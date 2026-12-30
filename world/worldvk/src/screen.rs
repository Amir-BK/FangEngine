// screen - the words on the screen with the richer look (FANG_VK_LOOK=1). The picture is left clean: the speed (and in the plane the
// height) when driving or flying, what F would do here, the warnings of the plane, the onslaught's score, and a line of keys that fades
// away after a few seconds of the game's own time (it comes back when you change between walking, free-fly, a car and the plane).
// Tab adds the numbers of the debug text (worldlib's Game::hud_items) at the top left, under whatever window is open. Without the look
// nothing here runs.

use fang::color::Color;
use fang::host::Input;
use fangvk::gpu::Gpu;
use worldlib::game::{shadow, speed_kmh, Game, HudText};
use worldlib::onslaught;
use worldlib::skydive;

use crate::ink::{self, PLATE, RED, SOFT, WHITE};
use crate::survhud::SurvHud;
use crate::survhud_draw;
use crate::dash::Dash;
use crate::map::MapView;

const HINT_SECONDS: f32 = 8.0; // the keys are shown this long ...
const HINT_FADE: f32 = 2.0; // ... and then fade over this long

const WALK: i32 = 0;
const FLY: i32 = 1;
const CAR: i32 = 2;
const PLANE: i32 = 3;
const BOAT: i32 = 4;
const BIKE: i32 = 5;
const DIVE: i32 = 6;
const CARRIED: i32 = 7; // in the aeroplane that a round of battle royale begins in
const SAY_PARACHUTE: f64 = 300.0; // metres above the ground: from here down the screen says how it opens

const KEY_GAP: i32 = 5; // font pixels between a key and what it does, and to the next key
const PAIR_GAP: i32 = 12;

pub struct Screen {
    pub debug: bool, // Tab: the numbers of the debug text too
    pub dash: Dash,  // the instruments of the car and the plane (dash.rs)
    pub map: MapView, // the map on M (map.rs)
    pub markers: Option<bool>, // the setting: the map's markers in the world; None: as the mode has it
    pub marked: String, // the markers that were in sight in the last frame (markdraw.rs's log)
    prev_tab: bool,
    mode: i32,
    since: f32, // seconds of game time in this mode
    items: Vec<HudText>,
    survival: SurvHud,
}

impl Screen {
    pub fn new() -> Screen {
        Screen { debug: false, dash: Dash::new(), map: MapView::new(), markers: None, marked: String::new(), prev_tab: false, mode: -1, since: 0.0, items: Vec::new(), survival: SurvHud::new() }
    }

    // The frame survival's windows are clicked in; before update.
    pub fn set_size(&mut self, width: i32, height: i32) {
        self.survival.set_size(width, height);
        self.map.size = (width, height);
    }

    // Once a frame, after the game's update.
    pub fn update(&mut self, input: &Input, game: &mut Game) {
        self.survival.update(input, game);
        self.map.update(input, game);
        if input.tab() && !self.prev_tab {
            self.debug = !self.debug;
        }
        self.prev_tab = input.tab();
        self.dash.update(input, game);
        let mode = if game.aboard() {
            PLANE
        } else if game.carried().is_some() {
            CARRIED
        } else if game.dive.is_some() {
            DIVE
        } else if game.driving() {
            CAR
        } else if game.riding() {
            BIKE
        } else if game.boating() {
            BOAT
        } else if game.char_mode {
            WALK
        } else {
            FLY
        };
        if mode != self.mode {
            self.mode = mode;
            self.since = 0.0;
        } else {
            self.since += input.dt;
        }
    }

