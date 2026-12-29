// eztree - trees with real branches and thousands of leaves, for the forests (docs/design/forest.md, whose contract this is). The
// branching follows EZ-Tree (github.com/dgreenheck/ez-tree at dcf309b, modified, MIT, Copyright (c) 2024 Daniel Greenheck; the notice is in
// THIRD-PARTY-NOTICES.md), written again for Fang: branches are grown section by section from a queue, each gnarled, twisted and pulled
// towards the sky, and its children are placed stratified along it. Added here: a branch stops at the outline its variant's crown is
// to have, so that no bare stick pokes out of the leaves. Pure: no clock, the same result on every run.

use crate::mats::{MAT_BARK, MAT_LEAF};
use fang::math::{atan2, cos, sin, Vec3, PI, TWO_PI};

// The trees of an East European forest in summer. Each has to be itself by its silhouette alone, from 50 m away.
pub const PINE: usize = 0; // Scots pine: a long bare trunk, a small open crown of needle clumps high up, dead stubs below it
pub const OAK: usize = 1; // pedunculate oak: a short trunk, heavy limbs, a broad lumpy dome
pub const SPRUCE: usize = 2; // Norway spruce: a narrow sharp cone to near the ground
pub const BIRCH: usize = 3; // silver birch: a slender white trunk nearly to the top, a light narrow crown of hanging twigs
pub const ALDER: usize = 4; // black alder: one straight trunk, a narrow dense dark crown of short level limbs
pub const ASPEN: usize = 5; // aspen: a tall clean pale trunk with a small rounded open crown high up
pub const TIMBER: usize = 6; // Norway spruce grown up among others: a tall bare trunk with dead branches, a thin crown on its upper half
pub const HAZEL: usize = 7; // a bush of many stems, of the undergrowth only: it has no stand-in (7 is the saguaro in a record, farforest.rs)
pub const SPECIES: usize = 8;
pub const VARIANTS: usize = 3; // of each species
pub const CROWN_R: [f64; SPECIES] = [0.19, 0.36, 0.18, 0.19, 0.18, 0.18, 0.115, 0.46]; // the crown's radius as a share of the height
pub const CROWN_BASE: [f64; SPECIES] = [0.55, 0.28, 0.08, 0.38, 0.25, 0.58, 0.50, 0.12]; // where the crown begins, likewise
pub const TRUNK_R: [f64; SPECIES] = [0.013, 0.022, 0.014, 0.011, 0.013, 0.012, 0.012, 0.014]; // the trunk's radius at breast height, likewise
pub const LEAF_REACH: f32 = 0.06; // the farthest a corner of a blade is from the blade's root
pub const BARKS: usize = 3; // levels of detail of the bark
pub const BARK_REACH: f32 = 0.05; // the largest radius a bark vertex can tell (color[3]), in tree heights
pub const RINGS: usize = 4; // of the body of revolution that stands in for a far tree
// For each species the rings from the crown's foot upwards, each a height and a radius in tree heights; above the last one the body closes
// at y = 1. It is the outline that holds 85% of the blades, on the average of the variants (world/eztreecheck measures it). fangvk/shaders/tree_forest.glsl has a copy.
pub const FAR: [[[f32; 2]; RINGS]; SPECIES] = [
    [[0.60, 0.106], [0.70, 0.112], [0.82, 0.169], [0.92, 0.122]],
    [[0.35, 0.291], [0.50, 0.330], [0.68, 0.308], [0.86, 0.238]],
    [[0.14, 0.162], [0.34, 0.153], [0.56, 0.119], [0.78, 0.078]],
    [[0.45, 0.157], [0.58, 0.181], [0.72, 0.170], [0.87, 0.127]],
    [[0.31, 0.160], [0.48, 0.167], [0.66, 0.125], [0.84, 0.082]],
    [[0.64, 0.127], [0.73, 0.145], [0.83, 0.157], [0.92, 0.126]],
    [[0.55, 0.091], [0.66, 0.096], [0.78, 0.082], [0.89, 0.057]],
    [[0.25, 0.231], [0.45, 0.321], [0.65, 0.424], [0.85, 0.320]],
];
// The mean shade of the blades round each of those rings (color[3] / 200), of the outer half of the crown.
pub const FAR_SHADE: [[f32; RINGS]; SPECIES] = [
    [0.79, 0.88, 0.92, 0.98],
    [0.79, 0.78, 0.80, 0.91],
    [0.71, 0.79, 0.84, 0.87],
    [0.79, 0.80, 0.85, 0.93],
    [0.77, 0.76, 0.79, 0.89],
    [0.80, 0.78, 0.84, 0.93],
    [0.68, 0.76, 0.84, 0.85],
    [0.63, 0.67, 0.89, 0.96],
];

const BREAST: f32 = 0.075; // breast height as a share of the height: 1.3 m of 17 m
const UNITS: f32 = 70.0; // EZ-Tree's units to the tree's height: its gnarliness and growth force depend on a branch's radius in them
const SPREAD: usize = 400; // so many blades at the front of the list are chosen farthest first

pub struct TreeMesh {
    pub bark: [Vec<Vert>; BARKS], // triangle lists
    pub leaves: Vec<Vert>,        // six vertices (two triangles) a blade
    pub trunk: [Trunk; BARKS],    // the trunk in each bark, for what is made of it when the tree is felled
}

// One cross section of a trunk: its middle, the way it goes there, a direction square to that, and the radius (tree heights).
#[derive(Clone, Copy)]
pub struct Ring {
    pub p: Vec3,
    pub d: Vec3,
    pub u: Vec3,
    pub r: f32,
}

// The trunk of one bark: its cross sections from the foot up, the faces round them, and where its vertices are in that bark.
pub struct Trunk {
    pub rings: Vec<Ring>,
    pub sides: usize,
    pub first: usize,
    pub count: usize,
}

#[derive(Clone, Copy)]
pub struct Vert {
    pub pos: Vec3,
    pub normal: Vec3,
    pub color: [u8; 4],
    pub mat: u8,
}

// ---------------------------------------------------------------- chance

// A counter run through an integer mixer: the state is one u32.
struct Rng {
    s: u32,
}

impl Rng {
    fn next(&mut self) -> u32 {
        self.s = self.s.wrapping_add(0x9e3779b9);
        let mut h = self.s;
        h = (h ^ (h >> 16)).wrapping_mul(0x85ebca6b);
        h = (h ^ (h >> 13)).wrapping_mul(0xc2b2ae35);
        h ^ (h >> 16)
    }
    // in [0, 1)
    fn unit(&mut self) -> f32 {
        ((self.next() >> 8) as f32) / 16777216.0
    }
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
    // in [-1, 1)
    fn sym(&mut self) -> f32 {
        2.0 * self.unit() - 1.0
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        (self.next() as usize) % n
    }
    fn vec(&mut self) -> Vec3 {
        let x = self.sym();
        let y = self.sym();
        let z = self.sym();
        Vec3::new(x, y, z)
    }
    // 0 .. n in random order
    fn slots(&mut self, n: usize) -> Vec<usize> {
        let mut out = Vec::new();
        for i in 0..n {
            out.push(i);
        }
        for i in 1..n {
            let j = self.below(i + 1);
            let t = out[i];
            out[i] = out[j];
            out[j] = t;
        }
        out
    }
}

// ---------------------------------------------------------------- the variants

// What tells the oaks apart.
struct Oak {
    lead: f32,     // the height the trunk reaches
    fork: f32,     // the height of the lowest limb
    limbs: usize,  // on the trunk, besides the one that carries it on
    low: f32,      // the lowest limb's angle from the trunk, in radians
    high: f32,     // and the highest one's
    wide: f32,     // where the crown is widest: 0 its foot, 1 the top
    boxy: f32,     // 0 an egg's outline, 1 a fuller one
    lumps: f32,    // how far the outline goes in and out
    skirt: f32,    // the outline's width at the crown's foot, at the least, as a share of the widest
    kids: usize,   // on a limb, besides the one that carries it on
    leaves: Foliage,
}

// What a broadleaf tree's blades are like.
#[derive(Clone, Copy)]
struct Foliage {
    blades: usize,
    size: f32,  // a blade's length
    ratio: f32, // its width as a share of its length
    clump: f32, // how far a blade's root strays from its place on the twig
    hang: f32,  // how much the blades point down
}

