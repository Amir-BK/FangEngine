// eztree - trees with real branches and thousands of leaves, for the forests (docs/design/forest.md, whose contract this is). The
// branching follows EZ-Tree (github.com/dgreenheck/ez-tree at dcf309b, modified, MIT, Copyright (c) 2024 Daniel Greenheck; the notice is in
// THIRD-PARTY-NOTICES.md), written again for Fang: branches are grown section by section from a queue, each gnarled, twisted and pulled
// towards the sky, and its children are placed stratified along it. Added here: a branch stops at the outline its variant's crown is
// to have, so that no bare stick pokes out of the leaves. Pure: no clock, the same result on every run.

use fang::batch::{MAT_BARK, MAT_LEAF};
use fang::math::{atan2, cos, sin, Vec3, TWO_PI};

pub const PINE: usize = 0;
pub const BROAD: usize = 1; // oak- and ash-like, also autumn trees and swamp cypresses
pub const SPECIES: usize = 2;
pub const VARIANTS: usize = 4; // of each species
pub const CROWN_R: [f64; SPECIES] = [0.26, 0.36]; // the crown's radius as a share of the height
pub const CROWN_BASE: [f64; SPECIES] = [0.14, 0.30]; // where the crown begins, likewise
pub const TRUNK_R: [f64; SPECIES] = [0.016, 0.022]; // the trunk's radius at breast height, likewise
pub const LEAF_REACH: f32 = 0.06; // the farthest a corner of a blade is from the blade's root
pub const BARKS: usize = 3; // levels of detail of the bark

const BREAST: f32 = 0.075; // breast height as a share of the height: 1.3 m of 17 m
const UNITS: f32 = 70.0; // EZ-Tree's units to the tree's height: its gnarliness and growth force depend on a branch's radius in them
const SPREAD: usize = 400; // so many blades at the front of the list are chosen farthest first

