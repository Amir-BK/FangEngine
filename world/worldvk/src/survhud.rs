// survhud - survival's screen (the richer look): the state of the HUD, the bag and container windows' mouse and keys, and where
// everything sits (`Layout`, one function of the frame's size, used by the clicks and by the drawing in survhud_draw.rs). The
// windows ask for things with Survival::act. Owner: the screen slice. Screen holds one, gives it every frame's input and size and
// draws it in its clean overlay.
//
// With a window open (I, or a searched container): left what is in the container or in the garment that lies there, then the places
// on the body, then the grids of what is worn (docs/design/inventory.md). The mouse moves a pointer, a click marks, a double click
// uses (eats, wears, takes in hand), a drag moves a thing (R turns it, Ctrl takes half a stack, onto a key of the hotbar binds it),
// X drops what is marked, M picks a thing up and puts it down with the arrows, I or Escape closes (Escape: main.rs). Enter acts on
// the mark: it takes the marked found thing, or uses the marked one. A click takes a found thing, the "take all" line takes
// everything. E: with only the bag open it is like Enter; with a container or a garment open it is not the screen's at all
// (survive_loot.rs: take all, or close an empty one). The figure stands while a window is open, so the arrows and WASD only move
// the mark.
//
// Test switches (environment), for scripted runs without a person: FANG_SURVHUD_LOG=1 writes what happened, and the bag, to
// stderr. FANG_SURVHUD_DEMO=found,search,low,die,carry,nomap,nogps makes a state that nothing in a script can reach yet, once,
// on the first frame: a searched container, a search under way, a hurt and bleeding player, a dead one, a daypack and a few things, a
// jacket with things in it at the feet, no map, no GPS.

use fang::host::{Input, BUTTON_LEFT, KEY_BRAKE, KEY_CTRL, KEY_DOWN, KEY_E, KEY_LEFT, KEY_M, KEY_R, KEY_RESTART, KEY_RIGHT, KEY_UP};
use survival::senses::Mind;
use fang::math::{cos, sin};
use survival::bag::{self, Cell, Stack, BACK, HANDS, HEAD, INSIDE, LEGS, LYING, PLACES, SHOULDER, SIDE, TOP, VEST};
use survival::item::{self, ItemId};
use survival::weapon;
use worldlib::game::Game;
use worldlib::survive::{Action, EventKind, Survival};
use worldlib::survive_loot::{Container, Search};

pub const FLASH: f32 = 0.6; // seconds of red at the edge after a blow
pub const HIT: f32 = 0.18; // seconds of the mark after a hit
pub const KILL: f32 = 1.6; // and of the word after a kill
pub const MESSAGE: f32 = 4.0; // seconds a line about dusk, night or dawn stays ...
pub const KEYS_SECONDS: f32 = 10.0; // the keys, after a new life
const AIM_KEYS: f32 = 5.0; // the keys of aiming, as one aims,
const AIM_TOLD: u8 = 3; // the first times
pub const HOTBAR_AWAKE: f32 = 4.0; // the hotbar stays bright this long after a change
const SEEN: &str = "They have seen you";
const TAKE_BAT: &str = "They have seen you. Take the bat"; // until it is taken
const DOUBLE_CLICK: f32 = 0.35;
pub const FOUND_COLUMNS: usize = 3;
pub const HOT: usize = 9;

#[derive(Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn has(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

// One stretch of cells of the window: a place on the body (one cell) or the grid of a garment.
#[derive(Clone, Copy)]
pub struct Pane {
    pub place: u8,  // as in Cell::place
    pub of: ItemId, // the garment whose grid it is (a grid only)
    pub cols: u8,
    pub rows: u8,
    pub at: Rect,   // its cells
}

impl Pane {
    pub fn body(&self) -> bool {
        self.place < PLACES
    }

    // The cells from (x, y), w wide and h high.
    pub fn cells(&self, x: u8, y: u8, w: u8, h: u8) -> Rect {
        let side = self.at.w / self.cols.max(1) as i32;
        Rect { x: self.at.x + x as i32 * side, y: self.at.y + y as i32 * side, w: w as i32 * side, h: h as i32 * side }
    }
}

// Where things are in a frame of w x h. `u` is 1 at 1280 x 720.
pub struct Layout {
    pub w: i32,
    pub h: i32,
    pub u: f32,
    pub text: i32, // a font pixel of the words
    pub cell: i32, // a cell of a grid
    pub pad: i32,
    pub title: i32, // the height of a title line
    pub panes: Vec<Pane>,
    pub found: Rect,   // the things of the open container (w 0 without one)
    pub found_n: usize,
    pub panel: Rect,   // round it all
}

