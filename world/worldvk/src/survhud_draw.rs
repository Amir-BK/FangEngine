// survhud_draw - what survhud.rs puts on the screen: the bars, the weapon, the hotbar, the clock, the cross-hair, the red edge,
// the windows and the death screen. White and light grey in the engine's 5 x 7 font, red only for what has gone wrong. Words and
// panels only with the richer look (hud_label, hud_panel). Owner: the screen slice.

use fang::color::Color;
use fang::math::{cos, sin, tan};
use fangvk::gpu::Gpu;
use survival::bag::{self, Cell, BACK, HEAD, LYING, VEST};
use survival::ballistics;
use survival::breaking;
use survival::building;
use survival::item::{self, ItemId, Kind};
use survival::needs::End;
use survival::senses::Mind;
use survival::weapon;
use worldlib::doors::DoorAt;
use worldlib::game::Game;
use worldlib::survive::Survival;
use worldlib::survive_sights;

use crate::screen::{banner, keys, prompt, size, RED, WHITE};
use crate::survhud::{Layout, Pane, Rect, SurvHud, FLASH, HIT, HOT, HOTBAR_AWAKE};
use crate::survhud_icons as icons;

const GREY: Color = Color { r: 200, g: 200, b: 200 };
const BLACK: Color = Color { r: 0, g: 0, b: 0 };

// How far above the foot of the frame the bottom row (bars, hotbar, weapon) stands: the keys are under it.
pub const FOOT: f32 = 46.0;
// ... and the line of what E or F would do, over that row.
pub const PROMPT: f32 = 122.0;
// Food and water below this are shown in a car or an aircraft (where Survival::objective begins to speak of them).
const LOW_ABOARD: f64 = 40.0;

const CLOSE_BEHIND: f64 = 150.0; // game units

// Which edge of the picture points at (dx, dy) from the player: 0 top, 1 bottom, 2 left, 3 right.
fn side_of(yaw: f32, dx: f64, dy: f64) -> i32 {
    let fwd = dx * -(sin(yaw) as f64) + dy * -(cos(yaw) as f64);
    let side = dx * (cos(yaw) as f64) - dy * (sin(yaw) as f64);
    if side.abs() > fwd.abs() {
        if side > 0.0 { 3 } else { 2 }
    } else if fwd > 0.0 {
        0
    } else {
        1
    }
}

// Where the door in front of the player is, in words, and whether it is straight ahead.
fn door_side(game: &Game, s: &Survival) -> (&'static str, bool) {
    if let Some(u) = s.door {
        if let Some(c) = game.world.door_corners(u.at) {
            let (x, y) = ((c[0][0] + c[3][0]) * 0.5, (c[0][1] + c[3][1]) * 0.5);
            let side = side_of(game.cam.yaw, x - s.player.x, y - s.player.y);
            // (one right before the view is ahead, though the player stands at its edge)
            let (vx, vy) = (x - game.cam.x, y - game.cam.y);
            let (fwd, off) = (-vx * (sin(game.cam.yaw) as f64) - vy * (cos(game.cam.yaw) as f64), vx * (cos(game.cam.yaw) as f64) - vy * (sin(game.cam.yaw) as f64));
            return match if side != 1 && off.abs() < fwd * 0.3 { 0 } else { side } {
                0 => (" ahead", true),
                1 => (" behind you", false),
                2 => (" to the left", false),
                _ => (" to the right", false),
            };
        }
    }
    ("", true)
}

// Four corners round the door that E and B are about, so that of two doors side by side one sees which. Not for one behind the camera.
fn door_marks(gpu: &mut Gpu, game: &Game, s: &Survival, l: &Layout) {
    let corners = match s.door {
        Some(u) => match game.world.door_corners(u.at) {
            Some(c) => c,
            None => return,
        },
        None => return,
    };
    let (sy, cy) = (sin(game.cam.yaw) as f64, cos(game.cam.yaw) as f64);
    let (sp, cp) = (sin(game.cam.pitch) as f64, cos(game.cam.pitch) as f64);
    let focal = 0.5 * (l.h as f64) / (tan(game.fov() * 0.5) as f64);
    let (mut x0, mut y0, mut x1, mut y1) = (1.0e9f64, 1.0e9f64, -1.0e9f64, -1.0e9f64);
    let mut before = 0;
    for c in corners.iter() {
        let (dx, dy, dz) = (c[0] - game.cam.x, c[1] - game.cam.y, c[2] - game.cam.alt);
        let level = -dx * sy - dy * cy;
        let ahead = level * cp + dz * sp;
        if ahead > 5.0 {
            before += 1;
        }
        // a corner beside or behind the eye goes far out to its side
        let far = ahead.max(5.0);
        let x = 0.5 * (l.w as f64) + (dx * cy - dy * sy) / far * focal;
        let y = 0.5 * (l.h as f64) - (dz * cp - level * sp) / far * focal;
        x0 = x0.min(x);
        x1 = x1.max(x);
        y0 = y0.min(y);
        y1 = y1.max(y);
    }
    let edge = (6.0 * l.u) as f64;
    let (x0, y0) = (x0.max(edge) as i32, y0.max(edge) as i32);
    let (x1, y1) = (x1.min((l.w as f64) - edge) as i32, y1.min((l.h as f64) - edge) as i32);
    let thick = ((2.0 * l.u) as i32).max(2);
    let long = ((x1 - x0).min(y1 - y0) / 4).min((22.0 * l.u) as i32);
    if before < 4 || long < 2 * thick {
        return;
    }
    for pass in 0..2 {
        let (c, g, a) = if pass == 0 { (BLACK, 1, 0.35) } else { (WHITE, 0, 0.75) };
        for k in 0..4 {
            let (left, top) = (k % 2 == 0, k / 2 == 0);
            gpu.hud_panel((if left { x0 } else { x1 - long }) - g, (if top { y0 } else { y1 - thick }) - g, long + 2 * g, thick + 2 * g, c, a);
            // the upright one starts beyond the other, so that no part is drawn twice
            let y = if top { y0 + thick } else { y1 - long };
            gpu.hud_panel((if left { x0 } else { x1 - thick }) - g, y + g, thick + 2 * g, long - thick, c, a);
        }
    }
}

