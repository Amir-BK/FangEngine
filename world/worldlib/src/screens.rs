// screens - what stops nobody but hides the view: the plates of signs, and what stands out from a house (the band over a shop, an awning,
// the eaves). A sign's obstacle is its thin post, and a house's is its walls, so the cameras asked nothing of these and stood behind them,
// or in them. A chunk keeps their broad triangles from its mesh as it is built: what is not drawn any more is not in the way either.

use fang::batch::Batch;
use worldgen::civic::FUEL;

use crate::housewalk::to_local;
use crate::town::HouseSpec;
use crate::world::World;

const BROAD: f64 = 7.0; // game units: posts and rails are narrower, and one sees past them, but
const NARROW: f64 = 2.5; // not when they are
const CLOSE: f64 = 30.0; // so near before the camera
const LOW: f64 = 34.0; // above a house's floor: steps and kerbs are below every camera
const PUMPS: f64 = 70.0; // at a petrol station: its pumps are things that stand there, and stop the camera only as such
const OUT: f64 = 3.0; // of a house's walls
const ASIDE: f64 = 8.0; // beside the line, at the camera's end: half of the near plane and a little
const ABOVE: f64 = 5.0;
const GAP: f64 = 9.0; // kept before a screen

type Tri = [[f64; 3]; 3]; // game units: x, y, height

#[derive(Clone, Copy)]
pub struct Screen {
    pub t: Tri,
    pub broad: bool,
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

// The height of the triangle over its longest side.
fn breadth(t: &Tri) -> f64 {
    let (e, f, g) = (sub(t[1], t[0]), sub(t[2], t[0]), sub(t[2], t[1]));
    let n = cross(e, f);
    dot(n, n).sqrt() / dot(e, e).max(dot(f, f)).max(dot(g, g)).sqrt().max(1.0e-6)
}

// The broad triangles of the batch from the one numbered `from` on. (ox, oy): the chunk's corner. Of a house only what stands out from it.
pub fn collect(b: &Batch, from: usize, ox: f64, oy: f64, house: Option<&HouseSpec>, out: &mut Vec<Screen>) {
    for t in from..b.colors.len() {
        let mut q = [[0.0f64; 3]; 3];
        for n in 0..3 {
            let p = b.positions[b.indices[t * 3 + n] as usize];
            q[n] = [ox + p.x as f64 * 100.0, oy + p.z as f64 * 100.0, p.y as f64 * 100.0];
        }
        if let Some(s) = house {
            let mut within = true;
            for n in 0..3 {
                let (a, f) = to_local(s, q[n][0], q[n][1]);
                within = within && (a - s.shift).abs() < s.w * 0.5 + OUT && f < s.front_b + OUT && f > s.front_b - s.d - OUT;
            }
            let low = if s.civic == FUEL { PUMPS } else { LOW };
            if within || q[0][2].max(q[1][2]).max(q[2][2]) < s.base + low {
                continue;
            }
        }
        let wide = breadth(&q);
        if wide > NARROW {
            out.push(Screen { t: q, broad: wide > BROAD });
        }
    }
}

// Where the line from p along d (to p + d: 1) meets the triangle.
fn meets(p: [f64; 3], d: [f64; 3], t: &Tri) -> Option<f64> {
    let (e, f) = (sub(t[1], t[0]), sub(t[2], t[0]));
    let h = cross(d, f);
    let a = dot(e, h);
    if a.abs() < 1.0e-9 {
        return None;
    }
    let s = sub(p, t[0]);
    let u = dot(s, h) / a;
    let q = cross(s, e);
    let v = dot(d, q) / a;
    let r = dot(f, q) / a;
    if u < 0.0 || v < 0.0 || u + v > 1.0 || r <= 0.0 || r > 1.0 { None } else { Some(r) }
}

impl World {
    // How far a camera may go from p to q, 0 to 1, before a screen comes between it and p or into its picture's edge.
    pub fn screened(&self, p: [f64; 3], q: [f64; 3]) -> f64 {
        let d = sub(q, p);
        let flat = (d[0] * d[0] + d[1] * d[1]).sqrt();
        let len = dot(d, d).sqrt();
        if len < 1.0 {
            return 1.0;
        }
        let (rx, ry) = if flat > 0.01 { (-d[1] / flat * ASIDE, d[0] / flat * ASIDE) } else { (ASIDE, 0.0) };
        let far = 1.0 + GAP / len;
        let mut lines = [d; 5];
        for k in 1..5 {
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let up = if k < 3 { ABOVE } else { -ABOVE };
            lines[k] = [d[0] + rx * side, d[1] + ry * side, d[2] + up];
        }
        for k in 0..5 {
            lines[k] = [lines[k][0] * far, lines[k][1] * far, lines[k][2] * far];
        }
        let mut lo = [0.0f64; 3];
        let mut hi = [0.0f64; 3];
        for n in 0..3 {
            lo[n] = p[n].min(q[n]) - ASIDE - GAP;
            hi[n] = p[n].max(q[n]) + ASIDE + GAP;
        }
        let mut best = far;
        let mut narrow: Vec<f64> = Vec::new();
        let (cx, cy) = ((p[0] / 1000.0).floor() as i32, (p[1] / 1000.0).floor() as i32);
        for y in (cy - 1)..(cy + 2) {
            for x in (cx - 1)..(cx + 2) {
                let list = match self.get(x, y) {
                    Some(i) => &self.slots[i].screens,
                    None => continue,
                };
                for one in list.iter() {
                    let t = &one.t;
                    let mut clear = false;
                    for n in 0..3 {
                        clear = clear || t[0][n].min(t[1][n]).min(t[2][n]) > hi[n] || t[0][n].max(t[1][n]).max(t[2][n]) < lo[n];
                    }
                    if clear {
                        continue;
                    }
                    for k in 0..5 {
                        if let Some(r) = meets(p, lines[k], t) {
                            if one.broad {
                                best = best.min(r * far);
                            } else {
                                narrow.push(r * far);
                            }
                        }
                    }
                }
            }
        }
        // a post right before the lens: in front of it, and of the next one there
        narrow.sort_by(|a, b| b.total_cmp(a));
        for r in narrow {
            if r < best && r > best - CLOSE / len {
                best = r;
            }
        }
        (best - GAP / len).max(0.0).min(1.0)
    }
}
