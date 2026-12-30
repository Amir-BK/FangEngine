// worldvk::landmarks - what stands in the yards of the country's sites (worldlib's outposts.rs: the sword memorial, water towers, cooling
// towers, a compound's walls and watchtowers), seen from beyond the chunks. It is the chunks' own geometry, made by the same function, a
// piece for each chunk, and a piece is drawn exactly while its chunk is not: so nothing appears or changes on the way there. The buildings
// of a site are the distant houses' (worldlib's farhouses.rs), whose tiles (trees.rs, kind 1) also say which sites are near enough;
// an island with its own roads (worldgen's isleroads.rs) knows all of its sites from the start. A church's steeple is drawn the same way
// (church.rs): the houses' tiles say which are near enough. Out to FANG_VK_HOUSE_KM the church's real mesh is drawn (housemesh.rs), with its
// steeple, so there the landmark is left out as it is while the chunk is drawn.
//
// The power grid (worldlib's powerline.rs) is kept apart, for it is hundreds of pylons and more poles: a landmark for each pylon, for each yard
// and for the poles of each chunk, the list made once for a world and no stand's geometry made with another's.

use fang::math::Vec3;
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_batch, TreeInstance, Vertex};
use worldgen::civic::{CHURCH, LODGE};
use worldgen::outposts::Site;
use worldgen::power::{Power, ANGLE, GANTRY};
use worldlib::church;
use worldlib::farhouses::Steeple;
use worldlib::farmap::Layer;
use worldlib::game::Game;
use worldlib::landmarks;
use worldlib::outposts;
use worldlib::powerline;
use worldlib::skilift;
use worldlib::town::house_centre;

use crate::fail;
use crate::trees::{chunk_drawn, TreeField};

// A piece is drawn up to so many times its radius away: there it is some 6 pixels wide.
const FAR: f32 = 300.0;
// (a steeple is what one steers by, from 3 km: its radius counts for more)
const STEEPLE_SEEN: f32 = 1.5;

// The grid: how far off its poles and its pylons are drawn (game units: 1.5 and 3 km, beyond which what is left of them only shimmers),
// how much farther than that a made group of poles is kept, and how many landmarks of it are made in a frame.
const POLES_SEEN: f64 = 50000.0;
const PYLONS_SEEN: f64 = 100000.0;
const KEPT: f64 = 6000.0;
const MADE_A_FRAME: usize = 4;

struct Piece {
    cx: i32,
    cy: i32,
    mesh: MeshId,
    mid: Vec3, // its middle from its chunk's corner, renderer units
    radius: f32,
}

struct Landmark {
    site: Site,
    record: MeshId, // its floor and how far the far ground is above that (tree.vert's landmark mode)
    pieces: Vec<Piece>,
}

// A pylon, a yard or the poles of a chunk.
struct Part {
    at: Site, // its middle, and the floor its pieces stand on
    stands: Vec<u32>, // Power::stands (none for a yard)
    yard: Option<usize>,
    poles: bool,
    made: Option<Landmark>,
}

pub struct Landmarks {
    made: Vec<Landmark>,
    grid: Vec<Part>,
    grid_of: (u32, u32, usize, u64), // the world the list was made for
    verts: Vec<Vertex>,
}

fn same(a: &Site, b: &Site) -> bool {
    a.kind == b.kind && a.x == b.x && a.y == b.y && a.z == b.z
}

// How far the far map's ground rises above the site's floor, game units.
fn rise(s: &Site, layer: &Layer) -> f64 {
    let mut most = 0.0f64;
    for j in -2..3 {
        for i in -2..3 {
            let (x, y) = (s.x + (i as f64) * 0.5 * s.half, s.y + (j as f64) * 0.5 * s.half);
            if let Some(g) = layer.ground_at(x, y) {
                most = most.max(g.h - s.z);
            }
        }
    }
    most
}

// The dead cable car (worldlib's skilift.rs) goes up a mountain, so one floor would not do for it: each of its stations and towers is a
// landmark of its own, a "site" of the lodge's kind at its foot, and has the pieces of the chunks that are nearest to it.
fn stand_pieces(game: &Game, s: &Site) -> Vec<outposts::Piece> {
    let world = &game.world;
    let lift = match world.cache.laid(&world.seed) {
        Some(net) => match &net.lift {
            Some(l) => l,
            None => return Vec::new(),
        },
        None => return Vec::new(),
    };
    let mut all = skilift::pieces(&world.seed, lift, &world.pal);
    all.retain(|p| {
        let away = |x: f64, y: f64| {
            let (dx, dy) = (((p.cx as f64) + 0.5) * 1000.0 - x, ((p.cy as f64) + 0.5) * 1000.0 - y);
            dx * dx + dy * dy
        };
        let mine = away(s.x, s.y);
        lift.stands.iter().all(|t| (t.x == s.x && t.y == s.y) || away(t.x, t.y) > mine)
    });
    all
}