// The reticle of a scope, and the soft dark edge of its ring (the ring itself is triangles: survive_sights.rs). Thin cross-hairs
// that are thick towards the edge, with small ticks below and to the sides for holding over.
fn scope(gpu: &mut Gpu, l: &Layout) {
    let (cx, cy) = (l.w / 2, l.h / 2);
    let round = survive_sights::SCOPE_ROUND * 0.5 * (l.h as f32);
    // the edge: three bands, darker outwards, each row of two pixels a span or two of each
    let band = (round * 0.025).max(2.0);
    let shade: [f32; 3] = [0.25, 0.5, 0.8];
    let half = |r: f32, y: f32| if y * y < r * r { (r * r - y * y).sqrt() } else { 0.0 };
    let top = round as i32 + 1;
    let mut row = -top;
    while row < top {
        let y = (row + 1) as f32;
        for k in 0..3 {
            let inner = round - band * ((3 - k) as f32);
            let outer = inner + band;
            let (a, z) = (half(inner, y) as i32, half(outer, y) as i32 + 1);
            if y.abs() >= outer {
                continue;
            }
            if a == 0 {
                gpu.hud_panel(cx - z, cy + row, 2 * z, 2, BLACK, shade[k]);
            } else {
                gpu.hud_panel(cx - z, cy + row, z - a, 2, BLACK, shade[k]);
                gpu.hud_panel(cx + a, cy + row, z - a, 2, BLACK, shade[k]);
            }
        }
        row += 2;
    }
    let thin = ((l.u * 1.2) as i32).max(1);
    let thick = thin * 3;
    let reach = round as i32;
    let from = (round * 0.42) as i32;
    // a light seam beside the dark lines, or they would be lost at night
    let lines = [
        Rect { x: cx - from, y: cy - thin / 2, w: 2 * from, h: thin },
        Rect { x: cx - thin / 2, y: cy - from, w: thin, h: 2 * from },
        Rect { x: cx - reach, y: cy - thick / 2, w: reach - from, h: thick },
        Rect { x: cx + from, y: cy - thick / 2, w: reach - from, h: thick },
        Rect { x: cx - thick / 2, y: cy + from, w: thick, h: reach - from },
    ];
    for t in lines.iter() {
        gpu.hud_panel(t.x - 1, t.y - 1, t.w + 2, t.h + 2, WHITE, 0.2);
    }
    for t in lines.iter() {
        gpu.hud_panel(t.x, t.y, t.w, t.h, BLACK, 0.95);
    }
    // the ticks: down the lower line and out along the two side ones
    let step = (round / 11.0) as i32;
    for k in 1..5 {
        let long = if k % 2 == 0 { step } else { step * 2 / 3 };
        gpu.hud_panel(cx - long / 2, cy + k * step, long, thin, BLACK, 0.95);
        let short = long * 2 / 3;
        gpu.hud_panel(cx - k * step, cy - short / 2, thin, short, BLACK, 0.95);
        gpu.hud_panel(cx + k * step, cy - short / 2, thin, short, BLACK, 0.95);
    }
}

impl SurvHud {
    // `map`: the map is open in the middle, and only what goes round it is drawn.
    pub fn draw(&self, gpu: &mut Gpu, game: &Game, map: bool) {
        let s = match &game.survival {
            Some(s) => s,
            None => return,
        };
        let l = Layout::new(gpu.width(), gpu.height(), s);
        if s.dead {
            // not at once: the figure is seen to fall (Enter starts again whenever it is pressed)
            if s.dead_for >= DEATH_WAIT {
                death(gpu, s, &l, self.best_kills, self.best_seconds);
            }
            return;
        }
        if !s.player.on_foot {
            // in the car and the plane only health (once hurt) and the clock are added, clear of the speed and the dashboards; food and water
            // too once they run low
            aboard(gpu, s, &l);
            if !map {
                clock(gpu, s, &l);
                crate_line(gpu, game, s, &l);
                self.line(gpu, s, &l);
            }
            let gun = weapon::def(s.weapon()).gun;
            if gun {
                armed(gpu, s, &l);
                window_cross(gpu, &l, s.window_at.is_some());
            }
            self.killed(gpu, &l);
            if gun && s.fight.shot > 6.0 && s.window_at.is_some() {
                prompt(gpu, l.h - (PROMPT * l.u) as i32 - (30.0 * l.u) as i32, l.u, "Left mouse", "shoot out of the window");
            }
            if s.police {
                let y = l.h - (PROMPT * l.u) as i32;
                if s.siren {
                    word(gpu, &l, l.w / 2, y, "the siren calls them all", RED, 1.0);
                } else {
                    prompt(gpu, y, l.u, "Q", "siren");
                }
            }
            return;
        }
        if s.hide.is_some() {
            slats(gpu, &l);
            self.edges(gpu, game, s, &l);
            if !map {
                clock(gpu, s, &l);
                self.line(gpu, s, &l);
            }
            prompt(gpu, l.h - (PROMPT * l.u) as i32, l.u, "B", "get out");
            return;
        }
        self.edges(gpu, game, s, &l);
        if !map && !s.ui_open() {
            self.line(gpu, s, &l);
        }
        bars(gpu, s, &l);
        armed(gpu, s, &l);
        if map {
            return;
        }
        if s.ui_open() {
            // the window takes the top of the screen: no clock and no lines under it, and a message goes over the hotbar
            self.hotbar(gpu, s, &l);
            self.windows(gpu, s);
            if self.message_left > 0.0 {
                word(gpu, &l, l.w / 2, l.h - (PROMPT * l.u) as i32, self.message, WHITE, self.message_left.min(1.0));
            }
            return;
        }
        clock(gpu, s, &l);
        self.hotbar(gpu, s, &l);
        self.cross(gpu, game, s, &l);
        let base = l.h - (PROMPT * l.u) as i32;
        if s.building.on {
            build_line(gpu, s, &l, base);
        }
        if let Some(done) = s.search_progress() {
            let w = (200.0 * l.u) as i32;
            let x = (l.w - w) / 2;
            let y = base + (6.0 * l.u) as i32;
            let high = (5.0 * l.u) as i32;
            gpu.hud_panel(x, y, w, high, BLACK, 0.5);
            gpu.hud_panel(x, y, ((w as f64) * done) as i32, high, WHITE, 0.9);
            word(gpu, &l, l.w / 2, base - 7 * l.text, "searching", GREY, 1.0);
        } else if let Some(done) = s.bar_progress() {
            strip(gpu, &l, base + (6.0 * l.u) as i32, done, WHITE);
            word(gpu, &l, l.w / 2, base - 7 * l.text, if s.door.map(|u| u.worn).unwrap_or(false) { "nailing it up again" } else { "barring the door" }, GREY, 1.0);
        } else if let Some(p) = s.use_prompt().filter(|_p| !s.building.on) {
            let front = s.door.map(|u| u.front).unwrap_or(false);
            let (side, ahead) = door_side(game, s);
            if s.door.is_some() && s.loot.container.is_none() {
                door_marks(gpu, game, s, &l);
            }
            if p == "Doorway blocked" && s.door.map(|u| u.own).unwrap_or(false) {
                prompt(gpu, base, l.u, "E", if front { "close front door" } else { "close door" });
            } else if p == "Doorway blocked" {
                word(gpu, &l, l.w / 2, base - 7 * l.text, "somebody stands in the doorway", GREY, 1.0);
            } else if p == "The switch is dead" {
                word(gpu, &l, l.w / 2, base - 7 * l.text, "the switch is dead", GREY, 1.0);
            } else {
                let mut words = if front { p.replace(" door", " front door") } else { p };
                if s.door.is_some() && s.loot.container.is_none() && !ahead {
                    words.push_str(side);
                }
                prompt(gpu, base, l.u, "E", &words);
            }
            if s.bar_prompt() {
                let (open, worn) = s.door.map(|u| (u.open, u.worn)).unwrap_or((false, false));
                let mut words = (if open && s.player.indoors { "shut and bar " } else if open { "get in and bar " } else if worn { "nail up " } else { "bar " }).to_string();
                words.push_str(if front { "the front door" } else { "the door" });
                words.push_str(if s.door.map(|u| u.own).unwrap_or(false) { " you stand in" } else { "" });
                prompt(gpu, base - (30.0 * l.u) as i32, l.u, "B", &words);
            }
        } else if s.player.swimming && s.needs.stamina <= 0.0 {
            word(gpu, &l, l.w / 2, base - 7 * l.text, "too tired to swim fast: get ashore", GREY, 1.0);
        }
        if s.building.on {
            // (its own lines are there)
        } else if s.hide_at.is_some() {
            prompt(gpu, base - (30.0 * l.u) as i32, l.u, "B", "hide in it");
        } else if let Some(w) = s.leap_at {
            prompt(gpu, base - (30.0 * l.u) as i32, l.u, "B", if w.high() > 70.0 { "jump out of the window" } else { "climb out of the window" });
        } else if s.build_hint() && s.use_prompt().is_none() && s.search_progress().is_none() && !s.beset {
            prompt(gpu, base, l.u, "T", "build with your wood");
        }
        if s.beset && s.needs.stamina >= 22.0 {
            prompt(gpu, base - (60.0 * l.u) as i32, l.u, "V", if behind(game, s) { "shove them off, behind you" } else { "shove them off" });
        }
        if s.breaking.told > 0.0 && s.door_told <= 0.0 && !s.dead {
            // what the player is breaking
            let y = base - (108.0 * l.u) as i32;
            let mut told = breaking::name(s.breaking.what).to_string();
            told.push_str(if s.breaking.hard { ": too hard for this" } else if s.breaking.left <= 0.0 { ": broken" } else { "" });
            word(gpu, &l, l.w / 2, y - 10 * l.text, &told, if s.breaking.hard { GREY } else { WHITE }, 1.0);
            if !s.breaking.hard {
                strip(gpu, &l, y, s.breaking.left, WHITE);
            }
        }
        if s.door_told > 0.0 {
            // a door near by is being beaten down
            let y = base - (108.0 * l.u) as i32;
            let gone = s.door_left <= 0.0;
            let red = s.door_left < 0.35;
            let mut told = "the door ".to_string();
            let (dx, dy, dz) = (s.door_at.0 - s.player.x, s.door_at.1 - s.player.y, s.door_at.2 - s.player.z);
            if dz.abs() > 60.0 {
                told.push_str(if dz > 0.0 { "upstairs, " } else { "downstairs, " });
            }
            told.push_str(match side_of(game.cam.yaw, dx, dy) {
                0 => "ahead",
                1 => "behind you",
                2 => "to the left",
                _ => "to the right",
            });
            told.push_str(if gone { ": broken in" } else { " still holds" });
            word(gpu, &l, l.w / 2, y - 10 * l.text, &told, if red { RED } else { WHITE }, 1.0);
            strip(gpu, &l, y, s.door_left, if red { RED } else { WHITE });
        }
        if self.aim_keys > 0.0 {
            let alpha = self.aim_keys.min(1.0);
            let mut told: Vec<&str> = Vec::new();
            let mut tell = |key: &'static str, what: &'static str| {
                told.push(key);
                told.push(what);
            };
            if !s.sights.up {
                tell("Tap Right", "look down the sights");
            } else {
                tell("Right", "lower the gun");
                if s.sights.scoped() {
                    tell("Wheel", "magnify");
                }
                if s.ballistics {
                    tell("Shift", "hold breath");
                }
                if s.ballistics && ballistics::zeros(s.weapon()).len() > 1 {
                    tell("Z", "sight distance");
                }
            }
            keys(gpu, l.u, alpha, &told);
        } else if self.keys_left > 0.0 {
            let alpha = self.keys_left.min(1.0);
            if l.w >= 1220 {
                keys(gpu, l.u, alpha, &["WASD", "move", "Shift", "sprint", "Left", "attack", "Right", "aim", "R", "reload", "C", "sneak", "E", "use", "I", "bag", "V", "shove", "Q", "torch", "M", "map"]);
            } else {
                // a narrow window: the ones to start with, large enough to read
                keys(gpu, l.u, alpha, &["WASD", "move", "Left", "attack", "E", "use", "I", "bag", "M", "map"]);
            }
        }
    }

