// opencheck - how open is the island: how much of it has trees, and where can an aeroplane be put down away from the airfields? Headless; it builds
// the game's own chunks (walker::dress: the shared world's settings) at places spread evenly over the land.
//   opencheck [KM [SEED]]     a place every KM kilometres (default 2.0) of the seed with that number (default 0)
// At each place a square of SIDE chunks is built and strips of LONG x WIDE are tried in it, in eight directions: a strip is good if nothing that
// stops an aeroplane stands in it or beside it (trees, rocks, houses, fences, poles), it is dry, nowhere steeper than GRADE along or across, and at
// one end at least nothing stands higher than CLIMB over the way in, for WAY.
// Exit status 1 if fewer places than LEAST have one, or the woods are gone (WOODED).

use worldgen::colour::Look;
use worldgen::hash::roll;
use worldgen::island::coast_dist;
use worldlib::chunk::{self, surf, Chunk, WATER_Y};
use worldlib::walker;
use worldlib::world::World;

const GU: f64 = 100.0 / 3.0; // game units a metre
const SIDE: i32 = 25; // chunks: 750 m
const LONG: f64 = 300.0 * GU;
const WIDE: f64 = 36.0 * GU; // the An-2 is 18 m wide
const GRADE: f64 = 0.07;
const CLIMB: f64 = 1.0 / 6.0;
const WAY: f64 = 100.0 * GU;
const LEAST: f64 = 0.15; // of the places; it was none at all without worldgen's clearings.rs
const WOODED: f64 = 0.12; // of the squares of 30 m, with 7 trees or more

struct Plot {
    x0: f64,
    y0: f64,
    chunks: Vec<Chunk>,
    stops: Vec<Vec<[f64; 4]>>, // of each chunk: x, y, reach, top
}