    // The whole overlay of one frame, between the last draw and the end of the frame.
    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, scale: i32) {
        if self.numbers() {
            self.items.clear();
            game.hud_items(gpu.width(), gpu.height(), scale, gpu.stats.triangles as i32, &mut self.items);
            top_left(game, gpu.width(), scale, &mut self.items);
            print(gpu, &self.items);
        }
        self.clean(gpu, game);
    }

    // Are Tab's numbers on the screen? (The map fills it.)
    pub fn numbers(&self) -> bool {
        self.debug && !self.map.open
    }

    pub fn clean(&mut self, gpu: &mut Gpu, game: &Game) {
        // the map lies under the instruments, the warnings and the state of the player
        self.map.draw(gpu, game);
        let h = gpu.height() as f32;
        // the size of everything follows the frame's height (1 at 720 lines), but no smaller than can still be read
        let u = (h / 720.0).max(0.7);
        let left = (24.0 * u) as i32;
        let foot = (h - 46.0 * u) as i32;
        let dashed = (game.airlift.is_some() && self.map.open) || self.dash.draw(gpu, game); // the instruments stand in for the numbers below (turned off in the menu: the numbers)
        if self.mode == PLANE {
            if let Some(f) = &game.flight {
                let rd = f.plane.readouts();
                // (in a shared world a passenger has no numbers and no warnings)
                let flies = !crate::dash::passenger(game);
                if !dashed && flies {
                    let x = measure(gpu, left, foot, u, &format!("{}", nearest(rd.ias_kmh)), "km/h");
                    measure(gpu, x + (30.0 * u) as i32, foot, u, &format!("{}", nearest(rd.altitude_agl.max(0.0))), "m");
                }
                let jumps = if game.led.is_some() { game.ride_prompts().iter().any(|t| t.1 == "Jump") } else { f.airborne() && game.airlift.is_none() };
                if jumps && !self.map.open {
                    // out of the door: how far the holding of F has come
                    let done = (f.jump_progress() as f32).max(0.0).min(1.0);
                    let base = 0.5 * h + 160.0 * u;
                    banner(gpu, base, 14.0 * u, WHITE, "Hold F to jump");
                    if done > 0.0 {
                        let (wide, high) = ((130.0 * u) as i32, ((3.0 * u) as i32).max(2));
                        let (x, y) = ((gpu.width() - wide) / 2, (base + 8.0 * u) as i32);
                        gpu.hud_panel(x, y, wide, high, PLATE, 0.6);
                        gpu.hud_panel(x, y, ((wide as f32) * done) as i32, high, WHITE, 1.0);
                    }
                }
                if !flies {
                } else if f.plane.crashed() {
                    // (in a shared world the server takes who was aboard out: there is nothing to reset)
                    if game.led.is_none() && game.airlift.is_none() {
                        let text = format!("Crashed: {}", f.plane.crash_reason().name());
                        banner(gpu, 0.5 * h - 50.0 * u, 21.0 * u, RED, &text);
                        prompt(gpu, (0.5 * h - 22.0 * u) as i32, u, "F", "reset");
                    }
                } else {
                    if rd.stall_warning && (f.frame / 8) % 2 == 0 {
                        banner(gpu, 0.5 * h + 70.0 * u, 21.0 * u, RED, "Stall");
                    }
                    if game.in_helicopter() {
                        if let Some(hs) = f.plane.heli {
                            if hs.vrs > 0.35 && (f.frame / 8) % 2 == 0 {
                                banner(gpu, 0.5 * h + 70.0 * u, 21.0 * u, RED, "Vortex ring, pitch forward");
                            } else if !rd.on_ground && rd.rpm < 295.0 && (f.frame / 8) % 2 == 0 {
                                banner(gpu, 0.5 * h + 70.0 * u, 21.0 * u, RED, "Low rotor RPM");
                            }
                        }
                        if rd.on_ground && !self.map.open {
                            banner(gpu, 0.5 * h + 120.0 * u, 14.0 * u, WHITE, if !f.plane.running { "Hold Shift to start the rotor" } else if rd.rpm < 315.0 { "Rotor starting" } else { "Hold Shift to lift off, tap Ctrl to sink" });
                        }
                    }
                    if !f.rotor && !f.plane.running && rd.on_ground && !self.map.open {
                        banner(gpu, 0.5 * h + 120.0 * u, 14.0 * u, WHITE, "Hold Shift to start the engine");
                    } else if f.player.parking && !self.map.open {
                        banner(gpu, 0.5 * h + 120.0 * u, 14.0 * u, WHITE, "Parking brake: throttle up or tap Space");
                    }
                }
            }
        } else if (self.mode == CAR && !dashed && !crate::dash::passenger(game)) || self.mode == BOAT || self.mode == BIKE {
            // (a boat has no instruments: its speed as the car's without them)
            measure(gpu, left, foot, u, &format!("{}", nearest(speed_kmh(game.speed_now))), "km/h");
        } else if let Some((line, t)) = game.carried() {
            if !self.map.open {
                if t < line.opens {
                    banner(gpu, 0.5 * h + 120.0 * u, 14.0 * u, WHITE, &format!("Over the island in {}", (line.opens - t).ceil() as i64));
                } else {
                    banner(gpu, 0.5 * h + 120.0 * u, 14.0 * u, WHITE, &format!("Space to jump, {} s left", (line.shuts - t).max(0.0).ceil() as i64));
                }
            }
        } else if let Some(d) = &game.dive {
            let up = d.now.height(&game.world);
            let x = measure(gpu, left, foot, u, &format!("{}", nearest(up.max(0.0) as f32)), "m");
            measure(gpu, x + (30.0 * u) as i32, foot, u, &format!("{}", nearest(d.now.speed_down() as f32)), "m/s down");
            if d.now.state == skydive::FALLS && up < SAY_PARACHUTE && !self.map.open {
                banner(gpu, 0.5 * h + 120.0 * u, 14.0 * u, WHITE, "Space opens the parachute");
            }
        } else if self.mode == WALK {
            // what F would do here (in survival: over the hotbar and over what E would do, and not with a window open)
            let (foot, open) = match &game.survival {
                Some(s) => {
                    let tired = s.player.swimming && s.needs.stamina <= 0.0;
                    let above = if s.building.on { 2.0 * survhud_draw::LINE + 4.0 } else if s.use_prompt().is_some() || s.search_progress().is_some() || tired { survhud_draw::LINE } else { 0.0 };
                    ((h - (survhud_draw::PROMPT + above) * u) as i32, s.ui_open() || s.dead || self.map.open)
                }
                None => (foot, self.map.open),
            };
            if open || game.rush.is_some() {
            } else if let Some(word) = game.boat_prompt() {
                prompt(gpu, foot, u, "F", if word == "ROW" { "row" } else { "drive boat" });
            } else if game.bike_in_reach().is_some() {
                prompt(gpu, foot, u, "F", "ride");
            } else if let Some(word) = game.car_prompt() {
                // (one that burns or has burnt out is not taken: the line says what it is)
                if word == "F DRIVE" {
                    prompt(gpu, foot, u, "F", "drive");
                } else {
                    prompt(gpu, foot, u, "", if word == "ON FIRE" { "on fire" } else { "burnt out" });
                }
            } else if game.plane_in_reach() {
                prompt(gpu, foot, u, "F", "board");
            }
        }
        if !self.map.open {
            // in a shared world: into a vehicle, out of it, over to a free wheel or stick (the way out in the air has its line above)
            for (i, (key, words)) in game.ride_prompts().into_iter().filter(|t| t.1 != "Jump").enumerate() {
                prompt(gpu, foot - (i as i32) * (survhud_draw::LINE * u) as i32, u, key, words);
            }
        }
        if game.onslaught.on && game.rush.is_none() {
            score(gpu, game, u);
        }
        self.survival.numbers = self.numbers();
        self.survival.draw(gpu, game, self.map.open);
        let shown = if game.rush.is_some() || game.airlift.is_some() || game.squad.is_some() { 0.0 } else { 1.0 - ((self.since - HINT_SECONDS) / HINT_FADE).max(0.0) };
        if shown <= 0.0 || self.map.open || game.pointer.shows(game) {
            return; // the map and edit mode have their own line of keys
        }
        if self.mode == PLANE && crate::dash::passenger(game) {
            keys(gpu, u, shown, &["Alt", "look round", "V", "view", "F", "jump, get out"]);
        } else if game.in_helicopter() {
            keys(gpu, u, shown, &["W S A D", "cyclic", "Q E", "pedals", "Shift Ctrl", "climb, sink", "B", "auto-hover", "V", "view", "F", "leave"]);
        } else if self.mode == PLANE {
            keys(gpu, u, shown, &["W S", "pitch", "A D", "roll", "Q E", "rudder", "Shift Ctrl", "throttle", "Space", "brakes", "B", "assist", "R", "flaps", "V", "view", "F", "leave"]);
        } else if self.mode == CARRIED {
            keys(gpu, u, shown, &["Space", "jump", "Mouse", "look", "M", "map"]);
        } else if self.mode == DIVE {
            if game.dive.map_or(false, |d| d.now.state == skydive::FALLS) {
                keys(gpu, u, shown, &["W", "head down", "S", "spread", "A D", "aside", "Space", "parachute", "Mouse", "look"]);
            } else {
                keys(gpu, u, shown, &["A D", "turn", "W", "dive", "S", "brakes, flare", "Mouse", "look"]);
            }
        } else if self.mode == BOAT && crate::dash::passenger(game) {
            keys(gpu, u, shown, &["Mouse", "look", "F", "get out", ".", "time", "Tab", "info"]);
        } else if self.mode == BOAT {
            keys(gpu, u, shown, &["W S", "ahead and astern", "A D", "steer", "F", "get out", ".", "time", "Tab", "info"]);
        } else if self.mode == BIKE {
            keys(gpu, u, shown, &["W S", "pedal and brake", "A D", "steer", "Shift", "pedal hard", "Click", "bell", "F", "get off", ".", "time", "Tab", "info"]);
        } else if self.mode == CAR && game.survival.is_some() {
            // survival has a radio in every car
            keys(gpu, u, shown, &["W S", "drive and brake", "A D", "steer", "Space", "handbrake", "T", "radio", "F", "get out", ".", "time", "Tab", "info"]);
        } else if self.mode == CAR {
            keys(gpu, u, shown, &["W S", "drive and brake", "A D", "steer", "Space", "handbrake", "F", "get out", ".", "time", "Tab", "info"]);
        } else if game.led.is_some() {
            if game.placed() {
                keys(gpu, u, shown, &["WASD", "move", "Shift", "sprint", "C", "sneak", "Alt", "look round", "M", "map", "Esc", "menu"]);
            }
        } else if self.mode == WALK && game.survival.is_some() {
            // survival shows its own keys, after each new life (survhud_draw.rs)
        } else if self.mode == FLY {
            keys(gpu, u, shown, &["WASD", "move", "Shift", "up", "X", "down", "Space", "fast", "C", "walk", "M", "map", "F1", "console", ".", "time", "Tab", "info"]);
        } else if game.world.airfield {
            keys(gpu, u, shown, &["WASD", "move", "Shift", "walk", "Space", "sprint", "C", "fly", "G", "airfield", "M", "map", "F1", "console", ".", "time", "Tab", "info"]);
        } else {
            keys(gpu, u, shown, &["WASD", "move", "Shift", "walk", "Space", "sprint", "C", "fly", "M", "map", "F1", "console", ".", "time", "Tab", "info"]);
        }
    }
}