    // Dusk, night or dawn, under the clock and the objective; a note, if one was found; and under them what the radio tower's Morse says.
    fn line(&self, gpu: &mut Gpu, s: &Survival, l: &Layout) {
        if let Some(text) = s.signal.line() {
            word(gpu, l, l.w / 2, (150.0 * l.u) as i32 + 33 * l.text, text, WHITE, 0.95);
        }
        if s.note_left > 0.0 {
            let (first, second) = s.note_text();
            let a = (s.note_left as f32).min(1.0);
            let y = (150.0 * l.u) as i32;
            word(gpu, l, l.w / 2, y, "a note", GREY, a);
            word(gpu, l, l.w / 2, y + 11 * l.text, first, WHITE, a);
            word(gpu, l, l.w / 2, y + 21 * l.text, second, WHITE, a);
        }
        if self.message_left > 0.0 {
            word(gpu, l, l.w / 2, (112.0 * l.u) as i32, self.message, WHITE, self.message_left.min(1.0));
        }
        if self.big > 0.0 {
            word(gpu, l, l.w / 2, (112.0 * l.u) as i32 + 11 * l.text, "something big is with them", RED, self.big.min(1.0));
        }
    }

    // The red edge towards a blow, and the dark one of a player near death.
    fn edges(&self, gpu: &mut Gpu, game: &Game, s: &Survival, l: &Layout) {
        let deep = (90.0 * l.u) as i32;
        if s.needs.health < 30.0 {
            for side in 0..4 {
                edge(gpu, l, side, deep, BLACK, 0.6);
            }
        }
        // one that is after the player and close, out of the picture: a faint edge on its side
        if self.flash <= 0.0 && s.player.on_foot && !s.dead {
            let mut near = CLOSE_BEHIND;
            let mut side = 0;
            for i in 0..s.foes.list.len() {
                let z = &s.foes.list[i];
                if !z.alive() || z.knock > 0.0 || z.mind != Mind::Hunt || (z.z - s.player.z).abs() > 40.0 {
                    continue;
                }
                let dx = z.x - s.player.x;
                let dy = z.y - s.player.y;
                let d = (dx * dx + dy * dy).sqrt();
                let which = side_of(game.cam.yaw, dx, dy);
                if d < near && which != 0 {
                    near = d;
                    side = which;
                }
            }
            if side != 0 {
                edge(gpu, l, side, deep / 2, RED, 0.2 + 0.45 * (1.0 - near / CLOSE_BEHIND) as f32);
            }
        }
        if self.flash <= 0.0 {
            return;
        }
        let a = 0.95 * (2.0 * self.flash / FLASH).min(1.0); // full for half the time, then fading
        match self.flash_from {
            Some((x, y)) => {
                let which = side_of(game.cam.yaw, x - s.player.x, y - s.player.y);
                edge(gpu, l, which, deep, RED, a);
            }
            None => {
                for which in 0..4 {
                    edge(gpu, l, which, deep / 2, RED, 0.6 * a);
                }
            }
        }
    }

