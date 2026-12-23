// The comparison the self-check rests on: everything a chunk shows and everything that stops or parks in it, as sorted lists of
// fingerprints, so that "exactly this is missing" and "nothing else changed" can be counted.

use worldgen::colour::Look;
use worldlib::chunk::Chunk;
use worldlib::editfile;
use worldlib::world::World;

use crate::things;

pub struct Print {
    pub tris: Vec<u64>,  // the mesh's triangles, by corners, colour and material: trees, rocks, bushes and dressing included
    pub obs: Vec<u64>,
    pub keep: Vec<u64>,
    pub lamps: Vec<u64>,
    pub props: Vec<u64>,
    pub cars: Vec<u64>,
}

pub fn mix(h: u64, v: u64) -> u64 {
    (h ^ v).wrapping_mul(0x100000001b3)
}

fn of(values: &[f64]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for i in 0..values.len() {
        h = mix(h, values[i].to_bits());
    }
    h
}

// The fingerprint of one triangle of a chunk's mesh.
pub fn tri_print(c: &Chunk, t: usize) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for k in 0..3 {
        let p = c.land.positions[c.land.indices[t * 3 + k] as usize];
        h = mix(mix(mix(h, p.x.to_bits() as u64), p.y.to_bits() as u64), p.z.to_bits() as u64);
    }
    let col = c.land.colors[t];
    h = mix(h, ((col.r as u64) << 16) | ((col.g as u64) << 8) | (col.b as u64));
    mix(h, c.land.mats[t] as u64)
}

pub fn chunk_print(c: &Chunk) -> (Vec<u64>, Vec<u64>, Vec<u64>, Vec<u64>) {
    let mut tris = Vec::new();
    for t in 0..c.land.colors.len() {
        tris.push(tri_print(c, t));
    }
    let mut obs = Vec::new();
    for o in c.obs.iter() {
        obs.push(of(&[o.kind as f64, o.x, o.y, o.hu, o.hv, o.z0, o.top, o.crown_r, o.crown_z0, o.crown_top, o.grown as f64, o.size]));
    }
    let mut keep = Vec::new();
    for k in c.keep.iter() {
        keep.push(of(&k[..]));
    }
    let mut lamps = Vec::new();
    for l in c.lamps.iter() {
        lamps.push(of(&[l[0], l[1], l[2], l[3] as f64]));
    }
    tris.sort();
    obs.sort();
    keep.sort();
    lamps.sort();
    (tris, obs, keep, lamps)
}

pub fn print(w: &mut World, look: &Look, cx: i32, cy: i32, detail: bool) -> Print {
    let c = things::build(w, look, cx, cy, detail);
    let (tris, obs, keep, lamps) = chunk_print(&c);
    let mut props = Vec::new();
    for p in things::props_of(w, cx, cy).iter() {
        props.push(of(&[p.kind as f64, p.x, p.y, p.ux, p.uy, p.len, p.wid, p.tint as f64, p.seed as f64]));
    }
    let mut cars = Vec::new();
    for c in things::cars_of(w, cx, cy).iter() {
        cars.push(of(&[c.x, c.y, c.angle, c.style as f64, c.paint as f64, c.look as f64, c.n as f64]));
    }
    props.sort();
    cars.sort();
    Print { tris: tris, obs: obs, keep: keep, lamps: lamps, props: props, cars: cars }
}

// How many of `a` are not in `b`, and of `b` not in `a` (both sorted, equal ones counted one for one).
pub fn differ(a: &[u64], b: &[u64]) -> (usize, usize) {
    let mut i = 0;
    let mut j = 0;
    let mut only_a = 0;
    let mut only_b = 0;
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            i += 1;
            j += 1;
        } else if a[i] < b[j] {
            only_a += 1;
            i += 1;
        } else {
            only_b += 1;
            j += 1;
        }
    }
    (only_a + a.len() - i, only_b + b.len() - j)
}

pub fn equal(a: &Print, b: &Print) -> bool {
    a.tris == b.tris && a.obs == b.obs && a.keep == b.keep && a.lamps == b.lamps && a.props == b.props && a.cars == b.cars
}

// Puts the edits of `lines` into a world of dead-signal, grid towns (the one the checks use).
pub fn edit(w: &mut World, lines: &str) {
    let text = format!("world dead-signal grid\n{}", lines);
    match editfile::parse(&text) {
        Ok(e) => w.set_edits(e),
        Err(errors) => {
            for m in errors.iter() {
                println!("FAIL the check's own edits: {}", m);
            }
            std::process::exit(1);
        }
    }
}