impl Plot {
    fn at(&self, x: f64, y: f64) -> Option<usize> {
        let i = ((x - self.x0) / 1000.0).floor() as i32;
        let j = ((y - self.y0) / 1000.0).floor() as i32;
        if i < 0 || j < 0 || i >= SIDE || j >= SIDE { None } else { Some((j * SIDE + i) as usize) }
    }
    // The ground's height; None: out of the plot, or wet.
    fn ground(&self, x: f64, y: f64) -> Option<f64> {
        let c = &self.chunks[self.at(x, y)?];
        let (lx, ly) = (x - (c.cx as f64) * 1000.0, y - (c.cy as f64) * 1000.0);
        let h = surf(&c.hn, lx, ly);
        let node = ((ly / 100.0) as usize).min(10) * 11 + ((lx / 100.0) as usize).min(10);
        if h < WATER_Y + 5.0 || c.wn[node] as f64 > h { None } else { Some(h) }
    }
    fn even(&self, mx: f64, my: f64, ux: f64, uy: f64) -> bool {
        let mut last = [None; 3];
        for s in 0..31 {
            let a = ((s as f64) / 30.0 - 0.5) * LONG;
            let mut row = [0.0; 3];
            for k in 0..3 {
                let v = ((k as f64) - 1.0) * WIDE * 0.5;
                row[k] = match self.ground(mx + ux * a - uy * v, my + uy * a + ux * v) {
                    Some(h) => h,
                    None => return false,
                };
                if let Some(l) = last[k] {
                    let l: f64 = l;
                    if (row[k] - l).abs() > GRADE * LONG / 30.0 {
                        return false;
                    }
                }
                last[k] = Some(row[k]);
            }
            if (row[0] - row[2]).abs() > GRADE * WIDE {
                return false;
            }
        }
        true
    }
    fn free(&self, mx: f64, my: f64, ux: f64, uy: f64) -> bool {
        let half = LONG * 0.5;
        let ends = [self.ground(mx - ux * half, my - uy * half).unwrap_or(0.0), self.ground(mx + ux * half, my + uy * half).unwrap_or(0.0)];
        let mut way = [true; 2];
        for list in self.stops.iter() {
            for o in list.iter() {
                let (dx, dy) = (o[0] - mx, o[1] - my);
                let along = dx * ux + dy * uy;
                if (dy * ux - dx * uy).abs() >= WIDE * 0.5 + o[2] {
                    continue;
                }
                let past = along.abs() - half - o[2];
                if past < 0.0 {
                    return false;
                }
                let e = (along > 0.0) as usize;
                if past < WAY && o[3] > ends[e] + past * CLIMB {
                    way[e] = false;
                }
            }
        }
        way[0] || way[1]
    }
    // (is there an even strip; the middle and the heading of one that is free too)
    fn strip(&self) -> (bool, Option<(i32, i32, i32)>) {
        let mut even = false;
        let mid = (SIDE as f64) * 500.0;
        for d in 0..8 {
            let a = (d as f64) * 0.39269908169872414;
            let (ux, uy) = (a.cos(), a.sin());
            for j in -3..4 {
                for i in -3..4 {
                    let (mx, my) = (self.x0 + mid + (i as f64) * 1100.0, self.y0 + mid + (j as f64) * 1100.0);
                    if self.even(mx, my, ux, uy) {
                        even = true;
                        if self.free(mx, my, ux, uy) {
                            return (true, Some((mx as i32, my as i32, (90 + (d as i32) * 45 / 2) % 360)));
                        }
                    }
                }
            }
        }
        (even, None)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let km: f64 = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(2.0);
    let which: usize = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(0);
    let mut world = World::new(worldlib::game::SEEDS[which % worldlib::game::SEEDS.len()]);
    walker::dress(&mut world);
    let seed = world.seed;
    let look = Look::new();
    let step = km * 1000.0 * GU;
    let n = ((seed.island as f64) / step).ceil() as i32;
    let (mut land, mut even, mut good, mut trees, mut chunks) = (0u32, 0u32, 0u32, 0u64, 0u64);
    let mut by = [0u64; 5]; // chunks by how many trees stand in them: 0, 1-2, 3-6, 7-12, more
    let mut spots: Vec<(i32, i32, i32)> = Vec::new();
    for j in -n..(n + 1) {
        for i in -n..(n + 1) {
            let x = ((i as f64) + 0.8 * (roll(i, j, 301) - 0.5)) * step;
            let y = ((j as f64) + 0.8 * (roll(i, j, 302) - 0.5)) * step;
            if coast_dist(&seed, x, y) < 6000.0 {
                continue;
            }
            land += 1;
            let cx0 = (x / 1000.0).floor() as i32 - SIDE / 2;
            let cy0 = (y / 1000.0).floor() as i32 - SIDE / 2;
            let mut p = Plot { x0: (cx0 as f64) * 1000.0, y0: (cy0 as f64) * 1000.0, chunks: Vec::new(), stops: Vec::new() };
            for cj in 0..SIDE {
                for ci in 0..SIDE {
                    let c = chunk::build(&seed, &mut world.cache, &look, &world.pal, cx0 + ci, cy0 + cj, true);
                    let t = c.grove.trees.len();
                    trees += t as u64;
                    chunks += 1;
                    by[if t == 0 { 0 } else if t < 3 { 1 } else if t < 7 { 2 } else if t < 13 { 3 } else { 4 }] += 1;
                    p.stops.push(c.obs.iter().map(|o| [o.x, o.y, if o.is_box() { o.reach() } else { o.hu }, o.top.max(o.crown_top)]).collect());
                    p.chunks.push(c);
                }
            }
            let s = p.strip();
            even += s.0 as u32;
            if let Some(found) = s.1 {
                good += 1;
                if spots.len() < 12 {
                    spots.push(found);
                }
            }
        }
    }
    let share = |a: f64, b: f64| (a / b * 1000.0).round() / 10.0;
    println!("{}: {} places, {} trees a hectare", worldlib::game::SEEDS[which % worldlib::game::SEEDS.len()], land, (trees as f64 / chunks as f64 / 0.09 * 10.0).round() / 10.0);
    println!("squares of 30 m with no tree {}%, 1-2 {}%, 3-6 {}%, 7-12 {}%, more {}%", share(by[0] as f64, chunks as f64), share(by[1] as f64, chunks as f64), share(by[2] as f64, chunks as f64), share(by[3] as f64, chunks as f64), share(by[4] as f64, chunks as f64));
    println!("places with an even strip of 300 m: {} ({}%); where nothing stands in it either: {} ({}%)", even, share(even as f64, land as f64), good, share(good as f64, land as f64));
    println!("some of them (x, y of the middle, heading): {:?}", spots);
    let wooded = (by[3] + by[4]) as f64 / chunks as f64;
    let ok = good as f64 >= LEAST * land as f64 && wooded >= WOODED;
    println!("{}", if ok { "PASS" } else { "FAIL" });
    if !ok {
        std::process::exit(1);
    }
}
