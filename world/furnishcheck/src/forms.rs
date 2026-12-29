// Of the dear pieces (furniture.rs, `dear`) a chunk has the body, with rough shapes inside the goods, and what is near the camera gets the goods over
// it. This holds the two to the whole piece: seen from the room, from many sides, body and goods together must look like the whole. A rough
// shape that sticks out of its goods shows at once, and so does a side that the body left out and that one can see after all.

use fang::batch::Batch;
use fang::math::{cos, sin};
use worldgen::furnish::{kind_name, Piece, BOOKSHELF, FLOOR_LAMP, SIZES, TABLE_LAMP, TV};
use worldlib::furniture::{add_body, add_goods, add_piece, dear, Place};
use worldlib::gfx::Pal;
use worldlib::roomuse;

const PI: f64 = 3.14159265358979;
const STEP: f64 = 0.4; // game units a pixel: 1.2 cm
const DEEPER: f64 = 0.05; // a difference in depth that counts
const ALLOWED: f64 = 0.0005; // the share of the pixels that may differ
const FAR_SHARE: usize = 5; // the body has at most one of so many of the whole one's triangles, over all pieces

struct Picture {
    wide: usize, // and high
    depth: Vec<f64>,
    look: Vec<u32>, // colour and material
}

struct View {
    right: [f64; 3],
    up: [f64; 3],
    to: [f64; 3], // from the eye into the picture
}