    // Four short ticks as far out as the weapon in hand may stray, and a mark when something was hit.
    fn cross(&self, gpu: &mut Gpu, game: &Game, s: &Survival, l: &Layout) {
        // down the sights the gun's own are aimed with
        if s.sights.scoped() {
            scope(gpu, l);
        }
        if game.boom.sights >= survive_sights::SWAP {
            self.killed(gpu, l);
            self.hit_mark(gpu, l);
            return;
        }
        let spread = s.fight.spread_now() as f32;
        let (cx, cy) = (l.w / 2, l.h / 2);
        let px = tan(spread) * 0.5 * (l.h as f32) / tan(game.fov() * 0.5);
        let thick = ((2.0 * l.u) as i32).max(2);
        let long = ((6.0 * l.u) as i32).max(3);
        let out = (px as i32).max((4.0 * l.u) as i32);
        let alpha = if s.player.aiming { 0.95 } else { 0.7 };
        let ticks = [
            Rect { x: cx - out - long, y: cy - thick / 2, w: long, h: thick },
            Rect { x: cx + out, y: cy - thick / 2, w: long, h: thick },
            Rect { x: cx - thick / 2, y: cy - out - long, w: thick, h: long },
            Rect { x: cx - thick / 2, y: cy + out, w: thick, h: long },
        ];
        for i in 0..ticks.len() {
            let t = ticks[i];
            gpu.hud_panel(t.x - 1, t.y - 1, t.w + 2, t.h + 2, BLACK, 0.35);
            gpu.hud_panel(t.x, t.y, t.w, t.h, WHITE, alpha);
        }
        self.killed(gpu, l);
        self.hit_mark(gpu, l);
    }

    fn hit_mark(&self, gpu: &mut Gpu, l: &Layout) {
        let (cx, cy) = (l.w / 2, l.h / 2);
        let thick = ((2.0 * l.u) as i32).max(2);
        if self.hit > 0.0 {
            let a = (self.hit / HIT * 2.0).min(1.0);
            let dot = thick;
            for k in 2..5 {
                let d = k * dot;
                gpu.hud_panel(cx - d - dot / 2, cy - d - dot / 2, dot, dot, WHITE, a);
                gpu.hud_panel(cx + d - dot / 2, cy - d - dot / 2, dot, dot, WHITE, a);
                gpu.hud_panel(cx - d - dot / 2, cy + d - dot / 2, dot, dot, WHITE, a);
                gpu.hud_panel(cx + d - dot / 2, cy + d - dot / 2, dot, dot, WHITE, a);
            }
        }
    }

    fn killed(&self, gpu: &mut Gpu, l: &Layout) {
        let (cx, cy) = (l.w / 2, l.h / 2);
        if self.kill > 0.0 {
            // under the cross-hair: what the last kill was, and how many one after the other
            let a = (self.kill * 2.0).min(1.0);
            let y = cy + (34.0 * l.u) as i32;
            let what = if self.road { "Road kill" } else if self.head { "Headshot" } else { "Killed" };
            word(gpu, l, cx, y, what, if self.head { RED } else { WHITE }, a);
            if self.streak > 1 {
                let big = size(24.0 * l.u).max(l.text + 1);
                let n = format!("{} in a row", self.streak);
                gpu.hud_label(cx - gpu.hud_label_width(big, &n) / 2, y + 11 * l.text, big, RED, a, &n);
            }
        }
    }

    // The nine keys, low in the middle: what each names and how many of it there are. With a window open the free ones show too: a thing
    // dragged onto one binds it.
    fn hotbar(&self, gpu: &mut Gpu, s: &Survival, l: &Layout) {
        let side = (24.0 * l.u) as i32 + bars_width(l);
        // bright for a while after a change, or while a window is open
        let a = if s.ui_open() { 1.0 } else { 0.35 + 0.65 * (self.hotbar_awake / (0.5 * HOTBAR_AWAKE)).min(1.0) };
        let held = s.bag.hand();
        for i in 0..HOT {
            let r = l.hot(i, side, row_high(l));
            let what = match s.bag.hot[i] {
                Some(w) => w,
                None => {
                    if s.ui_open() {
                        gpu.hud_panel(r.x, r.y, r.w, r.h, BLACK, 0.3);
                        gpu.hud_label(r.x + 2, r.y + 2, 1.max(l.text / 2), GREY, 0.8, &(i + 1).to_string());
                    }
                    continue;
                }
            };
            let count = s.bag.count(what);
            let in_hand = held.map(|e| e.item == what).unwrap_or(false);
            let dark: f32 = if in_hand { 0.55 } else { 0.3 };
            gpu.hud_panel(r.x, r.y, r.w, r.h, BLACK, dark * a);
            if in_hand {
                gpu.hud_panel(r.x, r.y + r.h + (2.0 * l.u) as i32, r.w, ((3.0 * l.u) as i32).max(2), WHITE, a.max(0.7));
            }
            gpu.hud_label(r.x + 2, r.y + 2, 1.max(l.text / 2), GREY, 0.8 * a, &(i + 1).to_string());
            let px = (r.w / (icons::ICON + 2)).max(1);
            stack(gpu, what, count.min(65535) as u16, r, px, 1.max(l.text - 1), if count > 0 { a } else { 0.3 * a });
        }
    }

