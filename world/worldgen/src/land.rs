// worldgen::land - the front of this crate: an island from a name, asked in metres. What lies behind it (the other modules, in game units) is
// what FangEngine's own game is built on, and changes with it.
//
// x runs east and y south, (0, 0) is the middle of the island, heights are above the sea. A pure function of the name and the size: the same
// questions get the same answers in any order and on any machine.

use crate::airfield::{HALF_LEN, HALF_WID};
use crate::biome::{biome_at, SWAMP};
use crate::hash::Seed;
use crate::island::{coast_dist, radius_from_km};
use crate::isleroads::towns_of;
use crate::organic_streets::{COUNTRY, HIGHWAY, RURAL};
use crate::roads::{HAMLET, OMT_F, VILLAGE};
use crate::terrain::{chunk_of, clampi, Cache, Ctx, NODE};
use crate::townname::town_name;
use crate::weather::{Timeline, Weather, Wind, Winds};
use crate::zones::{forest_score, Lobes, FOREST_THRESHOLD};

pub const UNITS_PER_METRE: f64 = 100.0 / 3.0; // the game units of the other modules
const SEA: f64 = -1.5; // the sea's surface in them
const KEPT: usize = 256; // pieces of ground (30 m square) that are kept: a row of them across a picture

// What is at one point.
#[derive(Clone, Copy, PartialEq)]
pub struct Spot {
    pub height: f64,        // of the ground, or of the bed under water
    pub water: Option<f64>, // the height of the water's surface, where there is any over the ground
    pub road: f64,          // metres to the middle of the nearest road or street; 1000 when it is that far or farther
    pub forest: bool,
    pub swamp: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Size {
    Hamlet,
    Village,
    Town,
}

#[derive(Clone)]
pub struct Place {
    pub name: String,
    pub size: Size,
    pub x: f64,
    pub y: f64,
    pub radius: f64, // of the circle its streets keep to
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Highway,
    Country,
    Gravel,
    Track,
}

// A road between places, from one junction to the next.
#[derive(Clone)]
pub struct Road {
    pub kind: Kind,
    pub points: Vec<[f64; 2]>,
}

// A grass runway: the middle of its two ends.
#[derive(Clone, Copy)]
pub struct Runway {
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub width: f64,
    pub height: f64,
}

pub struct Land {
    seed: Seed,
    cache: Cache,
    lobes: Lobes,
    ground: Vec<Ctx>,
    next: usize, // which of them goes first
    last: usize, // the one asked for last
    spells: Timeline,
    winds: Winds,
}

impl Land {
    // The island of this name (the first 32 bytes count), `km` from its middle to about its shore: 1.5 to 24, and the game's own is 10. Its
    // rivers, towns and roads are laid here, which takes a second or a few.
    pub fn island(name: &str, km: f64) -> Land {
        let mut seed = Seed::new(name);
        seed.island = radius_from_km(km);
        seed.relief = true;
        seed.rivers = true;
        seed.flow = true;
        seed.sea = true;
        seed.civic = true;
        seed.roads = true;
        seed.grown = true;
        let mut cache = Cache::new();
        cache.air.on = true;
        cache.towns.organic = true;
        cache.ready_isle(&seed);
        Land { spells: Timeline::new(&seed), winds: Winds::new(&seed), seed: seed, cache: cache, lobes: Lobes::new(), ground: Vec::new(), next: 0, last: 0 }
    }

    // The seed as the other modules take it.
    pub fn seed(&self) -> &Seed {
        &self.seed
    }

    // Metres to the shore: above 0 on land, below 0 at sea. Quick, unlike `at`.
    pub fn shore(&self, x: f64, y: f64) -> f64 {
        coast_dist(&self.seed, x * UNITS_PER_METRE, y * UNITS_PER_METRE) / UNITS_PER_METRE
    }

