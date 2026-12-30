// landmarks - what stands on the places an island has one of (worldgen::places, docs/design/landmarks.md): the radio tower, the park before the
// memorial, the port, the fishermen's jetties and the ferry's landings. Their houses are lots like any other (wharf.rs); here is all the rest.
// Each place has a file of its own; this one hands a chunk to those that are near it, and makes the same geometry for the view from afar.

use fang::batch::Batch;
use fang::math::atan2;
use worldgen::civic::LODGE;
use worldgen::hash::Seed;
use worldgen::isleroads::IsleRoads;
use worldgen::outposts::Site;
use worldgen::roads::{town_at, OMT_F};
use worldgen::places::{Places, FERRY, FERRY_ISLE, FISHERS, PARK, PORT, TOWER, TOWER_FOOT, TOWER_YARD};

use crate::chunk::{surf, LIFT_N};
use crate::gfx::Pal;
use crate::obstacle::Obstacle;
use crate::outposts::Piece;

// Where the walls and piles of a far piece end: just under the still water. The far sea (far.frag) is drawn behind everything and has no bed, so
// what went deeper would show on top of the water, and on the beach.
pub const FAR_FOOT: f64 = -4.0;

// One of them, and the ski lodge (worldgen::skilift), as the map names it and the console's `tp` finds it.
pub struct Named {
    pub name: &'static str,
    pub word: &'static str, // tp's
    pub x: f64,
    pub y: f64,
    pub before: (f64, f64, f32), // where one arrives, and the way one looks: at it
}

// All that this island has.
pub fn named(net: &IsleRoads) -> Vec<Named> {
    let mut out: Vec<Named> = Vec::new();
    if !net.civic {
        return out; // nothing stands on them
    }
    let mut add = |name: &'static str, word: &'static str, x: f64, y: f64, at: (f64, f64), lx: f64, ly: f64| {
        out.push(Named { name: name, word: word, x: x, y: y, before: (at.0, at.1, atan2(-lx as f32, -ly as f32)) });
    };
    if let Some(t) = &net.places.tower {
        let s = &t.at;
        add("Radio tower", "tower", s.x, s.y, s.at(TOWER_YARD[1] + 150.0, 0.0), -s.ux, -s.uy);
    }
    if let Some(p) = &net.places.park {
        let s = &p.at;
        add("Memorial", "memorial", s.x, s.y, s.at(p.terraces[4].a1 + 100.0, 0.0), -s.ux, -s.uy);
    }
    for q in net.places.quays.iter() {
        let (name, word) = match q.kind {
            PORT => ("Port", "port"),
            FISHERS => ("Fishing village", "village"),
            _ => ("Ferry", "ferry"),
        };
        let s = &q.at;
        add(name, word, s.x, s.y, s.at(150.0 - q.back, 0.0), s.ux, s.uy);
    }
    if let Some(l) = net.lots.iter().find(|l| l.civic == LODGE) {
        add("Ski lodge", "lodge", l.px, l.py, (l.px + l.fx * 700.0, l.py + l.fy * 700.0), -l.fx, -l.fy);
    }
    out
}

// The middle of the large town (worldgen::roads::with_large) nearest to a point.
pub fn city_near(seed: &Seed, x: f64, y: f64) -> Option<(f64, f64)> {
    let far = |p: &(f64, f64)| (p.0 - x) * (p.0 - x) + (p.1 - y) * (p.1 - y);
    let mut best: Option<(f64, f64)> = None;
    for k in 0..(seed.larges as usize).min(seed.large.len()) {
        let t = town_at(seed, seed.large[k].0 as i32, seed.large[k].1 as i32);
        let p = ((t.cx as f64) * OMT_F, (t.cy as f64) * OMT_F);
        if best.map_or(true, |b| far(&p) < far(&b)) {
            best = Some(p);
        }
    }
    best
}

// One chunk's share of a place: where its geometry goes, and what stops and carries there. A maker adds only what belongs to this chunk: a thing to the
// chunk its middle is in (`holds`), a surface cut to the chunk (town::clip_chunk).
pub struct Patch<'a> {
    pub b: &'a mut Batch,
    pub obs: &'a mut Vec<Obstacle>,
    pub lifts: &'a mut Vec<u8>, // Chunk::lift
    pub hn: Option<&'a [f32; 121]>, // the ground's mesh; none from afar
    pub pal: &'a Pal,
    pub cx: i32,
    pub cy: i32,
    pub detail: bool, // a near chunk: with what is too small to be seen from a far one
    pub far: bool, // for the view from beyond the chunks: without thin things (rods under 30 cm shimmer there)
}

