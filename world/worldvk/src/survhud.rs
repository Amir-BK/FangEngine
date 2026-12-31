// survhud - survival's screen (the richer look): the state of the HUD, where its hotbar sits (`Layout`), and the inventory window's
// place in it. The window itself is worldlib's invwin (where things sit, mouse, keys, pad) drawn by invdraw.rs with invpics.rs'
// pictures: this gives it what survival holds (Survival::window_view) and passes what it asks for to Survival::act. Owner: the
// screen slice. Screen holds one, gives it every frame's input and size and draws it in its clean overlay.
//
// Test switches (environment), for scripted runs without a person: FANG_SURVHUD_LOG=1 writes what happened, and the bag, to
// stderr. FANG_SURVHUD_DEMO=found,search,low,die,carry,dressed,litter,packs,nomap,nogps makes a state that nothing in a script can reach
// yet, once, on the first frame: a searched container, a search under way, a hurt and bleeding player, a dead one, a daypack and a
// few things, the largest clothes with things in them (instead of carry), a jacket, a full hiking pack and loose things at the
// feet (`jacket`: the jacket alone; `packs`: a filled hiking pack and jacket, an empty daypack and a few things), no map, no GPS.

use fang::host::{Input, BUTTON_LEFT, KEY_CTRL};
use fang::math::{cos, sin};
use survival::bag::{self, Bag, Cell, Stack, BACK, FITTED, HANDS, INSIDE, PLACES, TOP};
use survival::item;
use survival::weapon;
use worldlib::game::Game;
use worldlib::invwin::{self, Spot, Window, NOWHERE, PLACE_WORDS};
use worldlib::survive::{EventKind, Survival};
use worldlib::survive_loot::{Container, Search};
use worldlib::survive_npcs::PLAYER;

use crate::invpics::{Pictures, Portrait};

pub use worldlib::invwin::Rect;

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
pub const HOT: usize = 9;

// Where things are on the screen in a frame of w x h. `u` is 1 at 1280 x 720.
pub struct Layout {
    pub w: i32,
    pub h: i32,
    pub u: f32,
    pub text: i32, // a font pixel of the words
}

impl Layout {
    pub fn new(w: i32, h: i32) -> Layout {
        let u = ((h as f32) / 720.0).min((w as f32) / 1100.0).max(0.7);
        let least = if h >= 600 { 2 } else { 1 };
        Layout { w: w, h: h, u: u, text: crate::screen::size(14.0 * u).max(least) }
    }

    // The key `i` of the hotbar, low in the middle; raised over the bars in a window too narrow for both (`side`: what the bars take
    // of its width, `row`: the height of one of their rows).
    pub fn hot(&self, i: usize, side: i32, row: i32) -> Rect {
        let cell = (34.0 * self.u) as i32;
        let gap = (2.0 * self.u) as i32;
        let wide = HOT as i32 * cell + (HOT as i32 - 1) * gap;
        let x0 = (self.w - wide) / 2;
        let lift = if x0 < side + gap { 4 * row + (8.0 * self.u) as i32 } else { 0 };
        let y = self.h - (crate::survhud_draw::FOOT * self.u) as i32 - cell - lift;
        Rect { x: x0 + i as i32 * (cell + gap), y: y, w: cell, h: cell }
    }

    // All nine. With the inventory window open the bars are not drawn, and nothing is in their way.
    pub fn keys(&self, open: bool) -> [Rect; 9] {
        let side = if open { -self.w } else { (24.0 * self.u) as i32 + crate::survhud_draw::bars_width(self) };
        let mut keys = [Rect { x: 0, y: 0, w: 0, h: 0 }; 9];
        for i in 0..HOT {
            keys[i] = self.hot(i, side, 11 * self.text);
        }
        keys
    }
}