pub struct TreeMesh {
    pub bark: [Vec<Vert>; BARKS], // triangle lists
    pub leaves: Vec<Vert>,        // six vertices (two triangles) a blade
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

// What tells the broadleaf variants apart.
struct Broad {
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
    blades: usize,
    size: f32,     // a blade's length
    clump: f32,    // how far a blade's root strays from its place on the twig
}

fn broad(variant: usize) -> Broad {
    match variant {
        // a wide oak: a short trunk, limbs that go far out, a broad low dome
        0 => Broad { lead: 0.56, fork: 0.33, limbs: 11, low: 1.50, high: 0.70, wide: 0.28, boxy: 0.75, lumps: 0.12, skirt: 0.75, kids: 5, blades: 8000, size: 0.034, clump: 0.023 },
        // a round, dense one
        1 => Broad { lead: 0.66, fork: 0.34, limbs: 12, low: 1.35, high: 0.55, wide: 0.46, boxy: 0.55, lumps: 0.06, skirt: 0.50, kids: 5, blades: 8000, size: 0.035, clump: 0.024 },
        // a taller ash: a long leader, limbs that rise steeply, an egg that narrows downwards
        2 => Broad { lead: 0.82, fork: 0.36, limbs: 12, low: 0.90, high: 0.40, wide: 0.60, boxy: 0.20, lumps: 0.16, skirt: 0.22, kids: 4, blades: 7400, size: 0.034, clump: 0.022 },
        // several leafy masses with sky between them
        _ => Broad { lead: 0.66, fork: 0.34, limbs: 6, low: 1.30, high: 0.55, wide: 0.48, boxy: 0.6, lumps: 0.30, skirt: 0.50, kids: 6, blades: 7600, size: 0.035, clump: 0.019 },
    }
}

// What tells the pine variants apart.
struct Pine {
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
    whorls: usize, // the branches stand in so many rings, with sky between them; 0: spread evenly
}

fn pine(variant: usize) -> Pine {
    match variant {
        // a dense spruce: a sharp cone to near the ground, its branches hanging
        0 => Pine { branches: 108, full: 0.95, low: 1.98, high: 0.90, vary: 0.10, lift: 0.009, twigs: 3, blades: 9000, size: 0.038, lowest: 0.17, whorls: 0 },
        // a fir: fuller higher up, level branches in even tiers
        1 => Pine { branches: 98, full: 0.62, low: 1.60, high: 0.95, vary: 0.10, lift: 0.004, twigs: 3, blades: 8500, size: 0.039, lowest: 0.19, whorls: 13 },
        // a taller-crowned one whose branches rise, bare lower down
        2 => Pine { branches: 84, full: 0.45, low: 1.35, high: 0.60, vary: 0.26, lift: 0.014, twigs: 3, blades: 8000, size: 0.041, lowest: 0.27, whorls: 0 },
        // an open, irregular pine: a few uneven tiers of long branches
        _ => Pine { branches: 48, full: 0.55, low: 1.75, high: 0.85, vary: 0.50, lift: 0.016, twigs: 4, blades: 7200, size: 0.043, lowest: 0.22, whorls: 8 },
    }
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
    level: usize, // 0 the trunk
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
            let turn = (g.force / (r * UNITS).max(0.01)).max(-full).min(full);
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

// The outline of a broadleaf crown, in the finished tree's units.
struct Outline {
    base: f32,
    radius: f32,
    wide: f32,
    boxy: f32,
    lumps: f32,
    skirt: f32,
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

fn broad_skeleton(rng: &mut Rng, v: &Broad) -> Skeleton {
    let trunk_r = TRUNK_R[BROAD] as f32;
    let outline = Outline {
        base: CROWN_BASE[BROAD] as f32,
        radius: (CROWN_R[BROAD] as f32) * 0.93,
        wide: v.wide,
        boxy: v.boxy,
        lumps: v.lumps,
        skirt: v.skirt,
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
        queue.push(Task { p: at.p, d: d, len: reach * rng.range(0.58, 0.70), r: at.r * 0.66, level: 1, mass: sk.masses.len(), reach: reach });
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
        Growth { sections: 9, taper: 0.55, gnarl: 0.11, twist: 0.3, force: 0.022 },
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

fn pine_skeleton(rng: &mut Rng, v: &Pine) -> Skeleton {
    let trunk_r = TRUNK_R[PINE] as f32;
    let base = CROWN_BASE[PINE] as f32;
    let radius = (CROWN_R[PINE] as f32) * 1.0;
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
        let mut k = (((i as f32) + rng.unit()) / (v.branches as f32)).max(0.0).min(1.0);
        if v.whorls > 0 {
            let w = v.whorls as f32;
            k = ((k * w).floor() + 0.5 + 0.22 * rng.sym()) / w;
        }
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

fn broad_blades(rng: &mut Rng, sk: &Skeleton, v: &Broad) -> Vec<Blade> {
    let mut out = Vec::new();
    let n = sk.places.len();
    if n == 0 {
        return out;
    }
    let up = Vec3::new(0.0, 1.0, 0.0);
    let cy = (CROWN_BASE[BROAD] as f32) + v.wide * (1.0 - (CROWN_BASE[BROAD] as f32));
    let mid = Vec3::new(0.0, cy, 0.0);
    for i in 0..v.blades {
        let at = sk.places[i * n / v.blades];
        let root = at.p + rng.vec() * v.clump;
        let out_dir = (root - mid).normalized();
        let loose = rng.vec().normalized();
        let axis = loose + at.d * 0.45 + out_dir * 0.35 - up * 0.25;
        let face = out_dir * 0.6 + up * 0.55 + rng.vec() * 0.9;
        let len = v.size * rng.range(0.82, 1.14);
        let j = rng.vec();
        let tone = rng.sym();
        out.push(blade(root, axis, face, len, len * rng.range(0.62, 0.76), at.mass, j, tone));
    }
    out
}

fn pine_blades(rng: &mut Rng, sk: &Skeleton, v: &Pine) -> Vec<Blade> {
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
        let (depth, outward) = if species == BROAD {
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
        let mut n = (outward * 0.65 + own * 0.55 + up * 0.55 + b.jitter * 0.30).normalized();
        if n.length_sq() < 0.5 {
            n = up;
        }
        let under = if p.y < mass.y { 0.10 } else { 0.0 };
        let shade = (0.50 + 0.45 * depth.min(1.15) + 0.22 * (h - 0.45) - under + 0.09 * b.tone).max(0.45).min(1.22);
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

fn bark_vert(p: Vec3, n: Vec3, grey: u8) -> Vert {
    Vert { pos: p, normal: n, color: [grey, grey, grey, 255], mat: MAT_BARK }
}

// A tube of `sides` faces through the rings (middle, frame and radius), wound outwards.
fn tube(out: &mut Vec<Vert>, rings: &Vec<Sec>, sides: usize, grey: u8) {
    if rings.len() < 2 || sides < 3 {
        return;
    }
    for i in 0..(rings.len() - 1) {
        let p = rings[i];
        let q = rings[i + 1];
        let pv = p.d.cross(p.u);
        let qv = q.d.cross(q.u);
        for s in 0..sides {
            let a0 = TWO_PI * (s as f32) / (sides as f32);
            let a1 = TWO_PI * (((s + 1) % sides) as f32) / (sides as f32);
            let n0 = (p.u * cos(a0) + pv * sin(a0)).normalized();
            let n1 = (p.u * cos(a1) + pv * sin(a1)).normalized();
            let m0 = (q.u * cos(a0) + qv * sin(a0)).normalized();
            let m1 = (q.u * cos(a1) + qv * sin(a1)).normalized();
            let a = bark_vert(p.p + n0 * p.r, n0, grey);
            let b = bark_vert(p.p + n1 * p.r, n1, grey);
            let c = bark_vert(q.p + m1 * q.r, m1, grey);
            let d = bark_vert(q.p + m0 * q.r, m0, grey);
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

// The bark at one level of detail: the sides and pieces of each level of branch (0 sides leaves a level out). The trunk gets its
// foot: it goes into the ground and flares.
fn bark_mesh(sk: &Skeleton, sides: [usize; 4], parts: [usize; 4]) -> Vec<Vert> {
    let mut out = Vec::new();
    for i in 0..sk.branches.len() {
        let br = &sk.branches[i];
        let level = br.level.min(3);
        if sides[level] == 0 || br.secs.len() < 2 {
            continue;
        }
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
        let grey = 208 - (level as u8) * 14 - ((i % 5) as u8) * 3;
        tube(&mut out, &rings, sides[level], grey);
    }
    out
}

pub fn tree(species: usize, variant: usize) -> TreeMesh {
    let species = species % SPECIES;
    let variant = variant % VARIANTS;
    let mut rng = Rng { s: 0x51ed270b ^ ((species * VARIANTS + variant) as u32).wrapping_mul(0x2545f491) };
    let (mut sk, mut blades, wide) = if species == BROAD {
        let v = broad(variant);
        let sk = broad_skeleton(&mut rng, &v);
        let blades = broad_blades(&mut rng, &sk, &v);
        (sk, blades, v.wide)
    } else {
        let v = pine(variant);
        let sk = pine_skeleton(&mut rng, &v);
        let blades = pine_blades(&mut rng, &sk, &v);
        (sk, blades, 0.2)
    };
    normalise(&mut sk, &mut blades, CROWN_R[species] as f32);
    let blades = ordered(&mut rng, &blades, CROWN_BASE[species] as f32);
    let leaves = leaf_mesh(&blades, &sk, species, wide);
    let bark = if species == BROAD {
        [
            bark_mesh(&sk, [10, 6, 3, 3], [14, 8, 4, 1]),
            bark_mesh(&sk, [8, 4, 3, 0], [8, 5, 1, 1]),
            bark_mesh(&sk, [5, 0, 0, 0], [5, 1, 1, 1]),
        ]
    } else {
        [
            bark_mesh(&sk, [10, 3, 3, 0], [14, 5, 1, 1]),
            bark_mesh(&sk, [6, 3, 0, 0], [8, 1, 1, 1]),
            bark_mesh(&sk, [5, 0, 0, 0], [5, 1, 1, 1]),
        ]
    };
    TreeMesh { bark: bark, leaves: leaves }
}