impl Patch<'_> {
    pub fn ox(&self) -> f64 {
        (self.cx as f64) * 1000.0
    }

    pub fn oy(&self) -> f64 {
        (self.cy as f64) * 1000.0
    }

    // Is a point of the world in this chunk?
    pub fn holds(&self, x: f64, y: f64) -> bool {
        (x / 1000.0).floor() as i32 == self.cx && (y / 1000.0).floor() as i32 == self.cy
    }

    // The ground (or the bed) at a point of the world in or beside the chunk.
    pub fn ground(&self, x: f64, y: f64) -> f64 {
        match self.hn {
            Some(h) => surf(h, x - self.ox(), y - self.oy()),
            None => FAR_FOOT,
        }
    }

    // Is the chunk's middle within `r` of a point, or could a thing that reaches so far from it be in the chunk?
    pub fn near(&self, x: f64, y: f64, r: f64) -> bool {
        (x - self.ox() - 500.0).abs().max((y - self.oy() - 500.0).abs()) < r + 500.0
    }
}

// The part of the places of this kind that is in the chunk (0: of all of them).
fn part(p: &mut Patch, places: &Places, kind: u8) {
    if let Some(t) = &places.tower {
        if kind == 0 || kind == TOWER {
            crate::tower::add(p, t);
        }
    }
    if let Some(t) = &places.park {
        if kind == 0 || kind == PARK {
            crate::statuepark::add(p, t);
        }
    }
    for q in places.quays.iter() {
        if kind != 0 && kind != q.kind {
            continue;
        }
        crate::deck::lay(p, q);
        if q.kind == PORT {
            crate::port::add(p, q);
        } else if q.kind == FISHERS {
            crate::fishers::add(p, q);
        } else {
            crate::landing::add(p, q);
        }
    }
}

pub fn add(b: &mut Batch, obs: &mut Vec<Obstacle>, lifts: &mut Vec<u8>, hn: &[f32; 121], places: &Places, pal: &Pal, cx: i32, cy: i32, detail: bool) {
    let mut p = Patch { b: b, obs: obs, lifts: lifts, hn: Some(hn), pal: pal, cx: cx, cy: cy, detail: detail, far: false };
    part(&mut p, places, 0);
}

// The places as landmarks of the far view (worldvk's landmarks.rs), each standing on one floor: the park is one for every terrace.
pub fn stands(places: &Places) -> Vec<Site> {
    let mut out = Vec::new();
    if let Some(t) = &places.tower {
        out.push(Site { kind: TOWER, x: t.at.x, y: t.at.y, z: t.at.z, half: TOWER_FOOT });
    }
    if let Some(p) = &places.park {
        for t in p.terraces.iter() {
            let (x, y) = p.at.at((t.a0 + t.a1) * 0.5, 0.0);
            out.push(Site { kind: PARK, x: x, y: y, z: t.z, half: (t.a1 - t.a0) * 0.5 });
        }
    }
    for q in places.quays.iter() {
        let (x, y) = q.at.at(q.out() * 0.4, 0.0);
        out.push(Site { kind: q.kind, x: x, y: y, z: 0.0, half: 600.0 });
    }
    out
}

pub fn is_stand(kind: u8) -> bool {
    kind == TOWER || kind == PARK || kind == PORT || kind == FISHERS || kind == FERRY || kind == FERRY_ISLE
}

// All of a stand as the chunks would draw it, chunk by chunk (outposts::pieces).
pub fn pieces(places: &Places, s: &Site, pal: &Pal) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut obs: Vec<Obstacle> = Vec::new();
    let mut lifts = vec![0u8; LIFT_N * LIFT_N];
    let all = stands(places);
    let at = |v: f64| (v / 1000.0).floor() as i32;
    let reach = if s.kind == TOWER { 1900.0 } else if s.kind == PARK { 3200.0 } else { 5200.0 };
    for cy in at(s.y - reach)..(at(s.y + reach) + 1) {
        for cx in at(s.x - reach)..(at(s.x + reach) + 1) {
            // a chunk is the nearest stand's of its kind
            let away = |t: &Site| {
                let (dx, dy) = (((cx as f64) + 0.5) * 1000.0 - t.x, ((cy as f64) + 0.5) * 1000.0 - t.y);
                dx * dx + dy * dy
            };
            if all.iter().any(|t| t.kind == s.kind && !(t.x == s.x && t.y == s.y) && away(t) <= away(s)) {
                continue;
            }
            let mut b = Batch::new();
            obs.clear();
            let mut p = Patch { b: &mut b, obs: &mut obs, lifts: &mut lifts, hn: None, pal: pal, cx: cx, cy: cy, detail: false, far: true };
            part(&mut p, places, s.kind);
            if b.positions.len() > 0 {
                out.push(Piece { cx: cx, cy: cy, batch: b });
            }
        }
    }
    out
}