fn oak(variant: usize) -> Oak {
    match variant {
        // a wide one: a short trunk, limbs that go far out, a broad low dome
        0 => Oak { lead: 0.56, fork: 0.27, limbs: 11, low: 1.50, high: 0.70, wide: 0.34, boxy: 0.70, lumps: 0.20, skirt: 0.62, kids: 5,
            leaves: Foliage { blades: 7200, size: 0.033, ratio: 0.69, clump: 0.019, hang: 0.25 } },
        // a round, denser one
        1 => Oak { lead: 0.66, fork: 0.29, limbs: 12, low: 1.40, high: 0.55, wide: 0.46, boxy: 0.55, lumps: 0.14, skirt: 0.46, kids: 5,
            leaves: Foliage { blades: 7200, size: 0.033, ratio: 0.69, clump: 0.020, hang: 0.25 } },
        // several leafy masses with sky between them
        _ => Oak { lead: 0.66, fork: 0.30, limbs: 7, low: 1.35, high: 0.55, wide: 0.46, boxy: 0.60, lumps: 0.30, skirt: 0.50, kids: 6,
            leaves: Foliage { blades: 6800, size: 0.034, ratio: 0.69, clump: 0.018, hang: 0.25 } },
    }
}

// What tells the spruces apart.
struct Spruce {
    branches: usize,
    full: f32,   // how the branches shorten towards the top: 1 a straight cone, less a fuller one
    low: f32,    // the lowest branch's angle from the trunk, in radians (more than a quarter turn droops)
    high: f32,   // and the highest one's
    vary: f32,   // how unlike its neighbours a branch may be
    lift: f32,   // the growth force, which turns the ends up
    twigs: usize,
    blades: usize,
    size: f32,
    lowest: f32, // the height of the lowest branch
    snags: usize, // dead branches on the bare trunk
}

fn spruce(variant: usize) -> Spruce {
    match variant {
        // a dense one, its branches hanging
        0 => Spruce { branches: 108, full: 0.95, low: 1.98, high: 0.90, vary: 0.10, lift: 0.009, twigs: 3, blades: 9000,
            size: 0.036, lowest: 0.15, snags: 0 },
        // a slimmer one with more upturned ends
        1 => Spruce { branches: 104, full: 1.00, low: 1.85, high: 0.80, vary: 0.14, lift: 0.014, twigs: 3, blades: 8600,
            size: 0.036, lowest: 0.13, snags: 0 },
        // one whose branches hang steeply, a little more bare at the foot
        _ => Spruce { branches: 100, full: 0.85, low: 2.10, high: 1.00, vary: 0.18, lift: 0.012, twigs: 3, blades: 8600,
            size: 0.037, lowest: 0.19, snags: 0 },
    }
}

fn timber(variant: usize) -> Spruce {
    match variant {
        // one with an even crown
        0 => Spruce { branches: 52, full: 0.70, low: 2.00, high: 0.90, vary: 0.22, lift: 0.011, twigs: 3, blades: 4600,
            size: 0.028, lowest: 0.53, snags: 26 },
        // a ragged one with its crown higher up
        1 => Spruce { branches: 40, full: 0.60, low: 1.90, high: 0.85, vary: 0.34, lift: 0.014, twigs: 3, blades: 3900,
            size: 0.028, lowest: 0.61, snags: 34 },
        // one whose branches hang
        _ => Spruce { branches: 46, full: 0.65, low: 2.15, high: 1.00, vary: 0.28, lift: 0.010, twigs: 3, blades: 4300,
            size: 0.029, lowest: 0.55, snags: 20 },
    }
}

// What tells the Scots pines apart.
struct Scots {
    lead: f32,    // the height the trunk reaches
    fork: f32,    // the height of the lowest live limb
    limbs: usize,
    low: f32,     // the lowest limb's angle from the trunk, in radians
    high: f32,    // and the highest one's
    gnarl: f32,   // how bent the limbs are
    lift: f32,    // the growth force, which turns the ends up
    reach: f32,   // the longest limb
    puff: f32,    // the radius of a clump of needles
    flat: f32,    // a clump's height as a share of its radius
    stubs: usize, // dead stubs under the crown
    blades: usize,
    size: f32,
}

fn scots(variant: usize) -> Scots {
    match variant {
        // a grown one with a rounded crown
        0 => Scots { lead: 0.94, fork: 0.60, limbs: 13, low: 1.55, high: 0.75, gnarl: 0.12, lift: 0.012, reach: 0.16, puff: 0.058,
            flat: 0.72, stubs: 6,
            blades: 6200, size: 0.030 },
        // a narrower, more ragged one with its crown higher
        1 => Scots { lead: 0.93, fork: 0.63, limbs: 11, low: 1.75, high: 0.75, gnarl: 0.16, lift: 0.012, reach: 0.14, puff: 0.053,
            flat: 0.75, stubs: 8,
            blades: 5600, size: 0.030 },
        // an old one: a flat open top on bent limbs
        _ => Scots { lead: 0.92, fork: 0.74, limbs: 8, low: 1.50, high: 1.20, gnarl: 0.30, lift: 0.022, reach: 0.24, puff: 0.068,
            flat: 0.40, stubs: 6,
            blades: 6000, size: 0.031 },
    }
}

// Birch, alder and aspen: one trunk that leads to the top, limbs along it and twigs on those.
struct Leader {
    lead: f32,       // the height the trunk reaches
    taper: f32,      // of the trunk
    fork: f32,       // the height of the lowest limb
    limbs: usize,
    low: f32,        // the lowest limb's angle from the trunk, in radians
    high: f32,       // and the highest one's
    gnarl: f32,
    lift: f32,       // the growth force on the limbs
    wide: f32,       // the crown's outline, as an oak's
    boxy: f32,
    lumps: f32,
    skirt: f32,
    point: f32,
    foot: f32,       // how long the lowest limbs and their twigs are, as a share of what the outline gives: below 1 the crown is an egg
    kids: usize,     // twigs on a limb
    from: f32,       // the share of a limb's length where its first twig may be
    kid_len: f32,
    kid_angle: f32,  // a twig's angle from its limb
    kid_force: f32,  // the growth force on the twigs: below zero they hang
    places: usize,   // clusters of leaves along a twig
    leaves: Foliage,
}

fn leader(species: usize, variant: usize) -> Leader {
    // silver birch: steep thin limbs, long fine hanging twigs, a light narrow egg
    let birch = Leader { lead: 0.95, taper: 0.88, fork: 0.32, limbs: 16, low: 0.82, high: 0.46, gnarl: 0.07, lift: 0.006,
        wide: 0.34, boxy: 0.25,
        lumps: 0.14, skirt: 0.40, point: 0.60, foot: 0.56, kids: 6, from: 0.48, kid_len: 0.135, kid_angle: 1.10, kid_force: -0.034, places: 10,
        leaves: Foliage { blades: 5400, size: 0.0232, ratio: 0.62, clump: 0.0045, hang: 1.50 } };
    // black alder: many short level limbs, leaves close along them
    let alder = Leader { lead: 0.97, taper: 0.90, fork: 0.27, limbs: 36, low: 1.58, high: 1.08, gnarl: 0.05, lift: 0.006,
        wide: 0.22, boxy: 0.35,
        lumps: 0.09, skirt: 0.75, point: 0.65, foot: 1.0, kids: 4, from: 0.18, kid_len: 0.052, kid_angle: 1.00, kid_force: 0.006, places: 5,
        leaves: Foliage { blades: 8300, size: 0.028, ratio: 0.82, clump: 0.013, hang: 0.20 } };
    // aspen: a few rising limbs high on the trunk, round leaves in loose bunches towards their ends
    let aspen = Leader { lead: 0.92, taper: 0.72, fork: 0.58, limbs: 12, low: 1.02, high: 0.55, gnarl: 0.12, lift: 0.012,
        wide: 0.54, boxy: 0.45,
        lumps: 0.16, skirt: 0.28, point: 0.0, foot: 0.60, kids: 4, from: 0.36, kid_len: 0.060, kid_angle: 0.95, kid_force: 0.004, places: 4,
        leaves: Foliage { blades: 5400, size: 0.0255, ratio: 0.93, clump: 0.0125, hang: 0.45 } };
    let mut v = if species == BIRCH { birch } else if species == ALDER { alder } else { aspen };
    // the variants: the second one slimmer and looser, the third one fuller and lower
    if variant == 1 {
        v.fork += 0.03;
        v.limbs -= 2;
        v.wide += 0.07;
        v.lumps += 0.06;
        v.leaves.blades -= 300;
    } else if variant == 2 {
        v.fork -= 0.02;
        v.limbs += 2;
        v.wide -= 0.07;
        v.boxy += 0.10;
        v.leaves.blades += 300;
    }
    v
}

// ---------------------------------------------------------------- growth

// One cross section of a branch: its middle, the way the branch goes there, a direction square to it, and the radius.
#[derive(Clone, Copy)]
struct Sec {
    p: Vec3,
    d: Vec3,
    u: Vec3,
    r: f32,
}

struct Branch {
    level: usize, // 0 the trunk; on a Scots pine 3 is a dead stub
    secs: Vec<Sec>,
}

// How a branch of one level grows.
#[derive(Clone, Copy)]
struct Growth {
    sections: usize,
    taper: f32,
    gnarl: f32,
    twist: f32,
    force: f32,
}