impl Layout {
    pub fn new(w: i32, h: i32, s: &Survival) -> Layout {
        let u = ((h as f32) / 720.0).min((w as f32) / 1100.0).max(0.7);
        let least = if h >= 600 { 2 } else { 1 };
        let text = crate::screen::size(14.0 * u).max(least);
        // by the frame alone, so that nothing moves when something else is put on
        let c = (h / 24).min(w / 32).max(8);
        let pad = (16.0 * u) as i32;
        let title = (7 * text + 4).max(c * 7 / 10);
        let found_n = match &s.loot.container {
            Some(k) => k.items.len(),
            None => 0,
        };
        let has_found = s.loot.container.is_some() || s.lying().is_some();
        let left = if has_found { 7 * c + c / 2 } else { 0 };
        let body = 4 * c + c / 4;
        let total = left + body + c / 2 + 7 * c + c / 2 + 7 * c;
        let x0 = (w - total) / 2;
        let y0 = ((h * 45) / 100 - 10 * c).max(c / 2);
        let mut panes: Vec<Pane> = Vec::new();
        let places: [u8; 8] = [HEAD, TOP, VEST, LEGS, BACK, HANDS, SHOULDER, SIDE];
        for i in 0..places.len() {
            let x = x0 + left + (i % 2) as i32 * (2 * c + c / 4);
            let y = y0 + title + (i / 2) as i32 * (title + 2 * c + c / 8);
            panes.push(Pane { place: places[i], of: 0, cols: 1, rows: 1, at: Rect { x: x, y: y, w: 2 * c, h: 2 * c } });
        }
        let worn: [[u8; 3]; 2] = [[TOP, VEST, LEGS], [BACK, HANDS, HANDS]];
        for k in 0..2 {
            let x = x0 + left + body + c / 2 + k as i32 * (7 * c + c / 2);
            let mut y = y0;
            let n = if k == 0 { 3 } else { 2 };
            for i in 0..n {
                let what = match s.bag.get(Cell::on(worn[k][i])) {
                    Some(e) => e.item,
                    None => continue,
                };
                let (cols, rows) = bag::grid(what);
                if cols == 0 {
                    continue;
                }
                panes.push(Pane { place: INSIDE + worn[k][i], of: what, cols: cols, rows: rows, at: Rect { x: x, y: y + title, w: cols as i32 * c, h: rows as i32 * c } });
                y += title + rows as i32 * c + c / 4;
            }
        }
        let mut found = Rect { x: 0, y: 0, w: 0, h: 0 };
        if s.loot.container.is_some() {
            let step = 2 * c + c / 6;
            let rows = ((found_n + FOUND_COLUMNS - 1) / FOUND_COLUMNS).max(2) as i32;
            found = Rect { x: x0, y: y0 + title, w: FOUND_COLUMNS as i32 * step - c / 6, h: rows * step };
        } else if let Some(g) = s.lying() {
            let (cols, rows) = bag::grid(g.stack.item);
            panes.push(Pane { place: LYING, of: g.stack.item, cols: cols, rows: rows, at: Rect { x: x0, y: y0 + title, w: cols as i32 * c, h: rows as i32 * c } });
        }
        let (mut x1, mut y1, mut x2, mut y2) = (w, h, 0, 0);
        for p in panes.iter() {
            x1 = x1.min(p.at.x);
            y1 = y1.min(p.at.y - title);
            x2 = x2.max(p.at.x + p.at.w);
            y2 = y2.max(p.at.y + p.at.h);
        }
        if found.w > 0 {
            x1 = x1.min(found.x);
            x2 = x2.max(found.x + found.w);
        }
        if has_found {
            // room for the "take all" line
            let under = if found.w > 0 { found.y + found.h } else { y0 };
            y2 = y2.max(under + title + pad / 2);
        }
        let panel = Rect { x: x1 - pad, y: y1 - pad / 2, w: x2 - x1 + 2 * pad, h: y2 - y1 + pad };
        Layout { w: w, h: h, u: u, text: text, cell: c, pad: pad, title: title, panes: panes, found: found, found_n: found_n, panel: panel }
    }

    // Box `i` of the container's things.
    pub fn thing(&self, i: usize) -> Rect {
        let c = self.cell;
        let step = 2 * c + c / 6;
        Rect { x: self.found.x + (i % FOUND_COLUMNS) as i32 * step, y: self.found.y + (i / FOUND_COLUMNS) as i32 * step, w: 2 * c, h: 2 * c }
    }

    fn thing_at(&self, x: i32, y: i32) -> Option<usize> {
        for i in 0..self.found_n {
            if self.thing(i).has(x, y) {
                return Some(i);
            }
        }
        None
    }

    // The "take all" line, under the container's things or the grid of the garment that lies there.
    pub fn take_all(&self) -> Rect {
        let mut r = Rect { x: self.found.x, y: self.found.y + self.found.h, w: self.found.w, h: self.title + self.pad / 2 };
        for p in self.panes.iter() {
            if p.place == LYING {
                r = Rect { x: p.at.x, y: p.at.y + p.at.h, w: p.at.w, h: self.title + self.pad / 2 };
            }
        }
        r
    }

