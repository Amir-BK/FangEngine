// roofcut - Squad (worldlib's squad.rs) looks down into the houses that somebody is in: whatever stands higher than a man's chest over their floor is cut off. The chunks round the
// base keep their triangles here, and a chunk goes to the card again when what is cut in it changes.

use fangvk::mesh::Vertex;
use worldgen::outposts::BASE;
use worldlib::game::Game;
use worldlib::mats::MAT_INDOOR;
use worldlib::housewalk::{to_local, HouseWalk};
use worldlib::world::World;

const INDOOR: i8 = MAT_INDOOR as i8;
const SURFACES: i8 = 28; // beyond them are the rain's and the snow's, which have numbers of their own there
const OVER: f64 = 50.0; // over the floor: there it is cut
const EAVES: f64 = 45.0; // so far beyond the walls
const TENTS: [f64; 3] = [-840.0, -545.0, -250.0]; // outposts.rs: the middles of the tents, south of the base's
const TENT_Y: f64 = 716.0;
const TENT: (f64, f64) = (146.0, 214.0); // with its ropes

pub struct Kept {
    pub slot: usize,
    pub cx: i32,
    pub cy: i32,
    pub made: (u32, u32, u32), // Chunk::made, ajar, World::epoch
    pub verts: Vec<Vertex>,
    cut: Vec<usize>, // which of `places` were cut when it went to the card
}

struct Place {
    house: Option<(usize, usize)>, // slot, number; None: a tent
    mid: (f64, f64),
    reach: f64,
    over: f64, // the height above which nothing stays
}

pub struct RoofCut {
    pub kept: Vec<Kept>,
}

fn inside(h: &HouseWalk, x: f64, y: f64, more: f64) -> bool {
    let (a, f) = to_local(&h.spec, x, y);
    a > h.a0.min(h.a1) - more && a < h.a0.max(h.a1) + more && f > h.f0.min(h.f1) - more && f < h.f0.max(h.f1) + more
}

impl Place {
    fn holds(&self, world: &World, x: f64, y: f64, more: f64) -> bool {
        match self.house {
            Some((s, n)) => n < world.slots[s].open.len() && inside(&world.slots[s].open[n], x, y, more),
            None => (x - self.mid.0).abs() < TENT.0 + more && (y - self.mid.1).abs() < TENT.1 + more,
        }
    }
}

// The houses and tents that are to be open now.
fn places(game: &Game) -> Vec<Place> {
    let mut out: Vec<Place> = Vec::new();
    let q = match &game.squad {
        Some(q) => q,
        None => return out,
    };
    let shown = |x: f64, y: f64, p: &Place| p.holds(&game.world, x, y, 6.0);
    let mut all: Vec<Place> = Vec::new();
    for (i, s) in game.world.slots.iter().enumerate() {
        if !s.live {
            continue;
        }
        for (n, h) in s.open.iter().enumerate() {
            if (h.cx - q.site[0]).abs() < 1300.0 && (h.cy - q.site[1]).abs() < 1300.0 && (h.spec.civic == BASE || h.storeys <= 1) {
                let floor = q.grid.nearest(h.cx, h.cy, 8, &[]).map_or(q.site[2], |c| q.grid.z[c] as f64);
                all.push(Place { house: Some((i, n)), mid: (h.cx, h.cy), reach: h.reach + EAVES, over: floor + OVER });
            }
        }
    }
    for x in TENTS {
        all.push(Place { house: None, mid: (q.site[0] + x, q.site[1] + TENT_Y), reach: 240.0, over: q.site[2] + OVER });
    }
    for p in all {
        // (a house is there twice where two chunks draw it)
        if q.roofs || q.units.iter().any(|u| (u.ours && !u.bound || u.seen || !u.alive && u.last.is_some()) && shown(u.at[0], u.at[1], &p)) {
            out.push(p);
        }
    }
    out
}

fn mixed(a: &Vertex, b: &Vertex, t: f32) -> Vertex {
    let mut v = *a;
    for k in 0..3 {
        v.pos[k] = a.pos[k] + (b.pos[k] - a.pos[k]) * t;
        v.color[k] = (a.color[k] as f32 + (b.color[k] as f32 - a.color[k] as f32) * t) as u8;
    }
    v
}

impl RoofCut {
    pub fn new() -> RoofCut {
        RoofCut { kept: Vec::new() }
    }