// Some unit vector square to d.
fn square_to(d: Vec3) -> Vec3 {
    let a = if d.y.abs() < 0.9 { Vec3::new(0.0, 1.0, 0.0) } else { Vec3::new(1.0, 0.0, 0.0) };
    a.cross(d).normalized()
}

fn grow(rng: &mut Rng, origin: Vec3, dir: Vec3, len: f32, radius: f32, g: Growth) -> Vec<Sec> {
    let up = Vec3::new(0.0, 1.0, 0.0);
    let n = g.sections.max(1);
    let step = len / (n as f32);
    let mut p = origin;
    let mut d = dir.normalized();
    let mut u = square_to(d);
    let mut out = Vec::new();
    for i in 0..(n + 1) {
        let r = radius * (1.0 - g.taper * (i as f32) / (n as f32));
        out.push(Sec { p: p, d: d, u: u, r: r });
        if i == n {
            break;
        }
        p = p + d * step;
        // gnarliness, stronger on thin branches
        let thin = (1.0 / (r * UNITS).max(0.0001).sqrt()).max(1.0).min(4.0) * g.gnarl;
        let v = d.cross(u);
        let a = thin * rng.sym();
        let b = thin * rng.sym();
        d = (d + u * a + v * b).normalized();
        // the pull towards the sky: a turn of strength / radius, no farther than straight up
        let towards = up - d * d.dot(up);
        let off = towards.length();
        if off > 0.000001 {
            let full = atan2(off, d.dot(up));
            // (a force below zero pulls downwards, no farther than straight down)
            let turn = (g.force / (r * UNITS).max(0.01)).max(full - PI).min(full);
            let side = towards * (1.0 / off);
            d = (d * cos(turn) + side * sin(turn)).normalized();
        }
        u = (u - d * u.dot(d)).normalized();
        if u.length_sq() < 0.5 {
            u = square_to(d);
        }
        let v = d.cross(u);
        u = (u * cos(g.twist) + v * sin(g.twist)).normalized();
    }
    out
}

// The section a share t of the way along a branch.
fn along(secs: &Vec<Sec>, t: f32) -> Sec {
    let n = secs.len() - 1;
    let x = t.max(0.0).min(1.0) * (n as f32);
    let k = (x as usize).min(n - 1);
    let a = x - (k as f32);
    let p = secs[k];
    let q = secs[k + 1];
    let d = p.d.lerp(q.d, a).normalized();
    let u = (p.u - d * p.u.dot(d)).normalized();
    Sec { p: p.p.lerp(q.p, a), d: d, u: u, r: p.r + (q.r - p.r) * a }
}

// A child's direction: tilted by `angle` from the parent's, on the side that `turn` (radians) names.
fn child_dir(at: Sec, turn: f32, angle: f32) -> Vec3 {
    let v = at.d.cross(at.u);
    let side = at.u * cos(turn) + v * sin(turn);
    (at.d * cos(angle) + side * sin(angle)).normalized()
}

// A hazel: stems that part just above the ground and bow outwards, leaves on their upper halves.
fn hazel_skeleton(rng: &mut Rng, stems: usize) -> Skeleton {
    let up = Vec3::new(0.0, 1.0, 0.0);
    let mut sk = Skeleton { branches: Vec::new(), places: Vec::new(), masses: Vec::new() };
    let g = Growth { sections: 8, taper: 0.80, gnarl: 0.05, twist: 0.0, force: 0.010 };
    let trunk = grow(rng, Vec3::new(0.0, 0.02, 0.0), up, 0.88, TRUNK_R[HAZEL] as f32, g);
    let mut turn = rng.unit() * TWO_PI;
    for i in 0..(stems + 1) {
        let stem = if i == stems {
            let mut own = Vec::new();
            for k in 0..trunk.len() {
                own.push(trunk[k]);
            }
            own
        } else {
            let at = along(&trunk, rng.range(0.08, 0.20));
            turn += 2.39996 + 0.5 * rng.sym();
            let a = 0.30 + 0.62 * ((i as f32) + rng.unit()) / (stems as f32);
            let d = up * cos(a) + Vec3::new(cos(turn), 0.0, sin(turn)) * sin(a);
            let g = Growth { sections: 7, taper: 0.80, gnarl: 0.06, twist: 0.0, force: -0.003 };
            let len = rng.range(0.62, 0.92);
            grow(rng, at.p, d, len, 0.0105, g)
        };
        let mass = sk.masses.len();
        sk.masses.push(along(&stem, 0.65).p);
        let mut round = rng.unit() * TWO_PI;
        for j in 0..9 {
            let t = 0.24 + ((j as f32) + rng.unit()) * 0.74 / 9.0;
            let from = along(&stem, t);
            round += 2.39996 + 0.6 * rng.sym();
            let d = child_dir(from, round, 0.95 + 0.25 * rng.sym());
            let g = Growth { sections: 2, taper: 0.7, gnarl: 0.06, twist: 0.0, force: 0.002 };
            let l = rng.range(0.10, 0.20);
            let twig = grow(rng, from.p, d, l, 0.0032, g);
            for m in 0..5 {
                let at = along(&twig, 0.2 + 0.8 * ((m as f32) + rng.unit()) / 5.0);
                sk.places.push(Place { p: at.p, d: at.d, mass: mass });
            }
            sk.branches.push(Branch { level: 2, secs: twig });
        }
        if i < stems {
            sk.branches.push(Branch { level: 1, secs: stem });
        }
    }
    sk.branches.push(Branch { level: 0, secs: trunk });
    sk
}

// The outline of a broadleaf crown, in the finished tree's units.
struct Outline {
    base: f32,
    radius: f32,
    wide: f32,
    boxy: f32,
    lumps: f32,
    skirt: f32,
    point: f32, // how much the top is drawn towards a cone's: 0 an egg's, 1 straight sides
    turn: f32,
}

impl Outline {
    fn inside(&self, p: Vec3) -> bool {
        let h = (p.y - self.base) / (1.0 - self.base);
        if h > 0.97 {
            return false;
        }
        // below the crown's foot the outline is as at the foot (twigs that end down there are left out)
        let h = h.max(0.0);
        let span = if h < self.wide { self.wide } else { 1.0 - self.wide };
        let t = (h - self.wide) / span;
        let t2 = t * t;
        let mut f = (1.0 - t2 * (1.0 - self.boxy + self.boxy * t2)).max(0.0).sqrt();
        if h < self.wide {
            f = f.max(self.skirt);
        } else {
            f += (1.0 - t - f) * self.point;
        }
        let a = atan2(p.z, p.x);
        let lump = 0.5 * (sin(3.0 * a + self.turn + 7.0 * h) + sin(5.0 * a - 2.0 * self.turn - 11.0 * h));
        let r = self.radius * f * (1.0 + self.lumps * lump);
        p.x * p.x + p.z * p.z <= r * r
    }

    // How far it is from p along d to the outline.
    fn reach(&self, p: Vec3, d: Vec3) -> f32 {
        let step = 0.02;
        let mut far = 0.0;
        for i in 1..45 {
            let t = step * (i as f32);
            if !self.inside(p + d * t) {
                break;
            }
            far = t;
        }
        far
    }
}

// A place on a twig where a cluster of leaves sits; `mass` names the leafy mass it belongs to.
#[derive(Clone, Copy)]
struct Place {
    p: Vec3,
    d: Vec3,
    mass: usize,
}

struct Skeleton {
    branches: Vec<Branch>,
    places: Vec<Place>,
    masses: Vec<Vec3>, // the middle of each leafy mass
}

// A branch waiting to be grown.
#[derive(Clone, Copy)]
struct Task {
    p: Vec3,
    d: Vec3,
    len: f32,
    r: f32,
    level: usize,
    mass: usize,
    reach: f32, // the room its limb had
}

