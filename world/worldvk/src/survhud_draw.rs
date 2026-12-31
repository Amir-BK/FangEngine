// survhud_draw - what survhud.rs puts on the screen: the bars, the weapon, the hotbar, the clock, the cross-hair, the red edge,
// the windows and the death screen. In the colours of ink.rs, only with the richer look. Owner: the screen slice.

use fang::color::Color;
use fang::math::{cos, sin, tan};
use fangvk::gpu::Gpu;
use survival::bag::{self, Bag, BACK, HEAD, VEST};
use survival::blast;
use survival::building;
use survival::item::{self, ItemId, Kind};
use survival::needs::End;
use survival::senses::Mind;
use survival::weapon;
use worldlib::doors::DoorAt;
use worldlib::game::Game;
use worldlib::invwin::{self, View, Window};
use worldlib::royale::{By, Done, Round};
use worldlib::survive::{Blow, Survival};
use worldlib::survive_lying;
use worldlib::survive_sights;

use crate::ink::{self, capital, GREY, PLATE, RED, SOFT, WHITE};
use crate::screen::{banner, keys, prompt};
use crate::invdraw;
use crate::survhud::{Layout, Rect, SurvHud, FLASH, HIT, HOT, HOTBAR_AWAKE};
use crate::invpics::Pictures;

const BLACK: Color = Color { r: 0, g: 0, b: 0 };

// How far above the foot of the frame the bottom row (bars, hotbar, weapon) stands: the keys are under it.
pub const FOOT: f32 = 26.0;
// ... and the line of what E or F would do, over that row; what else there is to do stands over it, a LINE higher each.
pub const PROMPT: f32 = 71.0;
pub const LINE: f32 = 21.0;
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

const OTHER_FLOOR: f64 = 60.0; // a wall whose foot is so much over or under one's feet is on another floor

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

