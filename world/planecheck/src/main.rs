// planecheck - no two faces that look different may lie in one plane: the depth test then picks one of them by rounding, and which one changes
// with where the eye is (they flicker, or one spot of a road shows another surface from every side).
//   furniture  every size of every kind furnish.rs has, shut, hollow and with its fronts drawn, in the plain and in the richer look: no such
//              pair within GAP_PIECE
//   chunks     lattice and organic towns, an island town with its roads, and junctions outside the towns: the surfaces of the roads (asphalt, kerbs, gravel, paint) and the
//              houses with their rooms, and all that stands there from outside (as below). No such pair within GAP_ROAD, however the roads
//              meet, but for sides that cross (BAND)
//   town-N     the same for the Nth town of the island, for a look at more kinds of things than those few have; not in the default run
//   power      the grid's pylons, poles and yards from outside (worldlib's powerline.rs): every kind and fate made by hand, at all three levels of
//              detail, and the island's own first yard and stands
//   lift       the dead cable car's stations, towers and cabins from outside: everything there but the ground and what grows. Where one of the two lies
//              inside another body nobody sees it, and it does not count
//   outsides   the same for the island's other places (worldlib's landmarks.rs) and the ski lodge, their houses first shut and then opened, with
//              their rooms
// Faces of the same material and colour are left out (nobody can tell them apart), and so are road surfaces that draw the same there.
// Build: bash tools/wsl.sh tools/check-planes.sh. `planecheck list` prints every pair of the chunks and not only the worst of a kind;
// names (furniture, lattice, ...) check only those parts. `worked`: the houses as survival has them, with doors that are shut and furniture
// that is hollow; without it the doors stand open for good.
use fang::batch::Batch;
use worldlib::mats::{MAT_FOLIAGE, MAT_GRASS, MAT_GROUND, MAT_INDOOR, MAT_KERB, MAT_LEAF, MAT_PAINT, MAT_STREET, MAT_VERGE, MAT_WATER};
use worldgen::civic::{BUNKER_SHED, LODGE};
use worldgen::furnish::{Piece, KINDS, OF_SEED, SIZES};
use worldgen::places::{Spot, FERRY, FISHERS, PARK_FROM, PARK_HALF, PORT, TOWER_YARD};
use worldlib::furniture::{add_fronts, add_hollow, add_piece, has_looks, opens, Place};
use worldlib::game::SEEDS;
use worldlib::gfx::Pal;
use worldlib::world::World;

const GAP_PIECE: f64 = 0.04; // game units
const GAP_ROAD: f64 = 0.10;
// Faces that pass through each other (the falling sides of two loose roads) meet in a line that stays where it is. They may, where the band
// along it in which they are within TIE is no wider than BAND; flatter than that they count like any others.
const TIE: f64 = 0.045;
const BAND: f64 = 8.0;
const AREA_PIECE: f64 = 0.05; // square units that must overlap
const AREA_ROAD: f64 = 4.0;
const AREA_OUTSIDE: f64 = 3.0;
const AREA_ROOM: f64 = 3.0; // (the knob of an open door may touch the leaf of another)

struct Tri {
    p: [[f64; 3]; 3], // x, height, y in game units
    n: [f64; 3],
    d: f64,
    t: usize, // its number in the batch
}

// Two faces that share a plane over some area.
struct Clash {
    a: usize,
    b: usize,
    area: f64,
    gap: f64,
    at: [f64; 3],
    round: Vec<[f64; 3]>, // points of the area, off its middle
}