fn oak_skeleton(rng: &mut Rng, v: &Oak) -> Skeleton {
    let trunk_r = TRUNK_R[OAK] as f32;
    let outline = Outline {
        base: CROWN_BASE[OAK] as f32,
        radius: (CROWN_R[OAK] as f32) * 0.93,
        wide: v.wide,
        boxy: v.boxy,
        lumps: v.lumps,
        skirt: v.skirt,
        point: 0.0,
        turn: rng.unit() * TWO_PI,
    };
    let mut sk = Skeleton { branches: Vec::new(), places: Vec::new(), masses: Vec::new() };
    let taper = 0.66;
    let foot = 0.02;
    let base_r = trunk_r / (1.0 - taper * (BREAST - foot) / (v.lead - foot));
    let g = Growth { sections: 14, taper: taper, gnarl: 0.028, twist: -0.1, force: 0.02 };
    let trunk = grow(rng, Vec3::new(0.0, foot, 0.0), Vec3::new(0.0, 1.0, 0.0), v.lead - foot, base_r, g);

    let mut queue: Vec<Task> = Vec::new();
    // the limbs, stratified along the trunk and round it
    let start = (v.fork - foot) / (v.lead - foot);
    let slots = rng.slots(v.limbs);
    let phase = rng.unit();
    for i in 0..v.limbs {
        let t = start + ((i as f32) + rng.unit()) * (1.0 - start) / (v.limbs as f32);
        let at = along(&trunk, t);
        let turn = TWO_PI * (phase + ((slots[i] as f32) + 0.3 * rng.sym()) / (v.limbs as f32));
        let k = (i as f32) / ((v.limbs.max(2) - 1) as f32);
        let angle = v.low + (v.high - v.low) * k + 0.12 * rng.sym();
        let d = child_dir(at, turn, angle);
        let reach = outline.reach(at.p, d).max(0.10);
        queue.push(Task { p: at.p, d: d, len: reach * rng.range(0.58, 0.70), r: at.r * 0.76, level: 1, mass: sk.masses.len(), reach: reach });
        sk.masses.push(at.p + d * (reach * 0.68));
    }
    // and the one that carries the trunk on
    let tip = trunk[trunk.len() - 1];
    let reach = outline.reach(tip.p, tip.d).max(0.10);
    queue.push(Task { p: tip.p, d: tip.d, len: reach * 0.60, r: tip.r, level: 1, mass: sk.masses.len(), reach: reach });
    sk.masses.push(tip.p + tip.d * (reach * 0.6));
    sk.branches.push(Branch { level: 0, secs: trunk });

    let grows = [
        Growth { sections: 14, taper: 0.66, gnarl: 0.028, twist: -0.1, force: 0.02 },
        Growth { sections: 9, taper: 0.55, gnarl: 0.15, twist: 0.3, force: 0.022 },
        Growth { sections: 4, taper: 0.65, gnarl: 0.09, twist: 0.0, force: 0.012 },
        Growth { sections: 2, taper: 0.80, gnarl: 0.07, twist: 0.0, force: 0.008 },
    ];
    let mut next = 0;
    while next < queue.len() {
        let task = queue[next];
        next += 1;
        let level = task.level.min(3);
        let secs = grow(rng, task.p, task.d, task.len, task.r, grows[level]);
        // what hangs under the crown's foot would be a bare stick: it is left out, with all that would grow on it
        if level > 1 && secs[secs.len() - 1].p.y < outline.base {
            continue;
        }
        if level < 3 {
            let count = if level == 1 { v.kids } else { 3 };
            let start = if level == 1 { 0.22 } else { 0.12 };
            let angle = if level == 1 { 0.92 } else { 0.75 };
            let slots = rng.slots(count);
            let phase = rng.unit();
            for i in 0..count {
                let t = start + ((i as f32) + rng.unit()) * (1.0 - start) / (count as f32);
                let at = along(&secs, t);
                let turn = TWO_PI * (phase + ((slots[i] as f32) + 0.3 * rng.sym()) / (count as f32));
                let d = child_dir(at, turn, angle + 0.15 * rng.sym());
                let room = outline.reach(at.p, d);
                let want = if level == 1 { task.reach * rng.range(0.26, 0.42) } else { rng.range(0.055, 0.085) };
                let len = want.min(room * 0.85).max(0.02);
                queue.push(Task { p: at.p, d: d, len: len, r: at.r * 0.62, level: level + 1, mass: task.mass, reach: task.reach });
            }
            let end = secs[secs.len() - 1];
            let want = if level == 1 { task.reach * 0.28 } else { 0.065 };
            let len = want.min(outline.reach(end.p, end.d)).max(0.02);
            queue.push(Task { p: end.p, d: end.d, len: len, r: end.r, level: level + 1, mass: task.mass, reach: task.reach });
        } else {
            for i in 0..5 {
                let at = along(&secs, 0.12 + 0.88 * ((i as f32) + rng.unit()) / 5.0);
                sk.places.push(Place { p: at.p, d: at.d, mass: task.mass });
            }
            let end = secs[secs.len() - 1];
            sk.places.push(Place { p: end.p, d: end.d, mass: task.mass });
        }
        sk.branches.push(Branch { level: level, secs: secs });
    }
    sk
}

fn spruce_skeleton(rng: &mut Rng, v: &Spruce, species: usize) -> Skeleton {
    let trunk_r = TRUNK_R[species] as f32;
    let base = CROWN_BASE[species] as f32;
    let radius = CROWN_R[species] as f32;
    let up = Vec3::new(0.0, 1.0, 0.0);
    let mut sk = Skeleton { branches: Vec::new(), places: Vec::new(), masses: Vec::new() };
    let taper = 0.93;
    let foot = 0.02;
    let lead = 0.975;
    let base_r = trunk_r / (1.0 - taper * (BREAST - foot) / (lead - foot));
    let g = Growth { sections: 14, taper: taper, gnarl: 0.008, twist: 0.0, force: 0.012 };
    let trunk = grow(rng, Vec3::new(0.0, foot, 0.0), up, lead - foot, base_r, g);

    // the branches: stratified up the trunk, turned by about the golden angle so that neighbours in height part ways
    let mut spot: Vec<f32> = Vec::new(); // the length of twig each branch brings, for sharing out the leaves
    let mut mains: Vec<Vec<Sec>> = Vec::new();
    let mut sides: Vec<Vec<Sec>> = Vec::new();
    let mut owner: Vec<usize> = Vec::new();
    let mut turn = rng.unit() * TWO_PI;
    let lowest = v.lowest.max(base + 0.02);
    for i in 0..v.branches {
        let k = (((i as f32) + rng.unit()) / (v.branches as f32)).max(0.0).min(1.0);
        let y = lowest + (0.955 - lowest) * k;
        let at = along(&trunk, (y - foot) / (lead - foot));
        turn += 2.39996 + 0.5 * rng.sym();
        // shorter towards the top; the lowest few a little short as well
        let cone = (1.0 - k).max(0.0);
        let shape = cone * v.full.min(1.0) + (1.0 - v.full) * cone.sqrt();
        let foot_in = 0.75 + 0.25 * (k * 8.0).min(1.0);
        let len = radius * shape * foot_in * (1.0 + v.vary * rng.sym());
        // and near the apex no longer than a narrow point allows, however steeply the branches rise
        let len = (len + 0.022 * (cone * 6.0).min(1.0)).min(radius * 1.15).min((0.975 - y) * 0.55).max(0.006);
        let angle = v.low + (v.high - v.low) * k + 0.10 * rng.sym();
        let out = Vec3::new(cos(turn), 0.0, sin(turn));
        let d = (up * cos(angle) + out * sin(angle)).normalized();
        let g = Growth { sections: 6, taper: 0.75, gnarl: 0.05, twist: 0.0, force: v.lift };
        let main = grow(rng, at.p, d, len, (at.r * 0.45).max(0.0015), g);
        let mut total = len;
        for j in 0..v.twigs {
            let t = 0.12 + ((j as f32) + rng.unit()) * 0.72 / (v.twigs as f32);
            let from = along(&main, t);
            let flat = from.d.cross(up).normalized();
            let flat = if flat.length_sq() < 0.5 { from.u } else { flat };
            let sign = if (j + i) % 2 == 0 { 1.0 } else { -1.0 };
            let a = rng.range(0.75, 1.05);
            let d = (from.d * cos(a) + flat * (sign * sin(a)) + up * (0.18 * rng.sym() - 0.08)).normalized();
            let l = (len * 0.50 * (1.0 - 0.55 * t) * rng.range(0.75, 1.15)).max(0.004);
            let g = Growth { sections: 2, taper: 0.8, gnarl: 0.06, twist: 0.0, force: v.lift * 0.3 };
            sides.push(grow(rng, from.p, d, l, from.r * 0.6, g));
            owner.push(mains.len());
            total += l;
        }
        spot.push(total);
        mains.push(main);
    }
    // the leaves, shared out by length, about 18 places a branch
    let mut sum = 0.0;
    for i in 0..spot.len() {
        sum += spot[i];
    }
    let apart = sum / (18.0 * (v.branches.max(1) as f32));
    for i in 0..mains.len() {
        let mass = sk.masses.len();
        sk.masses.push(along(&mains[i], 0.5).p - up * 0.03);
        needle_places(rng, &mut sk.places, &mains[i], 0.14, apart, mass);
        for j in 0..sides.len() {
            if owner[j] == i {
                needle_places(rng, &mut sk.places, &sides[j], 0.20, apart, mass);
            }
        }
    }
    // the spire: short sprays round the top of the trunk
    let mass = sk.masses.len();
    sk.masses.push(Vec3::new(0.0, 0.90, 0.0));
    for i in 0..34 {
        let at = along(&trunk, 0.92 + 0.08 * ((i as f32) + rng.unit()) / 34.0);
        sk.places.push(Place { p: at.p, d: up, mass: mass });
    }
    // the top thins to a leader: fewer places the higher up (the same number of blades, so the others go lower down)
    let mut kept = Vec::new();
    for i in 0..sk.places.len() {
        let share = ((0.98 - sk.places[i].p.y) / 0.12).max(0.10).min(1.0);
        if rng.unit() < share * share {
            kept.push(sk.places[i]);
        }
    }
    sk.places = kept;
    // dead branches below the crown, thin and level or drooping, longer the higher they are
    for i in 0..v.snags {
        let k = ((i as f32) + rng.unit()) / (v.snags as f32);
        let at = along(&trunk, (0.16 + (v.lowest - 0.16) * k - foot) / (lead - foot));
        turn += 2.39996 + 0.7 * rng.sym();
        let a = rng.range(1.45, 1.95);
        let d = up * cos(a) + Vec3::new(cos(turn), 0.0, sin(turn)) * sin(a);
        let g = Growth { sections: 2, taper: 0.70, gnarl: 0.12, twist: 0.0, force: 0.0 };
        let l = radius * rng.range(0.22, 0.50 + 0.35 * k);
        let snag = grow(rng, at.p, d, l, 0.0019, g);
        sk.branches.push(Branch { level: 3, secs: snag });
    }
    sk.branches.push(Branch { level: 0, secs: trunk });
    for i in 0..mains.len() {
        let mut secs = Vec::new();
        for k in 0..mains[i].len() {
            secs.push(mains[i][k]);
        }
        sk.branches.push(Branch { level: 1, secs: secs });
    }
    for i in 0..sides.len() {
        let mut secs = Vec::new();
        for k in 0..sides[i].len() {
            secs.push(sides[i][k]);
        }
        sk.branches.push(Branch { level: 2, secs: secs });
    }
    sk
}

