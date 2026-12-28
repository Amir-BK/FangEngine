// ways - which way a sound takes to the ear: straight, through the walls between, or round by the openings (doorways, windows, corners of houses),
// whichever is louder. Which openings see each other is found when first asked and kept, so a `Ways` belongs to the scene it was made for.

use fang::math::{atan2, exp2, PI};

use crate::scene::{between, finite};
use crate::Scene;

// How the sound arrives.
#[derive(Clone, Copy)]
pub struct Way {
    pub from: [f32; 3], // from the ear to where it seems to come from, length 1
    pub long: f32,      // metres it travels
    pub gain: f32,      // 1: as loud as in the open at `long` metres
    pub hz: f32,        // the highest pitch left
    pub direct: bool,
}

const ALL_HZ: f32 = 18000.0;
const KNOWN: usize = 1024; // openings looked at, at most
const NEAR: usize = 64; // of these, the nearest to the two
const CORNERS: usize = 5; // openings on a way, at most

// What a corner leaves, by how far the way turns there (0, 90, 150 and 180 degrees): of the strength, and the highest pitch as a power of 2.
const TURN: [f32; 4] = [0.0, 0.5 * PI, PI * 5.0 / 6.0, PI];
const TURN_GAIN: [f32; 4] = [1.0, 0.45, 0.25, 0.15];
const TURN_HZ: [f32; 4] = [14.136, 11.551, 10.229, 9.814]; // 18000, 3000, 1200 and 900 Hz

pub struct Ways {
    at: Vec<[f32; 3]>,
    sees: Vec<u8>, // for each pair of openings: 0 not yet asked, 1 yes, 2 no
}

impl Ways {
    pub fn new(scene: &Scene) -> Ways {
        let mut at: Vec<[f32; 3]> = Vec::new();
        for i in 0..scene.openings.len() {
            let p = scene.openings[i].at;
            // An opening with a wall in it (a shut door) is none.
            if at.len() < KNOWN && finite(p) && !scene.buried(p) {
                at.push(p);
            }
        }
        let n = at.len();
        Ways { at, sees: vec![0u8; n * n] }
    }

    fn pair(&mut self, scene: &Scene, i: usize, j: usize) -> bool {
        let n = self.at.len();
        let (a, b) = (i.min(j), i.max(j));
        let c = a * n + b;
        if self.sees[c] == 0 {
            self.sees[c] = if scene.blocked(self.at[a], self.at[b]) { 2 } else { 1 };
        }
        self.sees[c] == 1
    }

    // The shortest way from the ear to the source over the openings: the places it goes by, from the ear's side on.
    fn round(&mut self, scene: &Scene, ear: [f32; 3], source: [f32; 3]) -> Vec<[f32; 3]> {
        // The nearest to the two (by the way over each), equals in the order they are listed.
        let mut near: Vec<(f32, usize)> = Vec::new();
        for i in 0..self.at.len() {
            let d = distance(ear, self.at[i]) + distance(self.at[i], source);
            if near.len() == NEAR && !(d < near[NEAR - 1].0) {
                continue;
            }
            let mut k = near.len();
            while k > 0 && d < near[k - 1].0 {
                k -= 1;
            }
            near.insert(k, (d, i));
            if near.len() > NEAR {
                near.pop();
            }
        }
        let n = near.len();
        let none = 1.0e30f32;
        // long[k][i]: the shortest way from the ear to opening i that goes by k openings before it.
        let mut long = vec![none; CORNERS * n];
        let mut back = vec![0usize; CORNERS * n];
        let mut out = vec![none; n]; // from opening i on to the source, if it sees it
        for i in 0..n {
            let p = self.at[near[i].1];
            if !scene.blocked(ear, p) {
                long[i] = distance(ear, p);
            }
            if !scene.blocked(source, p) {
                out[i] = distance(p, source);
            }
        }
        let mut best = none;
        let mut last = (0usize, 0usize);
        for k in 0..CORNERS {
            if k > 0 {
                for i in 0..n {
                    for j in 0..n {
                        let before = long[(k - 1) * n + j];
                        if j == i || !(before < best) {
                            continue;
                        }
                        let d = before + distance(self.at[near[j].1], self.at[near[i].1]);
                        if d < long[k * n + i] && d < best && self.pair(scene, near[j].1, near[i].1) {
                            long[k * n + i] = d;
                            back[k * n + i] = j;
                        }
                    }
                }
            }
            for i in 0..n {
                let d = long[k * n + i] + out[i];
                if d < best {
                    best = d;
                    last = (k, i);
                }
            }
        }
        let mut way: Vec<[f32; 3]> = Vec::new();
        if best < none {
            let (mut k, mut i) = last;
            loop {
                way.push(self.at[near[i].1]);
                if k == 0 {
                    break;
                }
                i = back[k * n + i];
                k -= 1;
            }
            way.reverse();
        }
        way
    }

    pub fn find(&mut self, scene: &Scene, ear: [f32; 3], source: [f32; 3]) -> Way {
        let nothing = Way { from: [1.0, 0.0, 0.0], long: 1.0, gain: 0.0, hz: ALL_HZ, direct: false };
        if !(finite(ear) && finite(source)) {
            return nothing;
        }
        let (dir, dist) = match between(ear, source) {
            Some(v) => v,
            None => return Way { from: [1.0, 0.0, 0.0], long: 0.0, gain: 1.0, hz: ALL_HZ, direct: true },
        };
        if !scene.blocked(ear, source) {
            return Way { from: dir, long: dist, gain: 1.0, hz: ALL_HZ, direct: true };
        }
        let (gain, hz) = scene.through(ear, source);
        let straight = Way { from: dir, long: dist, gain, hz, direct: false };
        let way = self.round(scene, ear, source);
        if way.is_empty() {
            return straight;
        }
        let mut long = 0.0f32;
        let mut gain = 1.0f32;
        let mut hz = ALL_HZ;
        let mut from = [0.0f32; 3];
        let mut aimed = false;
        let mut here = ear;
        for i in 0..way.len() {
            let p = way[i];
            let next = if i + 1 < way.len() { way[i + 1] } else { source };
            long += distance(here, p);
            // An opening the ear stands in says nothing of where the sound comes from: the one after it does.
            if !aimed {
                if let Some((d, len)) = between(ear, p) {
                    from = d;
                    aimed = len > 0.3;
                }
            }
            if let (Some((a, _)), Some((b, _))) = (between(here, p), between(p, next)) {
                let c = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
                let turned = atan2((c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt(), a[0] * b[0] + a[1] * b[1] + a[2] * b[2]);
                let (g, h) = corner(turned);
                gain *= g;
                hz = hz.min(h);
            }
            here = p;
        }
        long += distance(here, source);
        if !aimed {
            if let Some((d, _)) = between(ear, source) {
                from = d;
            }
        }
        if gain / long > straight.gain / straight.long {
            Way { from, long, gain, hz, direct: false }
        } else {
            straight
        }
    }
}

fn corner(turned: f32) -> (f32, f32) {
    let mut k = 0;
    while k < 2 && turned > TURN[k + 1] {
        k += 1;
    }
    let t = ((turned - TURN[k]) / (TURN[k + 1] - TURN[k])).max(0.0).min(1.0);
    let gain = TURN_GAIN[k] + (TURN_GAIN[k + 1] - TURN_GAIN[k]) * t;
    let hz = exp2(TURN_HZ[k] + (TURN_HZ[k + 1] - TURN_HZ[k]) * t).min(ALL_HZ);
    (gain, hz)
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let v = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}
