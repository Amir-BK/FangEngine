// dustdraw - the dust of what comes down: a house that cracks and falls (worldlib's ruins.rs) and a felled tree that lands (logs.rs), as soft
// balls of dust (fangvk's Puff). All of it is worked out from the thing, numbers of its own and the time since, so there is no list of particles
// to step; all that is kept is since when each has been coming down. One that is first seen down has no dust. The fires' flames and smoke
// (daylight.rs) are drawn with it, so that all are sorted as one. Lengths here are game units (3 cm).

use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use fangvk::gpu::Gpu;
use fangvk::mesh::Puff;
use survival::{breaking, collapse};
use worldgen::hash::{hash2, hash_int};
use worldgen::noise::smooth;
use worldlib::game::Game;
use worldlib::housewalk::to_world;
use worldlib::logs::Log;
use worldlib::town::{far_rise, house_centre, HouseSpec};

const HOUSES: usize = 3;          // at once, the nearest
const FEWER_BEYOND: f64 = 13333.0; // fewer and larger balls farther off than 400 m,
const NONE_BEYOND: f64 = 30000.0;  // and none beyond 900 m
const GONE: f64 = 12.0;           // seconds after a house gave way by which its dust has gone
const TRICKLES: f64 = 1.2; // the last of what trickled while a house cracked is gone so long after it gave way, seconds
const TREE_GONE: f64 = 1.5;       // and after a tree has landed

// A 9x9 cached height grid covering `±reach` around `(cx, cy)` so dust and blast puffs do not call `world.stand()` per puff per frame.
pub(crate) struct GroundGrid {
    x0: f64,
    y0: f64,
    step: f64,
    h: [f32; 81],
}

impl GroundGrid {
    pub(crate) fn sample(game: &Game, cx: f64, cy: f64, reach: f64, from: f64) -> GroundGrid {
        let step = (reach * 2.0 / 8.0).max(1.0);
        let x0 = cx - reach;
        let y0 = cy - reach;
        let mut h = [0.0f32; 81];
        for j in 0..9 {
            let y = y0 + step * j as f64;
            for i in 0..9 {
                let x = x0 + step * i as f64;
                h[j * 9 + i] = game.world.stand(x, y, from) as f32;
            }
        }
        GroundGrid { x0: x0, y0: y0, step: step, h: h }
    }

    pub(crate) fn at(&self, x: f64, y: f64) -> f64 {
        let fx = ((x - self.x0) / self.step).max(0.0).min(7.999);
        let fy = ((y - self.y0) / self.step).max(0.0).min(7.999);
        let i = fx.floor() as usize;
        let j = fy.floor() as usize;
        let u = fx - i as f64;
        let v = fy - j as f64;
        let h00 = self.h[j * 9 + i] as f64;
        let h10 = self.h[j * 9 + i + 1] as f64;
        let h01 = self.h[(j + 1) * 9 + i] as f64;
        let h11 = self.h[(j + 1) * 9 + i + 1] as f64;
        (h00 + (h10 - h00) * u) * (1.0 - v) + (h01 + (h11 - h01) * u) * v
    }
}

// What is kept of a house or a log: where it is, which says which one it is, and when it began (game.seconds), once it has.
struct Since {
    x: f64,
    y: f64,
    part: u8,    // of a felled tree
    at: Option<f64>,
    there: bool, // still in the world's list
    lay: Option<Log>, // how one that flew off was when it struck the ground: its dust stays there
    grid: Option<GroundGrid>, // cached ground heights for house dust puffs
}

fn find(list: &mut Vec<Since>, x: f64, y: f64, part: u8) -> Option<usize> {
    for i in 0..list.len() {
        if list[i].x == x && list[i].y == y && list[i].part == part {
            list[i].there = true;
            return Some(i);
        }
    }
    None
}

// A house as its dust sees it: its walls in its own frame, their height and the whole height, and the number its balls draw theirs from.
struct House {
    spec: HouseSpec,
    a0: f64,
    a1: f64,
    f0: f64,
    f1: f64,
    walls: f64,
    high: f64,
    seed: i32,
}

impl House {
    fn new(s: &HouseSpec) -> House {
        let walls = s.top() - s.base;
        House { spec: *s, a0: s.shift - s.w * 0.5, a1: s.shift + s.w * 0.5, f0: s.front_b - s.d, f1: s.front_b, walls: walls, high: walls + 0.5 * far_rise(s), seed: hash_int(s.lcx.floor() as i32, s.lcy.floor() as i32) as i32 }
    }

    // A number of its own for each thing about ball n, 0 to 1.
    fn draw(&self, n: usize, k: i32) -> f64 {
        hash2(self.seed, n as i32, 911 + k)
    }

    // The point `part` (0 to 1) of the way round its walls, and the way out there, in the world.
    fn wall(&self, part: f64) -> ((f64, f64), (f64, f64)) {
        let (w, d) = (self.a1 - self.a0, self.f1 - self.f0);
        let mut at = part.max(0.0).min(0.9999) * 2.0 * (w + d);
        let (a, f, oa, of);
        if at < w {
            a = self.a0 + at;
            f = self.f1;
            oa = 0.0;
            of = 1.0;
        } else if at < w + d {
            at -= w;
            a = self.a1;
            f = self.f1 - at;
            oa = 1.0;
            of = 0.0;
        } else if at < 2.0 * w + d {
            at -= w + d;
            a = self.a1 - at;
            f = self.f0;
            oa = 0.0;
            of = -1.0;
        } else {
            at -= 2.0 * w + d;
            a = self.a0;
            f = self.f0 + at;
            oa = -1.0;
            of = 0.0;
        }
        let p = to_world(&self.spec, a, f);
        let q = to_world(&self.spec, a + oa, f + of);
        (p, (q.0 - p.0, q.1 - p.1))
    }
}