// Places along one pine twig, from the share `from` of its length to its end, about `apart` from each other.
fn needle_places(rng: &mut Rng, out: &mut Vec<Place>, secs: &Vec<Sec>, from: f32, apart: f32, mass: usize) {
    let mut len = 0.0;
    for k in 1..secs.len() {
        len += (secs[k].p - secs[k - 1].p).length();
    }
    let n = ((len * (1.0 - from) / apart.max(0.001) + rng.unit()) as usize).max(1).min(60);
    for i in 0..n {
        let at = along(secs, from + (1.0 - from) * ((i as f32) + 0.3 + 0.7 * rng.unit()) / (n as f32));
        out.push(Place { p: at.p, d: at.d, mass: mass });
    }
}

// A clump of needles: places in a flattened ball round `mid`, more in its upper half, each pointing out of it. None under `floor`.
fn clump(rng: &mut Rng, sk: &mut Skeleton, mid: Vec3, radius: f32, flat: f32, floor: f32) {
    let mass = sk.masses.len();
    sk.masses.push(mid);
    let n = ((radius * radius * 26000.0) as usize).max(12);
    for _i in 0..n {
        let a = rng.unit() * TWO_PI;
        let out = rng.unit().sqrt();
        let dome = (1.0 - out * out).max(0.0).sqrt();
        let y = radius * flat * dome * rng.range(-0.55, 1.0);
        let mut p = mid + Vec3::new(cos(a) * out * radius, y, sin(a) * out * radius);
        if p.y < floor {
            p.y = floor + rng.unit() * 0.012;
        }
        let d = Vec3::new(cos(a) * out, 0.30 + 0.5 * dome, sin(a) * out).normalized();
        sk.places.push(Place { p: p, d: d, mass: mass });
    }
}

fn scots_skeleton(rng: &mut Rng, v: &Scots) -> Skeleton {
    let trunk_r = TRUNK_R[PINE] as f32;
    let floor = (CROWN_BASE[PINE] as f32) - 0.012;
    let up = Vec3::new(0.0, 1.0, 0.0);
    let mut sk = Skeleton { branches: Vec::new(), places: Vec::new(), masses: Vec::new() };
    let taper = 0.74;
    let foot = 0.02;
    let base_r = trunk_r / (1.0 - taper * (BREAST - foot) / (v.lead - foot));
    let g = Growth { sections: 14, taper: taper, gnarl: 0.007, twist: 0.0, force: 0.016 };
    let trunk = grow(rng, Vec3::new(0.0, foot, 0.0), up, v.lead - foot, base_r, g);

    // the live limbs, each with a clump at its end and most with a smaller one on a side twig
    let mut turn = rng.unit() * TWO_PI;
    for i in 0..v.limbs {
        let k = (((i as f32) + rng.unit()) / (v.limbs as f32)).max(0.0).min(1.0);
        let y = v.fork + (v.lead - 0.02 - v.fork) * k;
        let at = along(&trunk, (y - foot) / (v.lead - foot));
        turn += 2.39996 + 0.7 * rng.sym();
        let angle = v.low + (v.high - v.low) * k + 0.20 * rng.sym();
        let d = child_dir(Sec { p: at.p, d: up, u: Vec3::new(1.0, 0.0, 0.0), r: at.r }, turn, angle);
        // the longest limbs a third of the way up the crown: a rounded head
        let t = (k - 0.35) / 0.80;
        let len = v.reach * (1.0 - t * t).max(0.15).sqrt() * rng.range(0.62, 1.15);
        let g = Growth { sections: 6, taper: 0.62, gnarl: v.gnarl, twist: 0.0, force: v.lift };
        let limb = grow(rng, at.p, d, len, at.r * 0.52, g);
        let end = limb[limb.len() - 1];
        let size = v.puff * rng.range(0.78, 1.20);
        clump(rng, &mut sk, end.p + up * (size * v.flat * 0.25), size, v.flat, floor);
        if i % 4 != 3 {
            let from = along(&limb, rng.range(0.40, 0.65));
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let d = (from.d + from.d.cross(up).normalized() * (side * 1.1) + up * rng.range(0.1, 0.6)).normalized();
            let g = Growth { sections: 3, taper: 0.6, gnarl: v.gnarl * 0.8, twist: 0.0, force: v.lift * 0.5 };
            let l = len * rng.range(0.34, 0.52);
            let twig = grow(rng, from.p, d, l, from.r * 0.6, g);
            let tip = twig[twig.len() - 1];
            let size = v.puff * rng.range(0.55, 0.80);
            clump(rng, &mut sk, tip.p + up * (size * v.flat * 0.25), size, v.flat, floor);
            sk.branches.push(Branch { level: 2, secs: twig });
        }
        sk.branches.push(Branch { level: 1, secs: limb });
    }
    // the head
    let tip = trunk[trunk.len() - 1];
    clump(rng, &mut sk, tip.p, v.puff * 1.05, v.flat, floor);

    // dead stubs where limbs used to be
    for i in 0..v.stubs {
        let k = ((i as f32) + rng.unit()) / (v.stubs.max(1) as f32);
        let y = 0.30 + (v.fork - 0.05 - 0.30) * k;
        let at = along(&trunk, (y - foot) / (v.lead - foot));
        turn += 2.39996 + 0.7 * rng.sym();
        let d = child_dir(Sec { p: at.p, d: up, u: Vec3::new(1.0, 0.0, 0.0), r: at.r }, turn, rng.range(1.35, 1.95));
        let g = Growth { sections: 2, taper: 0.55, gnarl: 0.10, twist: 0.0, force: 0.0 };
        let l = rng.range(0.028, 0.062);
        let stub = grow(rng, at.p, d, l, 0.0032, g);
        sk.branches.push(Branch { level: 3, secs: stub });
    }
    sk.branches.push(Branch { level: 0, secs: trunk });
    sk
}