// Of the debug text only the numbers at the top left, and survival's own numbers below them: its other lines are where the clean overlay
// says the same.
pub fn top_left(game: &Game, width: i32, scale: i32, items: &mut Vec<HudText>) {
    items.retain(|it| it.y < 88 * scale);
    if let Some(s) = &game.survival {
        // (no wider than the clock in the middle leaves)
        let lines = s.report_lines((width * 3 / 10 / (6 * scale)).max(20) as usize);
        for i in 0..lines.len() {
            items.push(HudText { x: 8 * scale, y: (88 + 10 * i as i32) * scale, scale: scale, color: WHITE, text: lines[i].clone() });
        }
    }
}

// The debug text in the letters of all the rest, which have a rim of their own instead of its shadows. Its values and notices are tinted; here
// they are white, but for the red ones. They are narrower than the letters it was laid out for, so along a row each moves up to the one before.
pub fn print(gpu: &mut Gpu, items: &[HudText]) {
    let under = shadow();
    let (mut row, mut laid, mut x) = (i32::MIN, 0, 0); // the row, and where the last text ends in it: as laid out, and as drawn
    for it in items.iter() {
        let c = it.color;
        if (c.r, c.g, c.b) == (under.r, under.g, under.b) {
            continue;
        }
        x = if it.y == row && it.x >= laid { x + it.x - laid } else { it.x };
        row = it.y;
        gpu.hud_words(x, it.y, it.scale, if c.r > 128 && c.g >= 128 { WHITE } else { c }, 1.0, &it.text);
        laid = it.x + gpu.hud_label_width(it.scale, &it.text);
        x += gpu.hud_words_width(it.scale, &it.text);
    }
}

