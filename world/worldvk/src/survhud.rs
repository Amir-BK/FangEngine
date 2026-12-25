// survhud - survival's screen (the richer look): the state of the HUD, the bag and container windows' mouse and keys, and where
// everything sits (`Layout`, one function of the frame's size, used by the clicks and by the drawing in survhud_draw.rs). The
// windows ask for things with Survival::act. Owner: the screen slice. Screen holds one, gives it every frame's input and size and
// draws it in its clean overlay.
//
// With a window open (I, or a searched container): the mouse moves a pointer, click selects a pocket, double click uses it (a
// weapon or anything else: takes it in hand), drag moves a stack, X drops the marked pocket, M picks a stack up and puts it down
// with the arrows, I or Escape closes (Escape: main.rs). Enter acts on the mark: it takes the marked found thing, or uses the
// marked pocket. A click takes a found thing, the "take all" line takes everything. E: with only the bag open it is like Enter;
// with a container open it is not the screen's at all (survive_loot.rs: take all, or close an empty one). The figure stands while
// a window is open, so the arrows and WASD only move the mark.
//
// Test switches (environment), for scripted runs without a person: FANG_SURVHUD_LOG=1 writes what happened, and the bag, to
// stderr. FANG_SURVHUD_DEMO=found,search,low,die,carry,nomap,nogps makes a state that nothing in a script can reach yet, once,
// on the first frame: a searched container, a search under way, a hurt and bleeding player, a dead one, a few things in the bag, no map, no GPS.

use fang::host::{Input, BUTTON_LEFT, KEY_BRAKE, KEY_DOWN, KEY_E, KEY_LEFT, KEY_M, KEY_RESTART, KEY_RIGHT, KEY_UP};
use survival::senses::Mind;
use fang::math::{cos, sin};
use survival::bag::{Stack, POCKETS};
use survival::item::{self, Kind};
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
pub const COLUMNS: usize = 5;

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

// Where things are in a frame of w x h. `u` is 1 at 1280 x 720.
#[derive(Clone, Copy)]
pub struct Layout {
    pub w: i32,
    pub h: i32,
    pub u: f32,
    pub text: i32, // a font pixel of the words
    pub cell: i32, // a pocket of the windows
    pub gap: i32,
    pub pad: i32,
    pub title: i32, // the height of a window's title line
    pub bag: Rect,  // the bag window's panel
    pub found: Rect, // the container window's panel (w 0 without one)
    pub found_rows: usize,
    pub pockets: usize,
}

impl Layout {
    // `found`: how many things the open container holds, None without one.
    pub fn new(w: i32, h: i32, pockets: usize, found: Option<usize>) -> Layout {
        let cap = pockets.max(POCKETS);
        let u = ((h as f32) / 720.0).min((w as f32) / 1100.0).max(0.7);
        let least = if h >= 600 { 2 } else { 1 };
        let text = crate::screen::size(14.0 * u).max(least);
        let cell = (64.0 * u) as i32;
        let gap = (6.0 * u) as i32;
        let pad = (16.0 * u) as i32;
        let title = 7 * text + (10.0 * u) as i32;
        let columns = COLUMNS as i32;
        let wide = columns * cell + (columns - 1) * gap + 2 * pad;
        let bag_rows = ((cap + COLUMNS - 1) / COLUMNS) as i32;
        let bag_high = title + bag_rows * cell + (bag_rows - 1) * gap + 2 * pad;
        let found_rows = match found {
            Some(n) => ((n + COLUMNS - 1) / COLUMNS).max(2),
            None => 0,
        };
        // under its grid, the container has the "Take all" line
        let found_high = title + (found_rows as i32) * cell + (found_rows as i32 - 1) * gap + 2 * pad + title;
        let between = (12.0 * u) as i32;
        let mut bag = Rect { x: (w - wide) / 2, y: (h * 45) / 100 - bag_high / 2, w: wide, h: bag_high };
        let mut chest = Rect { x: 0, y: 0, w: 0, h: 0 };
        if found.is_some() {
            if 2 * wide + between <= w {
                bag.x = (w - 2 * wide - between) / 2;
                bag.y = (h * 45) / 100 - found_high.max(bag_high) / 2;
                chest = Rect { x: bag.x + wide + between, y: bag.y, w: wide, h: found_high };
            } else {
                // a narrow window: one over the other
                bag.y = ((h * 45) / 100 - (bag_high + between + found_high) / 2).max(0);
                chest = Rect { x: bag.x, y: bag.y + bag_high + between, w: wide, h: found_high };
            }
        }
        Layout { w: w, h: h, u: u, text: text, cell: cell, gap: gap, pad: pad, title: title, bag: bag, found: chest, found_rows: found_rows, pockets: cap }
    }