fn leader_skeleton(rng: &mut Rng, v: &Leader, species: usize) -> Skeleton {
    let trunk_r = TRUNK_R[species] as f32;
    let base = CROWN_BASE[species] as f32;
    let outline = Outline {
        base: base,
        radius: (CROWN_R[species] as f32) * 0.93,
        wide: v.wide,
        boxy: v.boxy,
        lumps: v.lumps,
        skirt: v.skirt,
        point: v.point,
        turn: rng.unit() * TWO_PI,
    };
    let up = Vec3::new(0.0, 1.0, 0.0);
    let hanging = v.kid_force < 0.0;
    let mut sk = Skeleton { branches: Vec::new(), places: Vec::new(), masses: Vec::new() };
    let foot = 0.02;
    let base_r = trunk_r / (1.0 - v.taper * (BREAST - foot) / (v.lead - foot));
    let g = Growth { sections: 14, taper: v.taper, gnarl: 0.011, twist: 0.0, force: 0.018 };
    let trunk = grow(rng, Vec3::new(0.0, foot, 0.0), up, v.lead - foot, base_r, g);

    let mut turn = rng.unit() * TWO_PI;
    for i in 0..v.limbs {
        let k = (((i as f32) + rng.unit()) / (v.limbs as f32)).max(0.0).min(1.0);
        let y = v.fork + (v.lead - 0.04 - v.fork) * k;
        let at = along(&trunk, (y - foot) / (v.lead - foot));
        turn += 2.39996 + 0.5 * rng.sym();
        let angle = v.low + (v.high - v.low) * k + 0.14 * rng.sym();
        let d = child_dir(Sec { p: at.p, d: up, u: Vec3::new(1.0, 0.0, 0.0), r: at.r }, turn, angle);
        // short at the crown's foot, full from about the middle of the trunk's leafy part
        let room = v.foot + (1.0 - v.foot) * (k / 0.4).min(1.0);
        let len = (outline.reach(at.p, d) * rng.range(0.72, 0.95) * room).max(0.025);
        let g = Growth { sections: 6, taper: 0.75, gnarl: v.gnarl, twist: 0.0, force: v.lift };
        let limb = grow(rng, at.p, d, len, (at.r * 0.56).max(0.0016), g);
        let mass = sk.masses.len();
        sk.masses.push(along(&limb, 0.6).p);
        let mut round = rng.unit() * TWO_PI;
        for j in 0..v.kids {
            let t = v.from + ((j as f32) + rng.unit()) * (1.0 - v.from) / (v.kids as f32);
            let from = along(&limb, t);
            round += 2.39996 + 0.6 * rng.sym();
            let d = child_dir(from, round, v.kid_angle + 0.25 * rng.sym());
            let mut l = v.kid_len * rng.range(0.55, 1.20) * room;
            if hanging {
                // no hanging twig reaches down past the crown's foot
                l = l.min((from.p.y - base) * 1.1).max(0.012);
            } else {
                l = l.min(outline.reach(from.p, d) * 0.95).max(0.012);
            }
            let sections = if hanging { 4 } else { 2 };
            let g = Growth { sections: sections, taper: 0.7, gnarl: 0.05, twist: 0.0, force: v.kid_force };
            let twig = grow(rng, from.p, d, l, (from.r * 0.5).max(0.0008), g);
            for m in 0..v.places {
                let at = along(&twig, 0.18 + 0.82 * ((m as f32) + rng.unit()) / (v.places as f32));
                sk.places.push(Place { p: at.p, d: at.d, mass: mass });
            }
            sk.branches.push(Branch { level: 2, secs: twig });
        }
        // the limb's own leaves, too; a birch's all hang in strings
        let own = if hanging { 0 } else { 3 };
        for m in 0..own {
            let at = along(&limb, 0.55 + 0.15 * ((m as f32) + rng.unit()));
            sk.places.push(Place { p: at.p, d: at.d, mass: mass });
        }
        sk.branches.push(Branch { level: 1, secs: limb });
    }
    // the leader's own leaves at the top
    let mass = sk.masses.len();
    sk.masses.push(Vec3::new(0.0, v.lead - 0.06, 0.0));
    let tuft = if hanging { 30 } else { 60 };
    for i in 0..tuft {
        let at = along(&trunk, 0.86 + 0.14 * ((i as f32) + rng.unit()) / (tuft as f32));
        let out = Vec3::new(rng.sym(), 0.3 * rng.sym(), rng.sym());
        sk.places.push(Place { p: at.p + out * (0.016 + 0.3 * (v.lead - at.p.y).max(0.0)), d: up, mass: mass });
    }
    sk.branches.push(Branch { level: 0, secs: trunk });
    sk
}

// ---------------------------------------------------------------- leaves

// A blade before it is packed: its root, the offsets of its tip and its two sides, its normal and its shade's random part.
#[derive(Clone, Copy)]
struct Blade {
    root: Vec3,
    tip: Vec3,
    left: Vec3,
    right: Vec3,
    mass: usize,
    jitter: Vec3,
    tone: f32,
}

// A blade from `root` along `axis`, `len` long and `width` wide, facing about `face`, folded along its middle.
fn blade(root: Vec3, axis: Vec3, face: Vec3, len: f32, width: f32, mass: usize, jitter: Vec3, tone: f32) -> Blade {
    let a = axis.normalized();
    let a = if a.length_sq() < 0.5 { Vec3::new(1.0, 0.0, 0.0) } else { a };
    let mut n = face - a * face.dot(a);
    if n.length_sq() < 0.0001 {
        n = square_to(a);
    }
    let n = n.normalized();
    let side = a.cross(n).normalized();
    let mid = a * (len * 0.45) + n * (width * 0.18);
    Blade { root: root, tip: a * len, left: mid - side * (width * 0.5), right: mid + side * (width * 0.5), mass: mass, jitter: jitter, tone: tone }
}

// The blades of a broadleaf tree, shared out evenly over the places. `mid` is the middle of the crown.
fn broad_blades(rng: &mut Rng, sk: &Skeleton, v: Foliage, mid: Vec3) -> Vec<Blade> {
    let mut out = Vec::new();
    let n = sk.places.len();
    if n == 0 {
        return out;
    }
    let up = Vec3::new(0.0, 1.0, 0.0);
    for i in 0..v.blades {
        let at = sk.places[i * n / v.blades];
        let root = at.p + rng.vec() * v.clump;
        let out_dir = (root - mid).normalized();
        let loose = rng.vec().normalized();
        let axis = loose + at.d * 0.45 + out_dir * 0.35 - up * v.hang;
        let face = out_dir * 0.6 + up * 0.55 + rng.vec() * 0.9;
        let len = v.size * rng.range(0.84, 1.14);
        let j = rng.vec();
        let tone = rng.sym();
        out.push(blade(root, axis, face, len, len * (v.ratio + rng.range(-0.07, 0.07)), at.mass, j, tone));
    }
    out
}

fn spruce_blades(rng: &mut Rng, sk: &Skeleton, v: &Spruce) -> Vec<Blade> {
    let mut out = Vec::new();
    let n = sk.places.len();
    if n == 0 {
        return out;
    }
    let up = Vec3::new(0.0, 1.0, 0.0);
    for i in 0..v.blades {
        let at = sk.places[i * n / v.blades];
        // close about the spire, so that it ends in a point
        let root = at.p + rng.vec() * 0.006;
        // round the twig by the golden angle, leaning forward and hanging a little
        let u = square_to(at.d);
        let w = at.d.cross(u);
        let a = (i as f32 % 1024.0) * 2.39996 + 0.6 * rng.sym();
        let side = u * cos(a) + w * sin(a);
        let apex = ((root.y - 0.86) / 0.09).max(0.0).min(1.0);
        let axis = at.d * (0.75 - 0.40 * apex) + side * (0.85 - 0.40 * apex) - up * 0.22 + up * (1.20 * apex);
        let face = up + rng.vec() * 0.9;
        let len = v.size * rng.range(0.80, 1.12) * (1.0 - 0.34 * apex);
        let j = rng.vec();
        let tone = rng.sym();
        out.push(blade(root, axis, face, len, len * rng.range(0.36, 0.46), at.mass, j, tone));
    }
    out
}

// Brushes of needles that stand out of their clump and a little up.
fn scots_blades(rng: &mut Rng, sk: &Skeleton, v: &Scots) -> Vec<Blade> {
    let mut out = Vec::new();
    let n = sk.places.len();
    if n == 0 {
        return out;
    }
    let up = Vec3::new(0.0, 1.0, 0.0);
    for i in 0..v.blades {
        let at = sk.places[i * n / v.blades];
        let root = at.p + rng.vec() * 0.004;
        let axis = at.d * 0.75 + rng.vec() * 0.75 + up * 0.20;
        let face = up + rng.vec() * 0.9;
        let len = v.size * rng.range(0.80, 1.12);
        let j = rng.vec();
        let tone = rng.sym();
        out.push(blade(root, axis, face, len, len * rng.range(0.36, 0.46), at.mass, j, tone));
    }
    out
}

// ---------------------------------------------------------------- units

// The top of the tree and the radius that 95% of the blades keep within.
fn extent(blades: &Vec<Blade>, sk: &Skeleton) -> (f32, f32) {
    const BINS: usize = 3000;
    let mut top = 0.01f32;
    let mut count = [0u32; BINS];
    for i in 0..blades.len() {
        let b = blades[i];
        top = top.max(b.root.y + b.tip.y.max(b.left.y).max(b.right.y).max(0.0));
        let corners = [b.root, b.root + b.tip, b.root + b.left, b.root + b.right];
        let mut far = 0.0f32;
        for k in 0..4 {
            far = far.max(corners[k].x * corners[k].x + corners[k].z * corners[k].z);
        }
        let bin = ((far.sqrt() * 2000.0) as usize).min(BINS - 1);
        count[bin] += 1;
    }
    for i in 0..sk.branches.len() {
        let secs = &sk.branches[i].secs;
        for k in 0..secs.len() {
            top = top.max(secs[k].p.y + secs[k].r);
        }
    }
    let want = blades.len() * 95 / 100;
    let mut seen = 0;
    let mut radius = 0.01f32;
    for i in 0..BINS {
        seen += count[i] as usize;
        if seen >= want {
            radius = ((i as f32) + 0.5) / 2000.0;
            break;
        }
    }
    (top, radius)
}