    fn windows(&self, gpu: &mut Gpu, s: &Survival) {
        let l = self.layout(s);
        let small = 1.max(l.text - 1);
        // the marked thing or cell, and the one the pointer is over
        let over = if self.by_mouse { l.cell_at(self.px, self.py) } else { None };
        let mut told: Option<(ItemId, u16)> = None;
        gpu.hud_panel(l.panel.x, l.panel.y, l.panel.w, l.panel.h, BLACK, 0.68);
        for p in l.panes.iter() {
            let title = if p.body() { PLACE_NAMES[p.place as usize] } else { item::def(p.of).name };
            gpu.hud_label(p.at.x, p.at.y - l.title + (l.title - 7 * small) / 2, small, GREY, 1.0, title);
            for y in 0..p.rows {
                for x in 0..p.cols {
                    let r = p.cells(x, y, 1, 1);
                    gpu.hud_panel(r.x + 1, r.y + 1, r.w - 2, r.h - 2, WHITE, 0.08);
                }
            }
        }
        for i in 0..s.bag.list.len() {
            let e = s.bag.list[i];
            if let Some(p) = l.pane(e.place) {
                self.thing(gpu, &l, p, e);
            }
        }
        if let Some(g) = s.lying() {
            if let Some(p) = l.pane(LYING) {
                for i in 0..g.cargo.len() {
                    let mut e = g.cargo[i];
                    e.place = LYING;
                    self.thing(gpu, &l, p, e);
                }
            }
        }
        if let Some(c) = over {
            if let Some(r) = l.rect_of(s, c) {
                outline(gpu, r, l.text, 0.45);
            }
            if let Some(e) = s.covering(c.place, c.x, c.y).and_then(|n| s.thing_in(n)) {
                told = Some((e.item, e.count));
            }
        }
        if !self.in_found {
            if let Some(r) = l.rect_of(s, self.at) {
                outline(gpu, r, l.text, 1.0);
            }
            if told.is_none() {
                if let Some(e) = s.covering(self.at.place, self.at.x, self.at.y).and_then(|n| s.thing_in(n)) {
                    told = Some((e.item, e.count));
                }
            }
        }
        if let Some(c) = &s.loot.container {
            gpu.hud_label(l.found.x, l.found.y - l.title + (l.title - 7 * small) / 2, small, WHITE, 1.0, c.title);
            let places = (l.found.h / (2 * l.cell + l.cell / 6)) as usize * crate::survhud::FOUND_COLUMNS;
            for i in 0..places {
                let r = l.thing(i);
                let over = self.by_mouse && i < c.items.len() && r.has(self.px, self.py);
                gpu.hud_panel(r.x, r.y, r.w, r.h, WHITE, if over { 0.2 } else { 0.08 });
                if self.in_found && i == self.found_at {
                    outline(gpu, r, l.text, 1.0);
                }
                if i < c.items.len() {
                    let st = c.items[i];
                    stack(gpu, st.item, st.count, r, (r.w / (icons::ICON + 2)).max(1), l.text, 1.0);
                    if over || (self.in_found && !self.by_mouse && i == self.found_at) {
                        told = Some((st.item, st.count));
                    }
                }
            }
        }
        let more = match &s.loot.container {
            Some(c) => Some(c.items.len()),
            None => s.lying().map(|g| g.cargo.len()),
        };
        if let Some(n) = more {
            let all = l.take_all();
            if n == 0 {
                gpu.hud_label(all.x, all.y + l.pad / 2, l.text, GREY, 1.0, "Nothing left");
            } else {
                if self.by_mouse && all.has(self.px, self.py) {
                    gpu.hud_panel(all.x, all.y, all.w, all.h, WHITE, 0.2);
                }
                gpu.hud_label(all.x, all.y + l.pad / 4, l.text, WHITE, 1.0, "E");
                gpu.hud_label(all.x + 11 * l.text, all.y + l.pad / 4, l.text, GREY, 1.0, "take all");
            }
        }
        let hint = if self.carry.is_some() {
            "M or Enter put down   R turn   I close"
        } else {
            match more {
                Some(0) => "Enter use   X drop   E close",
                Some(_) => {
                    if self.in_found {
                        "Enter or click take   E take all   I close"
                    } else {
                        "Enter use   M move   X drop   E take all"
                    }
                }
                None => "E use   M move   R turn   X drop   I close",
            }
        };
        let (title, what) = match told {
            Some((it, n)) => (titled(it, n), does(it)),
            None => (String::new(), String::new()),
        };
        // (over the hotbar in a frame with no room under the window)
        let high = 33 * l.text + l.pad;
        let lower = (l.panel.y + l.panel.h).min(l.h - high - (8.0 * l.u) as i32 - 2);
        about(gpu, (l.w, l.u, l.text, l.pad), lower, &title, &what, hint);
        // what is on its way, where it would lie, and the pointer over everything
        let moving = if self.drag.is_some() { self.drag } else { self.carry };
        if let Some(from) = moving {
            if let Some(e) = s.thing_in(from) {
                let target: Option<Cell> = if self.drag.is_some() { l.cell_at(self.px, self.py) } else { Some(self.at) };
                if let Some(c) = target {
                    if let Some(p) = l.pane(c.place) {
                        let r = if p.body() {
                            p.at
                        } else {
                            let (w, h) = bag::shape(e.item, self.turned);
                            p.cells(c.x.max(self.grab.0) - self.grab.0, c.y.max(self.grab.1) - self.grab.1, w, h)
                        };
                        outline(gpu, r, l.text, 0.7);
                    }
                }
                let px = (l.cell / icons::ICON).max(1);
                let (x, y) = if self.drag.is_some() {
                    (self.px - 6 * px, self.py - 6 * px)
                } else {
                    let r = l.rect_of(s, self.at).unwrap_or(l.panel);
                    (r.x + r.w / 2 - 4 * px, r.y + r.h / 2 - 4 * px)
                };
                icons::draw(gpu, e.item, x, y, px, 0.9);
            }
        }
        pointer(gpu, self.px, self.py, (l.u + 0.5) as i32 + 1);
    }

    // A thing in its cells: a panel over all of them, its picture, its count.
    fn thing(&self, gpu: &mut Gpu, l: &Layout, p: Pane, e: bag::Entry) {
        let r = if p.body() {
            p.at
        } else {
            let (w, h) = bag::shape(e.item, e.turned);
            p.cells(e.x, e.y, w, h)
        };
        let here = Cell::of(&e);
        let faint = self.drag == Some(here) || self.carry == Some(here);
        gpu.hud_panel(r.x + 2, r.y + 2, r.w - 4, r.h - 4, WHITE, 0.14);
        let px = (r.w.min(r.h) / (icons::ICON + 2)).max(1);
        stack(gpu, e.item, e.count, r, px, 1.max(l.text - 1), if faint { 0.3 } else { 1.0 });
    }
}

const PLACE_NAMES: [&str; 8] = ["hands", "head", "top", "vest", "legs", "back", "shoulder", "side"];

// "Bandage  x3".
pub fn titled(what: ItemId, count: u16) -> String {
    let mut title = item::def(what).name.to_string();
    if count > 1 {
        title.push_str(&format!("  x{}", count));
    }
    title
}

// Under the windows: what the marked thing is and does, and the keys. `at`: the frame's width, its u, the words' font pixel and the pad.
pub fn about(gpu: &mut Gpu, at: (i32, f32, i32, i32), lower: i32, title: &str, what: &str, hint: &str) {
    let (w, u, text, pad) = at;
    let line = 11 * text;
    let widest = gpu.hud_label_width(text, hint).max(gpu.hud_label_width(text, what));
    let wide = (widest + 2 * pad).min(w);
    let x = (w - wide) / 2;
    let y = lower + (8.0 * u) as i32;
    gpu.hud_panel(x, y, wide, 3 * line + pad, BLACK, 0.68);
    let y = y + pad * 3 / 4;
    centred(gpu, w / 2, y, text, title, WHITE, w);
    centred(gpu, w / 2, y + line, text, what, GREY, w);
    centred(gpu, w / 2, y + 2 * line, text, hint, GREY, w);
}

// What a thing does, in a line.
pub fn does(what: ItemId) -> String {
    let d = item::def(what);
    if d.kind == Kind::Weapon {
        let w = weapon::def(d.weapon);
        if w.gun {
            return format!("Gun, {} in the magazine, takes {}", w.magazine, item::def(w.ammo).name);
        }
        return "Weapon for close up".to_string();
    }
    if d.kind == Kind::Ammo {
        return "Ammunition".to_string();
    }
    if what == item::CLOTH || what == item::DIRTY_CLOTHES {
        return "Stops bleeding, for want of a bandage".to_string();
    }
    if d.kind == Kind::Material {
        return "Nothing to do with it yet".to_string();
    }
    if d.kind == Kind::Gear {
        let place = bag::slot(what);
        let kind = if place == BACK { "Backpack" } else if place == HEAD { "Headwear" } else if place == VEST { "Vest" } else { "Clothing" };
        let (cols, rows) = bag::grid(what);
        if cols == 0 {
            return format!("{} - wear", kind);
        }
        return format!("{}, {} x {} cells - wear", kind, cols, rows);
    }
    let mut parts: Vec<String> = Vec::new();
    if d.food != 0.0 {
        parts.push(format!("Food {}{}", if d.food > 0.0 { "+" } else { "" }, d.food as i64));
    }
    if d.water != 0.0 {
        parts.push(format!("Water {}{}", if d.water > 0.0 { "+" } else { "" }, d.water as i64));
    }
    if d.heal != 0.0 {
        parts.push(format!("Health +{}", d.heal as i64));
    }
    if d.stops_bleeding {
        parts.push("stops bleeding".to_string());
    }
    parts.join(", ")
}