pub struct SurvHud {
    pub width: i32,
    pub height: i32,
    // what fades
    pub flash: f32,
    pub numbers: bool, // Tab's stand high on the left (screen.rs)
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
    pub win: Window,            // the inventory window
    pub craft: crate::craftdraw::CraftHud, // focused 3D blueprint overlay
    pub pics: Option<Pictures>, // of the things and the figure, made at the first frame of a life in survival
    pub faces: Vec<Portrait>,   // of the four in Squad, and of whom they came for
    pub half: bool,             // Ctrl is held: half a stack goes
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

// The log's words, a shared world's too (onlinebag.rs): the checks read them.

// "bag legs:jeansx1 ... | keys 2:beans | mark hands open 1".
pub fn bag_words(bag: &Bag, mark: Cell, open: bool) -> String {
    let mut line = String::from("bag");
    for e in bag.list.iter() {
        line.push_str(&format!(" {}:{}x{}{}", cell_words(Cell::of(e)), item::WORDS[e.item as usize], e.count, if e.turned { " turned" } else { "" }));
    }
    line.push_str(" | keys");
    for k in 0..bag.hot.len() {
        if let Some(what) = bag.hot[k] {
            line.push_str(&format!(" {}:{}", k + 1, item::WORDS[what as usize]));
        }
    }
    line.push_str(&format!(" | mark {} open {}", cell_words(mark), if open { 1 } else { 0 }));
    line
}

// " at in-back@0,0 scroll 0,0": where the open window's own mark is.
pub fn window_words(win: &Window) -> String {
    let at = match win.mark {
        Spot::Cell(c) => cell_words(c),
        Spot::Near(id) => format!("near {}", id),
        Spot::Found(i) => format!("found {}", i),
        Spot::All(place) => format!("all{}", all_words(place)),
        Spot::Ground => "ground".to_string(),
        Spot::Key(k) => format!("key {}", k + 1),
    };
    format!(" at {} scroll {},{}", at, win.scroll[0], win.scroll[1])
}

// (for the checks, which aim at cells: where the window's parts are)
pub fn layout_words(l: &invwin::Layout) -> String {
    let mut parts = format!("layout cell {} panel {},{},{},{}", l.cell, l.panel.x, l.panel.y, l.panel.w, l.panel.h);
    for p in l.panes.iter() {
        parts.push_str(&format!(" {}={},{}", cell_words(Cell::new(p.place, 0, 0)), p.at.x, p.at.y));
    }
    for t in l.tiles.iter() {
        let name = match t.spot {
            Spot::Near(id) if t.head => format!("head{}", id),
            Spot::Near(id) => format!("near{}", id),
            Spot::Found(i) => format!("found{}", i),
            _ => "tile".to_string(),
        };
        parts.push_str(&format!(" {}={},{}", name, t.at.x, t.at.y));
    }
    for &(place, a) in l.all.iter() {
        parts.push_str(&format!(" all{}={},{}", all_words(place), a.x, a.y));
    }
    // (foot: where the column of what is worn ends; the rest of it is scrolled to)
    parts.push_str(&format!(" foot={},{}", l.views[2].x, l.views[2].y + l.views[2].h));
    parts.push_str(&format!(" ground={},{} key1={},{}", l.ground.x, l.ground.y, l.keys[0].x, l.keys[0].y));
    parts
}

// Whose "take all": the container's (nothing), or a section's by its slot.
fn all_words(place: u8) -> String {
    bag::lies(place).map_or(String::new(), |k| k.to_string())
}

// A cell in the log: "legs", "in-legs@2,0", "lying0@0,0" (of the garment shown in slot 0).
fn cell_words(cell: Cell) -> String {
    if cell == NOWHERE {
        "vicinity".to_string()
    } else if cell.place < PLACES {
        PLACE_WORDS[cell.place as usize].to_string()
    } else if let Some(k) = bag::lies(cell.place) {
        format!("lying{}@{},{}", k, cell.x, cell.y)
    } else if cell.place == FITTED {
        format!("fitted@{}", cell.x)
    } else {
        format!("in-{}@{},{}", PLACE_WORDS[(cell.place - INSIDE) as usize], cell.x, cell.y)
    }
}

// Is the player near enough to a house at (x, y) to hear it (survival::collapse)?
fn heard(s: &Survival, x: f64, y: f64) -> bool {
    let (dx, dy) = (x - s.player.x, y - s.player.y);
    dx * dx + dy * dy < survival::collapse::GROAN_HEARD * survival::collapse::GROAN_HEARD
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

// The same for a band of people.
fn raid_from(yaw: f32, dx: f64, dy: f64) -> &'static str {
    let ahead = -dx * (sin(yaw) as f64) - dy * (cos(yaw) as f64);
    let side = dx * (cos(yaw) as f64) - dy * (sin(yaw) as f64);
    if side.abs() > ahead.abs() {
        if side > 0.0 { "Armed people are looking for you: from the right" } else { "Armed people are looking for you: from the left" }
    } else if ahead > 0.0 {
        "Armed people are looking for you: ahead"
    } else {
        "Armed people are looking for you: behind you"
    }
}

const ANOTHER: &str = "Another survivor. Night is close";

impl SurvHud {
    pub fn new() -> SurvHud {
        SurvHud {
            width: 1280,
            height: 720,
            flash: 0.0,
            numbers: false,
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
            win: Window::new(),
            craft: crate::craftdraw::CraftHud::new(),
            pics: None,
            half: false,
            prev_buttons: 0,
            prev_seconds: 0.0,
            bag_seen: 0,
            log: std::env::var("FANG_SURVHUD_LOG").is_ok(),
            logged: String::new(),
            pulse_at: -1.0,
            faces: Vec::new(),
            demo: std::env::var("FANG_SURVHUD_DEMO").unwrap_or_default(),
        }
    }