    // The cell of the window under (x, y).
    pub fn cell_at(&self, x: i32, y: i32) -> Option<Cell> {
        for p in self.panes.iter() {
            if p.at.has(x, y) {
                let side = p.at.w / p.cols.max(1) as i32;
                return Some(if p.body() { Cell::on(p.place) } else { Cell::new(p.place, ((x - p.at.x) / side) as u8, ((y - p.at.y) / side) as u8) });
            }
        }
        None
    }

    pub fn pane(&self, place: u8) -> Option<Pane> {
        for p in self.panes.iter() {
            if p.place == place {
                return Some(*p);
            }
        }
        None
    }

    // What a cell, and the thing that covers it, take up on the screen.
    pub fn rect_of(&self, s: &Survival, cell: Cell) -> Option<Rect> {
        let p = self.pane(cell.place)?;
        if p.body() {
            return Some(p.at);
        }
        if let Some(named) = s.covering(cell.place, cell.x, cell.y) {
            if let Some(e) = s.thing_in(named) {
                let (w, h) = bag::shape(e.item, e.turned);
                return Some(p.cells(e.x, e.y, w, h));
            }
        }
        Some(p.cells(cell.x, cell.y, 1, 1))
    }

    // The key `i` of the hotbar, low in the middle; raised over the bars in a window too narrow for both.
    pub fn hot(&self, i: usize, side: i32, row: i32) -> Rect {
        let cell = (38.0 * self.u) as i32;
        let gap = (4.0 * self.u) as i32;
        let wide = HOT as i32 * cell + (HOT as i32 - 1) * gap;
        let x0 = (self.w - wide) / 2;
        let lift = if x0 < side + gap { 4 * row + (8.0 * self.u) as i32 } else { 0 };
        let y = self.h - (crate::survhud_draw::FOOT * self.u) as i32 - cell - lift;
        Rect { x: x0 + i as i32 * (cell + gap), y: y, w: cell, h: cell }
    }

    fn hot_at(&self, x: i32, y: i32) -> Option<usize> {
        let side = (24.0 * self.u) as i32 + crate::survhud_draw::bars_width(self);
        for i in 0..HOT {
            if self.hot(i, side, 11 * self.text).has(x, y) {
                return Some(i);
            }
        }
        None
    }
}

pub struct SurvHud {
    pub width: i32,
    pub height: i32,
    // what fades
    pub flash: f32,
    pub flash_from: Option<(f64, f64)>, // where the blow came from; None: from nowhere (hunger, bleeding)
    pub hit: f32,
    pub kill: f32,      // the word after a kill,
    pub head: bool,     // which was a shot in the head
    pub road: bool,     // the last one died under the car
    pub streak: u32,    // kills one soon after the other
    pub best_kills: u32, // of the lives before this one, since the program began
    pub best_seconds: f64,
    last: (u32, f64),   // kills and seconds of this life at the last frame
    pub message: &'static str,
    pub message_left: f32,
    pub big: f32, // seconds the screen still says that a brute is coming
    pub keys_left: f32,
    pub aim_keys: f32, // seconds the keys of aiming are still shown,
    aim_was: usize,    // what is aimed with: 0 nothing, 1 over the shoulder, 2 down the sights,
    aim_told: [u8; 3], // and how often the keys of each have been shown
    pub hotbar_awake: f32,
    pub time: f32, // of this life, for blinking
    // the windows
    pub open: bool,
    pub px: i32, // the pointer
    pub py: i32,
    pub by_mouse: bool,       // the pointer moved since the mark last moved by keys
    pub in_found: bool,       // the mark is in the container
    pub found_at: usize,      // the marked thing of the container
    pub at: Cell,             // the marked cell
    pub drag: Option<Cell>,   // a thing the left button holds
    pub carry: Option<Cell>,  // one picked up with M
    pub turned: bool,         // how what is on its way will lie,
    pub grab: (u8, u8),       // and by which of its cells it is held
    clicked_at: Option<Cell>,
    since_click: f32,
    prev_keys: u64,
    prev_buttons: u8,
    prev_seconds: f64,
    bag_seen: u64,
    log: bool,
    logged: String,
    pulse_at: f64,
    demo: String,
}

fn bag_stamp(s: &Survival) -> u64 {
    let mut n = 1u64;
    for e in s.bag.list.iter() {
        let v = (((e.item as u64) << 40) | ((e.count as u64) << 24) | ((e.place as u64) << 16) | ((e.x as u64) << 8) | e.y as u64) * 2 + e.turned as u64;
        n = n.wrapping_mul(1000003).wrapping_add(v);
    }
    for h in s.bag.hot.iter() {
        let v = match h {
            Some(what) => *what as u64 + 1,
            None => 0,
        };
        n = n.wrapping_mul(1000003).wrapping_add(v);
    }
    n
}

// The thing that covers a cell, by its own cell; the cell itself if it is free.
fn named(s: &Survival, cell: Cell) -> Cell {
    s.covering(cell.place, cell.x, cell.y).unwrap_or(cell)
}

const PLACE_WORDS: [&str; 8] = ["hands", "head", "top", "vest", "legs", "back", "shoulder", "side"];