// FANG_DECAY=0 to 100: the houses as well kept as that says (worldlib's upkeep.rs)
fn decay() -> u8 {
    std::env::var("FANG_DECAY").ok().and_then(|v| v.trim().parse::<u8>().ok()).unwrap_or(100)
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn tri_of(b: &Batch, t: usize) -> Option<Tri> {
    let mut p = [[0.0f64; 3]; 3];
    for k in 0..3 {
        let v = b.positions[b.indices[t * 3 + k] as usize];
        p[k] = [v.x as f64 * 100.0, v.y as f64 * 100.0, v.z as f64 * 100.0];
    }
    let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
    let v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
    let c = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let l = dot(c, c).sqrt();
    if l < 1.0e-3 {
        return None;
    }
    let n = [c[0] / l, c[1] / l, c[2] / l];
    Some(Tri { p: p, n: n, d: dot(n, p[0]), t: t })
}

// Where two triangles lie over each other: the area, its middle, and how far apart they are there. They must face the same way.
fn over(a: &Tri, b: &Tri, gap: f64) -> Option<(f64, f64, [f64; 3], Vec<[f64; 3]>)> {
    // (roads bend with the ground: faces a little apart in slope still count, by their distance where they overlap)
    if dot(a.n, b.n) < 0.9995 {
        return None;
    }
    let m = if a.n[1].abs() > 0.6 { 1 } else if a.n[0].abs() > 0.6 { 0 } else { 2 };
    let (i, j) = ((m + 1) % 3, (m + 2) % 3);
    let mut poly: Vec<[f64; 2]> = a.p.iter().map(|q| [q[i], q[j]]).collect();
    let q: Vec<[f64; 2]> = b.p.iter().map(|q| [q[i], q[j]]).collect();
    let turn = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[1][1] - q[0][1]) * (q[2][0] - q[0][0]);
    let s = if turn > 0.0 { 1.0 } else { -1.0 };
    for e in 0..3 {
        let (c, d) = (q[e], q[(e + 1) % 3]);
        let side = |p: [f64; 2]| s * ((d[0] - c[0]) * (p[1] - c[1]) - (d[1] - c[1]) * (p[0] - c[0]));
        let mut out: Vec<[f64; 2]> = Vec::new();
        for k in 0..poly.len() {
            let (v, w) = (poly[k], poly[(k + 1) % poly.len()]);
            let (sv, sw) = (side(v), side(w));
            if sv >= 0.0 {
                out.push(v);
            }
            if (sv > 0.0 && sw < 0.0) || (sv < 0.0 && sw > 0.0) {
                let t = sv / (sv - sw);
                out.push([v[0] + (w[0] - v[0]) * t, v[1] + (w[1] - v[1]) * t]);
            }
        }
        poly = out;
        if poly.len() < 3 {
            return None;
        }
    }
    // only where they are within the gap
    let apart = |q: [f64; 2]| {
        let mut at = [0.0; 3];
        at[i] = q[0];
        at[j] = q[1];
        at[m] = (a.d - a.n[i] * q[0] - a.n[j] * q[1]) / a.n[m];
        dot(b.n, at) - b.d
    };
    let across = (1.0 - dot(a.n, b.n) * dot(a.n, b.n)).max(0.0).sqrt();
    if 2.0 * TIE <= across * BAND && poly.iter().any(|q| apart(*q) > 0.0) && poly.iter().any(|q| apart(*q) < 0.0) {
        return None;
    }
    for s in [1.0, -1.0] {
        let mut out: Vec<[f64; 2]> = Vec::new();
        for k in 0..poly.len() {
            let (v, w) = (poly[k], poly[(k + 1) % poly.len()]);
            let (sv, sw) = (gap - s * apart(v), gap - s * apart(w));
            if sv >= 0.0 {
                out.push(v);
            }
            if (sv > 0.0 && sw < 0.0) || (sv < 0.0 && sw > 0.0) {
                let t = sv / (sv - sw);
                out.push([v[0] + (w[0] - v[0]) * t, v[1] + (w[1] - v[1]) * t]);
            }
        }
        poly = out;
        if poly.len() < 3 {
            return None;
        }
    }
    let (mut area, mut cx, mut cy) = (0.0, 0.0, 0.0);
    for k in 1..poly.len() - 1 {
        let t = 0.5 * ((poly[k][0] - poly[0][0]) * (poly[k + 1][1] - poly[0][1]) - (poly[k][1] - poly[0][1]) * (poly[k + 1][0] - poly[0][0])).abs();
        area += t;
        cx += t * (poly[0][0] + poly[k][0] + poly[k + 1][0]) / 3.0;
        cy += t * (poly[0][1] + poly[k][1] + poly[k + 1][1]) / 3.0;
    }
    if area < 1.0e-6 {
        return None;
    }
    let on = |u: f64, v: f64| {
        let mut at = [0.0; 3];
        at[i] = u;
        at[j] = v;
        at[m] = (a.d - a.n[i] * u - a.n[j] * v) / a.n[m];
        at
    };
    let (cx, cy) = (cx / area, cy / area);
    let at = on(cx, cy);
    let gap = (dot(b.n, at) - b.d).abs();
    let round = poly.iter().map(|q| on(cx + (q[0] - cx) * 0.8, cy + (q[1] - cy) * 0.8)).collect();
    Some((area / a.n[m].abs(), gap, at, round))
}

// The first face that the ray from `from` along `way` meets: how many times `way` it is away, and whether its back is turned.
fn first_hit(b: &Batch, from: [f64; 3], way: [f64; 3]) -> Option<(f64, bool)> {
    let mut first: Option<(f64, bool)> = None;
    for t in 0..b.colors.len() {
        let p = |i: usize| {
            let v = b.positions[b.indices[t * 3 + i] as usize];
            [v.x as f64 * 100.0 - from[0], v.y as f64 * 100.0 - from[1], v.z as f64 * 100.0 - from[2]]
        };
        let m = [b.normals[t].x as f64, b.normals[t].y as f64, b.normals[t].z as f64];
        let along = dot(m, way);
        let c = [p(0), p(1), p(2)];
        let s = dot(m, c[0]) / along;
        if along.abs() < 1.0e-6 || s <= 0.0 || first.map_or(false, |f| s >= f.0) {
            continue;
        }
        let q = [way[0] * s, way[1] * s, way[2] * s];
        let mut sides = [0.0; 3];
        for e in 0..3 {
            let (u, v) = (c[e], c[(e + 1) % 3]);
            let (g, h) = ([v[0] - u[0], v[1] - u[1], v[2] - u[2]], [q[0] - u[0], q[1] - u[1], q[2] - u[2]]);
            sides[e] = dot(m, [g[1] * h[2] - g[2] * h[1], g[2] * h[0] - g[0] * h[2], g[0] * h[1] - g[1] * h[0]]);
        }
        if sides.iter().all(|v| *v >= 0.0) || sides.iter().all(|v| *v <= 0.0) {
            first = Some((s, along > 0.0));
        }
    }
    first
}