// 0 up to `from`, 1 from `to` on, softly between.
fn rise(t: f64, from: f64, to: f64) -> f64 {
    smooth(((t - from) / (to - from)).max(0.0).min(1.0))
}

// 1 - e^(-t / slow): fast at first, then slower and slower, towards 1.
fn eased(t: f64, slow: f64) -> f64 {
    1.0 - fang::math::exp2((-t / slow * 1.4427) as f32) as f64
}

fn colour(stuff: u8) -> Color {
    match stuff {
        breaking::SIDING => Color::rgb(174, 160, 138),
        breaking::BRICK => Color::rgb(170, 148, 138),
        _ => Color::rgb(190, 184, 174),
    }
}

fn pale(c: Color) -> Color {
    Color::rgb(c.r.saturating_add(36), c.g.saturating_add(36), c.b.saturating_add(36))
}

// Where the balls go: the game's place to the renderer's.
struct Out<'a> {
    game: &'a Game,
    puffs: &'a mut Vec<Puff>,
    grid: Option<&'a GroundGrid>,
}

impl<'a> Out<'a> {
    // A ball at (x, y, z) with radius `wide`; it fades out towards what one would stand on under it, looked for from `from` down.
    fn ball(&mut self, x: f64, y: f64, z: f64, from: f64, wide: f64, col: Color, thick: f64, seed: f64, turn: f64) {
        if thick <= 0.004 {
            return;
        }
        let ground = match self.grid {
            Some(g) => g.at(x, y),
            None => self.game.world.stand(x, y, from),
        };
        let at = Vec3::new(((x - self.game.ox) * 0.01) as f32, (z.max(ground + 0.25 * wide) * 0.01) as f32, ((y - self.game.oy) * 0.01) as f32);
        self.puffs.push(Puff::cloud(at, (wide * 0.01) as f32, col, thick as f32, (seed * 997.0) as f32, turn as f32, (ground * 0.01) as f32));
    }

    // When what left its wall at `start` is all gone, in seconds from then: every ball is by GONE, each at a time of its own.
    fn ends(start: f64, draw: f64) -> f64 {
        (GONE - start) * (0.85 + 0.15 * draw)
    }

    // While it cracks, `t` seconds of it gone: thin trickles down from under the eaves and little clouds along the foot of the walls, more towards the end.
    // Once it has given way no more begin, and those in the air run out.
    fn cracking(&mut self, h: &House, col: Color, t: f64) {
        let part = (t / collapse::CRACKS).max(0.0).min(1.0);
        let many = 24 + ((h.a1 - h.a0 + h.f1 - h.f0) / 60.0) as usize;
        let col = pale(col); // it is off the face of the wall, and no darker than that
        let from = h.spec.base + 60.0;
        for k in 0..many {
            // each begins at a time of its own
            let begins = h.draw(k, 1) * 0.8;
            if part < begins {
                continue;
            }
            let strong = rise(part, begins, begins + 0.25) * (0.55 + 0.45 * part);
            let ((x, y), (ox, oy)) = h.wall((k as f64 + h.draw(k, 2)) / many as f64);
            let eaves = k % 2 == 0;
            for i in 0..6 {
                let pace = 0.85 + 0.4 * h.draw(k, 3);
                let run = t * pace + i as f64 / 6.0 + 0.1 * h.draw(k * 6 + i, 7) + h.draw(k, 4);
                let run = run - run.floor();
                if t - run / pace > collapse::CRACKS {
                    continue;
                }
                let n = k * 6 + i;
                let thick = strong * rise(run, 0.0, 0.15) * (1.0 - rise(run, 0.55, 1.0));
                if eaves {
                    // from the eaves down, spreading
                    let z = h.spec.base + h.walls - run * run * h.walls * 0.85;
                    let out = 20.0 + 16.0 * run;
                    self.ball(x + ox * out, y + oy * out, z, from, 9.0 + 30.0 * run, col, thick * (0.5 - 0.28 * run), h.draw(n, 5), h.draw(n, 6) * 6.3);
                } else {
                    let out = 20.0 + 70.0 * eased(run, 0.45);
                    let wide = 26.0 + 38.0 * run;
                    self.ball(x + ox * out, y + oy * out, h.spec.base + 6.0 + 20.0 * run, from, wide, col, 0.42 * thick, h.draw(n, 5), h.draw(n, 6) * 6.3);
                }
            }
        }
    }