// A cell in the log: "legs", "in-legs@2,0", "lying@0,0".
fn cell_words(cell: Cell) -> String {
    if cell.place < PLACES {
        PLACE_WORDS[cell.place as usize].to_string()
    } else if cell.place == LYING {
        format!("lying@{},{}", cell.x, cell.y)
    } else {
        format!("in-{}@{},{}", PLACE_WORDS[(cell.place - INSIDE) as usize], cell.x, cell.y)
    }
}

// Which side of the screen a band comes from.
const BIG: f32 = 6.0; // seconds

fn from_where(yaw: f32, dx: f64, dy: f64, horde: bool) -> &'static str {
    let ahead = -dx * (sin(yaw) as f64) - dy * (cos(yaw) as f64);
    let side = dx * (cos(yaw) as f64) - dy * (sin(yaw) as f64);
    if horde {
        return if side.abs() > ahead.abs() {
            if side > 0.0 { "A horde is coming from the right" } else { "A horde is coming from the left" }
        } else if ahead > 0.0 {
            "A horde is coming from ahead"
        } else {
            "A horde is coming from behind you"
        };
    }
    if side.abs() > ahead.abs() {
        if side > 0.0 { "They have your scent: from the right" } else { "They have your scent: from the left" }
    } else if ahead > 0.0 {
        "They have your scent: ahead"
    } else {
        "They have your scent: behind you"
    }
}

const ANOTHER: &str = "Another survivor. Night is close";

impl SurvHud {
    pub fn new() -> SurvHud {
        SurvHud {
            width: 1280,
            height: 720,
            flash: 0.0,
            flash_from: None,
            hit: 0.0,
            kill: 0.0,
            head: false,
            road: false,
            streak: 0,
            best_kills: 0,
            best_seconds: 0.0,
            last: (0, 0.0),
            message: "",
            message_left: 0.0,
            big: 0.0,
            keys_left: KEYS_SECONDS,
            aim_keys: 0.0,
            aim_was: 0,
            aim_told: [0; 3],
            hotbar_awake: HOTBAR_AWAKE,
            time: 0.0,
            open: false,
            px: 0,
            py: 0,
            by_mouse: false,
            in_found: false,
            found_at: 0,
            at: Cell::on(HANDS),
            drag: None,
            carry: None,
            turned: false,
            grab: (0, 0),
            clicked_at: None,
            since_click: 10.0,
            prev_keys: 0,
            prev_buttons: 0,
            prev_seconds: 0.0,
            bag_seen: 0,
            log: std::env::var("FANG_SURVHUD_LOG").is_ok(),
            logged: String::new(),
            pulse_at: -1.0,
            demo: std::env::var("FANG_SURVHUD_DEMO").unwrap_or_default(),
        }
    }

    // The frame the next update's clicks are aimed in.
    pub fn set_size(&mut self, width: i32, height: i32) {
        self.width = width;
        self.height = height;
    }

    pub fn layout(&self, s: &Survival) -> Layout {
        Layout::new(self.width, self.height, s)
    }

