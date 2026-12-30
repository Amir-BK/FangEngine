// brush - the wild bushes, the saplings of the undergrowth (Grove::under) and the waist-high shrubs of a wood's edge (groundcover.rs), and what
// goes over them: a car, or a blast. They stop nobody and are on no list of what is solid, so they are looked for here, by their places, when
// something comes that flattens them. What is flat is out of the picture at once and stays so while the world does, whenever its chunk is made
// again; no edit is spent on it, for a drive through a wood takes hundreds. What flies of them is survive_debris.rs's.

use fang::math::{cos, sin};

use crate::carbox::{hits_circle, CarState, HALF_LENGTH};
use crate::groundcover;
use crate::grove::GroveTree;
use crate::world::World;

pub const FROM: f64 = 45.0; // game units a second (5 km/h): slower than this a car parts them
const MOST: usize = 6000; // that are flat at once; the first of them stand again after that
const STEM: f64 = 0.13; // of its height: so far from its foot a car takes a bush along
const LOW: u8 = 20; // game units (0.6 m): ground cover lower than this is not a bush
const DENSE: f64 = 0.0004; // of its speed a car loses for each unit of a bush's height,
const SLOWEST: f64 = 0.92; // and what it keeps at least

// One that has just been flattened: its foot in the world, how high it was, and what it looked like (None: a low shrub).
#[derive(Clone, Copy)]
pub struct Brush {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub high: f64,
    pub grown: Option<GroveTree>,
}

impl Brush {
    // The share of its speed that a car keeps which goes through it.
    pub fn keeps(&self) -> f64 {
        (1.0 - DENSE * self.high).max(SLOWEST)
    }
}

impl World {
    // Flattens the bushes for which `hit` is true, of those with their feet in the rectangle (x0, y0, x1, y1). It is asked with a bush's foot and
    // how far from it the bush can be caught.
    pub fn flatten<F: Fn(f64, f64, f64) -> bool>(&mut self, within: [f64; 4], hit: F) -> Vec<Brush> {
        let mut out: Vec<Brush> = Vec::new();
        let chunk = |v: f64| (v / 1000.0).floor() as i32;
        let mut low: Vec<groundcover::Plant> = Vec::new();
        for cy in chunk(within[1])..(chunk(within[3]) + 1) {
            for cx in chunk(within[0])..(chunk(within[2]) + 1) {
                let i = match self.get(cx, cy) {
                    Some(i) => i,
                    None => continue,
                };
                let (ox, oy) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
                let inside = |x: f64, y: f64| x >= within[0] && x <= within[2] && y >= within[1] && y <= within[3];
                let first = out.len();
                for t in self.slots[i].grove.under.iter() {
                    let (x, y, high) = (ox + t.x as f64, oy + t.y as f64, t.height as f64);
                    if inside(x, y) && hit(x, y, high * STEM) {
                        out.push(Brush { x: x, y: y, z: t.h as f64, high: high, grown: Some(*t) });
                    }
                }
                if out.len() > first {
                    let gone = &out[first..];
                    self.slots[i].grove.under.retain(|t| !gone.iter().any(|b| b.x == ox + t.x as f64 && b.y == oy + t.y as f64));
                }
                let local = [within[0] - ox, within[1] - oy, within[2] - ox, within[3] - oy];
                groundcover::shrubs(&self.seed, &self.pal, &self.slots[i], self.organic, local, LOW, &mut low);
                for p in low.iter() {
                    let (x, y, high) = (ox + p.x, oy + p.y, p.size as f64);
                    if inside(x, y) && hit(x, y, high * 0.3) {
                        out.push(Brush { x: x, y: y, z: p.h, high: high, grown: None });
                        self.slots[i].trod.push((p.x, p.y));
                    }
                }
            }
        }
        for b in out.iter() {
            self.flat.push((b.x, b.y, b.grown.is_none()));
        }
        if self.flat.len() > MOST {
            let over = self.flat.len() - MOST;
            self.flat.drain(..over);
        }
        out
    }

    // The same for a car that stands, or is about to, as `next` says. Nothing for one that hardly moves.
    pub fn car_flattens(&mut self, next: &CarState) -> Vec<Brush> {
        if next.speed.abs() < FROM {
            return Vec::new();
        }
        let (c, s) = (cos(next.angle as f32) as f64, sin(next.angle as f32) as f64);
        let r = HALF_LENGTH + 40.0;
        let (rx, ry) = (r * c.abs() + r * 0.7 * s.abs(), r * s.abs() + r * 0.7 * c.abs());
        self.flatten([next.x - rx, next.y - ry, next.x + rx, next.y + ry], |x, y, reach| hits_circle(next, x, y, reach))
    }

    // The chunk in slot i has just been made: what is flat in it is not to stand there again.
    pub(crate) fn stay_flat(&mut self, i: usize) {
        if self.flat.is_empty() {
            return;
        }
        let c = &mut self.slots[i];
        let (ox, oy) = ((c.cx as f64) * 1000.0, (c.cy as f64) * 1000.0);
        let here: Vec<(f64, f64, bool)> = self.flat.iter().filter(|f| f.0 >= ox && f.0 < ox + 1000.0 && f.1 >= oy && f.1 < oy + 1000.0).copied().collect();
        if here.is_empty() {
            return;
        }
        c.grove.under.retain(|t| !here.iter().any(|f| !f.2 && f.0 == ox + t.x as f64 && f.1 == oy + t.y as f64));
        c.trod = here.iter().filter(|f| f.2).map(|f| (f.0 - ox, f.1 - oy)).collect();
    }
}