    fn cell_in(&self, window: Rect, i: usize) -> Rect {
        let column = (i % COLUMNS) as i32;
        let row = (i / COLUMNS) as i32;
        Rect { x: window.x + self.pad + column * (self.cell + self.gap), y: window.y + self.pad + self.title + row * (self.cell + self.gap), w: self.cell, h: self.cell }
    }

    pub fn pocket(&self, i: usize) -> Rect {
        self.cell_in(self.bag, i)
    }

    pub fn thing(&self, i: usize) -> Rect {
        self.cell_in(self.found, i)
    }

    pub fn take_all(&self) -> Rect {
        Rect { x: self.found.x + self.pad, y: self.found.y + self.found.h - self.pad - self.title, w: self.found.w - 2 * self.pad, h: self.title + self.pad / 2 }
    }

    pub fn pocket_at(&self, x: i32, y: i32) -> Option<usize> {
        for i in 0..self.pockets {
            if self.pocket(i).has(x, y) {
                return Some(i);
            }
        }
        None
    }

    fn thing_at(&self, x: i32, y: i32, n: usize) -> Option<usize> {
        for i in 0..n {
            if self.thing(i).has(x, y) {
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
    pub drag: Option<usize>,  // a pocket whose stack the left button holds
    pub carry: Option<usize>, // a pocket picked up with M
    clicked_at: Option<usize>,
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
    let mut n = s.hand as u64 + 1;
    let cap = s.bag.slots.len();
    n = n.wrapping_mul(1000003).wrapping_add(cap as u64);
    for i in 0..cap {
        let v = match s.bag.slot(i) {
            Some(st) => (st.item as u64) * 1000 + (st.count as u64) + 1,
            None => 0,
        };
        n = n.wrapping_mul(1000003).wrapping_add(v);
    }
    n
}

fn things(s: &Survival) -> Option<usize> {
    match &s.loot.container {
        Some(c) => Some(c.items.len()),
        None => None,
    }
}

// Eat, drink, dress with or equip it; anything else is taken in hand.
pub fn use_of(s: &Survival, i: usize) -> Option<Action> {
    let st = s.bag.slot(i)?;
    let k = item::def(st.item).kind;
    if k == Kind::Food || k == Kind::Drink || k == Kind::Heal || k == Kind::Gear || s.rag(i) {
        Some(Action::Use(i))
    } else {
        Some(Action::Hold(i))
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
            drag: None,
            carry: None,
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
        Layout::new(self.width, self.height, s.bag.slots.len(), things(s))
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
        let n = things(s).unwrap_or(0);
        if !self.open {
            // opening: the mark, and the pointer on it
            self.open = true;
            self.in_found = n > 0;
            self.found_at = 0;
            let r = if self.in_found { l.thing(0) } else { l.pocket(s.selected.min(l.pockets - 1)) };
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
        if input.dx != 0 || input.dy != 0 {
            self.px = (self.px + input.dx).max(0).min(self.width - 1);
            self.py = (self.py + input.dy).max(0).min(self.height - 1);
            self.by_mouse = true;
            // the mark goes with the pointer, so that the keys mean what is shown as pointed at
            if self.drag.is_none() {
                if let Some(i) = l.pocket_at(self.px, self.py) {
                    self.in_found = false;
                    s.selected = i;
                } else if self.carry.is_none() {
                    if let Some(i) = l.thing_at(self.px, self.py, n) {
                        self.in_found = true;
                        self.found_at = i;
                    }
                }
            }
        }
        if clicked {
            self.by_mouse = true;
            self.carry = None;
            if let Some(i) = l.pocket_at(self.px, self.py) {
                self.in_found = false;
                s.act(Action::Select(i));
                if self.clicked_at == Some(i) && self.since_click <= DOUBLE_CLICK {
                    if let Some(a) = use_of(s, i) {
                        s.act(a);
                    }
                    self.clicked_at = None;
                } else {
                    self.clicked_at = Some(i);
                    self.since_click = 0.0;
                    if s.bag.slot(i).is_some() {
                        self.drag = Some(i);
                    }
                }
            } else if let Some(i) = l.thing_at(self.px, self.py, n) {
                self.in_found = true;
                self.found_at = i;
                s.act(Action::Take(i));
                self.clicked_at = None;
            } else if n > 0 && l.take_all().has(self.px, self.py) {
                s.act(Action::TakeAll);
            }
        }
        if released {
            if let Some(from) = self.drag {
                if let Some(to) = l.pocket_at(self.px, self.py) {
                    if to != from {
                        s.act(Action::Move(from, to));
                        s.act(Action::Select(to));
                        self.clicked_at = None;
                    }
                }
            }
            self.drag = None;
        }
        self.keys(s, pressed, n);
    }

    // The arrows (and WASD), Enter, E, M and X.
    fn keys(&mut self, s: &mut Survival, pressed: u64, n: usize) {
        let dx: i32 = if pressed & KEY_LEFT != 0 { -1 } else if pressed & KEY_RIGHT != 0 { 1 } else { 0 };
        let dy: i32 = if pressed & KEY_UP != 0 { -1 } else if pressed & KEY_DOWN != 0 { 1 } else { 0 };
        if dx != 0 || dy != 0 {
            self.by_mouse = false;
            let l = self.layout(s);
            let has_found = s.loot.container.is_some();
            let stacked = has_found && l.found.x == l.bag.x;
            let columns = COLUMNS as i32;
            let bag_rows = ((l.pockets + COLUMNS - 1) / COLUMNS) as i32;
            let rows = if self.in_found { l.found_rows as i32 } else { bag_rows };
            let at = if self.in_found { self.found_at } else { s.selected.min(l.pockets - 1) } as i32;
            let mut column = at % columns + dx;
            let mut row = at / columns + dy;
            let mut over = self.in_found;
            // past the edge that faces the other window: into it
            if has_found && self.carry.is_none() {
                if !self.in_found && n > 0 && ((!stacked && column >= columns) || (stacked && row >= rows)) {
                    over = true;
                    column = if stacked { column } else { 0 };
                    row = if stacked { 0 } else { row.min(l.found_rows as i32 - 1) };
                } else if self.in_found && ((!stacked && column < 0) || (stacked && row < 0)) {
                    over = false;
                    column = if stacked { column } else { columns - 1 };
                    row = if stacked { bag_rows - 1 } else { row.min(bag_rows - 1) };
                }
            }
            let rows = if over { l.found_rows as i32 } else { bag_rows };
            column = column.max(0).min(columns - 1);
            row = row.max(0).min(rows - 1);
            let to = (row * columns + column) as usize;
            self.in_found = over;
            if over {
                self.found_at = if n == 0 { 0 } else { to.min(n - 1) };
            } else {
                s.act(Action::Select(to.min(l.pockets - 1)));
            }
        }
        if pressed & KEY_M != 0 && !self.in_found {
            match self.carry {
                Some(from) => {
                    s.act(Action::Move(from, s.selected));
                    self.carry = None;
                }
                None => {
                    if s.bag.slot(s.selected).is_some() {
                        self.carry = Some(s.selected);
                    }
                }
            }
        }
        // E is the screen's only without a container (with one it is loot's: take all, or close)
        let act = pressed & KEY_RESTART != 0 || (pressed & KEY_E != 0 && s.loot.container.is_none());
        if act {
            if self.in_found {
                if self.found_at < n {
                    s.act(Action::Take(self.found_at));
                }
            } else {
                match self.carry {
                    Some(from) => {
                        s.act(Action::Move(from, s.selected));
                        self.carry = None;
                    }
                    None => {
                        if let Some(a) = use_of(s, s.selected) {
                            s.act(a);
                        }
                    }
                }
            }
        }
        // survive.rs drops on X with the bag open; a container shows the bag without it being open
        if pressed & KEY_BRAKE != 0 && s.loot.container.is_some() && !s.bag_open {
            s.act(Action::Drop(s.selected));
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
            let what = if e.kind == EventKind::PickedUp || e.kind == EventKind::Used || e.kind == EventKind::Dropped { item::def(e.amount as u8).name.to_string() } else { (e.amount as i64).to_string() };
            eprintln!("survhud: event {}: {}", name, what);
        }
        let mut line = String::from("bag");
        for i in 0..s.bag.slots.len() {
            if let Some(st) = s.bag.slot(i) {
                line.push_str(&format!(" {}:{}x{}", i, item::WORDS[st.item as usize], st.count));
            }
        }
        line.push_str(&format!(" | hand {} mark {} open {}", s.hand, s.selected, if s.ui_open() { 1 } else { 0 }));
        if let Some(c) = &s.loot.container {
            line.push_str(" | found");
            for st in c.items.iter() {
                line.push_str(&format!(" {}x{}", item::WORDS[st.item as usize], st.count));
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
        } else if part == "carry" {
            s.bag.add(item::PISTOL, 1);
            s.bag.add(item::BAT, 1);
            s.bag.add(item::BEANS, 3);
            s.bag.add(item::WATER, 2);
            s.bag.add(item::BANDAGE, 3);
            s.bag.add(item::AMMO_9, 45);
            s.fight.loaded[survival::weapon::PISTOL as usize] = 12;
        }
    }
}