    // Once a frame, after Game::update and before the survival step: `events` are those of the last step, each seen once.
    pub fn update(&mut self, input: &Input, game: &mut Game) {
        let s = match game.survival.as_mut() {
            Some(s) => s,
            None => return,
        };
        if s.seconds < self.prev_seconds {
            // a new life: nothing of the last one stays on the screen
            let mut fresh = SurvHud::new();
            fresh.width = self.width;
            fresh.height = self.height;
            fresh.prev_keys = input.keys;
            fresh.prev_buttons = input.buttons;
            fresh.demo = String::new();
            fresh.best_kills = self.best_kills.max(self.last.0);
            fresh.best_seconds = self.best_seconds.max(self.last.1);
            let later = s.clock.hour > 18.5;
            *self = fresh;
            if later {
                self.say(ANOTHER);
                self.message_left *= 1.6;
            }
        }
        self.prev_seconds = s.seconds;
        self.last = (s.kills, s.seconds);
        if !self.demo.is_empty() {
            let what = self.demo.clone();
            self.demo = String::new();
            demo(s, &what);
        }
        let dt = input.dt;
        self.time += dt;
        self.flash = (self.flash - dt).max(0.0);
        self.hit = (self.hit - dt).max(0.0);
        self.kill = (self.kill - dt).max(0.0);
        self.streak = s.streak;
        self.message_left = (self.message_left - dt).max(0.0);
        self.big = (self.big - dt).max(0.0);
        self.keys_left = (self.keys_left - dt).max(0.0);
        self.hotbar_awake = (self.hotbar_awake - dt).max(0.0);
        self.aim_keys = (self.aim_keys - dt).max(0.0);
        // (a button that has just gone down may still be a tap: that is not aiming over the shoulder yet)
        let aims = if s.sights.up { 2 } else if s.sights.allowed && s.player.aiming && s.sights.pressed < 0.0 && weapon::def(s.weapon()).gun { 1 } else { 0 };
        if aims != self.aim_was {
            self.aim_was = aims;
            self.aim_keys = 0.0;
            if aims > 0 && self.aim_told[aims] < AIM_TOLD {
                self.aim_told[aims] += 1;
                self.aim_keys = AIM_KEYS;
            }
        }
        self.since_click += dt;
        for i in 0..s.events.len() {
            let e = s.events[i];
            if e.kind == EventKind::Hurt {
                let dx = e.x - s.player.x;
                let dy = e.y - s.player.y;
                self.flash = FLASH;
                self.flash_from = if dx * dx + dy * dy > 1.0 { Some((e.x, e.y)) } else { None };
            } else if e.kind == EventKind::Hit {
                self.hit = HIT;
            } else if e.kind == EventKind::ZombieDied {
                self.kill = if s.mode.rewards { KILL } else { 0.0 };
                self.head = false;
                self.road = !s.player.on_foot && s.fight.shot > 0.1;
            } else if e.kind == EventKind::Headshot {
                self.head = true;
            } else if e.kind == EventKind::NightWarning {
                if self.message_left <= 0.0 || self.message != ANOTHER {
                    self.say("It is getting dark");
                }
            } else if e.kind == EventKind::NightFalls {
                self.say("Night");
            } else if e.kind == EventKind::FullPower && e.amount > 1.0 {
                self.say("FULL POWER. THEY WILL ALL HEAR IT.");
                self.message_left *= 1.6;
            } else if e.kind == EventKind::Dawn {
                self.say("Dawn");
            } else if e.kind == EventKind::CrateComes {
                self.say("A supply crate is coming down");
            } else if e.kind == EventKind::Band {
                self.say(from_where(game.cam.yaw, e.x - s.player.x, e.y - s.player.y, false));
            } else if e.kind == EventKind::Horde {
                self.say(from_where(game.cam.yaw, e.x - s.player.x, e.y - s.player.y, true));
                self.message_left *= 1.6;
            } else if e.kind == EventKind::Brute {
                self.big = BIG;
            } else if e.kind == EventKind::Hides && e.amount > 0.0 {
                self.say(if s.unseen() { "Keep still. They lose the trail" } else { "They saw you get in" });
            } else if e.kind == EventKind::TooFast {
                self.say("Stop the car first: Space");
            } else if e.kind == EventKind::Spoils {
                self.say(if s.streak / 10 % 2 == 1 { "From the bonnet: 15 rounds and a bandage" } else { "From the bonnet: 15 rounds" });
            } else if e.kind == EventKind::Stalker {
                self.say(if e.amount < 2.0 {
                    "Something stands there and looks at you"
                } else if e.amount < 3.0 {
                    "It is still there"
                } else if e.amount < 4.0 {
                    "It does not leave you"
                } else {
                    "It has stopped hiding"
                });
            } else if e.kind == EventKind::Barred && e.amount > 1.0 {
                self.say(if e.amount < 3.0 { "Barred. It holds much longer now" } else { "Nailed up again. It holds a while more" });
            } else if e.kind == EventKind::Used && e.amount == item::BANDAGE as f64 {
                self.say(if s.needs.bleeding > 0 { "Bandaged. You still bleed" } else { "Bandaged. Better" });
            } else if e.kind == EventKind::Used && e.amount == item::MEDKIT as f64 {
                self.say("Patched up. Much better");
            } else if e.kind == EventKind::NoRoom {
                self.say("No room for that");
            } else if e.kind == EventKind::Lands && e.amount > 0.0 {
                self.say("You come down hard");
            } else if e.kind == EventKind::StalkerDied {
                self.say("What followed you is dead. It had a medkit");
            } else if e.kind == EventKind::Decoy {
                self.say("The siren keeps them busy. Get away from it");
            } else if e.kind == EventKind::PickedUp && e.amount as u8 == item::FIRE_BOTTLE && s.bag.count(item::FIRE_BOTTLE) == 1 {
                self.say("G throws the fire bottle");
            } else if e.kind == EventKind::Smelt {
                self.say("They smell you");
            } else if e.kind == EventKind::Dragged {
                self.say("It drags you out");
            } else if e.kind == EventKind::Charge {
                self.say("It charges. Out of its way");
            } else if e.kind == EventKind::BruteDown {
                self.say("The brute is down. It dropped a gun");
                self.message_left *= 1.6;
            } else if e.kind == EventKind::Opening {
                self.say(if s.bag.count(item::BAT) > 0 { SEEN } else { TAKE_BAT });
            } else if e.kind == EventKind::PickedUp && e.amount as u8 == item::BAT && self.message == TAKE_BAT {
                self.message_left = 0.0;
            } else if e.kind == EventKind::HordeBroken {
                self.say("The horde is broken");
                self.message_left *= 1.6;
            } else if e.kind == EventKind::SecondWind {
                self.say("Second wind");
            } else if e.kind == EventKind::Prowls && e.amount == 0.0 {
                self.say("Something walks round the house");
            } else if e.kind == EventKind::Rises {
                self.say("It was not dead");
            } else if e.kind == EventKind::Reward {
                self.say(if e.amount < 20.0 { "Ten in a row. A crate for you" } else { "What a run. A crate for you" });
                self.message_left *= 1.6;
            }
        }
        let stamp = bag_stamp(s);
        if stamp != self.bag_seen {
            self.bag_seen = stamp;
            self.hotbar_awake = HOTBAR_AWAKE;
        }
        if self.log {
            self.write_log(s);
        }
        let pressed = input.keys & !self.prev_keys;
        let down = input.buttons & BUTTON_LEFT != 0;
        let clicked = down && self.prev_buttons & BUTTON_LEFT == 0;
        let released = !down && self.prev_buttons & BUTTON_LEFT != 0;
        self.prev_keys = input.keys;
        self.prev_buttons = input.buttons;
        if s.ui_open() && !s.player.on_foot {
            s.act(Action::Close);
        }
        if !s.ui_open() || s.dead || !s.player.on_foot {
            self.open = false;
            self.drag = None;
            self.carry = None;
            return;
        }
        let l = self.layout(s);
        let n = l.found_n;
        if !self.open {
            // opening: the mark, and the pointer on it
            self.open = true;
            self.in_found = n > 0;
            self.found_at = 0;
            self.at = s.selected;
            if l.rect_of(s, self.at).is_none() {
                self.at = Cell::on(HANDS);
            }
            let r = if self.in_found { l.thing(0) } else { l.rect_of(s, self.at).unwrap_or(l.panel) };
            self.px = r.x + r.w / 2;
            self.py = r.y + r.h / 2;
            self.by_mouse = false;
            self.drag = None;
            self.carry = None;
            self.clicked_at = None;
            // what was held when it opened is not a click in it
            return;
        }
        if self.in_found && s.loot.container.is_none() {
            self.in_found = false;
        }
        if n > 0 && self.found_at >= n {
            self.found_at = n - 1;
        }
        // (a grid that is gone takes the mark along)
        if l.rect_of(s, self.at).is_none() {
            self.at = Cell::on(HANDS);
        }
        if input.dx != 0 || input.dy != 0 {
            self.px = (self.px + input.dx).max(0).min(self.width - 1);
            self.py = (self.py + input.dy).max(0).min(self.height - 1);
            self.by_mouse = true;
            // the mark goes with the pointer, so that the keys mean what is shown as pointed at
            if self.drag.is_none() {
                if let Some(c) = l.cell_at(self.px, self.py) {
                    self.in_found = false;
                    self.mark(s, c);
                } else if self.carry.is_none() {
                    if let Some(i) = l.thing_at(self.px, self.py) {
                        self.in_found = true;
                        self.found_at = i;
                    }
                }
            }
        }
        if clicked {
            self.by_mouse = true;
            self.carry = None;
            if let Some(c) = l.cell_at(self.px, self.py) {
                self.in_found = false;
                self.mark(s, c);
                let thing = named(s, c);
                if self.clicked_at == Some(thing) && self.since_click <= DOUBLE_CLICK {
                    s.act(Action::Use(thing));
                    self.clicked_at = None;
                } else {
                    self.clicked_at = Some(thing);
                    self.since_click = 0.0;
                    if let Some(e) = s.thing_in(thing) {
                        self.drag = Some(thing);
                        self.turned = e.turned;
                        self.grab = if c.place < PLACES { (0, 0) } else { (c.x - e.x, c.y - e.y) };
                    }
                }
            } else if let Some(i) = l.thing_at(self.px, self.py) {
                self.in_found = true;
                self.found_at = i;
                s.act(Action::Take(i));
                self.clicked_at = None;
            } else if (n > 0 || s.lying().is_some()) && l.take_all().has(self.px, self.py) {
                s.act(Action::TakeAll);
            }
        }
        if released {
            if let Some(from) = self.drag {
                if let Some(key) = l.hot_at(self.px, self.py) {
                    s.act(Action::Bind(key, from));
                } else if let Some(c) = l.cell_at(self.px, self.py) {
                    let half = input.keys & KEY_CTRL != 0;
                    self.put(s, from, c, half);
                }
            }
            self.drag = None;
        }
        self.keys(&l, s, pressed, n);
    }