// A piece, unless its chunk is drawn or it is farther off than `far` (renderer units).
fn draw_piece(gpu: &mut Gpu, game: &Game, l: &Landmark, p: &Piece, far: f32, ring: f32) {
    if chunk_drawn(game, p.cx, p.cy) {
        return;
    }
    let off = Vec3::new((((p.cx as f64) * 1000.0 - game.ox) * 0.01) as f32, 0.0, (((p.cy as f64) * 1000.0 - game.oy) * 0.01) as f32);
    let to = off + p.mid - game.cam_pos;
    if to.x * to.x + to.z * to.z > far * far {
        return;
    }
    gpu.draw_landmark(p.mesh, l.record, off, ring);
}

impl Landmarks {
    pub fn new() -> Landmarks {
        Landmarks { made: Vec::new(), grid: Vec::new(), grid_of: (0, 0, 0, 0), verts: Vec::new() }
    }

    fn record(gpu: &mut Gpu, layer: &Layer, s: &Site) -> MeshId {
        let gap = rise(s, layer).ceil().min(65535.0) as u16;
        let floor = s.z.max(0.0).min(65535.0) as u16;
        let at = [TreeInstance { pos: [gap, 0, floor, 0], tint: [0, 0, 0, 0] }];
        match gpu.upload_trees(&at, Vec3::ZERO, 0.0) {
            Ok(m) => m,
            Err(e) => fail("cannot upload a landmark", e),
        }
    }

    fn upload(&mut self, gpu: &mut Gpu, made: &[outposts::Piece], l: &mut Landmark) {
        for p in made.iter() {
            self.verts.clear();
            push_batch(&p.batch, &mut self.verts);
            match gpu.upload_mesh(&self.verts) {
                Ok(m) => {
                    let (mid, radius) = gpu.mesh_sphere(m);
                    l.pieces.push(Piece { cx: p.cx, cy: p.cy, mesh: m, mid: mid, radius: radius });
                }
                Err(e) => fail("cannot upload a landmark", e),
            }
        }
    }

    fn release(gpu: &mut Gpu, l: &Landmark) {
        gpu.release_mesh(l.record);
        for p in l.pieces.iter() {
            gpu.release_mesh(p.mesh);
        }
    }

    // The grid's list for this world.
    fn list(power: &Power) -> Vec<Part> {
        let mut out: Vec<Part> = Vec::new();
        for (i, y) in power.yards.iter().enumerate() {
            out.push(Part { at: Site { kind: LODGE, x: y.x, y: y.y, z: y.low, half: 430.0 }, stands: Vec::new(), yard: Some(i), poles: false, made: None });
        }
        let chunk = |v: f64| (v / 1000.0).floor() as i32;
        let mut poles: Vec<(i32, i32, u32)> = Vec::new();
        for (i, s) in power.stands.iter().enumerate() {
            if s.kind <= ANGLE {
                out.push(Part { at: Site { kind: LODGE, x: s.x, y: s.y, z: s.z, half: 140.0 }, stands: vec![i as u32], yard: None, poles: false, made: None });
            } else if s.kind != GANTRY {
                poles.push((chunk(s.x), chunk(s.y), i as u32));
            }
        }
        poles.sort();
        let mut k = 0;
        while k < poles.len() {
            let (cx, cy) = (poles[k].0, poles[k].1);
            let mut part = Part { at: Site { kind: LODGE, x: 0.0, y: 0.0, z: f64::MAX, half: 300.0 }, stands: Vec::new(), yard: None, poles: true, made: None };
            while k < poles.len() && poles[k].0 == cx && poles[k].1 == cy {
                let s = &power.stands[poles[k].2 as usize];
                part.stands.push(poles[k].2);
                part.at.x = s.x;
                part.at.y = s.y;
                part.at.z = part.at.z.min(s.z);
                k += 1;
            }
            out.push(part);
        }
        out
    }

    // As `update`, for the grid: what has come into range is made a few a frame, what has left it is let go of.
    fn update_grid(&mut self, gpu: &mut Gpu, game: &Game, layer: &Layer, fill: bool) {
        let net = game.world.cache.laid(&game.world.seed);
        let power = net.as_ref().and_then(|n| n.power.as_ref());
        let of = match power {
            Some(p) => (game.world.seed.sh, game.world.seed.island, p.stands.len(), p.stands.first().map_or(0, |s| s.x.to_bits() ^ s.y.to_bits().rotate_left(32))),
            None => (0, 0, 0, 0),
        };
        if of != self.grid_of {
            for part in self.grid.iter() {
                if let Some(l) = &part.made {
                    Landmarks::release(gpu, l);
                }
            }
            self.grid = power.map_or_else(Vec::new, Landmarks::list);
            self.grid_of = of;
        }
        let power = match power {
            Some(p) => p,
            None => return,
        };
        let mut budget = if fill { usize::MAX } else { MADE_A_FRAME };
        for k in 0..self.grid.len() {
            let at = self.grid[k].at;
            let (dx, dy) = (at.x - game.cam.x, at.y - game.cam.y);
            let far = if self.grid[k].poles { POLES_SEEN } else { PYLONS_SEEN };
            let kept = far + KEPT;
            let d2 = dx * dx + dy * dy;
            if self.grid[k].made.is_some() {
                if d2 > kept * kept || layer.ground_at(at.x, at.y).is_none() {
                    if let Some(l) = self.grid[k].made.take() {
                        Landmarks::release(gpu, &l);
                    }
                }
                continue;
            }
            if budget == 0 || d2 > far * far || layer.ground_at(at.x, at.y).is_none() {
                continue;
            }
            budget -= 1;
            let pal = &game.world.pal;
            let seed = &game.world.seed;
            let pieces = match self.grid[k].yard {
                Some(y) => powerline::far_yard(seed, power, y, pal),
                None => {
                    let s = &power.stands[self.grid[k].stands[0] as usize];
                    let (cx, cy) = ((s.x / 1000.0).floor() as i32, (s.y / 1000.0).floor() as i32);
                    vec![outposts::Piece { cx: cx, cy: cy, batch: powerline::far_stands(seed, power, &self.grid[k].stands, pal, cx, cy) }]
                }
            };
            let mut l = Landmark { site: at, record: Landmarks::record(gpu, layer, &at), pieces: Vec::new() };
            self.upload(gpu, &pieces, &mut l);
            self.grid[k].made = Some(l);
        }
    }