    // `t` seconds after it gave way. `share`: of the balls, fewer far off, and `larger` by as much.
    fn falling(&mut self, h: &House, col: Color, t: f64, share: f64, larger: f64, wind: (f64, f64)) {
        let (w, d) = (h.a1 - h.a0, h.f1 - h.f0);
        let size = 40.0 + w * d * 0.00038;
        let many = size.max(60.0).min(150.0) * share;
        let base = h.spec.base;
        let from = base + 90.0;
        // the wind takes it, once it hangs in the air
        let gone = (t - 1.6 * eased(t, 1.6)).max(0.0);
        let (wx, wy) = (wind.0 * gone, wind.1 * gone);
        let hits = 0.7 * collapse::TAKES; // the roof does
        // first a low skirt all along the foot of the walls, without a gap in it
        let skirt = (many * 0.2) as usize;
        for k in 0..skirt {
            let n = k + 5000;
            let s = t - 0.06 * h.draw(n, 0);
            if s <= 0.0 {
                continue;
            }
            let ((x, y), (ox, oy)) = h.wall((k as f64 + 0.3 * h.draw(n, 1)) / skirt as f64);
            let out = 25.0 + (110.0 + 90.0 * h.draw(n, 2)) * eased(s, 0.5);
            let wide = (80.0 + (30.0 + 25.0 * h.draw(n, 3)) * eased(s, 0.5) + 6.0 * s) * larger;
            let thick = 0.9 * rise(s, 0.0, 0.1) * (1.0 - rise(s, 1.8, 6.0));
            self.ball(x + ox * out + wx, y + oy * out + wy, base + 0.25 * wide, from, wide, col, thick, h.draw(n, 4), h.draw(n, 5) * 6.3 + 0.2 * s);
        }
        // shot out at the foot of the walls: they roll outwards along the ground, grow and slow down. A second wave when the roof hits.
        let jets = (many * 0.3) as usize;
        for k in 0..jets {
            let n = k + 1000;
            let second = k % 3 == 2;
            let start = if second { hits + 0.2 * h.draw(n, 0) } else { 0.3 * h.draw(n, 0) * h.draw(n, 0) };
            let s = t - start;
            if s <= 0.0 {
                continue;
            }
            let ((x, y), (ox, oy)) = h.wall((k as f64 + 0.8 * h.draw(n, 1)) / jets as f64);
            let reach = 200.0 + 200.0 * h.draw(n, 2);
            let out = reach * eased(s, 0.75) * if second { 0.75 } else { 1.0 } + 8.0 * s;
            let aside = (h.draw(n, 3) - 0.5) * 90.0 * eased(s, 1.0);
            let wide = (62.0 + (45.0 + 40.0 * h.draw(n, 4)) * eased(s, 0.6) + 8.0 * s) * larger;
            let z = base + 0.45 * wide + 55.0 * h.draw(n, 5) * eased(s, 1.8);
            let thick = 0.95 * rise(s, 0.0, 0.12) * (0.8 + 0.2 * rise(s, 0.2, 0.7)) * (1.0 - 0.4 * rise(s, 1.5, 4.0)) * (1.0 - rise(s, 6.0, Out::ends(start, h.draw(n, 6))));
            self.ball(x + ox * out - oy * aside + wx, y + oy * out + ox * aside + wy, z, from, wide, col, thick, h.draw(n, 7), h.draw(n, 8) * 6.3 + 0.2 * s);
        }
        // spilling from the walls as they go, high and low: they are behind it before they are down
        let spill = (many * 0.13) as usize;
        for k in 0..spill {
            let n = k + 4000;
            let s = t - (0.15 + 0.85 * h.draw(n, 0));
            if s <= 0.0 {
                continue;
            }
            let ((x, y), (ox, oy)) = h.wall((k as f64 + 0.8 * h.draw(n, 1)) / spill as f64);
            let out = 15.0 + (30.0 + 110.0 * h.draw(n, 2)) * eased(s, 0.7);
            let z = base + 30.0 + h.walls * 0.9 * h.draw(n, 3) * (1.0 - 0.6 * eased(s, 1.2)) + 8.0 * s;
            let wide = (85.0 + (30.0 + 30.0 * h.draw(n, 4)) * eased(s, 0.5) + 7.0 * s) * larger;
            let thick = 0.93 * rise(s, 0.0, 0.4) * (1.0 - 0.45 * rise(s, 1.4, 4.0)) * (1.0 - rise(s, 5.5, Out::ends(t - s, h.draw(n, 5))));
            self.ball(x + ox * out + wx, y + oy * out + wy, z, from, wide, col, thick, h.draw(n, 6), h.draw(n, 7) * 6.3 + 0.2 * s);
        }
        // a column over the middle, to half as high again as the house was
        let column = (many * 0.15) as usize;
        for k in 0..column {
            let n = k + 2000;
            let start = 0.05 + 1.0 * h.draw(n, 0);
            let s = t - start;
            if s <= 0.0 {
                continue;
            }
            let (a, f) = (h.a0 + w * (0.15 + 0.7 * h.draw(n, 1)), h.f0 + d * (0.15 + 0.7 * h.draw(n, 2)));
            let (x, y) = to_world(&h.spec, a, f);
            let up = (k as f64 + h.draw(n, 3)) / column as f64; // evenly up the column
            let top = h.high * (0.25 + 1.25 * up);
            let low = h.walls * 0.4 * h.draw(n, 4);
            let z = base + low + (top - low).max(0.0) * eased(s, 0.55) - 6.0 * s;
            let wide = (90.0 + (40.0 + 40.0 * h.draw(n, 5)) * eased(s, 0.7) + 8.0 * s) * larger;
            let thick = 0.92 * rise(s, 0.0, 0.5) * (1.0 - 0.35 * rise(s, 2.0, 4.5)) * (1.0 - rise(s, 6.0, Out::ends(start, h.draw(n, 6))));
            self.ball(x + wx * 1.3, y + wy * 1.3, z, from, wide, col, thick, h.draw(n, 7), h.draw(n, 8) * 6.3 + 0.15 * s);
        }
        // the great burst as the roof hits: all over where the house stood, outwards and up
        let burst = (many * 0.22) as usize;
        let (mx, my) = house_centre(&h.spec);
        for k in 0..burst {
            let n = k + 3000;
            let s = t - (hits - 0.28 + 0.3 * h.draw(n, 0));
            if s <= 0.0 {
                continue;
            }
            // over the whole floor, row by row, every other one low
            let (a, f) = (h.a0 + w * (((k / 2) as f64 * 0.618034 + 0.15 * h.draw(n, 1)) % 1.0), h.f0 + d * ((2 * k + 1) as f64 / (2 * burst) as f64));
            let low = k % 2 == 0;
            let (x, y) = to_world(&h.spec, a, f);
            let (dx, dy) = (x - mx, y - my);
            let long = (dx * dx + dy * dy).sqrt().max(1.0);
            let out = (if low { 20.0 + 100.0 * h.draw(n, 3) } else { 60.0 + 190.0 * h.draw(n, 3) }) * eased(s, 0.6);
            let z = if low { base + 25.0 + 30.0 * h.draw(n, 4) + 20.0 * eased(s, 0.8) } else { base + 50.0 + h.walls * 0.8 * h.draw(n, 4) + (30.0 + 140.0 * h.draw(n, 5)) * eased(s, 0.5) - 9.0 * s };
            let wide = (105.0 + (65.0 + 45.0 * h.draw(n, 6)) * eased(s, 0.35) + 9.0 * s) * larger;
            let thick = 0.96 * rise(s, 0.0, 0.15) * (1.0 - 0.4 * rise(s, 1.8, 4.5)) * (1.0 - rise(s, 6.0, Out::ends(t - s, h.draw(n, 7))));
            self.ball(x + dx / long * out + wx, y + dy / long * out + wy, z, from, wide, col, thick, h.draw(n, 8), h.draw(n, 9) * 6.3 - 0.18 * s);
        }
    }