// Whether a face that looks up passes through `at`: what stands there stands on a floor.
fn floor_at(b: &Batch, at: [f64; 3]) -> bool {
    let above = [at[0], at[1] + 0.1, at[2]];
    (0..b.colors.len()).any(|t| {
        let n = b.normals[t];
        n.y > 0.9 && tri_of(b, t).map_or(false, |q| {
            let h = (q.d - q.n[0] * at[0] - q.n[2] * at[2]) / q.n[1];
            let side = |i: usize, j: usize| (q.p[j][0] - q.p[i][0]) * (at[2] - q.p[i][2]) - (q.p[j][2] - q.p[i][2]) * (at[0] - q.p[i][0]);
            let s = [side(0, 1), side(1, 2), side(2, 0)];
            (h - above[1]).abs() < 0.2 && (s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0))
        })
    })
}

// Whether no eye gets to where it could see a face at `at`: it is under the ground, or an underside closer to it than LOW, or inside a body or
// a shut house, or an underside that lies on a floor. From outside one never sees the back of a face, from inside mostly (but not downwards: a shut house has no floor).
fn buried(b: &Batch, face: usize, at: [f64; 3]) -> bool {
    const LOW: f64 = 20.0;
    let n = b.normals[face];
    let n = [n.x as f64, n.y as f64, n.z as f64];
    let from = [at[0] + n[0] * 0.3, at[1] + n[1] * 0.3, at[2] + n[2] * 0.3];
    if n[1] < -0.7 && floor_at(b, at) {
        return true;
    }
    match first_hit(b, from, [0.0013, -1.0, 0.0017]) {
        None => return true,
        Some((far, _)) => {
            if n[1] < -0.7 && far < LOW {
                return true;
            }
        }
    }
    let (mut rays, mut backs) = (0, 0);
    for k in 0..27 {
        let way = [(k % 3) as f64 - 1.03, (k / 3 % 3) as f64 - 0.96, (k / 9) as f64 - 1.01];
        if dot(way, n) < 0.3 || (way[1] < -0.5 && n[1] > -0.7) {
            continue;
        }
        rays += 1;
        backs += match first_hit(b, from, way) {
            Some((_, true)) => 1,
            _ => 0,
        };
    }
    backs * 4 > rays
}

// The road data (or colour) of triangle t at a point: what the shader sees there.
fn seen_at(b: &Batch, t: usize, at: [f64; 3]) -> [f64; 6] {
    let i = [b.indices[t * 3] as usize, b.indices[t * 3 + 1] as usize, b.indices[t * 3 + 2] as usize];
    let c = b.colors[t];
    if i.iter().any(|&k| k >= b.smooth_colors.len() || k >= b.smooth_normals.len()) {
        return [c.r as f64, c.g as f64, c.b as f64, 0.0, 0.0, 0.0];
    }
    // seen along the axis the triangle faces most (the face under a kerb is upright)
    let n = b.normals[t];
    let m = if n.y.abs() > 0.6 { 1 } else if n.x.abs() > 0.6 { 0 } else { 2 };
    let (u, v) = ((m + 1) % 3, (m + 2) % 3);
    let p: Vec<(f64, f64)> = i.iter().map(|&k| [b.positions[k].x as f64 * 100.0, b.positions[k].y as f64 * 100.0, b.positions[k].z as f64 * 100.0]).map(|q| (q[u], q[v])).collect();
    let q = (at[u], at[v]);
    let det = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[1].1 - p[0].1) * (p[2].0 - p[0].0);
    let w1 = ((q.0 - p[0].0) * (p[2].1 - p[0].1) - (q.1 - p[0].1) * (p[2].0 - p[0].0)) / det;
    let w2 = ((p[1].0 - p[0].0) * (q.1 - p[0].1) - (p[1].1 - p[0].1) * (q.0 - p[0].0)) / det;
    let w = [1.0 - w1 - w2, w1, w2];
    let mut out = [0.0; 6];
    for k in 0..3 {
        let (c, n) = (b.smooth_colors[i[k]], b.smooth_normals[i[k]]);
        let v = [c.r as f64, c.g as f64, c.b as f64, n.x as f64 * 127.0, n.y as f64 * 127.0, n.z as f64 * 127.0];
        for q in 0..6 {
            out[q] += v[q] * w[k];
        }
    }
    out
}