    fn mark(&mut self, s: &mut Survival, c: Cell) {
        self.at = c;
        s.act(Action::Select(named(s, c)));
    }

    // What is on its way from `from` is put down with the cell it is held by on `c`; onto a stack of the same: onto that.
    fn put(&mut self, s: &mut Survival, from: Cell, c: Cell, half: bool) {
        let e = match s.thing_in(from) {
            Some(e) => e,
            None => return,
        };
        let mut to = if c.place < PLACES { c } else { Cell::new(c.place, c.x.max(self.grab.0) - self.grab.0, c.y.max(self.grab.1) - self.grab.1) };
        let under = named(s, c);
        if under != from {
            if let Some(o) = s.thing_in(under) {
                if o.item == e.item && o.count < item::def(o.item).stack {
                    to = under;
                }
            }
        }
        if to == from && self.turned == e.turned {
            return;
        }
        let count = if half { e.count / 2 + e.count % 2 } else { e.count };
        s.act(Action::Move { from: from, to: to, turned: self.turned, count: count });
        s.act(Action::Select(to));
        self.at = to;
        self.clicked_at = None;
    }

    // The arrows (and WASD), Enter, E, M, R and X.
    fn keys(&mut self, l: &Layout, s: &mut Survival, pressed: u64, n: usize) {
        let dx: i32 = if pressed & KEY_LEFT != 0 { -1 } else if pressed & KEY_RIGHT != 0 { 1 } else { 0 };
        let dy: i32 = if pressed & KEY_UP != 0 { -1 } else if pressed & KEY_DOWN != 0 { 1 } else { 0 };
        if dx != 0 || dy != 0 {
            self.by_mouse = false;
            self.step_mark(l, s, dx, if dx != 0 { 0 } else { dy });
        }
        if pressed & KEY_R != 0 && (self.drag.is_some() || self.carry.is_some()) {
            self.turned = !self.turned;
            self.grab = (self.grab.1, self.grab.0);
        }
        if pressed & KEY_M != 0 && !self.in_found {
            match self.carry {
                Some(from) => {
                    self.put(s, from, self.at, false);
                    self.carry = None;
                }
                None => {
                    let thing = named(s, self.at);
                    if let Some(e) = s.thing_in(thing) {
                        self.carry = Some(thing);
                        self.turned = e.turned;
                        self.grab = (0, 0);
                    }
                }
            }
        }
        // E is the screen's only without a container or an open garment (with one it is loot's: take all, or close)
        let loot = s.loot.container.is_some() || s.lying().is_some();
        let act = pressed & KEY_RESTART != 0 || (pressed & KEY_E != 0 && !loot);
        if act {
            if self.in_found {
                if self.found_at < n {
                    s.act(Action::Take(self.found_at));
                }
            } else {
                match self.carry {
                    Some(from) => {
                        self.put(s, from, self.at, false);
                        self.carry = None;
                    }
                    None => {
                        let thing = named(s, self.at);
                        s.act(Action::Use(thing));
                    }
                }
            }
        }
        // survive.rs drops on X with the bag open; a container shows the bag without it being open
        if pressed & KEY_BRAKE != 0 && s.loot.container.is_some() && !s.bag_open {
            s.act(Action::Drop(named(s, self.at)));
        }
    }