    // The ground is worked out in squares of 30 m and the last 256 are kept, so ask for neighbours one after the other: a new square takes about 0.2 ms, a point in a kept one far less.
    pub fn at(&mut self, x: f64, y: f64) -> Spot {
        let (ux, uy) = (x * UNITS_PER_METRE, y * UNITS_PER_METRE);
        let (cx, cy) = (chunk_of(ux), chunk_of(uy));
        let mut k = self.last;
        if k >= self.ground.len() || self.ground[k].cx != cx || self.ground[k].cy != cy {
            k = 0;
            while k < self.ground.len() && (self.ground[k].cx != cx || self.ground[k].cy != cy) {
                k += 1;
            }
        }
        if k == self.ground.len() {
            let c = Ctx::new(&self.seed, &mut self.cache, cx, cy);
            if self.ground.len() < KEPT {
                self.ground.push(c);
            } else {
                k = self.next;
                self.next = (self.next + 1) % KEPT;
                self.ground[k] = c;
            }
        }
        self.last = k;
        let c = &self.ground[k];
        let h = c.ground(ux, uy) + c.bed(ux, uy);
        let level = surface(c, ux, uy);
        let wet = h < level;
        Spot {
            height: (h - SEA) / UNITS_PER_METRE,
            water: if wet { Some((level - SEA) / UNITS_PER_METRE) } else { None },
            road: (c.road_reach(ux, uy) / UNITS_PER_METRE).min(1000.0),
            forest: !wet && !c.in_organic(ux, uy) && coast_dist(&self.seed, ux, uy) > 0.0 && forest_score(&self.seed, &mut self.lobes, ux, uy) > FOREST_THRESHOLD,
            swamp: biome_at(&self.seed, ux, uy) == SWAMP,
        }
    }

    // The towns, villages and hamlets; the one in the middle comes first.
    pub fn places(&self) -> Vec<Place> {
        let mut out = Vec::new();
        for t in towns_of(&self.seed) {
            if !t.ok {
                continue;
            }
            out.push(Place {
                name: town_name(&self.seed, t.tx, t.ty).to_english(),
                size: if t.class == HAMLET { Size::Hamlet } else if t.class == VILLAGE { Size::Village } else { Size::Town },
                x: (t.cx as f64) * OMT_F / UNITS_PER_METRE,
                y: (t.cy as f64) * OMT_F / UNITS_PER_METRE,
                radius: t.r / UNITS_PER_METRE,
            });
        }
        out
    }

    // The roads between them, and to the airfields. (The streets inside a town are only in `Spot::road`.)
    pub fn roads(&self) -> Vec<Road> {
        let mut out = Vec::new();
        if let Some(r) = self.cache.laid(&self.seed) {
            for road in r.roads.iter() {
                let kind = if road.cls == HIGHWAY { Kind::Highway } else if road.cls == COUNTRY { Kind::Country } else if road.cls == RURAL { Kind::Gravel } else { Kind::Track };
                let mut points = Vec::new();
                for p in road.pts.iter() {
                    points.push([p[0] / UNITS_PER_METRE, p[1] / UNITS_PER_METRE]);
                }
                out.push(Road { kind: kind, points: points });
            }
        }
        out
    }

    pub fn runways(&self) -> Vec<Runway> {
        let mut out = Vec::new();
        if let Some(r) = self.cache.laid(&self.seed) {
            for f in r.fields.iter() {
                if !f.ok {
                    continue;
                }
                let (a, b) = (f.world(-HALF_LEN, 0.0), f.world(HALF_LEN, 0.0));
                out.push(Runway {
                    a: [a.0 / UNITS_PER_METRE, a.1 / UNITS_PER_METRE],
                    b: [b.0 / UNITS_PER_METRE, b.1 / UNITS_PER_METRE],
                    width: 2.0 * HALF_WID / UNITS_PER_METRE,
                    height: (f.alt - SEA) / UNITS_PER_METRE,
                });
            }
        }
        out
    }

    // The weather and the wind `seconds` after the world began (weather.rs says what the numbers are).
    pub fn weather(&mut self, seconds: f64) -> (Weather, Wind) {
        let w = self.spells.at(seconds);
        let wind = self.winds.at(seconds.max(0.0), &w);
        (w, wind)
    }
}

// The water's surface at a point of a square, as the game draws it: between the four nodes round it, and just under the ground at a node that is dry.
fn surface(c: &Ctx, x: f64, y: f64) -> f64 {
    if c.fresh.none {
        return SEA;
    }
    let (i, j) = ((x / NODE).floor(), (y / NODE).floor());
    let (u, v) = (x / NODE - i, y / NODE - j);
    let a = clampi((i as i32) - c.cx * 10, 0, 9);
    let b = clampi((j as i32) - c.cy * 10, 0, 9);
    let mut l = [0.0f64; 4];
    for q in 0..4 {
        let (d, e) = (q & 1, q >> 1);
        let (nx, ny) = ((i + d as f64) * NODE, (j + e as f64) * NODE);
        l[q as usize] = c.water_node(((b + e) * 11 + a + d) as usize, c.ground(nx, ny) + c.bed(nx, ny));
    }
    // two triangles, as the ground and the water are drawn
    if u + v <= 1.0 { l[0] + (l[1] - l[0]) * u + (l[2] - l[0]) * v } else { l[3] + (l[2] - l[3]) * (1.0 - u) + (l[1] - l[3]) * (1.0 - v) }
}