fn centred(gpu: &mut Gpu, cx: i32, y: i32, scale: i32, text: &str, c: Color, width: i32) {
    let mut s = scale;
    while s > 1 && gpu.hud_label_width(s, text) > width {
        s -= 1;
    }
    let x = cx - gpu.hud_label_width(s, text) / 2;
    gpu.hud_label(x, y, s, c, 1.0, text);
}

fn word(gpu: &mut Gpu, l: &Layout, cx: i32, y: i32, text: &str, c: Color, alpha: f32) {
    let x = cx - gpu.hud_label_width(l.text, text) / 2;
    gpu.hud_label(x, y, l.text, c, alpha, text);
}

pub fn outline(gpu: &mut Gpu, r: Rect, t: i32, alpha: f32) {
    gpu.hud_panel(r.x, r.y, r.w, t, WHITE, alpha);
    gpu.hud_panel(r.x, r.y + r.h - t, r.w, t, WHITE, alpha);
    gpu.hud_panel(r.x, r.y + t, t, r.h - 2 * t, WHITE, alpha);
    gpu.hud_panel(r.x + r.w - t, r.y + t, t, r.h - 2 * t, WHITE, alpha);
}

// A stack in a box: its picture, and its count in the lower right corner.
pub fn stack(gpu: &mut Gpu, what: ItemId, count: u16, r: Rect, px: i32, scale: i32, alpha: f32) {
    icons::draw(gpu, what, r.x + (r.w - icons::ICON * px) / 2, r.y + (r.h - icons::ICON * px) / 2, px, alpha);
    if count > 1 {
        let n = count.to_string();
        let x = r.x + r.w - gpu.hud_label_width(scale, &n) - 2;
        gpu.hud_label(x, r.y + r.h - 7 * scale - 3, scale, WHITE, alpha, &n);
    }
}

// An arrow with its tip at (x, y).
pub fn pointer(gpu: &mut Gpu, x: i32, y: i32, px: i32) {
    const ARROW: [(i32, i32); 11] = [(0, 1), (0, 2), (0, 3), (0, 4), (0, 5), (0, 6), (0, 7), (0, 8), (0, 5), (2, 4), (3, 4)];
    for i in 0..ARROW.len() {
        let (a, w) = ARROW[i];
        gpu.hud_panel(x + a * px - px, y + (i as i32) * px - px, (w + 2) * px, 3 * px, BLACK, 0.5);
    }
    for i in 0..ARROW.len() {
        let (a, w) = ARROW[i];
        gpu.hud_panel(x + a * px, y + (i as i32) * px, w * px, px, WHITE, 1.0);
    }
}

// A bar in the middle, `part` of it full.
fn strip(gpu: &mut Gpu, l: &Layout, y: i32, part: f64, c: Color) {
    let w = (200.0 * l.u) as i32;
    let x = (l.w - w) / 2;
    let high = (5.0 * l.u) as i32;
    gpu.hud_panel(x, y, w, high, BLACK, 0.5);
    gpu.hud_panel(x, y, ((w as f64) * part) as i32, high, c, 0.9);
}

// A fading strip along one side: 0 top, 1 bottom, 2 left, 3 right.
fn edge(gpu: &mut Gpu, l: &Layout, side: i32, deep: i32, c: Color, alpha: f32) {
    const STEPS: i32 = 32;
    let step = (deep / STEPS).max(1);
    for i in 0..STEPS {
        let part = 1.0 - (i as f32) / (STEPS as f32);
        let a = alpha * part * part;
        let at = i * step;
        if side == 0 {
            gpu.hud_panel(0, at, l.w, step, c, a);
        } else if side == 1 {
            gpu.hud_panel(0, l.h - at - step, l.w, step, c, a);
        } else if side == 2 {
            gpu.hud_panel(at, 0, step, l.h, c, a);
        } else {
            gpu.hud_panel(l.w - at - step, 0, step, l.h, c, a);
        }
    }
}

// Where the supply crate is, as long as nobody has opened it, and the nearest door and car; nothing in the mode without guides. The radio tower's
// answer, which is far off, goes before a crate that has its flare here.
fn crate_line(gpu: &mut Gpu, game: &Game, s: &Survival, l: &Layout) {
    if s.dead || !s.mode.guides {
        return;
    }
    let mut line = String::new();
    if let Some((c, big)) = s.crate_ahead() {
        line = way_to(game, s, if big { "big supply crate" } else { "supply crate" }, c.x, c.y);
    }
    // on foot in the street: the nearest front door,
    if s.player.on_foot && !s.player.indoors {
        if let Some((x, y)) = front_door(game, s) {
            if !line.is_empty() {
                line.push_str(",  ");
            }
            line.push_str(&way_to(game, s, "front door", x, y));
        }
    }
    // and the nearest car, until one stands beside it
    if s.player.on_foot && !s.player.indoors {
        if let Some(cars) = &game.cars {
            if let Some((x, y)) = cars.nearest(s.player.x, s.player.y) {
                let d = ((x - s.player.x) * (x - s.player.x) + (y - s.player.y) * (y - s.player.y)).sqrt();
                if d > CAR_BESIDE && d < CAR_FAR {
                    if !line.is_empty() {
                        line.push_str(",  ");
                    }
                    line.push_str(&way_to(game, s, "car", x, y));
                }
            }
        }
    }
    // at the wheel: where most of them are
    if !s.player.on_foot && s.police {
        if let Some((x, y, n)) = crowd(s) {
            if !line.is_empty() {
                line.push_str(",  ");
            }
            line.push_str(&way_to(game, s, &format!("{} of them", n), x, y));
        }
    }
    if !line.is_empty() {
        word(gpu, l, l.w / 2, (22.0 * l.u) as i32 + 24 * l.text, &line, WHITE, 0.9);
    }
}

const CROWD_WIDE: f64 = 450.0; // game units: who stands this near to one another is a crowd,
const CROWD_LEAST: usize = 4; // if there are so many
const CROWD_FROM: f64 = 500.0; // and it is not here already

// The thickest crowd some way off: its place and how many.
fn crowd(s: &Survival) -> Option<(f64, f64, usize)> {
    let mut best = None;
    let mut most = CROWD_LEAST - 1;
    for z in s.foes.list.iter() {
        if !z.alive() || (z.x - s.player.x).abs() + (z.y - s.player.y).abs() < CROWD_FROM {
            continue;
        }
        let mut n = 0;
        for q in s.foes.list.iter() {
            if q.alive() && (q.x - z.x).abs() < CROWD_WIDE && (q.y - z.y).abs() < CROWD_WIDE {
                n += 1;
            }
        }
        if n > most {
            most = n;
            best = Some((z.x, z.y, n));
        }
    }
    best
}

// Whether the zombie nearest to the player is behind what the camera shows.
fn behind(game: &Game, s: &Survival) -> bool {
    let (fx, fy) = (-(sin(game.cam.yaw) as f64), -(cos(game.cam.yaw) as f64));
    let mut near = 130.0;
    let mut back = false;
    for z in s.foes.list.iter() {
        if !z.alive() || (z.z - s.player.z).abs() > 40.0 {
            continue;
        }
        let (dx, dy) = (z.x - s.player.x, z.y - s.player.y);
        let d = (dx * dx + dy * dy).sqrt();
        if d < near {
            near = d;
            back = dx * fx + dy * fy < 0.0;
        }
    }
    back
}

const DOOR_NEAR: f64 = 62.0; // game units: at a door one sees it
const DOOR_FAR: f64 = 620.0;