    // `t` seconds after a felled tree, or a part of one, landed: dust and earth along its trunk and where its crown came down.
    fn landing(&mut self, l: &Log, t: f64, larger: f64) {
        let seed = hash_int(l.x.floor() as i32, l.y.floor() as i32) as i32;
        let draw = |n: usize, k: i32| hash2(seed, n as i32 + 100 * l.part as i32, 977 + k);
        let (low, top) = (l.low(), l.top());
        let share = ((top - low) / l.high).max(0.35); // of the balls of a whole tree
        let fade = rise(t, 0.0, 0.08) * (1.0 - rise(t, 0.35, TREE_GONE));
        let from = l.z + 100.0;
        for k in 0..26usize {
            let crown = k >= 12;
            if crown && top <= l.crown || draw(k, 6) > share {
                continue;
            }
            let bough = l.crown.max(low);
            let h = if crown { bough + (top - bough) * draw(k, 0) } else { low + (top - low) * (k as f64 + draw(k, 0)) / 12.0 };
            let p = l.point(h);
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let across = side * (0.5 + 0.5 * draw(k, 1)) * if crown { l.crown_r * 0.8 + 40.0 * eased(t, 0.5) } else { l.thick(h) + 45.0 * eased(t, 0.4) };
            let (x, y) = (p[0] - l.uy * across, p[1] + l.ux * across);
            let wide = if crown { 24.0 + 34.0 * eased(t, 0.5) } else { 14.0 + 26.0 * eased(t, 0.4) } * larger;
            let ground = self.game.world.stand(x, y, from);
            let z = ground + 0.35 * wide + (15.0 + 45.0 * draw(k, 2)) * eased(t, 0.45);
            let col = if draw(k, 3) < 0.5 { Color::rgb(128, 108, 84) } else { Color::rgb(158, 140, 112) };
            self.ball(x, y, z, from, wide, col, if crown { 0.7 } else { 0.85 } * fade, draw(k, 4), draw(k, 5) * 6.3);
        }
    }
}

pub struct DustDraw {
    houses: Vec<Since>,
    cracked: Vec<(f64, f64)>, // the lots of those that crack, or did when they gave way
    trees: Vec<Since>,
    puffs: Vec<Puff>,
}

impl DustDraw {
    pub fn new() -> DustDraw {
        DustDraw { houses: Vec::new(), cracked: Vec::new(), trees: Vec::new(), puffs: Vec::new() }
    }