    // The frame the next update's clicks are aimed in.
    pub fn set_size(&mut self, width: i32, height: i32) {
        self.width = width;
        self.height = height;
    }

    // Once a frame, after Game::update and before the survival step: `events` are those of the last step, each seen once.
    pub fn update(&mut self, input: &Input, game: &mut Game) {
        // (in Squad the window is that of whoever is being equipped, and its pointer the game's own)
        let kit = game.squad_kit().map(|k| k.look);
        let at = game.squad.as_ref().map_or([0.0; 2], |q| q.view.pointer);
        let outfit = kit.unwrap_or(game.ch.outfit);
        let mut led = *input;
        if kit.is_some() && self.win.open {
            led.dx = at[0] as i32 - self.win.px;
            led.dy = at[1] as i32 - self.win.py;
        }
        let input = &led;
        let s = match game.survival.as_mut() {
            Some(s) => s,
            None => return,
        };
        if s.seconds < self.prev_seconds {
            // a new life: nothing of the last one stays on the screen
            let mut fresh = SurvHud::new();
            fresh.width = self.width;
            fresh.height = self.height;
            fresh.win.shut(input);
            fresh.pics = self.pics.take();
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
        if let Some(q) = &game.squad {
            for (n, k) in q.units.iter().filter(|k| k.ours).enumerate() {
                if n >= self.faces.len() {
                    self.faces.push(Portrait::new(k.look));
                } else if !self.faces[n].shows(&k.look) {
                    self.faces[n] = Portrait::new(k.look);
                }
            }
        }
        if self.pics.is_none() {
            self.pics = Some(Pictures::new());
        }
        if let Some(p) = self.pics.as_mut() {
            p.tint(game.ch.chosen);
        }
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
            } else if e.kind == EventKind::NpcDied && s.npcs.at(e.amount as u32).map_or(false, |k| s.npcs.list[k].killer == PLAYER) {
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
            } else if e.kind == EventKind::NpcRaid {
                self.say(raid_from(game.cam.yaw, e.x - s.player.x, e.y - s.player.y));
                self.message_left *= 1.6;
            } else if e.kind == EventKind::Brute {
                self.big = BIG;
            } else if e.kind == EventKind::Hides && e.amount > 0.0 {
                self.say(if s.unseen() { "Keep still. They lose the trail" } else { "They saw you get in" });
            } else if e.kind == EventKind::TooFast {
                self.say("Stop the car first: Space");
            } else if e.kind == EventKind::CarDies && e.amount > 0.0 {
                self.say("The engine is dead");
            } else if e.kind == EventKind::CarBurns {
                self.say(if s.mode.tanks { "The car is burning and will blow up: get out (F)" } else { "The car is burning: get out (F)" });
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
                let pack = survival::bag::slot(e.amount as u8) == survival::bag::BACK;
                self.say(if s.mode.round && pack && s.bag.has_pack() { "Your backpack is as large" } else { "No room for that" });
            } else if e.kind == EventKind::NoFit {
                self.say(survival::fit::no_fit_words(e.amount as u8));
            } else if e.kind == EventKind::Lands && e.amount > 0.0 {
                self.say("You come down hard");
            } else if e.kind == EventKind::StalkerDied {
                self.say("What followed you is dead. It had a medkit");
            } else if e.kind == EventKind::Decoy {
                self.say("The siren keeps them busy. Get away from it");
            } else if e.kind == EventKind::PickedUp && e.amount as u8 == item::GRENADE && s.bag.count(item::GRENADE) == 1 {
                self.say("G throws the grenade");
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
            } else if e.kind == EventKind::SiegeOver {
                let how = e.amount as u32 % 10;
                self.say(if how == 3 {
                    "They have lost you"
                } else if how == 4 {
                    "You have left the siege behind"
                } else if e.amount >= 10.0 {
                    "Not one got in. The siege is over"
                } else if how == 1 {
                    "The siege is broken"
                } else {
                    "They give up. The siege is over"
                });
                self.message_left *= 1.6;
            } else if e.kind == EventKind::HordeBroken {
                self.say("The horde is broken");
                self.message_left *= 1.6;
            } else if e.kind == EventKind::SecondWind {
                self.say("Second wind");
            } else if e.kind == EventKind::Prowls && e.amount == 0.0 {
                self.say("Something walks round the house");
            } else if e.kind == EventKind::Rises {
                self.say("It was not dead");
            } else if e.kind == EventKind::HouseGroans && s.collapse.first == Some((e.x, e.y)) && heard(s, e.x, e.y) {
                self.say(if s.collapse.tree_on_it { "A tree lies on the house, and it groans. It will not hold much longer" } else { "The house groans. Its walls will not hold much longer" });
                self.message_left *= 1.6;
            } else if e.kind == EventKind::HouseCracks && heard(s, e.x, e.y) {
                self.say("It is coming down. Get out!");
                self.message_left *= 1.6;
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
        let pressed_left = (input.buttons & BUTTON_LEFT != 0) && (self.prev_buttons & BUTTON_LEFT == 0);
        self.prev_buttons = input.buttons;
        self.half = input.keys & KEY_CTRL != 0;
        if s.ui_open() && !s.player.on_foot {
            s.act(worldlib::survive::Action::Close);
        }
        if !s.ui_open() || s.dead || !s.player.on_foot {
            self.win.shut(input);
            self.craft.shut(input);
            return;
        }
        if s.loot.container.is_none() {
            if let Some(bp_id) = s.craft.active {
                self.win.shut(input);
                self.craft.update(input, game, self.width, self.height, bp_id);
                return;
            }
        }
        self.craft.shut(input);
        if let Some(p) = self.pics.as_mut() {
            p.dress(outfit, s.slung());
        }
        let keys = Layout::new(self.width, self.height).keys(true);
        let mut asks = Vec::new();
        {
            let view = s.window_view(outfit);
            self.win.update(input, &view, self.width, self.height, keys, &mut asks);
            if s.loot.container.is_none() && pressed_left && self.win.drag.is_none() && self.win.by_mouse {
                let inv_l = self.win.layout(&view, self.width, self.height, keys);
                if let Some(list) = crate::craftdraw::list(&inv_l, s) {
                    for &(at, ri, _here) in list.rows.iter() {
                        if at.has(self.win.px, self.win.py) {
                            asks.push(worldlib::survive::Action::CraftPlace(s.recipe(ri)));
                            break;
                        }
                    }
                }
                if let Some(kind) = crate::fortifydraw::clicked(s, &inv_l, self.win.px, self.win.py) {
                    asks.push(worldlib::survive::Action::FortPlan(kind));
                }
            }
        }
        for a in asks {
            s.act(a);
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
                if d < 1500.0 && z.after_player() {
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
                EventKind::PartOn => "part on",
                EventKind::PartOff => "part off",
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
            let what = if e.kind == EventKind::PickedUp || e.kind == EventKind::Used || e.kind == EventKind::Dropped || e.kind == EventKind::NoRoom || e.kind == EventKind::PartOn || e.kind == EventKind::PartOff { item::def(e.amount as u8).name.to_string() } else { (e.amount as i64).to_string() };
            eprintln!("survhud: event {}: {}", name, what);
        }
        let mut line = bag_words(&s.bag, s.selected, s.ui_open());
        if self.win.open {
            line.push_str(&window_words(&self.win));
        }
        if let Some(c) = &s.loot.container {
            line.push_str(" | found");
            for st in c.items.iter() {
                line.push_str(&format!(" {}x{}", item::WORDS[st.item as usize], st.count));
            }
        }
        for k in 0..bag::SHOWN {
            if let Some(g) = s.lying(k) {
                line.push_str(&format!(" | lying {}", item::WORDS[g.stack.item as usize]));
                for e in g.cargo.iter() {
                    line.push_str(&format!(" {},{}:{}x{}", e.x, e.y, item::WORDS[e.item as usize], e.count));
                }
            }
        }
        line.push_str(&format!(" | ground {}", s.loot.ground.len()));
        for g in s.loot.ground.iter() {
            line.push_str(&format!(" {}:{}x{}", g.id, item::WORDS[g.stack.item as usize], g.stack.count));
            if g.cargo.len() > 0 {
                line.push_str(&format!("+{}", g.cargo.len()));
            }
        }
        if line != self.logged {
            eprintln!("survhud: {}", line);
            eprintln!("survhud: report {}", s.report());
            if self.win.open {
                let l = self.win.layout(&s.window_view(worldlib::people::Outfit::default()), self.width, self.height, Layout::new(self.width, self.height).keys(true));
                eprintln!("survhud: {}", layout_words(&l));
            }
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
        } else if part == "litter" {
            // a jacket and a full hiking pack to open, and loose things, some more than a stack
            let mut with = bag::Bag::empty();
            with.add(item::JACKET, 1);
            with.add(item::BEANS, 1);
            with.add(item::BANDAGE, 2);
            let jacket = with.lift(Cell::on(TOP));
            let mut full = bag::Bag::empty();
            full.add(item::HIKING_PACK, 1);
            for (what, n) in [(item::MOSIN, 1), (item::SMG, 1), (item::MEDKIT, 1), (item::SHOTGUN, 1), (item::BEANS, 3), (item::WATER, 2), (item::HATCHET, 1), (item::CEREAL, 1), (item::WOOD, 5), (item::NAILS, 40)] {
                full.add(what, n);
            }
            let pack = full.lift(Cell::on(BACK));
            let (x, y, z) = (s.player.x, s.player.y, s.player.z);
            s.drop_parted(&jacket, x, y, z);
            s.drop_parted(&pack, x, y, z);
            for (what, n) in [(item::WATER, 1), (item::BEANS, 2), (item::AMMO_308, 12), (item::MOSIN, 1), (item::CAP, 1), (item::BANDAGE, 6)] {
                s.drop_stack(Stack { item: what, count: n }, x, y, z);
            }
        } else if part == "packs" {
            // a filled hiking pack, a filled jacket, an empty daypack and a few loose things
            let (x, y, z) = (s.player.x, s.player.y, s.player.z);
            let mut full = bag::Bag::empty();
            full.add(item::HIKING_PACK, 1);
            for (what, n) in [(item::MOSIN, 1), (item::HATCHET, 1), (item::MEDKIT, 1), (item::BEANS, 3), (item::WATER, 2), (item::CEREAL, 1), (item::WOOD, 5), (item::NAILS, 40)] {
                full.add(what, n);
            }
            let pack = full.lift(Cell::on(BACK));
            let mut with = bag::Bag::empty();
            with.add(item::JACKET, 1);
            for (what, n) in [(item::BEANS, 1), (item::BANDAGE, 2), (item::AMMO_9, 30)] {
                with.add(what, n);
            }
            let jacket = with.lift(Cell::on(TOP));
            s.drop_parted(&pack, x, y, z);
            s.drop_parted(&jacket, x, y, z);
            for (what, n) in [(item::DAYPACK, 1), (item::WATER, 1), (item::APPLE, 2), (item::AMMO_308, 12), (item::CAP, 1)] {
                s.drop_stack(Stack { item: what, count: n }, x, y, z);
            }
        } else if part == "dressed" {
            // the largest clothes, with something in each
            for what in [item::HIKING_PACK, item::JACKET, item::VEST, item::CARGO_PANTS, item::BOONIE] {
                if let Some(left) = s.bag.put_on(&[bag::loose(what, 1)]) {
                    let (x, y, z) = (s.player.x, s.player.y, s.player.z);
                    s.drop_parted(&left, x, y, z);
                }
            }
            s.bag.take(Cell::on(HANDS), 1);
            for (what, n) in [(item::PISTOL, 1), (item::BAT, 1), (item::RIFLE, 1), (item::BEANS, 3), (item::WATER, 2), (item::BANDAGE, 7), (item::AMMO_9, 75), (item::MEDKIT, 1), (item::KNIFE, 1), (item::SOUP, 2), (item::CEREAL, 1), (item::CHOCOLATE, 2), (item::TAPE, 1), (item::NAILS, 60), (item::SHELLS, 20), (item::APPLE, 3)] {
                s.bag.add(what, n);
            }
            s.fight.loaded[survival::weapon::PISTOL as usize] = 12;
        } else if part == "carry" {
            s.bag.add(item::DAYPACK, 1);
            s.bag.add(item::PISTOL, 1);
            s.bag.add(item::BAT, 1);
            s.bag.add(item::BEANS, 2);
            s.bag.add(item::WATER, 2);
            s.bag.add(item::BANDAGE, 3);
            s.bag.add(item::AMMO_9, 45);
            s.fight.loaded[survival::weapon::PISTOL as usize] = 12;
        } else if part == "armed" {
            // every place for weapons full, and the hands
            for what in [item::PISTOL, item::REVOLVER, item::AK, item::SMG, item::FIRE_AXE] {
                s.bag.add(what, 1);
            }
        }
    }
}