fn nearest(v: f32) -> i32 {
    if v < 0.0 {
        -((0.5 - v) as i32)
    } else {
        (v + 0.5) as i32
    }
}

// A font pixel's size for text whose capitals are about `cap` pixels high.
pub fn size(cap: f32) -> i32 {
    ((cap / 7.0 + 0.5) as i32).max(1)
}

// A number with its small unit, from pixel x on, its foot at `base`. Returns where it ends.
fn measure(gpu: &mut Gpu, x: i32, base: i32, u: f32, number: &str, unit: &str) -> i32 {
    let small = size(14.0 * u);
    let large = ink::big(small);
    gpu.hud_words(x, base - 7 * large, large, WHITE, 1.0, number);
    let x = x + gpu.hud_words_width(large, number) + 4 * small;
    gpu.hud_words(x, base - 7 * small, small, SOFT, 1.0, unit);
    x + gpu.hud_words_width(small, unit)
}

// Large text in the middle of the frame, its foot at `base`.
pub fn banner(gpu: &mut Gpu, base: f32, cap: f32, color: Color, text: &str) {
    let scale = size(cap);
    let x = (gpu.width() - gpu.hud_words_width(scale, text)) / 2;
    gpu.hud_words(x, base as i32 - 7 * scale, scale, color, 1.0, text);
}

