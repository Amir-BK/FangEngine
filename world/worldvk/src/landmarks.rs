// worldvk::landmarks - what stands in the yards of the country's sites (worldlib's outposts.rs: the sword memorial, water towers, cooling
// towers, a compound's walls and watchtowers), seen from beyond the chunks. It is the chunks' own geometry, made by the same function, a
// piece for each chunk, and a piece is drawn exactly while its chunk is not: so nothing appears or changes on the way there. The buildings
// of a site are the distant houses' (worldlib's farhouses.rs), whose tiles (trees.rs, kind 1) also say which sites are near enough;
// an island with its own roads (worldgen's isleroads.rs) knows all of its sites from the start. A church's steeple is drawn the same way
// (church.rs): the houses' tiles say which are near enough. Out to FANG_VK_HOUSE_KM the church's real mesh is drawn (housemesh.rs), with its
// steeple, so there the landmark is left out as it is while the chunk is drawn.

use fang::math::Vec3;
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_batch, TreeInstance, Vertex};
use worldgen::civic::{CHURCH, LODGE};
use worldgen::outposts::Site;
use worldlib::church;
use worldlib::farhouses::Steeple;
use worldlib::farmap::Layer;
use worldlib::game::Game;
use worldlib::landmarks;
use worldlib::outposts;
use worldlib::skilift;
use worldlib::town::house_centre;

use crate::fail;
use crate::trees::{chunk_drawn, TreeField};

// A piece is drawn up to so many times its radius away: there it is some 6 pixels wide.
const FAR: f32 = 300.0;
// (a steeple is what one steers by, from 3 km: its radius counts for more)
const STEEPLE_SEEN: f32 = 1.5;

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

pub struct Landmarks {
    made: Vec<Landmark>,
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

impl Landmarks {
    pub fn new() -> Landmarks {
        Landmarks { made: Vec::new(), verts: Vec::new() }
    }

    fn make(&mut self, gpu: &mut Gpu, game: &Game, layer: &Layer, steeples: &Vec<Steeple>, s: Site) {
        let gap = rise(&s, layer).ceil().min(65535.0) as u16;
        let floor = s.z.max(0.0).min(65535.0) as u16;
        let at = [TreeInstance { pos: [gap, 0, floor, 0], tint: [0, 0, 0, 0] }];
        let record = match gpu.upload_trees(&at, Vec3::ZERO, 0.0) {
            Ok(m) => m,
            Err(e) => fail("cannot upload a landmark", e),
        };
        let mut l = Landmark { site: s, record: record, pieces: Vec::new() };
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
        for p in made.iter() {
            self.verts.clear();
            push_batch(&p.batch, &mut self.verts);
            match gpu.upload_mesh(&self.verts) {
                Ok(m) => {
                    let (mid, radius) = gpu.mesh_sphere(m);
                    let radius = if s.kind == CHURCH { radius * STEEPLE_SEEN } else { radius };
                    l.pieces.push(Piece { cx: p.cx, cy: p.cy, mesh: m, mid: mid, radius: radius });
                }
                Err(e) => fail("cannot upload a landmark", e),
            }
        }
        self.made.push(l);
    }

    // Between frames, after the houses' tiles: lets go of the sites that are out of range and makes the missing ones, one a frame (all of
    // them while the host fills the view).
    pub fn update(&mut self, gpu: &mut Gpu, game: &Game, houses: &TreeField, layer: &Layer, fill: bool) {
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
            gpu.release_mesh(l.record);
            for p in l.pieces.iter() {
                gpu.release_mesh(p.mesh);
            }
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
                if chunk_drawn(game, p.cx, p.cy) || l.site.kind == CHURCH && houses.meshed.has(p.cx, p.cy) {
                    continue;
                }
                let off = Vec3::new((((p.cx as f64) * 1000.0 - game.ox) * 0.01) as f32, 0.0, (((p.cy as f64) * 1000.0 - game.oy) * 0.01) as f32);
                let to = off + p.mid - game.cam_pos;
                if to.x * to.x + to.z * to.z > FAR * FAR * p.radius * p.radius {
                    continue;
                }
                gpu.draw_landmark(p.mesh, l.record, off, ring);
            }
        }
    }
}