fn alike(b: &Batch, s: usize, t: usize, at: [f64; 3]) -> bool {
    if b.mats[s] != b.mats[t] {
        return false;
    }
    let (p, q) = (seen_at(b, s, at), seen_at(b, t, at));
    // steps of 255 (127 for the last three) that nobody sees; gravel is drawn from the place alone and only fades with its data
    let step = if b.mats[s] == MAT_VERGE || b.mats[s] == MAT_KERB && b.normals[s].y.abs() < 0.5 { 8.0 } else { 3.0 };
    (0..6).all(|k| (p[k] - q[k]).abs() < step)
}

// All pairs among the triangles that `take` lets in.
fn clashes(b: &Batch, first: usize, gap: f64, least: f64, take: &dyn Fn(u8) -> bool) -> Vec<Clash> {
    const CELL: f64 = 50.0;
    let mut tris: Vec<Tri> = Vec::new();
    for t in first..b.colors.len() {
        if take(b.mats[t]) {
            if let Some(v) = tri_of(b, t) {
                tris.push(v);
            }
        }
    }
    let mut cells: std::collections::HashMap<(i32, i32), Vec<usize>> = std::collections::HashMap::new();
    let span = |t: &Tri, k: usize| {
        let lo = t.p[0][k].min(t.p[1][k]).min(t.p[2][k]);
        let hi = t.p[0][k].max(t.p[1][k]).max(t.p[2][k]);
        (((lo - 0.1) / CELL).floor() as i32, ((hi + 0.1) / CELL).floor() as i32)
    };
    for k in 0..tris.len() {
        let (x0, x1) = span(&tris[k], 0);
        let (y0, y1) = span(&tris[k], 2);
        for y in y0..y1 + 1 {
            for x in x0..x1 + 1 {
                cells.entry((x, y)).or_default().push(k);
            }
        }
    }
    let mut out: Vec<Clash> = Vec::new();
    for (cell, list) in cells.iter() {
        for i in 0..list.len() {
            for j in i + 1..list.len() {
                let (s, t) = (&tris[list[i]], &tris[list[j]]);
                // a pair is looked at in the first cell both are in
                if (span(s, 0).0.max(span(t, 0).0), span(s, 2).0.max(span(t, 2).0)) != *cell {
                    continue;
                }
                if let Some((area, apart, at, round)) = over(s, t, gap) {
                    if area >= least && !alike(b, s.t, t.t, at) {
                        out.push(Clash { a: s.t, b: t.t, area: area, gap: apart, at: at, round: round });
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| (a.a, a.b).cmp(&(b.a, b.b)));
    out
}

fn piece(kind: u8, w: f64, d: f64, h: f64, house: u32, tint: u32) -> Piece {
    Piece { kind: kind, floor: 0, room: 0, x: 0.0, y: 0.0, hx: w * 0.5, hy: d * 0.5, base: 40.0, height: h, turn: 0, blocks: true, house: house, tint: tint, state: OF_SEED }
}

// Every mesh with `houses` sets of house colours, and `tints` looks of each for the kinds whose look shows.
fn furniture(pal: &Pal, look: &str, houses: u32, tints: u32) -> usize {
    let mut bad = 0;
    let mut kinds = [(0usize, 0usize); KINDS];
    for n in 0..SIZES.len() {
        let (kind, w, d, h) = SIZES[n];
        let looks = if has_looks(kind) { tints } else { 1 };
        for n in 0..houses * looks {
            let (house, tint) = (n / looks, n % looks);
            for form in 0..4 {
                if form > 0 && !opens(kind) {
                    continue;
                }
                let p = piece(kind, w, d, h, house, if looks > 1 { tint } else { house * 7 + 1 });
                let mut b = Batch::new();
                if form == 0 {
                    add_piece(&mut b, &p, &Place::flat(), pal);
                } else {
                    add_hollow(&mut b, &p, &Place::flat(), pal);
                    add_fronts(&mut b, &p, &Place::flat(), pal, (form - 1) as f64 * 0.5, 0);
                }
                let list = clashes(&b, 0, GAP_PIECE, AREA_PIECE, &|_| true);
                kinds[kind as usize].0 += 1;
                if !list.is_empty() {
                    kinds[kind as usize].1 += 1;
                }
                if n == 0 || (!list.is_empty() && kinds[kind as usize].1 == 1) {
                    for c in list.iter() {
                        let (p, q) = (b.colors[c.a], b.colors[c.b]);
                        println!("  {} {}x{}x{} form {}: {:.2} square units at u {:.1} h {:.1} v {:.1}, {:.3} apart, #{:02x}{:02x}{:02x} and #{:02x}{:02x}{:02x}", worldgen::furnish::kind_name(kind), w, d, h, form, c.area, c.at[0], c.at[1] - 40.0, c.at[2], c.gap, p.r, p.g, p.b, q.r, q.g, q.b);
                    }
                }
            }
        }
    }
    for k in 0..KINDS {
        let ok = kinds[k].1 == 0;
        bad += if ok { 0 } else { 1 };
        println!("{} furniture{}.{} no two different faces in one plane: {} of {} meshes have some", if ok { "PASS" } else { "FAIL" }, look, worldgen::furnish::kind_name(k as u8), kinds[k].1, kinds[k].0);
    }
    bad
}

fn name(m: u8) -> String {
    match m {
        MAT_STREET => "street".to_string(),
        MAT_KERB => "kerb".to_string(),
        MAT_VERGE => "verge".to_string(),
        MAT_PAINT => "paint".to_string(),
        _ => format!("mat{}", m),
    }
}

// Builds the rooms of the houses round a chunk, as the game does for who stands there.
fn open_houses(w: &mut World, cx: i32, cy: i32) {
    let (mut idle, mut rounds) = (0, 0);
    while idle < 3 && rounds < 20000 {
        rounds += 1;
        let made = w.plans_made;
        w.prefetch_house(cx, cy);
        let built = w.build_next(cx, cy);
        idle = if built || w.plans_made != made || w.plans.iter().any(|p| !p.ready()) { 0 } else { idle + 1 };
    }
}

// Everything that is neither the ground, a road nor grown.
fn made(m: u8) -> bool {
    !(m == MAT_GROUND || m == MAT_FOLIAGE || m == MAT_LEAF || m == MAT_GRASS || m == MAT_WATER || m == MAT_STREET || m == MAT_KERB || m == MAT_VERGE || m == MAT_PAINT)
}

// The pairs of a chunk that somebody can see.
fn seen(b: &Batch) -> Vec<Clash> {
    let mut found = clashes(b, 0, GAP_PIECE, AREA_OUTSIDE, &made);
    found.retain(|f| !(buried(b, f.a, f.at) && f.round.iter().all(|q| buried(b, f.a, *q))));
    found
}

// (the open houses `open`, to say in which one a pair is: its lot's code, then from its left end, from its back wall and over its floor)
fn tell(b: &Batch, f: &Clash, what: &str, cx: i32, cy: i32, open: &Vec<worldlib::housewalk::HouseWalk>) {
    let (p, q, n) = (b.colors[f.a], b.colors[f.b], b.normals[f.a]);
    println!("  {}: {:.1} square units at {:.0},{:.0} height {:.1}, facing {:.2} {:.2} {:.2}, {:.3} apart: {} #{:02x}{:02x}{:02x} and {} #{:02x}{:02x}{:02x}", what, f.area, cx as f64 * 1000.0 + f.at[0], cy as f64 * 1000.0 + f.at[2], f.at[1], n.x, n.y, n.z, f.gap, name(b.mats[f.a]), p.r, p.g, p.b, name(b.mats[f.b]), q.r, q.g, q.b);
    for h in open.iter() {
        let (a, o) = worldlib::housewalk::to_local(&h.spec, cx as f64 * 1000.0 + f.at[0], cy as f64 * 1000.0 + f.at[2]);
        if a > h.a0 - 1.0 && a < h.a1 + 1.0 && o > h.f0 - 1.0 && o < h.f1 + 1.0 {
            println!("    in the house of code {}: {:.1} from its left end, {:.1} from its back, {:.1} over its floor", h.spec.civic, a - h.a0, o - h.f0, f.at[1] - h.floor_z(0));
        }
    }
}

fn chunks(what: &str, x: f64, y: f64, organic: bool, island: bool, reach: i32, list_all: bool, worked: bool) -> usize {
    let mut w = World::with_max(SEEDS[0], reach + 3);
    w.doors.worked = worked;
    if island {
        w.set_relief(true);
        w.set_island(worldgen::island::DEFAULT_RADIUS);
        w.set_roads(true);
    }
    w.set_organic(organic);
    w.set_rich(true);
    w.set_decay(decay());
    w.set_houses(true);
    w.radius = reach;
    let (cx, cy) = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
    w.stream(cx, cy, reach, 0);
    open_houses(&mut w, cx, cy);
    let road = |m: u8| m == MAT_STREET || m == MAT_KERB || m == MAT_VERGE || m == MAT_PAINT;
    let mut bad = 0;
    for part in 0..2 {
        let mut kinds: Vec<(String, usize, f64, f64, String)> = Vec::new();
        let mut faces = 0usize;
        for dy in -reach..reach + 1 {
            for dx in -reach..reach + 1 {
                let c = match w.get(cx + dx, cy + dy) {
                    Some(i) => &w.slots[i],
                    None => continue,
                };
                let b = &c.land;
                let take = |m: u8| if part == 0 { road(m) } else { m & MAT_INDOOR != 0 };
                faces += b.mats.iter().filter(|m| take(**m)).count();
                let found = if part == 0 { clashes(b, 0, GAP_ROAD, AREA_ROAD, &take) } else { clashes(b, 0, GAP_PIECE, AREA_ROOM, &take) };
                for f in found.iter() {
                    let (m, n) = (b.mats[f.a].min(b.mats[f.b]), b.mats[f.a].max(b.mats[f.b]));
                    let key = format!("{}-{}", name(m), name(n));
                    let place = format!("{:.0},{:.0} height {:.0}", c.cx as f64 * 1000.0 + f.at[0], c.cy as f64 * 1000.0 + f.at[2], f.at[1]);
                    if list_all {
                        println!("  {} {} {:.1} square units, {:.3} apart, at {}: {:?} {:?}", what, key, f.area, f.gap, place, seen_at(b, f.a, f.at).map(|v| v.round()), seen_at(b, f.b, f.at).map(|v| v.round()));
                    }
                    match kinds.iter_mut().find(|k| k.0 == key) {
                        Some(k) => {
                            k.1 += 1;
                            k.2 += f.area;
                            if f.area > k.3 {
                                k.3 = f.area;
                                k.4 = place;
                            }
                        }
                        None => kinds.push((key, 1, f.area, f.area, place)),
                    }
                }
            }
        }
        for k in kinds.iter() {
            println!("  {}: {} pairs of {}, {:.0} square units, the largest at {}", what, k.1, k.0, k.2, k.4);
        }
        let ok = kinds.is_empty() && (faces > 0 || part == 1);
        bad += if ok { 0 } else { 1 };
        println!("{} {}.{} no two different faces in one plane, of {}", if ok { "PASS" } else { "FAIL" }, what, if part == 0 { "roads" } else { "rooms" }, faces);
    }
    // what stands there, from outside: the houses in the middle opened, those at the edge shut
    let (mut faces, mut pairs, mut area) = (0usize, 0usize, 0.0);
    let mut told: Vec<(i32, i32, [f64; 3])> = Vec::new();
    for dy in -reach..reach + 1 {
        for dx in -reach..reach + 1 {
            let c = match w.get(cx + dx, cy + dy) {
                Some(i) => &w.slots[i],
                None => continue,
            };
            faces += c.land.mats.iter().filter(|m| made(**m)).count();
            for f in seen(&c.land).iter() {
                pairs += 1;
                area += f.area;
                if list_all || pairs <= 3 {
                    tell(&c.land, f, what, c.cx, c.cy, &c.open);
                    told.push((c.cx, c.cy, f.at));
                }
            }
        }
    }
    // (and in which of the houses that are shut)
    for (qx, qy, at) in told.iter() {
        let mut list = Vec::new();
        worldlib::town::openable_lots(&worldgen::terrain::Ctx::new(&w.seed, &mut w.cache, *qx, *qy), *qx, *qy, &mut list);
        for s in list.iter().filter(|s| !w.slots.iter().any(|c| c.live && c.open.iter().any(|h| h.spec.lcx == s.lcx && h.spec.lcy == s.lcy))) {
            let (a, o) = worldlib::housewalk::to_local(s, *qx as f64 * 1000.0 + at[0], *qy as f64 * 1000.0 + at[2]);
            let (a, o) = (a - s.shift + s.w * 0.5, s.front_b - o);
            if a > -20.0 && a < s.w + 20.0 && o > -20.0 && o < s.d + 20.0 {
                println!("    at {:.0} height {:.1}: by the shut house of code {}, {:.1} x {:.1}: {:.1} from its left end, {:.1} behind its front, {:.1} over its base, which is {:.1} under its walls' top", *qx as f64 * 1000.0 + at[0], at[1], s.civic, s.w, s.d, a, o, at[1] - s.base, s.top() - s.base);
            }
        }
    }
    bad += if pairs == 0 { 0 } else { 1 };
    println!("{} {}.outsides no two different faces in one plane, of {}: {} pairs, {:.0} square units", if pairs == 0 { "PASS" } else { "FAIL" }, what, faces, pairs, area);
    bad
}

// The chunks that a place reaches into: the rectangle a0..a1 by o0..o1 of its frame, and what stands on its edge.
fn cells_of(at: &Spot, r: [f64; 4]) -> Vec<(i32, i32)> {
    const EDGE: f64 = 200.0;
    let mut out: Vec<(i32, i32)> = Vec::new();
    let (na, no) = (((r[1] - r[0] + 2.0 * EDGE) / 250.0) as i32 + 1, ((r[3] - r[2] + 2.0 * EDGE) / 250.0) as i32 + 1);
    for i in 0..na + 1 {
        for j in 0..no + 1 {
            let p = at.at(r[0] - EDGE + (r[1] - r[0] + 2.0 * EDGE) * i as f64 / na as f64, r[2] - EDGE + (r[3] - r[2] + 2.0 * EDGE) * j as f64 / no as f64);
            let c = ((p.0 / 1000.0).floor() as i32, (p.1 / 1000.0).floor() as i32);
            if !out.contains(&c) {
                out.push(c);
            }
        }
    }
    out
}

// The outsides of what an island has only once or twice: the cable car, or the other places.
fn outsides(lift: bool, list_all: bool, worked: bool) -> usize {
    let mut w = World::with_max(SEEDS[0], 4);
    w.doors.worked = worked;
    w.set_relief(true);
    w.set_island(worldgen::island::DEFAULT_RADIUS);
    w.set_roads(true);
    w.set_organic(true);
    w.set_rich(true);
    w.set_decay(decay());
    w.set_houses(true);
    let net = match w.cache.laid(&w.seed) {
        Some(n) => n,
        None => {
            println!("FAIL outsides: the island has no roads of its own");
            return 1;
        }
    };
    // name, and the chunks it is in
    let mut spots: Vec<(&str, Vec<(i32, i32)>)> = Vec::new();
    let round = |x: f64, y: f64, half: f64| cells_of(&Spot { x: x, y: y, z: 0.0, ux: 1.0, uy: 0.0 }, [-half, half, -half, half]);
    if lift {
        if let Some(l) = &net.lift {
            for (k, s) in l.stands.iter().enumerate() {
                let end = k == 0 || k == l.stands.len() - 1;
                spots.push((if k == 0 { "valley-station" } else if end { "summit-station" } else { "tower" }, vec![((s.x / 1000.0).floor() as i32, (s.y / 1000.0).floor() as i32)]));
            }
            let at = worldlib::skilift::hung(l);
            spots.push(("cabins", round(at[0], at[1], 800.0)));
        }
    } else {
        if let Some(t) = &net.places.tower {
            spots.push(("tower", cells_of(&t.at, TOWER_YARD)));
        }
        if let Some(p) = &net.places.park {
            spots.push(("park", cells_of(&p.at, [-PARK_FROM, p.terraces[4].a1, -PARK_HALF, PARK_HALF])));
        }
        for q in net.places.quays.iter() {
            let out = q.decks.iter().fold(0.0f64, |m, d| m.max(d.a1));
            spots.push((match q.kind { PORT => "port", FISHERS => "village", FERRY => "ferry", _ => "ferry-isle" }, cells_of(&q.at, [-q.back, out, -q.half, q.half])));
        }
        if let Some(l) = net.lots.iter().find(|l| l.civic == LODGE) {
            spots.push(("lodge", round(l.px, l.py, 800.0)));
        }
        if let Some(l) = net.lots.iter().find(|l| l.civic == BUNKER_SHED) {
            spots.push(("bunker", round(l.px, l.py, 800.0)));
        }
    }
    let part = if lift { "lift" } else { "outsides" };
    let mut bad = 0;
    // the houses as one sees them from afar, shut, and then as they are close by, with their rooms
    for open in [false, true] {
        if open && lift {
            break; // (nothing there has rooms)
        }
        for (what, cells) in spots.iter() {
            let (mut faces, mut pairs, mut area) = (0usize, 0usize, 0.0);
            let mut round = (i32::MIN, i32::MIN);
            for (qx, qy) in cells.iter().copied() {
                // (the eye goes on when it comes to a chunk that is not beside it)
                if round.0 == i32::MIN || (qx - round.0).abs() > 1 || (qy - round.1).abs() > 1 {
                    round = (qx, qy);
                    w.radius = 1;
                    w.stream(qx, qy, 1, 0);
                    if open {
                        open_houses(&mut w, qx, qy);
                    }
                }
                let c = match w.get(qx, qy) {
                    Some(i) => &w.slots[i],
                    None => continue,
                };
                let b = &c.land;
                faces += b.mats.iter().filter(|m| made(**m)).count();
                for f in seen(b).iter() {
                    pairs += 1;
                    area += f.area;
                    if list_all || pairs <= 3 {
                        tell(b, f, &if open { format!("{}, opened", what) } else { what.to_string() }, qx, qy, &c.open);
                    }
                }
            }
            let ok = pairs == 0 && faces > 0;
            bad += if ok { 0 } else { 1 };
            println!("{} {}.{}{} no two different faces in one plane, of {} in {} chunks: {} pairs, {:.0} square units", if ok { "PASS" } else { "FAIL" }, part, what, if open { ", opened," } else { "" }, faces, cells.len(), pairs, area);
        }
    }
    if spots.is_empty() {
        println!("FAIL {}: nothing to look at", part);
        bad += 1;
    }
    bad
}

// The grid: its hand-made sample, and the chunks of the island's own yards and of the first stands of every kind.
fn grid(list_all: bool) -> usize {
    let mut w = World::with_max(SEEDS[0], 4);
    w.set_relief(true);
    w.set_island(worldgen::island::DEFAULT_RADIUS);
    w.set_roads(true);
    w.set_organic(true);
    w.set_rich(true);
    w.set_houses(true);
    let mut pal = Pal::new();
    pal.dress(true);
    let mut bad = 0;
    let judge = |what: String, b: &Batch, list: bool| {
        let faces = b.mats.iter().filter(|m| made(**m)).count();
        let (mut pairs, mut area) = (0usize, 0.0);
        for f in seen(b).iter() {
            pairs += 1;
            area += f.area;
            if list || pairs <= 3 {
                tell(b, f, &what, 0, 0, &Vec::new());
            }
        }
        let ok = pairs == 0 && faces > 0;
        println!("{} power.{} no two different faces in one plane, of {}: {} pairs, {:.0} square units", if ok { "PASS" } else { "FAIL" }, what, faces, pairs, area);
        if ok { 0 } else { 1 }
    };
    for (level, what) in ["sample-far", "sample-chunk", "sample-near"].iter().enumerate() {
        bad += judge(what.to_string(), &worldlib::powerline::sample(&w.seed, &pal, 100.0, level as u8), list_all);
    }
    let net = w.cache.laid(&w.seed);
    let power = match net.as_ref().and_then(|n| n.power.as_ref()) {
        Some(p) => p,
        None => {
            println!("FAIL power: the island has no grid");
            return bad + 1;
        }
    };
    let mut spots: Vec<(String, f64, f64)> = Vec::new();
    for (i, y) in power.yards.iter().enumerate() {
        spots.push((format!("yard-{}", i), y.x, y.y));
    }
    for kind in 0..6u8 {
        if let Some(s) = power.stands.iter().find(|s| s.kind == kind) {
            spots.push((format!("stand-kind-{}", kind), s.x, s.y));
        }
    }
    for (what, x, y) in spots.iter() {
        let (qx, qy) = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
        w.radius = 1;
        w.stream(qx, qy, 1, 0);
        if let Some(i) = w.get(qx, qy) {
            bad += judge(what.clone(), &w.slots[i].land, list_all);
        }
    }
    bad
}

// name, x, y, organic streets, on the island, how many chunks round it. The junctions are roadcheck's `spots`: where roads outside the
// towns meet (highways, country roads, gravel, tracks).
const SITES: [(&str, f64, f64, bool, bool, i32); 7] = [
    ("lattice", 0.0, 0.0, false, false, 4),
    ("organic", 0.0, 0.0, true, false, 4),
    ("island-gate", -125704.0, -197844.0, true, true, 5),
    ("highway-junction", 73702.0, -44744.0, true, true, 1),
    ("country-junction", -176677.0, -146259.0, true, true, 1),
    ("gravel-junction", 140239.0, -181816.0, true, true, 1),
    ("track-junction", 275343.0, -51000.0, true, true, 1),
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let list_all = args.iter().any(|a| a == "list");
    let worked = args.iter().any(|a| a == "worked");
    let only: Vec<&String> = args.iter().filter(|a| *a != "list" && *a != "worked").collect();
    let wanted = |n: &str| only.is_empty() || only.iter().any(|a| *a == n);
    let mut bad = 0;
    let mut done = 0;
    if wanted("furniture") {
        bad += furniture(&Pal::new(), "", 6, 8);
        let mut rich = Pal::new();
        rich.dress(true);
        bad += furniture(&rich, ".rich", 12, 8);
        done += 1;
    }
    if wanted("power") {
        bad += grid(list_all);
        done += 1;
    }
    if wanted("lift") {
        bad += outsides(true, list_all, worked);
        done += 1;
    }
    if wanted("outsides") {
        bad += outsides(false, list_all, worked);
        done += 1;
    }
    for s in SITES.iter() {
        if wanted(s.0) {
            bad += chunks(s.0, s.1, s.2, s.3, s.4, s.5, list_all, worked);
            done += 1;
        }
    }
    for a in only.iter() {
        if let Some(n) = a.strip_prefix("town-").and_then(|n| n.parse::<usize>().ok()) {
            let mut w = World::with_max(SEEDS[0], 4);
            w.set_relief(true);
            w.set_island(worldgen::island::DEFAULT_RADIUS);
            w.set_roads(true);
            w.set_organic(true);
            let towns = worldgen::isleroads::towns_of(&w.seed);
            if let Some(t) = towns.get(n) {
                bad += chunks(a, t.cx as f64 * worldgen::roads::OMT_F, t.cy as f64 * worldgen::roads::OMT_F, true, true, 4, list_all, worked);
                done += 1;
            } else {
                println!("{}: there are {} towns", a, towns.len());
            }
        }
    }
    if done == 0 {
        println!("FAIL no such part: {:?}", only);
        bad = 1;
    }
    if bad == 0 {
        println!("ALL PASS");
    } else {
        println!("{} FAILED", bad);
        std::process::exit(1);
    }
}