// A key and what it does, in the middle, its foot at `base`.
pub fn prompt(gpu: &mut Gpu, base: i32, u: f32, key: &str, what: &str) {
    let scale = size(14.0 * u);
    let kw = if key.is_empty() { 0 } else { gpu.hud_words_width(scale, key) + KEY_GAP * scale };
    let x = (gpu.width() - kw - gpu.hud_words_width(scale, what)) / 2;
    gpu.hud_words(x, base - 7 * scale, scale, WHITE, 1.0, key);
    gpu.hud_words(x + kw, base - 7 * scale, scale, SOFT, 1.0, what);
}

// The line of keys at the bottom: `pairs` is key, what, key, what, ... It is made smaller if the frame is too narrow for it.
pub fn keys(gpu: &mut Gpu, u: f32, alpha: f32, pairs: &[&str]) {
    let foot = gpu.height() - (5.0 * u) as i32;
    keys_at(gpu, foot, u, alpha, pairs);
}

// The same with its foot at another height.
pub fn keys_at(gpu: &mut Gpu, foot: i32, u: f32, alpha: f32, pairs: &[&str]) {
    let mut scale = size(14.0 * u);
    while scale > 1 && keys_width(gpu, scale, pairs) > gpu.width() - 20 {
        scale -= 1;
    }
    let mut x = (gpu.width() - keys_width(gpu, scale, pairs)) / 2;
    let y = foot - 7 * scale;
    for i in 0..pairs.len() {
        let key = i % 2 == 0;
        gpu.hud_words(x, y, scale, if key { WHITE } else { SOFT }, alpha, pairs[i]);
        x += gpu.hud_words_width(scale, pairs[i]) + if key { KEY_GAP } else { PAIR_GAP } * scale;
    }
}

fn keys_width(gpu: &Gpu, scale: i32, pairs: &[&str]) -> i32 {
    let mut w = 0;
    for i in 0..pairs.len() {
        w += gpu.hud_words_width(scale, pairs[i]) + if i % 2 == 0 { KEY_GAP } else { PAIR_GAP } * scale;
    }
    w - PAIR_GAP * scale
}

// The onslaught run: its clock, the player's state and the kills, and how it ended.
fn score(gpu: &mut Gpu, game: &Game, u: f32) {
    let o = &game.onslaught;
    let (mm, ss) = o.clock();
    let line = format!("{}{}:{}{}    Health {}    Level {}    {}    Kills {}", mm / 10, mm % 10, ss / 10, ss % 10, o.hp as i32, o.level, o.weapon_label(), o.kills);
    gpu.hud_words((24.0 * u) as i32, (18.0 * u) as i32, size(14.0 * u), WHITE, 1.0, &line);
    let middle = 0.5 * (gpu.height() as f32) - 50.0 * u;
    if o.state == onslaught::STATE_OVERRUN {
        banner(gpu, middle, 21.0 * u, WHITE, "Overrun");
    } else if o.time >= onslaught::SURVIVE_TIME && o.time < onslaught::SURVIVE_TIME + 10.0 {
        banner(gpu, middle, 21.0 * u, WHITE, "You survived");
    }
}