    // The mark goes to the nearest other cell or found thing that way.
    fn step_mark(&mut self, l: &Layout, s: &mut Survival, dx: i32, dy: i32) {
        let from = if self.in_found { l.thing(self.found_at) } else { l.rect_of(s, self.at).unwrap_or(l.panel) };
        let (fx, fy) = (from.x + from.w / 2, from.y + from.h / 2);
        let mut best = 1 << 30;
        let mut to_cell: Option<Cell> = None;
        let mut to_found: Option<usize> = None;
        // how far a box is that way (None: it is not)
        let score = |r: Rect| -> Option<i32> {
            let (x, y) = (r.x + r.w / 2, r.y + r.h / 2);
            let along = (x - fx) * dx + (y - fy) * dy;
            let aside = ((x - fx) * dy).abs() + ((y - fy) * dx).abs();
            let past = if dx > 0 { x >= from.x + from.w } else if dx < 0 { x < from.x } else if dy > 0 { y >= from.y + from.h } else { y < from.y };
            if past { Some(along + 3 * aside) } else { None }
        };
        for p in l.panes.iter() {
            for y in 0..p.rows {
                for x in 0..p.cols {
                    if let Some(q) = score(p.cells(x, y, 1, 1)) {
                        if q < best {
                            best = q;
                            to_cell = Some(if p.body() { Cell::on(p.place) } else { Cell::new(p.place, x, y) });
                        }
                    }
                }
            }
        }
        // (nothing is carried into the container)
        if self.carry.is_none() {
            for i in 0..l.found_n {
                if let Some(q) = score(l.thing(i)) {
                    if q < best {
                        best = q;
                        to_found = Some(i);
                    }
                }
            }
        }
        if let Some(i) = to_found {
            self.in_found = true;
            self.found_at = i;
        } else if let Some(c) = to_cell {
            self.in_found = false;
            self.mark(s, c);
        }
    }

    fn say(&mut self, what: &'static str) {
        self.message = what;
        self.message_left = MESSAGE;
    }