    // After everything opaque: the dust of this frame, `fires` (their flames and smoke), and snow spray/spindrift with it.
    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, fires: &[Puff], car_shedding: f32) {
        if !gpu.look_on() {
            return;
        }
        self.puffs.clear();
        self.puffs.extend_from_slice(fires);
        let eye = (game.ox + game.cam_pos.x as f64 * 100.0, game.oy + game.cam_pos.z as f64 * 100.0);
        if game.world.ruins.any() || game.world.ruins.cracks.len() > 0 {
            self.of_houses(game, eye);
        } else {
            self.houses.clear();
            self.cracked.clear();
        }
        if game.world.logs.any() {
            self.of_trees(game, eye);
        } else {
            self.trees.clear();
        }
        self.of_falls(game, eye);
        self.of_snow(game, eye, car_shedding);
        if self.puffs.len() > 0 {
            gpu.draw_puffs(&mut self.puffs, game.seconds as f32);
        }
    }

    fn of_houses(&mut self, game: &Game, eye: (f64, f64)) {
        let now = game.seconds;
        for s in self.houses.iter_mut() {
            s.there = false;
        }
        // those with dust in the air, with how far off they are: a house that cracks (its seconds gone) or one that fell (which of the list)
        let mut near: Vec<(u64, bool, usize, f64)> = Vec::new();
        let far = |x: f64, y: f64| ((x - eye.0) * (x - eye.0) + (y - eye.1) * (y - eye.1)).sqrt();
        for i in 0..game.world.ruins.cracks.len() {
            let c = &game.world.ruins.cracks[i];
            let (x, y) = house_centre(&c.spec);
            near.push((far(x, y) as u64, true, i, collapse::CRACKS - c.left));
            if !self.cracked.contains(&(c.spec.lcx, c.spec.lcy)) {
                self.cracked.push((c.spec.lcx, c.spec.lcy));
            }
        }
        for i in 0..game.world.ruins.list.len() {
            let r = &game.world.ruins.list[i];
            let falling = !r.lies();
            let at = match find(&mut self.houses, r.spec.lcx, r.spec.lcy, 0) {
                Some(k) => {
                    // one that has given way again (it was built again in between) begins anew
                    if falling && self.houses[k].at.map_or(true, |a| now - a > collapse::TAKES + 0.5) {
                        self.houses[k].at = Some(now - r.age);
                    }
                    self.houses[k].at
                }
                None => {
                    let at = if falling { Some(now - r.age) } else { None };
                    self.houses.push(Since { x: r.spec.lcx, y: r.spec.lcy, part: 0, at: at, there: true, lay: None, grid: None });
                    at
                }
            };
            if let Some(a) = at {
                if now - a < GONE {
                    near.push((far(r.x, r.y) as u64, false, i, now - a));
                }
            }
        }
        self.houses.retain(|s| s.there);
        near.sort_by_key(|n| n.0);
        let wind = match &game.skies {
            Some(s) => {
                let a = s.wind.dir as f32;
                let speed = 25.0 + 160.0 * s.blow;
                (cos(a) as f64 * speed, sin(a) as f64 * speed)
            }
            None => (36.0, 24.0),
        };
        let mut drawn = 0;
        for k in 0..near.len() {
            let (dist, cracking, i, t) = near[k];
            if drawn >= HOUSES || dist as f64 > NONE_BEYOND {
                break;
            }
            drawn += 1;
            let beyond = dist as f64 > FEWER_BEYOND;
            let (share, larger) = if beyond { (0.4, 1.45) } else { (1.0, 1.0) };
            if cracking {
                if !beyond {
                    let c = &game.world.ruins.cracks[i];
                    let h = House::new(&c.spec);
                    let mut out = Out { game: game, puffs: &mut self.puffs, grid: None };
                    out.cracking(&h, colour(worldlib::ruins::stuff_of(&c.spec).unwrap_or(breaking::RENDER)), t);
                }
            } else {
                let r = &game.world.ruins.list[i];
                let h = House::new(&r.spec);
                let grid_idx = find(&mut self.houses, r.spec.lcx, r.spec.lcy, 0);
                if let Some(gi) = grid_idx {
                    if self.houses[gi].grid.is_none() {
                        let reach = r.spec.w.max(r.spec.d) * 0.5 + 420.0;
                        self.houses[gi].grid = Some(GroundGrid::sample(game, r.x, r.y, reach, r.spec.base + 90.0));
                    }
                }
                let grid = grid_idx.and_then(|gi| self.houses[gi].grid.as_ref());
                let mut out = Out { game: game, puffs: &mut self.puffs, grid: grid };
                if t < TRICKLES && !beyond && self.cracked.contains(&(r.spec.lcx, r.spec.lcy)) {
                    out.cracking(&h, colour(r.stuff), collapse::CRACKS + t);
                }
                out.falling(&h, colour(r.stuff), t, share, larger, wind);
            }
        }
    }

    fn of_trees(&mut self, game: &Game, eye: (f64, f64)) {
        let now = game.seconds;
        for s in self.trees.iter_mut() {
            s.there = false;
        }
        for i in 0..game.world.logs.list.len() {
            let l = &game.world.logs.list[i];
            if l.post != 0 {
                continue; // (a lamp's post raises none)
            }
            let found = find(&mut self.trees, l.x, l.y, l.part);
            let (mut l, mut struck) = (l, None);
            if let (Some(k), Some(f)) = (found, &l.flight) {
                if !f.first && self.trees[k].lay.is_none() {
                    self.trees[k].lay = Some(l.rested());
                    self.trees[k].at = Some(now - f.since);
                }
            }
            if let Some(k) = found {
                struck = self.trees[k].lay;
            }
            if let Some(q) = &struck {
                l = q;
            }
            if !l.lies() {
                // on its way down (again, if what it leant on has gone)
                match found {
                    Some(k) => self.trees[k].at = None,
                    None => self.trees.push(Since { x: l.x, y: l.y, part: l.part, at: None, there: true, lay: None, grid: None }),
                }
                continue;
            }
            let k = match found {
                Some(k) => k,
                None => continue, // it lay already when first seen
            };
            let since = l.age - l.takes;
            let at = match self.trees[k].at {
                Some(a) => a,
                None => {
                    self.trees[k].at = Some(now - since);
                    now - since
                }
            };
            let t = now - at;
            let (dx, dy) = (l.x - eye.0, l.y - eye.1);
            let dist = (dx * dx + dy * dy).sqrt();
            if t < TREE_GONE && dist < NONE_BEYOND {
                let mut out = Out { game: game, puffs: &mut self.puffs, grid: None };
                out.landing(l, t, if dist > FEWER_BEYOND { 1.45 } else { 1.0 });
            }
        }
        self.trees.retain(|s| s.there);
    }

    // Volumetric wind-drifted plunge-pool mist, frothy splash boil, and lip spray wisps at nearby waterfalls.
    fn of_falls(&mut self, game: &Game, eye: (f64, f64)) {
        let now = game.seconds;
        let (wx_wind, wy_wind) = match &game.skies {
            Some(sk) => {
                let wa = sk.wind.dir as f32;
                let blow = sk.blow.max(0.0).min(1.0);
                ((cos(wa) as f64) * blow, (sin(wa) as f64) * blow)
            }
            None => (0.0, 0.0),
        };
        let mut seen: Vec<u32> = Vec::new();
        for s in game.world.slots.iter() {
            if !s.live || s.falls.is_empty() {
                continue;
            }
            let ox = (s.cx as f64) * 1000.0;
            let oy = (s.cy as f64) * 1000.0;
            for f in s.falls.iter() {
                if seen.contains(&f.key) {
                    continue;
                }
                let high = f.from - f.to;
                if high < 25.0 {
                    continue;
                }
                let wx = ox + f.x;
                let wy = oy + f.y;
                let dist = ((wx - eye.0) * (wx - eye.0) + (wy - eye.1) * (wy - eye.1)).sqrt();
                if dist > 20000.0 {
                    continue;
                }
                seen.push(f.key);
                let dist_fade = 1.0 - rise(dist, 13000.0, 20000.0);
                let far = dist > 9500.0;
                let impact = 24.0 + 0.26 * high;
                let hscale = (high / 140.0).max(0.6).min(1.9);
                let mist_n = if far { 10usize } else { 16usize };
                let splash_n = if far { 12usize } else { 20usize };
                let lip_n = if high > 60.0 && !far { 8usize } else { 0usize };
                let size_k = if far { 1.3 } else { 1.0 };
                let seed_base = f.key as i32;
                let ground = ((f.to - 16.0) * 0.01) as f32;

                // 1. Taller billowing gorge mist rising up to 0.75 * fall height and drifting downwind.
                for k in 0..mist_n {
                    let h0 = hash2(seed_base, k as i32, 311);
                    let h1 = hash2(seed_base, k as i32, 312);
                    let h2 = hash2(seed_base, k as i32, 313);
                    let h3 = hash2(seed_base, k as i32, 314);
                    let rate = 0.20 + 0.14 * h0;
                    let cyc = now * rate + h1;
                    let tau = cyc - cyc.floor();
                    let alpha = rise(tau, 0.0, 0.16) * (1.0 - rise(tau, 0.44, 1.0)) * (0.22 + 0.14 * h2) * dist_fade;
                    if alpha <= 0.004 {
                        continue;
                    }
                    let side = ((((k as f64) + 0.5) / (mist_n as f64)) * 2.0 - 1.0) * f.half * 0.70 + (h3 - 0.5) * 12.0;
                    let along = impact + (6.0 + 22.0 * h2) * tau;
                    let drift = (35.0 + 40.0 * h0) * tau;
                    let px = wx + f.dx * along - f.dy * side + wx_wind * drift;
                    let py = wy + f.dy * along + f.dx * side + wy_wind * drift;
                    let pz = f.to + 12.0 + (high * 0.75 * (0.65 + 0.35 * h0)) * eased(tau, 0.55);
                    let wide = (44.0 + 26.0 * h2) * (0.80 + 0.85 * tau) * hscale.min(1.4) * size_k;
                    let at = Vec3::new(((px - game.ox) * 0.01) as f32, (pz * 0.01) as f32, ((py - game.oy) * 0.01) as f32);
                    self.puffs.push(Puff::cloud(at, (wide * 0.01) as f32, Color::rgb(230, 240, 244), alpha as f32, (h3 * 997.0) as f32, (h1 * 6.3) as f32, ground));
                }

                // 2. Dense churning impact boil right along the splash line.
                for k in 0..splash_n {
                    let h0 = hash2(seed_base, k as i32, 411);
                    let h1 = hash2(seed_base, k as i32, 412);
                    let h2 = hash2(seed_base, k as i32, 413);
                    let rate = 0.55 + 0.38 * h0;
                    let cyc = now * rate + h1;
                    let tau = cyc - cyc.floor();
                    let alpha = rise(tau, 0.0, 0.12) * (1.0 - rise(tau, 0.40, 1.0)) * 0.65 * dist_fade;
                    if alpha <= 0.004 {
                        continue;
                    }
                    let side = ((((k as f64) + 0.5) / (splash_n as f64)) * 2.0 - 1.0) * f.half * 0.84 + (h2 - 0.5) * 12.0;
                    let along = impact + 7.0 * (h0 - 0.5) + 12.0 * tau;
                    let px = wx + f.dx * along - f.dy * side + wx_wind * 12.0 * tau;
                    let py = wy + f.dy * along + f.dx * side + wy_wind * 12.0 * tau;
                    let pz = f.to + 5.0 + 24.0 * tau;
                    let wide = (30.0 + 22.0 * h2) * (0.80 + 0.60 * tau) * size_k;
                    let at = Vec3::new(((px - game.ox) * 0.01) as f32, (pz * 0.01) as f32, ((py - game.oy) * 0.01) as f32);
                    self.puffs.push(Puff::cloud(at, (wide * 0.01) as f32, Color::rgb(242, 248, 250), alpha as f32, (h0 * 997.0) as f32, (h2 * 6.3) as f32, ground));
                }

                // 3. Fine crest/lip breakaway spray wisps curling off the top brink.
                for k in 0..lip_n {
                    let h0 = hash2(seed_base, k as i32, 511);
                    let h1 = hash2(seed_base, k as i32, 512);
                    let h2 = hash2(seed_base, k as i32, 513);
                    let rate = 0.62 + 0.36 * h0;
                    let cyc = now * rate + h1;
                    let tau = cyc - cyc.floor();
                    let alpha = rise(tau, 0.0, 0.14) * (1.0 - rise(tau, 0.42, 1.0)) * 0.30 * dist_fade;
                    if alpha <= 0.004 {
                        continue;
                    }
                    let side = ((((k as f64) + 0.5) / (lip_n as f64)) * 2.0 - 1.0) * f.half * 0.72 + (h2 - 0.5) * 10.0;
                    let along = 8.0 + 24.0 * tau;
                    let px = wx + f.dx * along - f.dy * side + wx_wind * 18.0 * tau;
                    let py = wy + f.dy * along + f.dx * side + wy_wind * 18.0 * tau;
                    let pz = f.from - 6.0 - 28.0 * tau * tau;
                    let wide = (16.0 + 14.0 * h2) * (0.75 + 0.90 * tau);
                    let at = Vec3::new(((px - game.ox) * 0.01) as f32, (pz * 0.01) as f32, ((py - game.oy) * 0.01) as f32);
                    self.puffs.push(Puff::cloud(at, (wide * 0.01) as f32, Color::rgb(240, 246, 248), alpha as f32, (h0 * 997.0) as f32, (h1 * 6.3) as f32, ground));
                }
            }
        }
    }

    // Tire snow rooster-tails, driven-car snow shedding flurries, sprint heel kick-ups, and blizzard ground-hugging spindrift.
    fn of_snow(&mut self, game: &Game, eye: (f64, f64), car_shedding: f32) {
        let skies = match &game.skies {
            Some(s) if s.cover > 0.15 => s,
            _ => return,
        };
        let cover = skies.cover as f32;
        let now = game.seconds;
        let wa = skies.wind.dir as f32;
        let wind_x = cos(wa) as f64;
        let wind_y = sin(wa) as f64;
        let wind_s = skies.wind.strength as f32;
        let snow_col = Color::rgb(236, 244, 252);

        // 1. Driven car rear-tire rooster-tails & roof snow shedding.
        if let Some(d) = game.cars.as_ref().and_then(|c| c.driven) {
            let s = &d.state;
            let speed_mps = (s.speed.abs() / 33.333) as f32;
            if speed_mps > 2.5 && !game.world.indoors(s.x, s.y, d.z + 15.0) {
                let a = s.angle as f32;
                let fx = cos(a) as f64;
                let fy = sin(a) as f64;
                let lx = -fy;
                let ly = fx;
                let dir_sign = if s.speed >= 0.0 { 1.0 } else { -1.0 };
                let intensity = ((speed_mps - 2.0) / 14.0).min(1.0) * cover * (0.75 + 0.55 * d.train.skid);
                let ground = (d.z * 0.01) as f32;
                for wheel in 0..2 {
                    let side = if wheel == 0 { 25.0 } else { -25.0 };
                    let wx = s.x - fx * 48.0 * dir_sign + lx * side;
                    let wy = s.y - fy * 48.0 * dir_sign + ly * side;
                    for k in 0..5usize {
                        let h0 = hash2(wheel as i32 + 11, k as i32, 701);
                        let h1 = hash2(wheel as i32 + 11, k as i32, 702);
                        let rate = 1.6 + 0.9 * h0;
                        let cyc = now * rate + h1;
                        let tau = cyc - cyc.floor();
                        let alpha = rise(tau, 0.0, 0.14) * (1.0 - rise(tau, 0.35, 1.0)) * 0.52 * intensity as f64;
                        if alpha <= 0.008 {
                            continue;
                        }
                        let back = (18.0 + (45.0 + 35.0 * speed_mps as f64) * tau) * dir_sign;
                        let spread = (h0 - 0.5) * (20.0 + 35.0 * tau);
                        let px = wx - fx * back + lx * spread + wind_x * 28.0 * tau;
                        let py = wy - fy * back + ly * spread + wind_y * 28.0 * tau;
                        let pz = d.z + 10.0 + (18.0 + 32.0 * h1) * tau;
                        let wide = (18.0 + 26.0 * tau) * (0.7 + 0.5 * intensity as f64);
                        let at = Vec3::new(((px - game.ox) * 0.01) as f32, (pz * 0.01) as f32, ((py - game.oy) * 0.01) as f32);
                        self.puffs.push(Puff::cloud(at, (wide * 0.01) as f32, snow_col, alpha as f32, (h0 * 997.0) as f32, (h1 * 6.3) as f32, ground));
                    }
                }
                if car_shedding > 0.05 {
                    let shed_a = (car_shedding * 0.55).min(0.45) as f64;
                    for k in 0..4usize {
                        let h0 = hash2(k as i32, 3, 733);
                        let h1 = hash2(k as i32, 3, 734);
                        let cyc = now * (2.2 + 0.8 * h0) + h1;
                        let tau = cyc - cyc.floor();
                        let alpha = rise(tau, 0.0, 0.15) * (1.0 - rise(tau, 0.35, 1.0)) * shed_a;
                        if alpha <= 0.008 {
                            continue;
                        }
                        let px = s.x + fx * (35.0 - 110.0 * tau) + lx * (h0 - 0.5) * 46.0 + wind_x * 25.0 * tau;
                        let py = s.y + fy * (35.0 - 110.0 * tau) + ly * (h0 - 0.5) * 46.0 + wind_y * 25.0 * tau;
                        let pz = d.z + 44.0 + 18.0 * h1 - 12.0 * tau;
                        let wide = 22.0 + 22.0 * tau;
                        let at = Vec3::new(((px - game.ox) * 0.01) as f32, (pz * 0.01) as f32, ((py - game.oy) * 0.01) as f32);
                        self.puffs.push(Puff::cloud(at, (wide * 0.01) as f32, snow_col, alpha as f32, (h0 * 997.0) as f32, (h1 * 6.3) as f32, ground));
                    }
                }
            }
        } else if game.ch.speed > 90.0 && cover > 0.35 {
            // 2. Footstep snow kick-up while running/sprinting through deeper snow.
            let ch = &game.ch;
            if !game.world.indoors(ch.x, ch.y, ch.z + 10.0) {
                let ground = (ch.z * 0.01) as f32;
                let a = ch.yaw;
                let fx = cos(a) as f64;
                let fy = sin(a) as f64;
                for k in 0..3usize {
                    let h0 = hash2(k as i32, 7, 751);
                    let h1 = hash2(k as i32, 7, 752);
                    let cyc = now * (2.6 + 0.7 * h0) + h1;
                    let tau = cyc - cyc.floor();
                    let alpha = rise(tau, 0.0, 0.12) * (1.0 - rise(tau, 0.35, 1.0)) * 0.30 * cover as f64;
                    if alpha <= 0.008 {
                        continue;
                    }
                    let px = ch.x - fx * (10.0 + 28.0 * tau) + (h0 - 0.5) * 18.0;
                    let py = ch.y - fy * (10.0 + 28.0 * tau) + (h1 - 0.5) * 18.0;
                    let pz = ch.z + 6.0 + 18.0 * tau;
                    let wide = 10.0 + 14.0 * tau;
                    let at = Vec3::new(((px - game.ox) * 0.01) as f32, (pz * 0.01) as f32, ((py - game.oy) * 0.01) as f32);
                    self.puffs.push(Puff::cloud(at, (wide * 0.01) as f32, snow_col, alpha as f32, (h0 * 997.0) as f32, (h1 * 6.3) as f32, ground));
                }
            }
        }

        // 3. Blizzard / windy-snow ground-hugging spindrift ribbons near the camera.
        if cover > 0.40 && wind_s > 0.55 {
            let drift_strength = ((wind_s - 0.50) / 0.50).min(1.0) * ((cover - 0.35) / 0.65).min(1.0);
            let count = (12.0 + 8.0 * drift_strength) as usize;
            let px_perp = -wind_y;
            let py_perp = wind_x;
            for k in 0..count {
                let h0 = hash2(k as i32, 19, 777);
                let h1 = hash2(k as i32, 19, 778);
                let h2 = hash2(k as i32, 19, 779);
                let speed = 190.0 + 170.0 * wind_s as f64;
                let span = 1800.0;
                let cyc = now * (speed / span) + h0;
                let tau = cyc - cyc.floor();
                let along = (tau - 0.5) * span;
                let side = (h1 - 0.5) * 1500.0;
                let px = eye.0 + wind_x * along + px_perp * side;
                let py = eye.1 + wind_y * along + py_perp * side;
                let gz = game.world.footing(px, py).max(game.world.surface(px, py));
                if game.world.indoors(px, py, gz + 12.0) {
                    continue;
                }
                let alpha = rise(tau, 0.0, 0.22) * (1.0 - rise(tau, 0.78, 1.0)) * (0.14 + 0.14 * h2) * drift_strength as f64;
                if alpha <= 0.008 {
                    continue;
                }
                let wide = 120.0 + 110.0 * h2;
                let at = Vec3::new(((px - game.ox) * 0.01) as f32, ((gz + 20.0 + 28.0 * h0) * 0.01) as f32, ((py - game.oy) * 0.01) as f32);
                self.puffs.push(Puff::cloud(at, (wide * 0.01) as f32, snow_col, alpha as f32, (h2 * 997.0) as f32, (h0 * 6.3) as f32, (gz * 0.01) as f32));
            }
        }
    }
}