// The front door nearest to the player that still stands.
// What is being built with, what is against it, and the keys.
fn build_line(gpu: &mut Gpu, s: &Survival, l: &Layout, base: i32) {
    let d = building::def(s.building.kind);
    let mut told = d.name.to_string();
    told.push_str(", ");
    told.push_str(&s.can_build().to_string());
    told.push_str(" left");
    let mut color = WHITE;
    if s.can_build() == 0 {
        told = d.name.to_string();
        told.push_str(": takes ");
        told.push_str(&d.cost.to_string());
        told.push(' ');
        told.push_str(survival::item::def(d.item).name);
        color = RED;
    } else if let Some(p) = &s.building.spot {
        if p.why.len() > 0 {
            told.push_str(": ");
            told.push_str(p.why);
            color = GREY;
        }
    }
    word(gpu, l, l.w / 2, base - (34.0 * l.u) as i32 - 7 * l.text, &told, color, 1.0);
    let mut line: Vec<&str> = vec!["Left mouse", "place"];
    if s.building.back.is_some() {
        line.push("Right mouse");
        line.push("take back");
    }
    line.push("Wheel");
    line.push("kind");
    line.push("T");
    line.push("done");
    crate::screen::keys_at(gpu, base, l.u, 1.0, &line);
}

fn front_door(game: &Game, s: &Survival) -> Option<(f64, f64)> {
    let mut near = DOOR_FAR;
    let mut best = None;
    let w = &game.world;
    for i in 0..w.slots.len() {
        if !w.slots[i].live {
            continue;
        }
        for k in 0..w.slots[i].open.len() {
            let h = &w.slots[i].open[k];
            if (h.cx - s.player.x).abs() > h.reach + DOOR_FAR || (h.cy - s.player.y).abs() > h.reach + DOOR_FAR {
                continue;
            }
            for n in 0..h.doors.len() {
                if !h.cuts[h.doors[n].cut].front || h.doors[n].hp <= 0.0 {
                    continue;
                }
                let (x, y, _z) = w.door_place(DoorAt { slot: i, house: k, n: n });
                let d = ((x - s.player.x) * (x - s.player.x) + (y - s.player.y) * (y - s.player.y)).sqrt();
                if d < near {
                    near = d;
                    best = Some((x, y));
                }
            }
        }
    }
    if near > DOOR_NEAR { best } else { None }
}

const CAR_BESIDE: f64 = 230.0; // game units: a car nearer than that needs no pointing out,
const CAR_FAR: f64 = 4000.0; // one farther than that is no help

// "what N m to the left".
fn way_to(game: &Game, s: &Survival, what: &str, x: f64, y: f64) -> String {
    let yaw = game.cam.yaw;
    let dx = x - s.player.x;
    let dy = y - s.player.y;
    let ahead = -(dx * (sin(yaw) as f64) + dy * (cos(yaw) as f64));
    let side = dx * (cos(yaw) as f64) - dy * (sin(yaw) as f64);
    let right = side > 0.0;
    let way = if side.abs() > ahead.abs() * 2.4 {
        if right { "to the right" } else { "to the left" }
    } else if ahead < 0.0 {
        "behind you"
    } else if side.abs() > ahead * 0.4 {
        if right { "ahead, right" } else { "ahead, left" }
    } else {
        "ahead"
    };
    let far = ((dx * dx + dy * dy).sqrt() * 0.03).round() as i64;
    format!("{} {} m {}", what, far, way)
}

fn clock(gpu: &mut Gpu, s: &Survival, l: &Layout) {
    let text = format!("day {}  {}", s.clock.day, s.clock.label());
    let y = (22.0 * l.u) as i32;
    word(gpu, l, l.w / 2, y, &text, WHITE, 0.9);
    word(gpu, l, l.w / 2, y + 12 * l.text, &s.objective(), GREY, 0.9);
    if s.kills > 0 {
        let n = format!("kills {}", s.kills);
        gpu.hud_label(l.w - (24.0 * l.u) as i32 - gpu.hud_label_width(l.text, &n), y, l.text, WHITE, 0.9, &n);
    }
}

fn row_high(l: &Layout) -> i32 {
    11 * l.text
}

pub fn bars_width(l: &Layout) -> i32 {
    // the longest word, a gap and the bar
    (7 * 6 + 4) * l.text + (90.0 * l.u) as i32
}

// One of the four: its word and a thin bar. Quiet while full, red when low. `low`: below this it has gone wrong.
fn meter(gpu: &mut Gpu, l: &Layout, x: i32, y: i32, name: &str, value: f64, low: f64) {
    let bad = value < low;
    let a: f32 = if bad { 1.0 } else if value >= 99.0 { 0.45 } else { 0.85 };
    let c = if bad { RED } else { WHITE };
    gpu.hud_label(x, y, l.text, if bad { RED } else { GREY }, a, name);
    let bx = x + (7 * 6 + 4) * l.text;
    let w = (90.0 * l.u) as i32;
    let high = 3 * l.text;
    let by = y + 2 * l.text;
    gpu.hud_panel(bx, by, w, high, BLACK, 0.5 * a);
    let part = (value / 100.0).max(0.0).min(1.0);
    gpu.hud_panel(bx, by, ((w as f64) * part) as i32, high, c, a);
}

// Top left in a car, a boat or an aircraft: health, and what is running out, with the key that helps.
fn aboard(gpu: &mut Gpu, s: &Survival, l: &Layout) {
    let x = (24.0 * l.u) as i32;
    let mut y = (24.0 * l.u) as i32;
    if s.needs.health < 99.0 {
        meter(gpu, l, x, y, "health", s.needs.health, 30.0);
    }
    let rows = [("food", s.needs.food, Kind::Food), ("water", s.needs.water, Kind::Drink)];
    for i in 0..rows.len() {
        let (name, value, kind) = rows[i];
        if value >= LOW_ABOARD {
            continue;
        }
        y += row_high(l);
        meter(gpu, l, x, y, name, value, 20.0);
        if let Some(n) = s.key_of(kind) {
            let text = format!("key {}", n);
            gpu.hud_label(x + bars_width(l) + 6 * l.text, y, l.text, WHITE, 0.9, &text);
        }
    }
    if s.needs.bleeding > 0 {
        gpu.hud_label(x, y + row_high(l), l.text, RED, 1.0, "bleeding");
    }
}

fn bars(gpu: &mut Gpu, s: &Survival, l: &Layout) {
    let x = (24.0 * l.u) as i32;
    let y = l.h - (FOOT * l.u) as i32 - 4 * row_high(l);
    let n = &s.needs;
    meter(gpu, l, x, y, "health", n.health, 30.0);
    meter(gpu, l, x, y + row_high(l), "food", n.food, 20.0);
    meter(gpu, l, x, y + 2 * row_high(l), "water", n.water, 20.0);
    meter(gpu, l, x, y + 3 * row_high(l), "stamina", n.stamina, if n.winded { 101.0 } else { 0.0 });
    let mut over = y - row_high(l);
    if n.bleeding > 0 {
        let text = if n.bleeding > 1 { format!("bleeding x{}", n.bleeding) } else { "bleeding".to_string() };
        gpu.hud_label(x, over, l.text, RED, 1.0, &text);
        over -= row_high(l);
    }
    if s.sneaking {
        let level = s.foes.alert_level();
        let (label, col) = if level >= 2 {
            ("sneaking  spotted", RED)
        } else if level == 1 {
            ("sneaking  caution", Color { r: 240, g: 190, b: 70 })
        } else {
            ("sneaking  hidden", Color { r: 120, g: 220, b: 140 })
        };
        gpu.hud_label(x, over, l.text, col, 0.9, label);
        over -= row_high(l);
    }
    if s.torch && (survival::night::is_night(s.clock.hour) || s.player.indoors) {
        gpu.hud_label(x, over, l.text, GREY, 0.9, "torch on");
        over -= row_high(l);
    }
    if s.heard > 0.0 {
        // how far off that was heard
        let far = (s.heard * 0.03 + 0.5) as i32;
        gpu.hud_label(x, over, l.text, if far >= 25 { RED } else { GREY }, 0.9, &format!("your noise carries {} m", far));
    }
}

