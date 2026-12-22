// screen - the words on the screen with the richer look (FANG_VK_LOOK=1). The picture is left clean: the speed (and in the plane the
// height) when driving or flying, what F would do here, the warnings of the plane, the onslaught's score, and a line of keys that fades
// away after a few seconds of the game's own time (it comes back when you change between walking, free-fly, a car and the plane).
// Tab brings the full debug text back, every line of it (worldlib's Game::hud_items). Without the look nothing here runs.

use fang::color::Color;
use fang::host::Input;
use fangvk::gpu::Gpu;
use worldlib::game::{speed_kmh, Game, HudText};
use worldlib::onslaught;

const HINT_SECONDS: f32 = 8.0; // the keys are shown this long ...
const HINT_FADE: f32 = 2.0; // ... and then fade over this long

const WALK: i32 = 0;
const FLY: i32 = 1;
const CAR: i32 = 2;
const PLANE: i32 = 3;

const REGULAR: f32 = 1.05; // stroke radius of the letters (hud_label)
const BOLD: f32 = 1.4;

pub struct Screen {
    pub debug: bool, // Tab: the debug text instead of the clean overlay
    prev_tab: bool,
    mode: i32,
    since: f32, // seconds of game time in this mode
    items: Vec<HudText>,
}

impl Screen {
    pub fn new() -> Screen {
        Screen { debug: false, prev_tab: false, mode: -1, since: 0.0, items: Vec::new() }
    }