    fn make(&mut self, gpu: &mut Gpu, game: &Game, layer: &Layer, steeples: &Vec<Steeple>, s: Site) {
        let mut l = Landmark { site: s, record: Landmarks::record(gpu, layer, &s), pieces: Vec::new() };
        let made = if s.kind == CHURCH {
            steeples.iter().filter(|c| house_centre(&c.spec) == (s.x, s.y)).map(|c| church::far_steeple(&c.spec, &game.world.pal, c.cx, c.cy)).collect()
        } else if s.kind == LODGE {
            stand_pieces(game, &s)
        } else if landmarks::is_stand(s.kind) {
            match game.world.cache.laid(&game.world.seed) {
                Some(net) => landmarks::pieces(&net.places, &s, &game.world.pal),
                None => Vec::new(),
            }
        } else {
            outposts::pieces_facing(s, &game.world.pal, outposts::facing(game.world.cache.laid(&game.world.seed).as_deref()))
        };
        self.upload(gpu, &made, &mut l);
        self.made.push(l);
    }

    // Between frames, after the houses' tiles: lets go of the sites that are out of range and makes the missing ones, one a frame (all of
    // them while the host fills the view).
    pub fn update(&mut self, gpu: &mut Gpu, game: &Game, houses: &TreeField, layer: &Layer, fill: bool) {
        self.update_grid(gpu, game, layer, fill);
        let mut sites: Vec<Site> = Vec::new();
        match game.world.cache.laid(&game.world.seed) {
            Some(net) => {
                for i in 0..net.sites.len() {
                    let s = net.sites[i].2;
                    if layer.ground_at(s.x, s.y).is_some() {
                        sites.push(s);
                    }
                }
                for s in landmarks::stands(&net.places) {
                    if net.civic && layer.ground_at(s.x, s.y).is_some() {
                        sites.push(s);
                    }
                }
                if let Some(lift) = &net.lift {
                    for s in lift.stands.iter() {
                        if layer.ground_at(s.x, s.y).is_some() {
                            sites.push(Site { kind: LODGE, x: s.x, y: s.y, z: s.z, half: 300.0 });
                        }
                    }
                }
            }
            None => sites.extend(houses.sites.iter()),
        }
        for c in houses.steeples.iter() {
            if game.world.ruins.list.iter().any(|r| r.spec.lcx == c.spec.lcx && r.spec.lcy == c.spec.lcy) {
                continue; // (a church that is coming down, or lies)
            }
            let (x, y) = house_centre(&c.spec);
            if layer.ground_at(x, y).is_some() {
                sites.push(Site { kind: CHURCH, x: x, y: y, z: c.spec.base, half: 250.0 });
            }
        }
        let mut k = 0;
        while k < self.made.len() {
            let s = self.made[k].site;
            if sites.iter().any(|t| same(t, &s)) {
                k += 1;
                continue;
            }
            let l = self.made.swap_remove(k);
            Landmarks::release(gpu, &l);
        }
        for s in sites.iter() {
            if self.made.iter().any(|l| same(&l.site, s)) {
                continue;
            }
            self.make(gpu, game, layer, &houses.steeples, *s);
            if !fill {
                break;
            }
        }
    }

    pub fn draw(&self, gpu: &mut Gpu, game: &Game, houses: &TreeField, ring: f32) {
        for l in self.made.iter() {
            for p in l.pieces.iter() {
                let steeple = l.site.kind == CHURCH;
                if steeple && houses.meshed.has(p.cx, p.cy) {
                    continue;
                }
                draw_piece(gpu, game, l, p, FAR * p.radius * if steeple { STEEPLE_SEEN } else { 1.0 }, ring);
            }
        }
        for part in self.grid.iter() {
            if let Some(l) = &part.made {
                // (a yard is as wide as a site's compound and is seen as far as the pylons)
                let far = if part.poles { POLES_SEEN } else { PYLONS_SEEN };
                for p in l.pieces.iter() {
                    draw_piece(gpu, game, l, p, (far * 0.01) as f32, ring);
                }
            }
        }
    }
}