// Four corners round the door that E and B are about, so that of two doors side by side one sees which. Not for one behind the camera, and
// a side of it that is not in the picture gets none: they stood at the picture's edge, round nothing.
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
    let shown = [x0 >= edge, x1 <= (l.w as f64) - edge]; // left, right
    let far = 4.0 * (l.w as f64);
    let (x0, y0) = (x0.max(-far) as i32, y0.max(edge) as i32);
    let (x1, y1) = (x1.min(far) as i32, y1.min((l.h as f64) - edge) as i32);
    let thick = ((2.0 * l.u) as i32).max(2);
    let long = ((x1 - x0).min(y1 - y0) / 4).min((22.0 * l.u) as i32);
    if before < 4 || long < 2 * thick {
        return;
    }
    for pass in 0..2 {
        let (c, g, a) = if pass == 0 { (BLACK, 1, 0.35) } else { (WHITE, 0, 0.75) };
        for k in 0..4 {
            let (left, top) = (k % 2 == 0, k / 2 == 0);
            if !shown[k % 2] {
                continue;
            }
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

// A red dot's dot: the middle of the frame, where the shot goes at the set distance; 3 pixels at 720 lines, with a faint glow.
fn red_dot(gpu: &mut Gpu, l: &Layout) {
    let d = ((l.h as f32 / 240.0 + 0.5) as i32).max(2);
    let (x, y) = (l.w / 2 - d / 2, l.h / 2 - d / 2);
    let red = Color::rgb(255, 36, 24);
    for (out, alpha) in [(d, 0.10), ((d + 1) / 2, 0.22)] {
        // (two rectangles across each other: rounder than one)
        gpu.hud_panel(x - out, y, d + 2 * out, d, red, alpha);
        gpu.hud_panel(x, y - out, d, d + 2 * out, red, alpha);
    }
    gpu.hud_panel(x, y, d, d, red, 1.0);
}

impl SurvHud {
    // `map`: the map is open in the middle, and only what goes round it is drawn.
    pub fn draw(&self, gpu: &mut Gpu, game: &Game, map: bool) {
        let s = match &game.survival {
            Some(s) => s,
            None => return,
        };
        let l = Layout::new(gpu.width(), gpu.height());
        let base = l.h - (PROMPT * l.u) as i32;
        if let Some(a) = &game.airlift {
            crate::airliftdraw::draw(gpu, game, a, map);
            return;
        }
        if let Some(q) = &game.squad {
            crate::squaddraw::draw(gpu, game, q, self, map);
            return;
        }
        if let Some(r) = &game.rush {
            // Onslaught has a screen of its own
            if !map {
                self.edges(gpu, game, s, &l);
                if !s.dead && !r.choosing() {
                    self.killed(gpu, &l);
                    let dot = ((3.0 * l.u) as i32).max(3); // (the gun aims by itself; with the button it goes for this)
                    gpu.hud_panel(l.w / 2 - dot / 2 - 1, l.h / 2 - dot / 2 - 1, dot + 2, dot + 2, BLACK, 0.4);
                    gpu.hud_panel(l.w / 2 - dot / 2, l.h / 2 - dot / 2, dot, dot, WHITE, 0.9);
                }
                crate::rushdraw::draw(gpu, game, s, r);
            }
            return;
        }
        if s.dead {
            // not at once: the figure is seen to fall (Enter starts again whenever it is pressed)
            if s.dead_for >= DEATH_WAIT {
                match s.round.as_ref().and_then(|r| r.done) {
                    Some(d) => round_over(gpu, s, &l, &d),
                    None => death(gpu, s, &l, self.best_kills, self.best_seconds),
                }
            }
            return;
        }
        // a round that is won, told a moment after the last of the others fell
        if let Some(r) = &s.round {
            if let Some(d) = r.done {
                if d.won && r.t - d.time >= DEATH_WAIT {
                    round_over(gpu, s, &l, &d);
                    return;
                }
            }
        }
        if !s.player.on_foot {
            // in the car and the plane only health (once hurt) and the clock are added, clear of the speed and the dashboards; food and water
            // too once they run low
            let mut under = (18.0 * l.u) as i32;
            if !map {
                under = self.corner(gpu, game, s, &l);
                self.line(gpu, s, &l);
            }
            aboard(gpu, game, s, &l, under);
            let gun = weapon::def(s.weapon()).gun;
            if gun {
                armed(gpu, s, &l);
                window_cross(gpu, &l, s.window_at.is_some());
            }
            self.killed(gpu, &l);
            if gun && s.fight.shot > 6.0 && s.window_at.is_some() {
                prompt(gpu, l.h - ((PROMPT + LINE) * l.u) as i32, l.u, "Left click", "shoot out of the window");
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
                self.corner(gpu, game, s, &l);
                self.line(gpu, s, &l);
            }
            prompt(gpu, l.h - (PROMPT * l.u) as i32, l.u, "B", "get out");
            return;
        }
        self.edges(gpu, game, s, &l);
        if s.ui_open() && !map {
            // the window takes the screen: no bars, clock or weapon under it, and a message goes over the hotbar
            self.inventory(gpu, game, s, &l);
            return;
        }
        if !map {
            self.line(gpu, s, &l);
        }
        bars(gpu, s, &l);
        armed(gpu, s, &l);
        if map {
            return;
        }
        self.corner(gpu, game, s, &l);
        hotbar(gpu, self.pics.as_ref(), &s.bag, false, self.hotbar_awake, &l);
        self.cross(gpu, game, s, &l);
        crate::craftdraw::world_label(gpu, game, s, &l);
        if s.building.on {
            build_line(gpu, s, &l, base);
        }
        if let Some(done) = s.craft_progress() {
            strip(gpu, &l, base + (6.0 * l.u) as i32, done, WHITE);
            word(gpu, &l, l.w / 2, base - 7 * l.text, "assembling", GREY, 1.0);
        } else if let Some((done, what)) = s.fort_progress() {
            strip(gpu, &l, base + (6.0 * l.u) as i32, done, WHITE);
            word(gpu, &l, l.w / 2, base - 7 * l.text, what, GREY, 1.0);
        } else if let Some(done) = s.search_progress() {
            strip(gpu, &l, base + (6.0 * l.u) as i32, done, WHITE);
            word(gpu, &l, l.w / 2, base - 7 * l.text, "searching", GREY, 1.0);
        } else if let Some(done) = s.bar_progress() {
            strip(gpu, &l, base + (6.0 * l.u) as i32, done, WHITE);
            word(gpu, &l, l.w / 2, base - 7 * l.text, if s.door.map(|u| u.worn).unwrap_or(false) { "nailing it up again" } else { "barring the door" }, GREY, 1.0);
        } else if let Some(p) = s.use_prompt().filter(|_p| !s.building.on && !s.leans_by_e()) {
            let front = s.door.map(|u| u.front).unwrap_or(false);
            let (side, ahead) = door_side(game, s);
            if s.door.is_some() && s.loot.container.is_none() {
                door_marks(gpu, game, s, &l);
            }
            if p == "Doorway blocked" && s.door.map(|u| u.own).unwrap_or(false) {
                prompt(gpu, base, l.u, "E", if front { "close front door" } else { "close door" });
            } else if p == "Doorway blocked" {
                word(gpu, &l, l.w / 2, base - 7 * l.text, "somebody stands in the doorway", GREY, 1.0);
            } else if p == "The trap door is in use" {
                word(gpu, &l, l.w / 2, base - 7 * l.text, "somebody is in the way of the trap door", GREY, 1.0);
            } else if p == "The switch is dead" {
                word(gpu, &l, l.w / 2, base - 7 * l.text, "the switch is dead", GREY, 1.0);
            } else {
                let mut words = if front { p.replace(" door", " front door") } else { p };
                if s.door.is_some() && s.loot.container.is_none() && !ahead {
                    words.push_str(side);
                }
                match words.strip_prefix("Hold E: ") {
                    Some(rest) => prompt(gpu, base, l.u, "Hold E", rest),
                    None => prompt(gpu, base, l.u, "E", &words),
                }
            }
            if let Some(words) = s.fort_bar_prompt() {
                match words.strip_prefix("Hold B: ") {
                    Some(rest) => prompt(gpu, base - (LINE * l.u) as i32, l.u, "Hold B", rest),
                    None => prompt(gpu, base - (LINE * l.u) as i32, l.u, "B", &words),
                }
            } else if s.bar_prompt() {
                let (open, worn) = s.door.map(|u| (u.open, u.worn)).unwrap_or((false, false));
                let mut words = (if open && s.player.indoors { "shut and bar " } else if open { "get in and bar " } else if worn { "nail up " } else { "bar " }).to_string();
                words.push_str(if front { "the front door" } else { "the door" });
                words.push_str(if s.door.map(|u| u.own).unwrap_or(false) { " you stand in" } else { "" });
                prompt(gpu, base - (LINE * l.u) as i32, l.u, "B", &words);
            }
        } else if s.blaze.douse.is_some() && !s.building.on {
            prompt(gpu, base, l.u, "E", "put it out with water");
        } else if let Some(words) = s.fort_doorway_prompt().filter(|_w| !s.building.on) {
            prompt(gpu, base, l.u, "Hold B", words.strip_prefix("Hold B: ").unwrap_or(&words));
        } else if let Some(n) = bandage_key(s).filter(|_n| !s.building.on) {
            prompt(gpu, base, l.u, &n.to_string(), "Bandage");
        } else if s.player.swimming && s.needs.stamina <= 0.0 {
            word(gpu, &l, l.w / 2, base - 7 * l.text, "too tired to swim fast: get ashore", GREY, 1.0);
        }
        if s.building.on {
            // (its own lines are there)
        } else if s.hide_at.is_some() {
            prompt(gpu, base - (LINE * l.u) as i32, l.u, "B", "hide in it");
        } else if s.leap_at.is_some() {
            // (below)
        } else if s.build_hint() && !s.player.swimming && !lowest_taken(s) && !s.beset {
            prompt(gpu, base, l.u, "T", "build with your wood");
        }
        crate::fortifydraw::hint(gpu, s, &l, base);
        let mut shove = 2.0 * LINE;
        if let (Some(w), false) = (s.leap_at, s.building.on) {
            // over what else E and B do here
            let up = if !lowest_taken(s) && s.hide_at.is_none() { 0.0 } else if s.hide_at.is_none() && !s.bar_prompt() { LINE } else { 2.0 * LINE };
            prompt(gpu, base - (up * l.u) as i32, l.u, "Space", if w.into { "climb in at the window" } else if w.high() > 70.0 { "jump out of the window" } else { "climb out of the window" });
            if up > LINE {
                shove = 3.0 * LINE;
            }
        } else if s.leap.is_none() && !s.building.on && s.hide.is_none() && game.ch.vault.prompt.is_some() {
            let up = if !lowest_taken(s) && s.hide_at.is_none() { 0.0 } else { LINE };
            prompt(gpu, base - (up * l.u) as i32, l.u, "Space", "vault");
        }
        if s.beset && s.needs.stamina >= 22.0 {
            prompt(gpu, base - (shove * l.u) as i32, l.u, "V", if behind(game, s) { "shove them off, behind you" } else { "shove them off" });
        }
        if s.breaking.told > 0.0 && s.door_told <= 0.0 && !s.dead {
            // of what the player is breaking only what the eye cannot see (no name, no bar: the owner, 2026-12-27)
            let told = if s.breaking.hard { "too hard for this" } else if s.breaking.left <= 0.0 && s.breaking.low { "too small to get through" } else { "" };
            let y = base - ((4.0 * LINE + 6.0) * l.u) as i32 - 10 * l.text;
            if let Some(at) = s.breaking.at {
                // zombies at a wall of the player's: which, and which way
                let mut told = s.breaking.named.to_string();
                // (of one on another floor that is said, not the way: one does not see it from here)
                let up = at[2] - s.player.z;
                told.push_str(match side_of(game.cam.yaw, at[0] - s.player.x, at[1] - s.player.y) {
                    _ if up < -OTHER_FLOOR => " downstairs",
                    _ if up > OTHER_FLOOR => " upstairs",
                    0 => " ahead",
                    1 => " behind you",
                    2 => " to the left",
                    _ => " to the right",
                });
                told.push_str(if s.breaking.left <= 0.0 { ": broken" } else { "" });
                word(gpu, &l, l.w / 2, y, &told, WHITE, 1.0);
            } else if !told.is_empty() {
                word(gpu, &l, l.w / 2, y, told, GREY, 1.0);
            }
        }
        if s.door_told > 0.0 {
            // a door near by is being beaten down
            let y = base - ((4.0 * LINE + 6.0) * l.u) as i32;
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
        if self.aim_keys > 0.0 && s.blasts.held <= 0.0 {
            // (while G is held the arm has a line of its own, and the right button another meaning)
            let alpha = self.aim_keys.min(1.0);
            let mut told: Vec<&str> = Vec::new();
            let mut tell = |key: &'static str, what: &'static str| {
                told.push(key);
                told.push(what);
            };
            if s.mode.leans {
                tell("Q E", "lean");
            }
            if !s.sights.up {
                tell("Tap Right", "look down the sights");
                if s.arms {
                    tell("Shift", "hold breath");
                }
            } else {
                tell("Right click", "lower the gun");
                if s.sights.scoped() {
                    tell("Wheel", "magnify");
                }
                if s.ballistics || s.arms {
                    tell("Shift", "hold breath");
                }
                if s.ballistics && s.distances(s.weapon()).len() > 1 {
                    tell(if s.arms { "PgUp PgDn" } else { "Z" }, "sight distance");
                }
            }
            keys(gpu, l.u, alpha, &told);
        } else if self.keys_left > 0.0 {
            let alpha = self.keys_left.min(1.0);
            if l.w >= 1220 {
                let mut told = vec!["WASD", "move", "Shift", "sprint", "Left click", "attack", "Right click", "aim", "R", "reload", "C", "sneak", "E", "use", "I", "bag", "V", "shove", "Q", "torch", "M", "map"];
                if s.arms {
                    told.splice(12..12, ["Z", "lie down"]);
                }
                if s.mode.leans {
                    told.extend(["Q E", "lean"]);
                }
                keys(gpu, l.u, alpha, &told);
            } else {
                // a narrow window: the ones to start with, large enough to read
                keys(gpu, l.u, alpha, &["WASD", "move", "Left click", "attack", "E", "use", "I", "bag", "M", "map"]);
            }
        }
    }

    // High on the left: the hour, what there is to do, and the ways to things; the kills on the other side. Answers where it ends. (With
    // Tab's numbers there, in the middle.)
    fn corner(&self, gpu: &mut Gpu, game: &Game, s: &Survival, l: &Layout) -> i32 {
        let mut y = (18.0 * l.u) as i32;
        let left = (24.0 * l.u) as i32;
        let mut lines: Vec<(String, Color)> = Vec::new();
        if let Some(r) = &s.round {
            lines = round_lines(game, s, r);
        } else {
            let (hour, day) = (s.clock.label().to_string(), format!("Day {}", s.clock.day));
            let gap = 6 * l.text;
            let first = gpu.hud_words_width(l.text, &hour) + gap;
            let x = if self.numbers { (l.w - first - gpu.hud_words_width(l.text, &day)) / 2 } else { left };
            gpu.hud_words(x, y, l.text, WHITE, 1.0, &hour);
            gpu.hud_words(x + first, y, l.text, SOFT, 1.0, &day);
            y += 12 * l.text;
            // (what a key over the hotbar says is not said twice)
            if bandage_key(s).is_none() || !s.player.on_foot {
                lines.push((s.objective(), SOFT));
            }
            if let Some(line) = s.siege_line() {
                lines.push((line, WHITE));
            }
        }
        for line in ways(game, s) {
            lines.push((line, SOFT));
        }
        for (text, c) in lines.iter() {
            let text = capital(text);
            let x = if self.numbers { (l.w - gpu.hud_words_width(l.text, &text)) / 2 } else { left };
            gpu.hud_words(x, y, l.text, *c, 1.0, &text);
            y += 12 * l.text;
        }
        let kills = if s.round.is_some() { s.npcs.slain as u32 } else { s.kills as u32 };
        if kills > 0 {
            let n = format!("Kills {}", kills);
            gpu.hud_words(l.w - left - gpu.hud_words_width(l.text, &n), (18.0 * l.u) as i32, l.text, SOFT, 1.0, &n);
        }
        y + 4 * l.text
    }

    // Dusk, night or dawn, under the clock and the objective. (What the radio tower's Morse says is for the ear.)
    fn line(&self, gpu: &mut Gpu, s: &Survival, l: &Layout) {
        if s.lie_told > 0.0 {
            // why there was no lying down
            let why = match s.lie_no {
                survive_lying::NO_ROOM => "no room to lie down here",
                survive_lying::TOO_STEEP => "too steep to lie down here",
                survive_lying::TOO_WET => "the water is too deep to lie in",
                _ => "not now",
            };
            word(gpu, l, l.w / 2, (l.h as f32 * 0.66) as i32, why, WHITE, (s.lie_told as f32).min(1.0));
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
        if s.blasts.dazed > 0.0 && !s.dead {
            // still dazed by a blast: a little darker all round
            for side in 0..4 {
                edge(gpu, l, side, deep, BLACK, 0.45 * s.blasts.dazed as f32);
            }
        }
        if s.fires.player_burn > 0.0 && !s.dead {
            let flick = 0.42 + 0.14 * sin(self.time * 13.0) + 0.08 * sin(self.time * 23.0);
            let a = (s.fires.player_burn / 1.5).min(1.0) as f32 * flick;
            let fire_col = Color::rgb(255, 88, 16);
            edge(gpu, l, 1, deep, fire_col, a);
            edge(gpu, l, 2, deep / 2, fire_col, a * 0.72);
            edge(gpu, l, 3, deep / 2, fire_col, a * 0.72);
        }
        // one that is after the player and close, out of the picture: a faint edge on its side
        if self.flash <= 0.0 && s.player.on_foot && !s.dead {
            let mut near = CLOSE_BEHIND;
            let mut side = 0;
            for i in 0..s.foes.list.len() {
                let z = &s.foes.list[i];
                if !z.alive() || z.knock > 0.0 || z.mind != Mind::Hunt || z.after != 0 || (z.z - s.player.z).abs() > 40.0 {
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
        if s.sights.dotted() {
            red_dot(gpu, l);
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
        // with no room for the gun, which then does not shoot, faint; and the trigger says so
        let full = s.fight.room.full;
        let alpha = if full { 0.25 } else if s.player.aiming { 0.95 } else { 0.7 };
        if s.fight.room.told > 0.0 {
            word(gpu, l, cx, cy + (34.0 * l.u) as i32, "No room to shoot", WHITE, (s.fight.room.told as f32 * 3.0).min(1.0));
        } else if s.sights.up && s.fight.room.blind && s.fight.reload_left <= 0.0 {
            word(gpu, l, cx, cy + (34.0 * l.u) as i32, "No room to look down the sights", WHITE, 0.8);
        }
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
            word(gpu, l, cx, y, what, WHITE, a);
            if self.streak > 1 {
                let big = ink::big(l.text);
                let n = format!("{} in a row", self.streak);
                gpu.hud_words(cx - gpu.hud_words_width(big, &n) / 2, y + 11 * l.text, big, WHITE, a, &n);
            }
        }
    }

    // The inventory window (invdraw.rs), the hotbar under it, and how one is over it.
    pub fn inventory(&self, gpu: &mut Gpu, game: &Game, s: &Survival, l: &Layout) {
        let pics = match &self.pics {
            Some(p) => p,
            None => return,
        };
        let no_other = s.loot.container.is_none();
        if no_other {
            if let Some(bp_id) = s.craft.active {
                self.craft.draw(gpu, game, s, pics, l, bp_id);
                return;
            }
        }
        // (before its first update the window has nothing to show)
        if !self.win.open {
            hotbar(gpu, self.pics.as_ref(), &s.bag, true, self.hotbar_awake, l);
            return;
        }
        let kit = game.squad_kit();
        let mut view = s.window_view(kit.map_or(game.ch.outfit, |k| k.look));
        if let Some(k) = kit {
            view.whose = k.f.name;
        }
        let said = if self.message_left > 0.0 { Some(self.message) } else { None };
        let layout = window(gpu, &self.win, &view, pics, &s.bag, self.half, said, l);
        if kit.is_some() {
            return;
        }
        bars(gpu, s, l);
        if no_other {
            crate::fortifydraw::draw_list(gpu, s, &self.win, &layout);
            crate::craftdraw::draw_sketches(gpu, game, s, &self.win, &layout);
        }
    }
}

const REST: f32 = 0.55; // how much of itself the hotbar shows when it has not been used for a while: still to be read on snow

// The nine keys, low in the middle: what each names and how many of it there are. With a window open the free ones show too: a thing
// dragged onto one binds it.
pub fn hotbar(gpu: &mut Gpu, pics: Option<&Pictures>, bag: &Bag, open: bool, awake: f32, l: &Layout) {
    let mut keys = l.keys(open);
    if !open {
        // what there is stands in the middle
        let (first, last) = ((0..HOT).find(|&i| bag.hot[i].is_some()).unwrap_or(0), (0..HOT).rev().find(|&i| bag.hot[i].is_some()).unwrap_or(HOT - 1));
        let by = (keys[0].x + keys[HOT - 1].x - keys[first].x - keys[last].x) / 2;
        for k in keys.iter_mut() {
            k.x += by;
        }
    }
    // bright for a while after a change, or while a window is open
    let a = if open { 1.0 } else { REST + (1.0 - REST) * (awake / (0.5 * HOTBAR_AWAKE)).min(1.0) };
    let held = bag.hand();
    for i in 0..HOT {
        let r = keys[i];
        let what = match bag.hot[i] {
            Some(w) => w,
            None => {
                if open {
                    gpu.hud_panel(r.x, r.y, r.w, r.h, WHITE, 0.08);
                    gpu.hud_words(r.x + 3, r.y + 3, 1.max(l.text - 1), GREY, 0.8, &(i + 1).to_string());
                }
                continue;
            }
        };
        let count = bag.count(what);
        let in_hand = held.map(|e| e.item == what).unwrap_or(false);
        let dark: f32 = if in_hand { 0.75 } else { 0.55 };
        gpu.hud_panel(r.x, r.y, r.w, r.h, if open { WHITE } else { PLATE }, if open { 0.08 } else { dark * a });
        if in_hand {
            gpu.hud_panel(r.x, r.y + r.h + (2.0 * l.u) as i32, r.w, ((2.0 * l.u) as i32).max(2), WHITE, a.max(0.7));
        }
        let shown = if count > 0 { a } else { 0.3 * a };
        if let Some(pics) = pics {
            let inner = Rect { x: r.x + 2, y: r.y + 2, w: r.w - 4, h: r.h - 4 };
            pics.item_within(gpu, what, inner, r.w / 2, shown);
        }
        if a > REST {
            gpu.hud_words(r.x + 3, r.y + 3, 1.max(l.text - 1), SOFT, (a - REST) / (1.0 - REST), &(i + 1).to_string());
        }
        if count > 1 {
            let n = count.to_string();
            let scale = l.text;
            gpu.hud_words(r.x + r.w - gpu.hud_words_width(scale, &n) - 2, r.y + r.h - 7 * scale - 3, scale, WHITE, shown, &n);
        }
    }
}

// The inventory window (invdraw.rs) with the hotbar under it, of single player's view or a shared world's; where its parts are comes
// back. `said`: a line that goes before the keys'.
pub fn window(gpu: &mut Gpu, win: &Window, view: &View, pics: &Pictures, bag: &Bag, half: bool, said: Option<&str>, l: &Layout) -> invwin::Layout {
    let layout = win.layout(view, l.w, l.h, l.keys(true));
    invdraw::draw(gpu, win, view, &layout, pics, half, said, |gpu| hotbar(gpu, Some(pics), bag, true, 0.0, l));
    layout
}

// "Bandage  x3".
pub fn titled(what: ItemId, count: u16) -> String {
    let mut title = item::def(what).name.to_string();
    if count > 1 {
        title.push_str(&format!("  x{}", count));
    }
    title
}

// What a thing does, in a line.
pub fn does(what: ItemId) -> String {
    let d = item::def(what);
    if d.kind == Kind::Weapon {
        let w = weapon::def(d.weapon);
        if d.weapon == weapon::CROSSBOW {
            return format!("Crossbow: quiet, one bolt at a time, takes {}", item::def(w.ammo).name);
        }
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
    // (what G throws or lays: survive_blast.rs, survive_fire.rs)
    let word = match what {
        item::FIRE_BOTTLE => "G throws it: burns where it breaks",
        item::GRENADE => "G throws it: goes up in 4 seconds",
        item::PIPE_BOMB => "G throws it: draws zombies, up in 6 seconds",
        item::CHARGE => "G lays it, on a wall too: up in 10 seconds",
        item::GAS_BOTTLE => "G lays it: goes up when it is shot or burns",
        _ => "",
    };
    if !word.is_empty() {
        return word.to_string();
    }
    if item::filled(what).is_some() && d.kind == Kind::Material {
        return "Fill it at a rain barrel".to_string();
    }
    if d.kind == Kind::Material {
        return "Crafting material".to_string();
    }
    if d.kind == Kind::Part {
        return "Fitted to a gun".to_string();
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

pub fn word(gpu: &mut Gpu, l: &Layout, cx: i32, y: i32, text: &str, c: Color, alpha: f32) {
    let text = capital(text);
    let x = cx - gpu.hud_words_width(l.text, &text) / 2;
    gpu.hud_words(x, y, l.text, c, alpha, &text);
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
fn ways(game: &Game, s: &Survival) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    if s.dead || !s.mode.guides {
        return lines;
    }
    if let Some((c, big)) = s.crate_ahead() {
        lines.push(way_to(game, s, if big { "big supply crate" } else { "supply crate" }, c.x, c.y));
    }
    // on foot in the street: the nearest front door,
    if s.player.on_foot && !s.player.indoors {
        if let Some((x, y)) = front_door(game, s) {
            lines.push(way_to(game, s, "front door", x, y));
        }
    }
    // and the nearest car, until one stands beside it
    if s.player.on_foot && !s.player.indoors {
        if let Some(cars) = &game.cars {
            if let Some((x, y)) = cars.nearest(s.player.x, s.player.y) {
                let d = ((x - s.player.x) * (x - s.player.x) + (y - s.player.y) * (y - s.player.y)).sqrt();
                if d > CAR_BESIDE && d < CAR_FAR {
                    lines.push(way_to(game, s, "car", x, y));
                }
            }
        }
    }
    // at the wheel: where most of them are
    if !s.player.on_foot && s.police {
        if let Some((x, y, n)) = crowd(s) {
            lines.push(way_to(game, s, &format!("{} of them", n), x, y));
        }
    }
    lines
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

// What is being built with, what is against it, and the keys.
fn build_line(gpu: &mut Gpu, s: &Survival, l: &Layout, base: i32) {
    if survival::framing::is(s.building.kind) {
        // a piece of a house (survive_raise.rs)
        let (told, bad) = s.raise_line();
        if s.fort_progress().is_some() {
            return; // (what is being hammered at is told there)
        }
        // (what is to be said of it stands over it: in one line it would run into those over the bars)
        let (told, note) = match told.find(" - ") {
            Some(i) => (&told[..i], &told[i + 3..]),
            None => (&told[..], ""),
        };
        let over = base - (34.0 * l.u) as i32 - 7 * l.text;
        word(gpu, l, l.w / 2, over, told, if bad { GREY } else { WHITE }, 1.0);
        if note.len() > 0 {
            word(gpu, l, l.w / 2, over - 11 * l.text, note, if bad { RED } else { WHITE }, 1.0);
        }
        let mut line: Vec<&str> = vec!["Left click", "plan"];
        if s.raise.first {
            line.push("Right click");
            line.push("drop the plan");
        } else if s.raise.piece.is_some() {
            line.push("Hold right mouse");
            line.push("take down");
        }
        if s.raise.wants {
            line.push(if s.raise.plan.map(|p| p.ready()).unwrap_or(false) { "Hold E" } else { "E" });
            line.push("build");
        }
        line.extend(["Wheel", "kind", "T", "done"]);
        crate::screen::keys_at(gpu, base, l.u, 1.0, &line);
        return;
    }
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
    let mut line: Vec<&str> = vec!["Left click", "place"];
    if s.building.back.is_some() {
        line.push("Right click");
        line.push("take back");
    }
    line.push("Wheel");
    line.push("kind");
    line.push("T");
    line.push("done");
    crate::screen::keys_at(gpu, base, l.u, 1.0, &line);
}

// The front door nearest to the player that still stands.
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

// A round's lines where the clock is: who is left, the circle, and the way back into it.
fn round_lines(game: &Game, s: &Survival, r: &Round) -> Vec<(String, Color)> {
    let mut lines = vec![(format!("{} alive", r.alive), WHITE)];
    let left = (r.now.left + 999) / 1000;
    let text = if r.done.is_some() {
        String::from("the round is over")
    } else if r.drops() > 0.0 {
        let s = r.drops().ceil() as u32 + r.now.left / 1000;
        format!("circle closes in {}:{}{}", s / 60, s % 60 / 10, s % 10)
    } else if r.now.left == 0 {
        String::from("the last circle")
    } else {
        format!("circle {} {}:{}{}", if r.now.closing { "closing" } else { "closes in" }, left / 60, left % 60 / 10, left % 10)
    };
    lines.push((text, if r.now.closing { WHITE } else { SOFT }));
    if r.done.is_none() && r.drops() <= 0.0 {
        if let Some(far) = r.outside(s.player.x, s.player.y) {
            // the way to the middle, the distance to the edge
            let c = r.placed(r.now.current);
            let d = far + c[2];
            let part = (far.max(33.0) + 16.0) / d;
            lines.push((way_to(game, s, "outside the circle:", s.player.x + (c[0] - s.player.x) * part, s.player.y + (c[1] - s.player.y) * part), RED));
        }
    }
    lines
}

// The player's round is over: his place, what did it, and the way to the next.
fn round_over(gpu: &mut Gpu, s: &Survival, l: &Layout, d: &Done) {
    gpu.hud_panel(0, 0, l.w, l.h, BLACK, 0.55);
    let middle = 0.5 * (l.h as f32);
    let of = survival::royale::SEATS;
    let ending = match d.place { 1 => "st", 2 => "nd", 3 => "rd", _ => "th" };
    let head = if d.won { String::from("You won") } else { format!("{}{} of {}", d.place, ending, of) };
    banner(gpu, middle - 30.0 * l.u, 21.0 * l.u, WHITE, &head);
    let why = match d.by {
        By::Nobody => String::from("the last one standing"),
        By::Circle => String::from("The circle killed you"),
        By::Zombies => String::from("Zombies killed you"),
        By::Npc { name, level, weapon } => format!("Killed by {} ({}) with {}{}", name, level, if weapon == "fists" { "" } else { "the " }, weapon),
        By::Other(End::Killed) if s.blow != Blow::Zombies && s.blow != Blow::Person => String::from(blow_words(s.blow)),
        By::Other(end) => String::from(end_words(end)),
    };
    word(gpu, l, l.w / 2, middle as i32, &why, WHITE, 1.0);
    let time = d.time as u64;
    let dead = if s.mode.residents > 0.0 { format!(", zombies {}", s.kills) } else { String::new() };
    word(gpu, l, l.w / 2, middle as i32 + 12 * l.text * 2, &format!("kills {}{}", s.npcs.slain, dead), GREY, 1.0);
    word(gpu, l, l.w / 2, middle as i32 + 12 * l.text * 3, &format!("time {}:{}{}", time / 60, time % 60 / 10, time % 10), GREY, 1.0);
    prompt(gpu, middle as i32 + 12 * l.text * 5 + 7 * l.text, l.u, "Enter", "next round");
}

// The key of something that stops bleeding, while there is blood to stop.
// Is something said in the lowest line of the prompts, so that whatever else can be done goes over it?
pub fn lowest_taken(s: &Survival) -> bool {
    s.use_prompt().is_some()
        || s.craft_progress().is_some()
        || s.fort_progress().is_some()
        || s.search_progress().is_some()
        || s.bar_progress().is_some()
        || s.blaze.douse.is_some()
        || s.fort_doorway_prompt().is_some()
        || bandage_key(s).is_some()
        || (s.player.swimming && s.needs.stamina <= 0.0)
}

fn bandage_key(s: &Survival) -> Option<usize> {
    if s.needs.bleeding == 0 {
        return None;
    }
    (0..HOT).find(|&i| s.bag.hot[i].map_or(false, |what| item::def(what).stops_bleeding && s.bag.count(what) > 0)).map(|i| i + 1)
}

fn row_high(l: &Layout) -> i32 {
    11 * l.text
}

const TILE: f32 = 32.0; // one of health, food and water,
const TILE_STEP: f32 = 34.0; // and from one to the next

// How wide the tiles are, and how high with the line of the breath under them.
pub fn bars_width(l: &Layout) -> i32 {
    ((2.0 * TILE_STEP + TILE) * l.u) as i32
}

pub fn bars_high(l: &Layout) -> i32 {
    ((TILE + 4.0) * l.u) as i32
}

const HEART: [&str; 9] = ["..xx.xx..", ".xxxxxxx.", "xxxxxxxxx", "xxxxxxxxx", "xxxxxxxxx", ".xxxxxxx.", "..xxxxx..", "...xxx...", "....x...."];
const FOOD: [&str; 9] = ["x.x.x..x.", "x.x.x.xx.", "x.x.x.xx.", "xxxxx.xx.", ".xxx..xx.", "..x...xx.", "..x....x.", "..x....x.", "..x....x."];
const DROP: [&str; 9] = ["....x....", "....x....", "...xxx...", "...xxx...", "..xxxxx..", ".xxxxxxx.", ".xxxxxxx.", "..xxxxx..", "...xxx..."];

// Health, food or water: its picture empties from the top. Quiet while full; dark on red once it is below `low`.
fn tile(gpu: &mut Gpu, l: &Layout, x: i32, y: i32, picture: &[&str; 9], value: f64, low: f64) {
    let side = (TILE * l.u) as i32;
    let bad = value < low;
    let a: f32 = if bad { 1.0 } else if value >= 99.0 { 0.5 } else { 0.9 };
    gpu.hud_panel(x, y, side, side, if bad { RED } else { PLATE }, if bad { 1.0 } else { 0.7 * a });
    let px = (side * 3 / 4 / 9).max(1);
    let (x, y) = (x + (side - 9 * px) / 2, y + (side - 9 * px) / 2);
    // (down to this it has run out)
    let gone = ((9 * px) as f64 * (1.0 - (value / 100.0).max(0.0).min(1.0)) + 0.5) as i32;
    let c = if bad { PLATE } else { WHITE };
    for (k, row) in picture.iter().enumerate() {
        let (top, foot) = (k as i32 * px, (k as i32 + 1) * px);
        let cut = gone.max(top).min(foot);
        let bytes = row.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let from = i;
            while i < bytes.len() && bytes[i] == b'x' {
                i += 1;
            }
            if i > from {
                let (at, wide) = (x + from as i32 * px, (i - from) as i32 * px);
                gpu.hud_panel(at, y + top, wide, cut - top, c, 0.32 * a);
                gpu.hud_panel(at, y + cut, wide, foot - cut, c, a);
            }
            i += 1;
        }
    }
}

fn meter_width(l: &Layout) -> i32 {
    // the longest word, a gap and the bar
    40 * l.text + (90.0 * l.u) as i32
}

// A word and a thin bar. Quiet while full, red when low. `low`: below this it has gone wrong.
fn meter(gpu: &mut Gpu, l: &Layout, x: i32, y: i32, name: &str, value: f64, low: f64) {
    let bad = value < low;
    let a: f32 = if bad { 1.0 } else if value >= 99.0 { 0.45 } else { 0.85 };
    let c = if bad { RED } else { WHITE };
    gpu.hud_words(x, y, l.text, if bad { RED } else { GREY }, a, name);
    let bx = x + 40 * l.text;
    let w = (90.0 * l.u) as i32;
    let high = 3 * l.text;
    let by = y + 2 * l.text;
    gpu.hud_panel(bx, by, w, high, BLACK, 0.5 * a);
    let part = (value / 100.0).max(0.0).min(1.0);
    gpu.hud_panel(bx, by, ((w as f64) * part) as i32, high, c, a);
}

// Under the clock in a car, a boat or an aircraft: health, and what is running out, with the key that helps.
fn aboard(gpu: &mut Gpu, game: &Game, s: &Survival, l: &Layout, mut y: i32) {
    let x = (24.0 * l.u) as i32;
    let rows = [("food", s.needs.food, Kind::Food), ("water", s.needs.water, Kind::Drink)];
    if s.needs.health < 99.0 {
        meter(gpu, l, x, y, "Health", s.needs.health, 30.0);
        y += row_high(l);
    }
    for (name, value, kind) in rows {
        if value >= LOW_ABOARD {
            continue;
        }
        meter(gpu, l, x, y, if name == "food" { "Food" } else { "Water" }, value, 20.0);
        if let Some(n) = s.key_of(kind) {
            gpu.hud_words(x + meter_width(l) + 6 * l.text, y, l.text, WHITE, 1.0, &n.to_string());
        }
        y += row_high(l);
    }
    // what is left of the car, once it has taken harm
    if let Some(whole) = game.cars.as_ref().and_then(|c| c.driven).map(|d| d.cond.whole) {
        if whole < 0.995 {
            meter(gpu, l, x, y, "Car", whole * 100.0, survival::crash::SMOKES * 100.0);
            y += row_high(l);
        }
    }
    if s.fires.player_burn > 0.0 {
        gpu.hud_words(x, y, l.text, Color::rgb(255, 110, 30), 1.0, "On fire");
        y += row_high(l);
    }
    if s.needs.bleeding > 0 {
        gpu.hud_words(x, y, l.text, RED, 1.0, "Bleeding");
    }
}

// Low left: health, food and water, the breath under them, and over them in words what else there is to know.
fn bars(gpu: &mut Gpu, s: &Survival, l: &Layout) {
    let x = (24.0 * l.u) as i32;
    let y = l.h - (FOOT * l.u) as i32 - bars_high(l);
    let step = (TILE_STEP * l.u) as i32;
    let n = &s.needs;
    tile(gpu, l, x, y, &HEART, n.health, 30.0);
    let mut wide = bars_width(l);
    if s.round.is_none() {
        tile(gpu, l, x + step, y, &FOOD, n.food, 20.0);
        tile(gpu, l, x + 2 * step, y, &DROP, n.water, 20.0);
    } else {
        wide = (TILE * l.u) as i32; // (in a round nobody grows hungry: royale.rs)
    }
    let high = ((2.0 * l.u) as i32).max(2);
    let foot = y + bars_high(l) - high;
    let quiet = if n.stamina >= 99.0 { 0.5 } else { 1.0 };
    gpu.hud_panel(x, foot, wide, high, PLATE, 0.7 * quiet);
    gpu.hud_panel(x, foot, ((wide as f64) * (n.stamina / 100.0).max(0.0).min(1.0)) as i32, high, if n.winded { RED } else { WHITE }, quiet);
    let mut over = y - row_high(l);
    // what is wrong, in one line
    let mut wrong: Vec<String> = Vec::new();
    if s.fires.player_burn > 0.0 {
        wrong.push("on fire".to_string());
    }
    if n.bleeding > 0 {
        wrong.push(if n.bleeding > 1 { format!("bleeding x{}", n.bleeding) } else { "bleeding".to_string() });
    }
    if s.round.is_none() && n.water < 20.0 {
        wrong.push("thirsty".to_string());
    }
    if s.round.is_none() && n.food < 20.0 {
        wrong.push("hungry".to_string());
    }
    if !wrong.is_empty() {
        let col = if s.fires.player_burn > 0.0 { Color::rgb(255, 110, 30) } else { WHITE };
        gpu.hud_words(x, over, l.text, col, 1.0, &capital(&wrong.join(", ")));
        over -= row_high(l);
    }
    if s.sneaking || s.player.lying {
        let how = if s.player.lying { "Lying" } else { "Sneaking" };
        let level = s.foes.alert_level();
        if level >= 2 {
            let label = format!("{}, spotted", how);
            let pad = 3 * l.text;
            gpu.hud_panel(x, over - l.text, gpu.hud_words_width(l.text, &label) + 2 * pad, 9 * l.text, RED, 1.0);
            gpu.hud_words(x + pad, over, l.text, PLATE, 1.0, &label);
            over -= l.text;
        } else {
            gpu.hud_words(x, over, l.text, if level == 1 { WHITE } else { SOFT }, 1.0, &format!("{}, {}", how, if level == 1 { "caution" } else { "hidden" }));
        }
        over -= row_high(l);
    }
    if s.torch && (survival::night::is_night(s.clock.hour) || s.player.indoors) {
        gpu.hud_words(x, over, l.text, SOFT, 1.0, "Torch on");
        over -= row_high(l);
    }
    if s.heard > 0.0 {
        // how far off that was heard
        let far = (s.heard * 0.03 + 0.5) as i32;
        gpu.hud_words(x, over, l.text, if far >= 25 { WHITE } else { SOFT }, 1.0, &format!("Heard {} m away", far));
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
        let big = ink::big(l.text);
        let more = reserve.to_string();
        let x = right - gpu.hud_words_width(l.text, &more);
        gpu.hud_words(x, foot - 7 * l.text, l.text, GREY, 1.0, &more);
        let n = loaded.to_string();
        let x = x - gpu.hud_words_width(big, &n) - 4 * l.text;
        gpu.hud_words(x, foot - 7 * big, big, if loaded == 0 { RED } else { WHITE }, 1.0, &n);
        y = foot - 7 * big - 11 * l.text;
        if s.fight.reload_left > 0.0 {
            let part = (1.0 - s.fight.reload_left / s.tuned(w).reload).max(0.0).min(1.0);
            let wide = (90.0 * l.u) as i32;
            let by = y - 6 * l.text;
            gpu.hud_panel(right - wide, by, wide, 2 * l.text, BLACK, 0.5);
            gpu.hud_panel(right - wide, by, ((wide as f64) * part) as i32, 2 * l.text, WHITE, 0.9);
            let t = "Reloading";
            let x = right - gpu.hud_words_width(l.text, t);
            gpu.hud_words(x, by - 10 * l.text, l.text, GREY, 1.0, t);
        }
    }
    let x = right - gpu.hud_words_width(l.text, name);
    gpu.hud_words(x, y, l.text, SOFT, 1.0, name);
    if s.ballistics && def.gun && s.player.on_foot {
        // the distance its sights are set to
        let t = format!("Sights {:.0} m", s.zero_of(w));
        gpu.hud_words(x - 8 * l.text - gpu.hud_words_width(l.text, &t), y, l.text, GREY, 1.0, &t);
    }
    let what = s.blasts.chosen;
    let left = s.bag.count(what);
    if left > 0 && s.player.on_foot {
        let t = format!("{} {}", item::def(what).name.to_lowercase(), left);
        let x = right - gpu.hud_words_width(l.text, &t);
        let y = y - if def.gun && s.fight.reload_left > 0.0 { 28 } else { 12 } * l.text; // above what tells of the reloading
        let mut kinds = 0;
        for id in blast::ORDER.iter() {
            if s.bag.count(*id) > 0 {
                kinds += 1;
            }
        }
        if s.blasts.held > 0.0 && kinds > 1 {
            // while G is held: all there is in one row, the chosen one bright
            let mut x = right;
            for i in 0..blast::ORDER.len() {
                let id = blast::ORDER[blast::ORDER.len() - 1 - i];
                let n = s.bag.count(id);
                if n == 0 {
                    continue;
                }
                let t = format!("{} {}", item::def(id).name.to_lowercase(), n);
                x -= gpu.hud_words_width(l.text, &t);
                gpu.hud_words(x, y, l.text, if id == what { WHITE } else { GREY }, if id == what { 1.0 } else { 0.7 }, &t);
                x -= 12 * l.text;
            }
        } else {
            gpu.hud_words(x, y, l.text, GREY, 1.0, &t);
            gpu.hud_words(x - 9 * l.text, y, l.text, WHITE, 1.0, "G");
        }
        if s.blasts.held > 0.0 {
            let goes = if blast::throw(what).speed > 0.0 { "throw" } else { "lay" };
            let line = ["let go", goes, "right", "put back", "wheel", "next"];
            let foot = gpu.height() - (74.0 * l.u) as i32; // over the hotbar, under what E would do
            crate::screen::keys_at(gpu, foot, l.u, 1.0, if kinds > 1 { &line } else { &line[0..4] });
        }
    }
}

const DEATH_WAIT: f64 = 1.5; // seconds of the fall before the screen says so

fn end_words(end: End) -> &'static str {
    match end {
        End::Thirst => "You died of thirst",
        End::Hunger => "You starved",
        End::Bleeding => "You bled to death",
        End::Drowned => "You drowned",
        End::Killed | End::Alive => "You died",
    }
}

// What a blow came from that was the end.
fn blow_words(blow: Blow) -> &'static str {
    match blow {
        Blow::Zombies => "Zombies killed you",
        Blow::Person => "Somebody killed you",
        Blow::Tree => "A falling tree killed you",
        Blow::House => "A falling house killed you",
        Blow::Fire => "You burned to death",
        Blow::Fall => "A fall killed you",
        Blow::Blast => "An explosion killed you",
        Blow::Crash => "A car crash killed you",
        Blow::Animal => "Wild animals killed you",
    }
}

fn death(gpu: &mut Gpu, s: &Survival, l: &Layout, best_kills: u32, best_seconds: f64) {
    gpu.hud_panel(0, 0, l.w, l.h, BLACK, 0.55);
    let middle = 0.5 * (l.h as f32);
    banner(gpu, middle - 30.0 * l.u, 21.0 * l.u, WHITE, if s.needs.end == End::Killed { blow_words(s.blow) } else { end_words(s.needs.end) });
    let lived = s.seconds as u64;
    let rows = [("Nights lived", s.night.lived.to_string()), ("Zombies killed", s.kills.to_string()), ("Time", format!("{}:{}{}", lived / 60, lived % 60 / 10, lived % 10))];
    for (i, (what, n)) in rows.iter().enumerate() {
        let y = middle as i32 + 12 * l.text * (i as i32);
        gpu.hud_words(l.w / 2 - 4 * l.text - gpu.hud_words_width(l.text, what), y, l.text, SOFT, 1.0, what);
        gpu.hud_words(l.w / 2 + 4 * l.text, y, l.text, WHITE, 1.0, n);
    }
    if best_seconds > 0.0 {
        let best = best_seconds as u64;
        let record = s.kills > best_kills || s.seconds > best_seconds;
        let text = if record { "Your best life so far".to_string() } else { format!("best so far: {} killed, {}:{}{}", best_kills, best / 60, best % 60 / 10, best % 10) };
        word(gpu, l, l.w / 2, middle as i32 + 12 * l.text * 4, &text, if record { WHITE } else { SOFT }, 1.0);
    }
    prompt(gpu, middle as i32 + 12 * l.text * 6 + 7 * l.text, l.u, "Enter", "start again");
}