fn stretched(p: Vec3, wide: f32, high: f32) -> Vec3 {
    Vec3::new(p.x * wide, p.y * high, p.z * wide)
}

// Stretches the skeleton and the blades' roots (not the radii and not the blades themselves) until the top is at 1 and the crown is
// as wide as the species'. A few rounds, since the blades' own size does not stretch.
fn normalise(sk: &mut Skeleton, blades: &mut Vec<Blade>, crown: f32) {
    for _round in 0..5 {
        let (top, radius) = extent(blades, sk);
        let high = 1.0 / top;
        let wide = crown / radius.max(0.01);
        for i in 0..blades.len() {
            blades[i].root = stretched(blades[i].root, wide, high);
        }
        for i in 0..sk.masses.len() {
            sk.masses[i] = stretched(sk.masses[i], wide, high);
        }
        for i in 0..sk.branches.len() {
            for k in 0..sk.branches[i].secs.len() {
                let s = sk.branches[i].secs[k];
                let d = stretched(s.d, wide, high).normalized();
                let mut u = (s.u - d * s.u.dot(d)).normalized();
                if u.length_sq() < 0.5 {
                    u = square_to(d);
                }
                sk.branches[i].secs[k] = Sec { p: stretched(s.p, wide, high), d: d, u: u, r: s.r };
            }
        }
    }
}

// The part of the crown (of 5 heights by 7 directions) a blade is in.
fn stratum(p: Vec3, base: f32) -> usize {
    let h = (((p.y - base) / (1.0 - base) * 5.0).max(0.0) as usize).min(4);
    let a = (((atan2(p.z, p.x) / TWO_PI + 0.5) * 7.0).max(0.0) as usize).min(6);
    h * 7 + a
}

// The order of the blades. The first SPREAD are stratified: each comes from the part of the crown that is furthest behind its share,
// and is the blade there farthest from all chosen before, so that the first few already outline the crown. The rest are shuffled.
fn ordered(rng: &mut Rng, blades: &Vec<Blade>, base: f32) -> Vec<Blade> {
    let n = blades.len();
    let mut out = Vec::new();
    if n == 0 {
        return out;
    }
    let mut part = Vec::new();
    let mut all = [0usize; 35];
    let mut have = [0usize; 35];
    for i in 0..n {
        let c = stratum(blades[i].root, base);
        part.push(c);
        all[c] += 1;
    }
    let mut taken = vec![false; n];
    let mut near = Vec::new();
    for i in 0..n {
        near.push(100.0 + blades[i].root.x * blades[i].root.x + blades[i].root.z * blades[i].root.z); // before any is chosen: the outer ones
    }
    while out.len() < SPREAD.min(n) {
        let share = ((out.len() + 1) as f32) / (n as f32);
        let mut want = 0;
        let mut behind = -1.0e9f32;
        for c in 0..35 {
            let d = (all[c] as f32) * share - (have[c] as f32);
            if have[c] < all[c] && d > behind {
                behind = d;
                want = c;
            }
        }
        let mut best = 0;
        let mut far = -1.0f32;
        for i in 0..n {
            if !taken[i] && part[i] == want && near[i] > far {
                far = near[i];
                best = i;
            }
        }
        taken[best] = true;
        have[want] += 1;
        out.push(blades[best]);
        let from = blades[best].root;
        for i in 0..n {
            let d = (blades[i].root - from).length_sq();
            if d < near[i] {
                near[i] = d;
            }
        }
    }
    let slots = rng.slots(n);
    for i in 0..n {
        let k = slots[i];
        if !taken[k] {
            out.push(blades[k]);
        }
    }
    out
}

// ---------------------------------------------------------------- meshes

fn offset_byte(v: f32) -> u8 {
    ((v / LEAF_REACH * 0.5 + 0.5) * 255.0 + 0.5).max(0.0).min(255.0) as u8
}

fn leaf_mesh(blades: &Vec<Blade>, sk: &Skeleton, species: usize, wide: f32) -> Vec<Vert> {
    let up = Vec3::new(0.0, 1.0, 0.0);
    let base = CROWN_BASE[species] as f32;
    let crown = CROWN_R[species] as f32;
    let cy = base + wide * (1.0 - base);
    let mut out = Vec::new();
    for i in 0..blades.len() {
        let b = blades[i];
        let p = b.root;
        let h = ((p.y - base) / (1.0 - base)).max(0.0).min(1.0);
        // how far out of the crown's inside it is: 0 in the middle, 1 at the outline
        let (depth, outward) = if species != SPRUCE && species != TIMBER {
            let half = if p.y > cy { 1.0 - cy } else { cy - base };
            let ex = p.x / crown;
            let ey = (p.y - cy) / half.max(0.05);
            let ez = p.z / crown;
            let e = (ex * ex + ey * ey + ez * ez).sqrt();
            (e, Vec3::new(p.x, p.y - cy, p.z).normalized())
        } else {
            let here = crown * (1.0 - h) + 0.03;
            let e = (p.x * p.x + p.z * p.z).sqrt() / here;
            (e, Vec3::new(p.x, 0.0, p.z).normalized())
        };
        let mass = if b.mass < sk.masses.len() { sk.masses[b.mass] } else { Vec3::new(0.0, cy, 0.0) };
        let own = (p - mass).normalized();
        // a pine's clumps are lit each on its own
        let each = if species == PINE { 1.0 } else { 0.55 };
        let mut n = (outward * 0.65 + own * each + up * 0.55 + b.jitter * 0.30).normalized();
        if n.length_sq() < 0.5 {
            n = up;
        }
        let under = if p.y < mass.y { 0.10 } else { 0.0 };
        let lit = if species == PINE {
            0.86 + 0.24 * ((p.y - mass.y) / 0.025).max(-1.0).min(1.0)
        } else {
            0.50 + 0.45 * depth.min(1.15) - under
        };
        let shade = (lit + 0.22 * (h - 0.45) + 0.09 * b.tone).max(0.45).min(1.22);
        let s = (shade * 200.0).max(0.0).min(255.0) as u8;
        let zero = Vec3::ZERO;
        let corners = [zero, b.right, b.tip, zero, b.tip, b.left];
        for k in 0..6 {
            let o = corners[k];
            out.push(Vert { pos: p, normal: n, color: [offset_byte(o.x), offset_byte(o.y), offset_byte(o.z), s], mat: MAT_LEAF });
        }
    }
    out
}

// The colour factor (200 is 1.0) on the instance's bark colour of a ring at height y with radius r. `grey` is the branch's own.
fn paint(species: usize, level: usize, grey: u8, y: f32, r: f32) -> [u8; 3] {
    if species == PINE {
        if level == 3 {
            return [112, 138, 180]; // a dead stub: grey
        }
        if level > 0 {
            return [200, 200, 200];
        }
        // the trunk: dark grey-brown below, passing into the orange of the instance's colour
        let t = ((y - 0.33) / 0.18).max(0.0).min(1.0);
        let rest = 1.0 - t;
        return [(200.0 - 96.0 * rest + 0.5) as u8, (200.0 - 66.0 * rest + 0.5) as u8, (200.0 - 18.0 * rest + 0.5) as u8];
    }
    if species == TIMBER && level == 3 {
        return [165, 165, 165]; // a dead branch
    }
    if species == BIRCH {
        if level == 0 && y < 0.052 {
            return [60, 60, 60]; // the rough dark foot
        }
        // white where thick, nearly black-brown where thin
        let full = if level == 0 { 0.0040 } else { 0.0062 };
        let t = ((r - 0.0012) / (full - 0.0012)).max(0.0).min(1.0);
        let g = (50.0 + 150.0 * t + 0.5) as u8;
        return [g, g, g];
    }
    [grey, grey, grey]
}

// color[3] of a ring: its radius, as the square root of the share of BARK_REACH (fine steps where it is thin), and whether the branch
// is missing from the next coarser bark.
fn radius_byte(r: f32, goes: bool) -> u8 {
    let code = ((r / BARK_REACH).max(0.0).min(1.0).sqrt() * 127.0 + 0.5) as u8;
    if goes { 128 + code.min(127) } else { code.min(127) }
}