fn dot(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

// From the front (+y of a piece that is not turned), `yaw` to the side and `pitch` from above, in degrees.
fn view(yaw: f64, pitch: f64) -> View {
    let (y, p) = ((yaw * PI / 180.0) as f32, (pitch * PI / 180.0) as f32);
    let (sy, cy, sp, cp) = (sin(y) as f64, cos(y) as f64, sin(p) as f64, cos(p) as f64);
    View { right: [-cy, 0.0, sy], up: [-sy * sp, cp, -cy * sp], to: [-sy * cp, -sp, -cy * cp] }
}

fn draw(b: &Batch, v: &View, half: f64) -> Picture {
    let n = (half * 2.0 / STEP) as usize;
    let mut p = Picture { wide: n, depth: vec![1.0e9; n * n], look: vec![0; n * n] };
    for t in 0..b.triangle_count() {
        let m = b.normals[t];
        // (the game does not draw what shows its back)
        if dot(&[m.x as f64, m.y as f64, m.z as f64], &v.to) >= 0.0 {
            continue;
        }
        let mut c = [[0.0f64; 3]; 3];
        for k in 0..3 {
            let q = b.positions[b.indices[t * 3 + k] as usize];
            let q = [q.x as f64 * 100.0, q.y as f64 * 100.0, q.z as f64 * 100.0];
            c[k] = [(dot(&q, &v.right) + half) / STEP, (dot(&q, &v.up) + half) / STEP, dot(&q, &v.to)];
        }
        let area = (c[1][0] - c[0][0]) * (c[2][1] - c[0][1]) - (c[2][0] - c[0][0]) * (c[1][1] - c[0][1]);
        if area.abs() < 1.0e-9 {
            continue;
        }
        let low = |k: usize| c[0][k].min(c[1][k]).min(c[2][k]).floor().max(0.0) as usize;
        let high = |k: usize| (c[0][k].max(c[1][k]).max(c[2][k]).ceil().max(0.0) as usize).min(n);
        let col = b.colors[t];
        let look = (col.r as u32) << 24 | (col.g as u32) << 16 | (col.b as u32) << 8 | b.mats[t] as u32;
        for y in low(1)..high(1) {
            for x in low(0)..high(0) {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let part = |i: usize, j: usize| ((c[j][0] - c[i][0]) * (py - c[i][1]) - (px - c[i][0]) * (c[j][1] - c[i][1])) / area;
                let (e0, e1, e2) = (part(1, 2), part(2, 0), part(0, 1));
                if e0 < 0.0 || e1 < 0.0 || e2 < 0.0 {
                    continue;
                }
                let d = e0 * c[0][2] + e1 * c[1][2] + e2 * c[2][2];
                if d < p.depth[y * n + x] {
                    p.depth[y * n + x] = d;
                    p.look[y * n + x] = look;
                }
            }
        }
    }
    p
}

// What one piece showed: pixels of it, those where something sticks out, those where something is missing, those of another colour.
#[derive(Clone, Copy)]
struct Found {
    all: u64,
    out: u64,
    gone: u64,
    other: u64,
}

const NOTHING: Found = Found { all: 0, out: 0, gone: 0, other: 0 };

// What differs is counted where it is at least two pixels wide and high: books stand a millimetre apart, and through such a gap one sees now and then
// the rough shape and not the wood behind. `low`: heights under it are left out (from below, the piece's underside, which stands on the floor).
fn compare(whole: &Picture, both: &Picture, v: &View, half: f64, low: f64, f: &mut Found) {
    let n = whole.wide;
    let mut what = vec![0u8; n * n];
    for i in 0..n * n {
        let (a, b) = (whole.depth[i], both.depth[i]);
        if a > 1.0e8 && b > 1.0e8 {
            continue;
        }
        f.all += 1;
        let (x, y) = (((i % n) as f64 + 0.5) * STEP - half, ((i / n) as f64 + 0.5) * STEP - half);
        if x * v.right[1] + y * v.up[1] + a.min(b) * v.to[1] < low {
            continue;
        }
        what[i] = if b < a - DEEPER { 1 } else if b > a + DEEPER { 2 } else if whole.look[i] != both.look[i] { 3 } else { 0 };
    }
    for y in 0..n - 1 {
        for x in 0..n - 1 {
            let at = y * n + x;
            let k = what[at];
            if k != 0 && what[at + 1] != 0 && what[at + n] != 0 && what[at + n + 1] != 0 {
                match k {
                    1 => f.out += 1,
                    2 => f.gone += 1,
                    _ => f.other += 1,
                }
            }
        }
    }
}

// Every dear kind in every size it comes in, for every use of a room, in several houses' colours. True if all are right.
pub fn run() -> bool {
    let mut pal = Pal::new();
    pal.dress(true);
    let mut views: Vec<View> = Vec::new();
    for yaw in [-150.0, -65.0, -25.0, 0.0, 40.0, 115.0, 180.0] {
        for pitch in [4.0, 30.0] {
            views.push(view(yaw, pitch));
        }
    }
    views.push(view(15.0, -12.0));
    let mut good = true;
    let (mut sum_whole, mut sum_body) = (0usize, 0usize);
    for kind in [BOOKSHELF, TV, TABLE_LAMP, FLOOR_LAMP] {
        let mut sizes: Vec<(f64, f64, f64)> = SIZES.iter().filter(|s| s.0 == kind).map(|s| (s.1, s.2, s.3)).collect();
        if kind == BOOKSHELF {
            sizes.push((60.0, 14.0, 60.0)); // the bunker's
            sizes.push((70.0, 14.0, 60.0));
        }
        let uses = if kind == BOOKSHELF { roomuse::VESTRY + 1 } else { 1 };
        for used in 0..uses {
            let mut f = NOTHING;
            let mut worst = (0.0f64, String::new());
            let (mut whole, mut body, mut goods, mut most_body, mut most_goods) = (0usize, 0usize, 0usize, 0usize, 0usize);
            for (n, &(w, d, h)) in sizes.iter().enumerate() {
                for look in 0..6u32 {
                    let p = Piece { kind: kind, floor: 0, room: 0, x: 0.0, y: 0.0, hx: w * 0.5, hy: d * 0.5, base: 0.0, height: h, turn: 0, blocks: true, house: look * 5 + 1, tint: look * 977 + n as u32 * 31 + used as u32, state: 0 };
                    let at = Place { used: used, ..Place::flat() };
                    let (mut a, mut b) = (Batch::new(), Batch::new());
                    add_piece(&mut a, &p, &at, &pal);
                    add_body(&mut b, &p, &at, &pal, false);
                    let bare = b.triangle_count();
                    add_goods(&mut b, &p, &at, &pal);
                    let more = b.triangle_count() - bare;
                    whole += a.triangle_count();
                    body += bare;
                    goods += more;
                    most_body = most_body.max(bare);
                    most_goods = most_goods.max(more);
                    let mut one = NOTHING;
                    for v in views.iter() {
                        let half = ((w * w + d * d + h * h).sqrt() + 4.0).max(h * 1.2 + d);
                        compare(&draw(&a, v, half), &draw(&b, v, half), v, half, if v.to[1] > 0.0 { 1.7 } else { -1.0e9 }, &mut one);
                    }
                    let bad = (one.out + one.gone + one.other) as f64 / one.all.max(1) as f64;
                    if bad > worst.0 {
                        worst = (bad, format!("{}x{}x{} look {}: {} stick out, {} missing, {} of another colour, of {}", w, d, h, look, one.out, one.gone, one.other, one.all));
                    }
                    f.all += one.all;
                }
            }
            let ok = worst.0 <= ALLOWED && f.all > 0 && dear(kind, &pal) && goods > 0;
            good &= ok;
            sum_whole += whole;
            sum_body += body;
            let count = sizes.len() * 6;
            println!("{} {} used {}: {} triangles whole, {} in a chunk ({} at most), {} near the camera ({} at most); worst {:.3}%{}{}", if ok { "PASS" } else { "FAIL" }, kind_name(kind), used, whole / count, body / count, most_body, goods / count, most_goods, worst.0 * 100.0, if worst.0 > 0.0 { ": " } else { "" }, worst.1);
        }
    }
    let ok = sum_body * FAR_SHARE <= sum_whole;
    println!("{} a chunk has {} of {} triangles (one of {} at most)", if ok { "PASS" } else { "FAIL" }, sum_body, sum_whole, FAR_SHARE);
    good && ok
}