    // A chunk goes to the card: its triangles are kept, if it is one of the base's, and what is to go of them goes. (`verts`: its own.)
    pub fn takes(&mut self, game: &Game, slot: usize, verts: &mut Vec<Vertex>) {
        let q = match &game.squad {
            Some(q) => q,
            None => {
                self.kept.clear();
                return;
            }
        };
        let s = &game.world.slots[slot];
        self.kept.retain(|k| k.slot != slot);
        let near = |c: i32, at: f64| (c as f64 * 1000.0 + 500.0 - at).abs() < 1900.0;
        if !near(s.cx, q.site[0]) || !near(s.cy, q.site[1]) {
            return;
        }
        let mut k = Kept { slot: slot, cx: s.cx, cy: s.cy, made: (s.made, s.ajar, game.world.epoch), verts: verts.clone(), cut: Vec::new() };
        cut(&mut k, &game.world, &places(game), verts);
        self.kept.push(k);
    }

    // The chunks in which something else is to be cut than is: which slot, and its triangles now.
    pub fn changed(&mut self, game: &Game) -> Vec<(usize, Vec<Vertex>)> {
        let mut out = Vec::new();
        if self.kept.is_empty() {
            return out;
        }
        let list = places(game);
        for k in self.kept.iter_mut() {
            let s = &game.world.slots[k.slot];
            if !s.live || s.cx != k.cx || s.cy != k.cy || (s.made, s.ajar, game.world.epoch) != k.made {
                continue; // (it is built again, and comes here by itself)
            }
            if keys(k, &list) != k.cut {
                let mut verts = k.verts.clone();
                cut(k, &game.world, &list, &mut verts);
                out.push((k.slot, verts));
            }
        }
        out
    }
}

fn touches(k: &Kept, p: &Place) -> bool {
    (k.cx as f64 * 1000.0 + 500.0 - p.mid.0).abs() < 520.0 + p.reach && (k.cy as f64 * 1000.0 + 500.0 - p.mid.1).abs() < 520.0 + p.reach
}

fn key(p: &Place) -> usize {
    match p.house {
        Some((s, n)) => s * 1000 + n,
        None => 100_000_000 + (p.mid.0.rem_euclid(1.0e6)) as usize,
    }
}

fn keys(k: &Kept, list: &[Place]) -> Vec<usize> {
    list.iter().filter(|p| touches(k, p)).map(key).collect()
}

fn cut(k: &mut Kept, world: &World, list: &[Place], verts: &mut Vec<Vertex>) {
    k.cut = keys(k, list);
    let mine: Vec<&Place> = list.iter().filter(|p| touches(k, p)).collect();
    if mine.is_empty() {
        return;
    }
    let (ox, oy) = (k.cx as f64 * 1000.0, k.cy as f64 * 1000.0);
    let all = std::mem::replace(verts, Vec::new());
    verts.reserve(all.len());
    for t in all.chunks_exact(3) {
        let top = t[0].pos[1].max(t[1].pos[1]).max(t[2].pos[1]) as f64 * 100.0;
        let x = ox + (t[0].pos[0] + t[1].pos[0] + t[2].pos[0]) as f64 * 33.3333;
        let y = oy + (t[0].pos[2] + t[1].pos[2] + t[2].pos[2]) as f64 * 33.3333;
        let place = mine.iter().find(|p| (x - p.mid.0).abs() < p.reach && (y - p.mid.1).abs() < p.reach && p.holds(world, x, y, EAVES));
        let mut t = [t[0], t[1], t[2]];
        // (it stands in the open now: the sky lights it, and not what came in at the windows)
        if place.is_some() && t[0].normal[3] >= INDOOR && t[0].normal[3] < INDOOR + SURFACES {
            for v in t.iter_mut() {
                v.normal[3] -= INDOOR;
            }
        }
        let level = match place {
            Some(p) if top > p.over => (p.over * 0.01) as f32,
            _ => {
                verts.extend_from_slice(&t);
                continue;
            }
        };
        // what is left of it under the cut: a corner, or two
        let mut ring: Vec<Vertex> = Vec::with_capacity(4);
        for i in 0..3 {
            let (a, b) = (&t[i], &t[(i + 1) % 3]);
            if a.pos[1] <= level {
                ring.push(*a);
            }
            if (a.pos[1] <= level) != (b.pos[1] <= level) {
                ring.push(mixed(a, b, (level - a.pos[1]) / (b.pos[1] - a.pos[1])));
            }
        }
        for i in 2..ring.len() {
            verts.push(ring[0]);
            verts.push(ring[i - 1]);
            verts.push(ring[i]);
        }
    }
}