    // FANG_SURVHUD_LOG: the events (but for the zombies' own), and the bag, the windows and the ground when they change.
    fn write_log(&mut self, s: &Survival) {
        // once a second how hot it is: health, stamina, kills, how many are after the player within 45 m, how near the nearest is (m)
        if s.seconds.floor() != self.pulse_at {
            self.pulse_at = s.seconds.floor();
            let mut after = 0;
            let mut near = 9999.0f64;
            for i in 0..s.foes.list.len() {
                let z = &s.foes.list[i];
                if !z.alive() {
                    continue;
                }
                let dx = z.x - s.player.x;
                let dy = z.y - s.player.y;
                let d = (dx * dx + dy * dy).sqrt();
                near = near.min(d);
                if d < 1500.0 && (z.mind == Mind::Chase || z.mind == Mind::Hunt) {
                    after += 1;
                }
            }
            eprintln!("survhud: pulse {} hp {} stamina {} kills {} after {} near {}{}", self.pulse_at as i64, s.needs.health.ceil() as i64, s.needs.stamina.ceil() as i64, s.kills, after, (near * 0.03).round() as i64, if s.dead { " DEAD" } else { "" });
        }
        for i in 0..s.events.len() {
            let e = s.events[i];
            let name = match e.kind {
                EventKind::PickedUp => "picked up",
                EventKind::Used => "used",
                EventKind::Dropped => "dropped",
                EventKind::NoRoom => "no room",
                EventKind::PlayerDied => "died",
                EventKind::Hurt if e.amount >= 2.0 => "hurt",
                EventKind::Door => "door",
                EventKind::DoorHit => "door hit",
                EventKind::DoorBroken => "door broken",
                EventKind::NightWarning => "night warning",
                EventKind::NightFalls => "night falls",
                EventKind::Dawn => "dawn",
                _ => continue,
            };
            let what = if e.kind == EventKind::PickedUp || e.kind == EventKind::Used || e.kind == EventKind::Dropped || e.kind == EventKind::NoRoom { item::def(e.amount as u8).name.to_string() } else { (e.amount as i64).to_string() };
            eprintln!("survhud: event {}: {}", name, what);
        }
        let mut line = String::from("bag");
        for e in s.bag.list.iter() {
            line.push_str(&format!(" {}:{}x{}{}", cell_words(Cell::of(e)), item::WORDS[e.item as usize], e.count, if e.turned { " turned" } else { "" }));
        }
        line.push_str(" | keys");
        for k in 0..s.bag.hot.len() {
            if let Some(what) = s.bag.hot[k] {
                line.push_str(&format!(" {}:{}", k + 1, item::WORDS[what as usize]));
            }
        }
        line.push_str(&format!(" | mark {} open {}", cell_words(s.selected), if s.ui_open() { 1 } else { 0 }));
        if let Some(c) = &s.loot.container {
            line.push_str(" | found");
            for st in c.items.iter() {
                line.push_str(&format!(" {}x{}", item::WORDS[st.item as usize], st.count));
            }
        }
        if let Some(g) = s.lying() {
            line.push_str(&format!(" | lying {}", item::WORDS[g.stack.item as usize]));
            for e in g.cargo.iter() {
                line.push_str(&format!(" {},{}:{}x{}", e.x, e.y, item::WORDS[e.item as usize], e.count));
            }
        }
        line.push_str(&format!(" | ground {}", s.loot.ground.len()));
        if line != self.logged {
            eprintln!("survhud: {}", line);
            eprintln!("survhud: report {}", s.report());
            self.logged = line;
        }
    }
}

// FANG_SURVHUD_DEMO (see the head of this file).
fn demo(s: &mut Survival, what: &str) {
    for part in what.split(',') {
        if part == "found" {
            let mut items: Vec<Stack> = Vec::new();
            items.push(Stack { item: item::BEANS, count: 2 });
            items.push(Stack { item: item::WATER, count: 1 });
            items.push(Stack { item: item::AMMO_9, count: 15 });
            items.push(Stack { item: item::BANDAGE, count: 3 });
            s.loot.container = Some(Container { title: "Kitchen cupboard", items: items });
        } else if part == "search" {
            s.loot.search = Some(Search { done: 1.6, need: 2.5 });
        } else if part == "low" {
            s.needs.health = 22.0;
            s.needs.food = 64.0;
            s.needs.water = 14.0;
            s.needs.stamina = 45.0;
            s.needs.bleed();
        } else if part == "die" {
            s.needs.health = 0.0;
        } else if part == "nomap" {
            s.map = false;
        } else if part == "nogps" {
            s.gps = false;
        } else if part == "jacket" {
            // (filled as one would fill it, then dropped)
            let mut with = bag::Bag::empty();
            with.add(item::JACKET, 1);
            with.add(item::BEANS, 1);
            with.add(item::BANDAGE, 2);
            let parted = with.lift(Cell::on(TOP));
            let (x, y, z) = (s.player.x, s.player.y, s.player.z);
            s.drop_parted(&parted, x, y, z);
        } else if part == "carry" {
            s.bag.add(item::DAYPACK, 1);
            s.bag.add(item::PISTOL, 1);
            s.bag.add(item::BAT, 1);
            s.bag.add(item::BEANS, 2);
            s.bag.add(item::WATER, 2);
            s.bag.add(item::BANDAGE, 3);
            s.bag.add(item::AMMO_9, 45);
            s.fight.loaded[survival::weapon::PISTOL as usize] = 12;
        }
    }
}