    // Once a frame, after the game's update.
    pub fn update(&mut self, input: &Input, game: &Game) {
        if input.tab() && !self.prev_tab {
            self.debug = !self.debug;
        }
        self.prev_tab = input.tab();
        let mode = if game.aboard() {
            PLANE
        } else if game.driving() {
            CAR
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

    // The whole overlay of one frame, between the last draw and the end of the frame: the debug text or the clean one.
    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, scale: i32) {
        if !self.debug {
            self.clean(gpu, game);
            return;
        }
        self.items.clear();
        game.hud_items(gpu.width(), gpu.height(), scale, gpu.stats.triangles as i32, &mut self.items);
        for it in self.items.iter() {
            gpu.hud_text(it.x, it.y, it.scale, it.color, &it.text);
        }
    }

    pub fn clean(&self, gpu: &mut Gpu, game: &Game) {
        let h = gpu.height() as f32;
        // the size of everything follows the frame's height (1 at 720 lines), but no smaller than can still be read
        let u = (h / 720.0).max(0.7);
        if self.mode == PLANE {
            if let Some(f) = &game.flight {
                let rd = f.plane.readouts();
                let x = measure(gpu, 36.0 * u, h - 58.0 * u, u, &format!("{}", nearest(rd.ias_kmh)), "km/h");
                measure(gpu, x + 30.0 * u, h - 58.0 * u, u, &format!("{}", nearest(rd.altitude_agl.max(0.0))), "m");
                if f.plane.crashed() {
                    let text = format!("CRASHED: {} - F TO RESET", f.plane.crash_reason().name());
                    banner(gpu, 0.5 * h - 50.0 * u, 24.0 * u, Color::rgb(255, 86, 70), &text);
                } else {
                    if rd.stall_warning && (f.frame / 8) % 2 == 0 {
                        banner(gpu, 0.5 * h + 70.0 * u, 34.0 * u, Color::rgb(255, 96, 72), "STALL");
                    }
                    if f.player.parking {
                        banner(gpu, 0.5 * h + 120.0 * u, 18.0 * u, Color::rgb(255, 208, 96), "Parking brake: throttle up or tap Space");
                    }
                }
            }
        } else if self.mode == CAR {
            measure(gpu, 36.0 * u, h - 58.0 * u, u, &format!("{}", nearest(speed_kmh(game.speed_now))), "km/h");
        } else if self.mode == WALK {
            // what F would do here
            if game.car_in_reach().is_some() {
                prompt(gpu, h - 62.0 * u, u, "F", "drive");
            } else if game.plane_in_reach() {
                prompt(gpu, h - 62.0 * u, u, "F", "board");
            }
        }
        if game.onslaught.on {
            score(gpu, game, u);
        }
        let shown = 1.0 - ((self.since - HINT_SECONDS) / HINT_FADE).max(0.0);
        if shown <= 0.0 {
            return;
        }
        if self.mode == PLANE {
            keys(gpu, u, shown, &["W S", "pitch", "A D", "roll", "Q E", "rudder", "Shift Ctrl", "throttle", "Space", "brakes", "F", "leave", ".", "time", "Tab", "info"]);
        } else if self.mode == CAR {
            keys(gpu, u, shown, &["W S", "drive and brake", "A D", "steer", "Space", "handbrake", "F", "get out", ".", "time", "Tab", "info"]);
        } else if self.mode == FLY {
            keys(gpu, u, shown, &["WASD", "move", "Shift", "up", "X", "down", "Space", "fast", "C", "walk", "F1", "console", ".", "time", "Tab", "info"]);
        } else if game.world.airfield {
            keys(gpu, u, shown, &["WASD", "move", "Shift", "walk", "Space", "sprint", "C", "fly", "G", "airfield", "F1", "console", ".", "time", "Tab", "info"]);
        } else {
            keys(gpu, u, shown, &["WASD", "move", "Shift", "walk", "Space", "sprint", "C", "fly", "F1", "console", ".", "time", "Tab", "info"]);
        }
    }
}

fn nearest(v: f32) -> i32 {
    if v < 0.0 {
        -((0.5 - v) as i32)
    } else {
        (v + 0.5) as i32
    }
}

// A large number with its small unit, from pixel x on. Returns where it ends.
fn measure(gpu: &mut Gpu, x: f32, base: f32, u: f32, number: &str, unit: &str) -> f32 {
    let white = Color::rgb(255, 255, 255);
    gpu.hud_label(x, base, 40.0 * u, BOLD, white, 1.0, number);
    let x = x + gpu.hud_label_width(40.0 * u, BOLD, number) + 9.0 * u;
    gpu.hud_label(x, base, 17.0 * u, REGULAR, Color::rgb(214, 226, 240), 1.0, unit);
    x + gpu.hud_label_width(17.0 * u, REGULAR, unit)
}

// Large text in the middle of the frame.
fn banner(gpu: &mut Gpu, base: f32, cap: f32, color: Color, text: &str) {
    let x = 0.5 * ((gpu.width() as f32) - gpu.hud_label_width(cap, BOLD, text));
    gpu.hud_label(x, base, cap, BOLD, color, 1.0, text);
}

// A key and what it does, in the middle.
fn prompt(gpu: &mut Gpu, base: f32, u: f32, key: &str, what: &str) {
    let cap = 18.0 * u;
    let gap = 10.0 * u;
    let kw = gpu.hud_label_width(cap, BOLD, key);
    let x = 0.5 * ((gpu.width() as f32) - kw - gap - gpu.hud_label_width(cap, REGULAR, what));
    gpu.hud_label(x, base, cap, BOLD, Color::rgb(255, 214, 120), 1.0, key);
    gpu.hud_label(x + kw + gap, base, cap, REGULAR, Color::rgb(255, 255, 255), 1.0, what);
}

// The line of keys at the bottom: `pairs` is key, what, key, what, ... It is made smaller if the frame is too narrow for it.
fn keys(gpu: &mut Gpu, u: f32, alpha: f32, pairs: &[&str]) {
    let w = gpu.width() as f32;
    let mut cap = 13.0 * u;
    let mut total = 0.0f32;
    for i in 0..pairs.len() {
        total += gpu.hud_label_width(cap, if i % 2 == 0 { BOLD } else { REGULAR }, pairs[i]) + if i % 2 == 0 { 0.55 * cap } else { 1.7 * cap };
    }
    total -= 1.7 * cap;
    let fit = (w - 20.0) / total.max(1.0);
    if fit < 1.0 {
        cap *= fit;
        total *= fit;
    }
    let mut x = 0.5 * (w - total);
    let base = (gpu.height() as f32) - 20.0 * u;
    for i in 0..pairs.len() {
        let key = i % 2 == 0;
        let weight = if key { BOLD } else { REGULAR };
        let color = if key { Color::rgb(255, 214, 120) } else { Color::rgb(236, 242, 250) };
        gpu.hud_label(x, base, cap, weight, color, alpha, pairs[i]);
        x += gpu.hud_label_width(cap, weight, pairs[i]) + if key { 0.55 * cap } else { 1.7 * cap };
    }
}

// The onslaught run: its clock, the player's state and the kills, and how it ended.
fn score(gpu: &mut Gpu, game: &Game, u: f32) {
    let o = &game.onslaught;
    let (mm, ss) = o.clock();
    let line = format!("{}{}:{}{}    HP {}    LV {}    {}    KILLS {}", mm / 10, mm % 10, ss / 10, ss % 10, o.hp as i32, o.level, o.weapon_label(), o.kills);
    gpu.hud_label(36.0 * u, 44.0 * u, 18.0 * u, BOLD, Color::rgb(255, 255, 255), 1.0, &line);
    let middle = 0.5 * (gpu.height() as f32) - 50.0 * u;
    if o.state == onslaught::STATE_OVERRUN {
        banner(gpu, middle, 44.0 * u, Color::rgb(255, 86, 70), "OVERRUN");
    } else if o.time >= onslaught::SURVIVE_TIME && o.time < onslaught::SURVIVE_TIME + 10.0 {
        banner(gpu, middle, 36.0 * u, Color::rgb(160, 255, 160), "YOU SURVIVED");
    }
}