// Low right: the weapon, the rounds in it and in the bag, the reload.
// The cross-hair at the wheel: red with somebody to shoot at.
fn window_cross(gpu: &mut Gpu, l: &Layout, on: bool) {
    let (cx, cy) = (l.w / 2, l.h * 41 / 100); // above the roof of the car
    let far = (16.0 * l.u) as i32;
    let long = (9.0 * l.u) as i32;
    let thick = ((2.0 * l.u) as i32).max(2);
    let col = if on { RED } else { GREY };
    for k in [-1, 1] {
        gpu.hud_panel(cx + k * far - long / 2, cy - thick / 2, long, thick, col, 0.85);
        gpu.hud_panel(cx - thick / 2, cy + k * far - long / 2, thick, long, col, 0.85);
    }
}

// The doors of the wardrobe from the inside: dark, with slits between the slats.
fn slats(gpu: &mut Gpu, l: &Layout) {
    let side = l.w * 9 / 100;
    gpu.hud_panel(0, 0, side, l.h, BLACK, 0.97);
    gpu.hud_panel(l.w - side, 0, side, l.h, BLACK, 0.97);
    let (top, foot) = (l.h * 15 / 100, l.h * 78 / 100);
    gpu.hud_panel(side, 0, l.w - 2 * side, top, BLACK, 0.97);
    gpu.hud_panel(side, foot, l.w - 2 * side, l.h - foot, BLACK, 0.97);
    let rows = 7;
    let step = (foot - top) / rows;
    for k in 0..rows {
        gpu.hud_panel(side, top + k * step + step * 74 / 100, l.w - 2 * side, step * 26 / 100, BLACK, 0.93);
    }
    // where the two doors meet
    let post = l.w * 2 / 100;
    gpu.hud_panel((l.w - post) / 2, top, post, foot - top, BLACK, 0.95);
}

fn armed(gpu: &mut Gpu, s: &Survival, l: &Layout) {
    let right = l.w - (24.0 * l.u) as i32;
    let foot = l.h - (FOOT * l.u) as i32;
    let w = s.weapon();
    let def = weapon::def(w);
    let name = match s.bag.hand() {
        Some(e) if w != weapon::FISTS => item::def(e.item).name,
        _ => "Fists",
    };
    let mut y = foot - 7 * l.text;
    if def.gun {
        let (loaded, reserve) = s.rounds();
        let big = size(28.0 * l.u).max(l.text + 1);
        let more = format!("/ {}", reserve);
        let x = right - gpu.hud_label_width(l.text, &more);
        gpu.hud_label(x, foot - 7 * l.text, l.text, GREY, 1.0, &more);
        let n = loaded.to_string();
        let x = x - gpu.hud_label_width(big, &n) - 4 * l.text;
        gpu.hud_label(x, foot - 7 * big, big, if loaded == 0 { RED } else { WHITE }, 1.0, &n);
        y = foot - 7 * big - 11 * l.text;
        if s.fight.reload_left > 0.0 {
            let part = (1.0 - s.fight.reload_left / def.reload).max(0.0).min(1.0);
            let wide = (90.0 * l.u) as i32;
            let by = y - 6 * l.text;
            gpu.hud_panel(right - wide, by, wide, 2 * l.text, BLACK, 0.5);
            gpu.hud_panel(right - wide, by, ((wide as f64) * part) as i32, 2 * l.text, WHITE, 0.9);
            let t = "reloading";
            let x = right - gpu.hud_label_width(l.text, t);
            gpu.hud_label(x, by - 10 * l.text, l.text, GREY, 1.0, t);
        }
    }
    let x = right - gpu.hud_label_width(l.text, name);
    gpu.hud_label(x, y, l.text, WHITE, 0.9, name);
    if s.ballistics && def.gun && s.player.on_foot {
        // the distance its sights are set to
        let t = format!("sights {:.0} m", s.zero_of(w));
        gpu.hud_label(x - 8 * l.text - gpu.hud_label_width(l.text, &t), y, l.text, GREY, 1.0, &t);
    }
    let bottles = s.bag.count(item::FIRE_BOTTLE);
    if bottles > 0 && s.player.on_foot {
        let t = format!("fire bottle {}", bottles);
        let x = right - gpu.hud_label_width(l.text, &t);
        let y = y - if def.gun && s.fight.reload_left > 0.0 { 28 } else { 12 } * l.text; // above what tells of the reloading
        gpu.hud_label(x, y, l.text, GREY, 1.0, &t);
        gpu.hud_label(x - 9 * l.text, y, l.text, WHITE, 1.0, "G");
    }
}

const DEATH_WAIT: f64 = 1.5; // seconds of the fall before the screen says so

fn end_words(end: End) -> &'static str {
    match end {
        End::Thirst => "You died of thirst",
        End::Hunger => "You starved",
        End::Bleeding => "You bled to death",
        End::Drowned => "You drowned",
        End::Killed => "Zombies killed you",
        End::Alive => "You died",
    }
}

fn death(gpu: &mut Gpu, s: &Survival, l: &Layout, best_kills: u32, best_seconds: f64) {
    gpu.hud_panel(0, 0, l.w, l.h, BLACK, 0.55);
    let middle = 0.5 * (l.h as f32);
    banner(gpu, middle - 40.0 * l.u, 44.0 * l.u, RED, end_words(s.needs.end));
    let lived = s.seconds as u64;
    let rows = [format!("nights lived   {}", s.night.lived), format!("zombies killed {}", s.kills), format!("time           {}:{}{}", lived / 60, lived % 60 / 10, lived % 10)];
    let wide = gpu.hud_label_width(l.text, &rows[0]).max(gpu.hud_label_width(l.text, &rows[1])).max(gpu.hud_label_width(l.text, &rows[2]));
    for i in 0..rows.len() {
        gpu.hud_label((l.w - wide) / 2, middle as i32 + 12 * l.text * (i as i32), l.text, GREY, 1.0, &rows[i]);
    }
    if best_seconds > 0.0 {
        let best = best_seconds as u64;
        let record = s.kills > best_kills || s.seconds > best_seconds;
        let text = if record { "Your best life so far".to_string() } else { format!("best so far: {} killed, {}:{}{}", best_kills, best / 60, best % 60 / 10, best % 10) };
        word(gpu, l, l.w / 2, middle as i32 + 12 * l.text * 3, &text, if record { WHITE } else { GREY }, 1.0);
    }
    word(gpu, l, l.w / 2, middle as i32 + 12 * l.text * 5, "Enter to start again", WHITE, 1.0);
}