// A tube of `sides` faces through the rings (middle, frame and radius), wound outwards.
fn tube(out: &mut Vec<Vert>, rings: &Vec<Sec>, sides: usize, species: usize, level: usize, grey: u8, goes: bool) {
    if rings.len() < 2 || sides < 3 {
        return;
    }
    for i in 0..(rings.len() - 1) {
        let p = rings[i];
        let q = rings[i + 1];
        let pv = p.d.cross(p.u);
        let qv = q.d.cross(q.u);
        let pc = paint(species, level, grey, p.p.y, p.r);
        let qc = paint(species, level, grey, q.p.y, q.r);
        let pc = [pc[0], pc[1], pc[2], radius_byte(p.r, goes)];
        let qc = [qc[0], qc[1], qc[2], radius_byte(q.r, goes)];
        for s in 0..sides {
            let a0 = TWO_PI * (s as f32) / (sides as f32);
            let a1 = TWO_PI * (((s + 1) % sides) as f32) / (sides as f32);
            let n0 = (p.u * cos(a0) + pv * sin(a0)).normalized();
            let n1 = (p.u * cos(a1) + pv * sin(a1)).normalized();
            let m0 = (q.u * cos(a0) + qv * sin(a0)).normalized();
            let m1 = (q.u * cos(a1) + qv * sin(a1)).normalized();
            let a = Vert { pos: p.p + n0 * p.r, normal: n0, color: pc, mat: MAT_BARK };
            let b = Vert { pos: p.p + n1 * p.r, normal: n1, color: pc, mat: MAT_BARK };
            let c = Vert { pos: q.p + m1 * q.r, normal: m1, color: qc, mat: MAT_BARK };
            let d = Vert { pos: q.p + m0 * q.r, normal: m0, color: qc, mat: MAT_BARK };
            out.push(a);
            out.push(b);
            out.push(c);
            out.push(a);
            out.push(c);
            out.push(d);
        }
    }
}

// The rings of a branch with `parts` pieces instead of all of its sections.
fn thinned(secs: &Vec<Sec>, parts: usize, out: &mut Vec<Sec>) {
    let n = secs.len() - 1;
    let m = parts.max(1).min(n);
    for i in 0..(m + 1) {
        out.push(secs[i * n / m]);
    }
}

// A ring more at height y, on the straight line between its neighbours, so that a change of colour there is where it belongs.
fn split(rings: &mut Vec<Sec>, y: f32) {
    for i in 1..rings.len() {
        let p = rings[i - 1];
        let q = rings[i];
        if p.p.y < y - 0.004 && q.p.y > y + 0.004 {
            let a = (y - p.p.y) / (q.p.y - p.p.y);
            rings.insert(i, Sec { p: p.p.lerp(q.p, a), d: q.d, u: q.u, r: p.r + (q.r - p.r) * a });
            return;
        }
    }
}

// The sides and pieces of each level of branch in the bark of detail k (0 sides leaves a level out). A coarser bark has no branch
// that a finer one lacks.
fn plan(species: usize, k: usize) -> ([usize; 4], [usize; 4]) {
    if k >= 2 {
        // the trunk alone, at most 60 triangles: fewer pieces where colour rings are added to it
        let pieces = if species == PINE || species == BIRCH { 3 } else { 5 };
        return ([5, 0, 0, 0], [pieces, 1, 1, 1]);
    }
    if species == OAK {
        if k == 0 { ([10, 6, 3, 3], [14, 8, 4, 1]) } else { ([8, 4, 3, 0], [8, 5, 1, 1]) }
    } else if species == SPRUCE {
        if k == 0 { ([10, 3, 3, 0], [14, 5, 1, 1]) } else { ([6, 3, 0, 0], [8, 1, 1, 1]) }
    } else if species == TIMBER {
        if k == 0 { ([10, 3, 3, 3], [14, 5, 1, 2]) } else { ([6, 3, 0, 0], [8, 1, 1, 1]) }
    } else if species == PINE {
        if k == 0 { ([10, 6, 4, 3], [14, 6, 3, 2]) } else { ([7, 4, 3, 0], [8, 4, 2, 1]) }
    } else if species == BIRCH {
        if k == 0 { ([9, 4, 3, 0], [14, 6, 4, 1]) } else { ([6, 3, 0, 0], [8, 4, 1, 1]) }
    } else if species == ALDER {
        if k == 0 { ([9, 4, 3, 0], [14, 4, 2, 1]) } else { ([6, 3, 0, 0], [8, 2, 1, 1]) }
    } else {
        if k == 0 { ([9, 5, 3, 0], [14, 6, 2, 1]) } else { ([6, 3, 0, 0], [8, 4, 1, 1]) }
    }
}

// Whether a branch is in the bark of detail k: wholly or not at all.
fn holds(species: usize, k: usize, br: &Branch) -> bool {
    let (sides, _) = plan(species, k);
    sides[br.level.min(3)] > 0 && br.secs.len() >= 2
}

// The bark at one level of detail. The trunk gets its foot: it goes into the ground and flares.
fn bark_mesh(sk: &Skeleton, species: usize, k: usize) -> (Vec<Vert>, Trunk) {
    let (sides, parts) = plan(species, k);
    let mut out = Vec::new();
    let mut trunk = Trunk { rings: Vec::new(), sides: sides[0], first: 0, count: 0 };
    for i in 0..sk.branches.len() {
        let br = &sk.branches[i];
        let level = br.level.min(3);
        if !holds(species, k, br) {
            continue;
        }
        // in this bark and not in the next coarser one: the shader draws it down to nothing before that one takes over
        let goes = k + 1 < BARKS && !holds(species, k + 1, br);
        let mut rings = Vec::new();
        if level == 0 {
            let first = br.secs[0];
            // the foot rings lie as the first section does, or the foot is twisted against the trunk
            rings.push(Sec { p: Vec3::new(first.p.x, -0.03, first.p.z), d: first.d, u: first.u, r: first.r * 1.6 });
            if parts[0] > 6 {
                rings.push(Sec { p: Vec3::new(first.p.x, 0.0, first.p.z), d: first.d, u: first.u, r: first.r * 1.32 });
            }
        }
        thinned(&br.secs, parts[level], &mut rings);
        if level == 0 && species == PINE {
            split(&mut rings, 0.33);
            if k < 2 {
                split(&mut rings, 0.42);
            }
            split(&mut rings, 0.51);
        }
        if level == 0 && species == BIRCH {
            split(&mut rings, 0.042);
            split(&mut rings, 0.070);
        }
        let grey = 208 - (level as u8) * 14 - ((i % 5) as u8) * 3;
        let first = out.len();
        tube(&mut out, &rings, sides[level], species, level, grey, goes);
        if level == 0 {
            for s in rings.iter() {
                trunk.rings.push(Ring { p: s.p, d: s.d, u: s.u, r: s.r });
            }
            trunk.first = first;
            trunk.count = out.len() - first;
        }
    }
    (out, trunk)
}

pub fn tree(species: usize, variant: usize) -> TreeMesh {
    let species = species % SPECIES;
    let variant = variant % VARIANTS;
    let mut rng = Rng { s: 0x51ed270b ^ ((species * VARIANTS + variant) as u32).wrapping_mul(0x2545f491) };
    let base = CROWN_BASE[species] as f32;
    // `wide`: where the crown is widest, 0 its foot, 1 the top
    let (mut sk, mut blades, wide) = if species == PINE {
        let v = scots(variant);
        let sk = scots_skeleton(&mut rng, &v);
        let blades = scots_blades(&mut rng, &sk, &v);
        (sk, blades, 0.45)
    } else if species == OAK {
        let v = oak(variant);
        let sk = oak_skeleton(&mut rng, &v);
        let blades = broad_blades(&mut rng, &sk, v.leaves, Vec3::new(0.0, base + v.wide * (1.0 - base), 0.0));
        (sk, blades, v.wide)
    } else if species == SPRUCE || species == TIMBER {
        let v = if species == SPRUCE { spruce(variant) } else { timber(variant) };
        let sk = spruce_skeleton(&mut rng, &v, species);
        let blades = spruce_blades(&mut rng, &sk, &v);
        (sk, blades, 0.2)
    } else if species == HAZEL {
        let sk = hazel_skeleton(&mut rng, 8 + variant);
        let v = Foliage { blades: 3400, size: 0.040, ratio: 0.80, clump: 0.022, hang: 0.25 };
        let blades = broad_blades(&mut rng, &sk, v, Vec3::new(0.0, 0.45, 0.0));
        (sk, blades, 0.4)
    } else {
        let v = leader(species, variant);
        let sk = leader_skeleton(&mut rng, &v, species);
        let blades = broad_blades(&mut rng, &sk, v.leaves, Vec3::new(0.0, base + v.wide * (1.0 - base), 0.0));
        (sk, blades, v.wide)
    };
    normalise(&mut sk, &mut blades, CROWN_R[species] as f32);
    let blades = ordered(&mut rng, &blades, base);
    let leaves = leaf_mesh(&blades, &sk, species, wide);
    let (a, ta) = bark_mesh(&sk, species, 0);
    let (b, tb) = bark_mesh(&sk, species, 1);
    let (c, tc) = bark_mesh(&sk, species, 2);
    TreeMesh { bark: [a, b, c], leaves: leaves, trunk: [ta, tb, tc] }
}
