// airbase - the meshes and obstacles of an airfield's compound (worldgen::airbase has the layout): the chain-link fence with barbed wire,
// the gate with its leaves, raised arm, signs and chicane, the gatehouse and the arched store (huts of sites.rs), the fuel depot,
// floodlights, crates, sandbags and the car park's bays. The barracks is a lot (worldgen::airbase::barracks_lot), so town.rs draws it.
// The chunk that holds a thing's middle draws it; every chunk it reaches into gets its obstacle.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CLOTH, MAT_CONCRETE, MAT_ENAMEL, MAT_GLASS, MAT_LIT, MAT_PAINT, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::airbase::{self as plan, Panel, Solid};
use worldgen::airfield::Airfield;
use worldgen::edits;
use worldgen::hash::mixed;
use worldgen::terrain::Ctx;

use crate::gfx::Pal;
use crate::housewalk::HouseWalk;
use crate::nightlights::{Lamp, LAMP_STREET};
use crate::obstacle::{Obstacle, KIND_BOX, KIND_FENCE, KIND_POLE, RIDGE_V, WIRE};
use crate::roompaint::aged;
use crate::shapes::{disc, link, prism, pt, quad_pts};
use crate::signfall::{self, Stood};
use crate::sites::{self, Ask};
use crate::town::{road_poly, Frame, HouseSpec};

const NEAR: f64 = 200.0; // how far beyond a chunk its collision knows of the fence and the gear
const LIFT_BAY: f64 = 6.0;

fn ground(ctx: &Ctx, x: f64, y: f64) -> f64 {
    ctx.ground(x, y) + ctx.bed(x, y)
}

fn owns(x: f64, y: f64, ox: f64, oy: f64) -> bool {
    x >= ox && x < ox + 1000.0 && y >= oy && y < oy + 1000.0
}

fn near(x: f64, y: f64, ox: f64, oy: f64, m: f64) -> bool {
    x >= ox - m && x < ox + 1000.0 + m && y >= oy - m && y < oy + 1000.0 + m
}

// The compound's huts, where no other airfield's strip crosses their places.
pub(crate) fn huts(air: &Vec<Airfield>, af: &Airfield, out: &mut Vec<HouseSpec>) {
    let g = plan::gatehouse(af);
    if plan::room_for(af, air, g.x, g.y, 200.0, 110.0) {
        out.push(sites::hut_spec(sites::GATEHOUSE, &g, af.alt));
    }
    let s = plan::store(af);
    if plan::room_for(af, air, s.x, s.y, 400.0, 220.0) {
        out.push(sites::hut_spec(sites::STORE, &s, af.alt));
    }
}

// Those of them that the chunk at (ox, oy) draws.
pub fn add_lots(ctx: &Ctx, af: &Airfield, ox: f64, oy: f64, out: &mut Vec<HouseSpec>) {
    let mut list = Vec::new();
    huts(&ctx.air, af, &mut list);
    for i in 0..list.len() {
        if owns(list[i].lcx, list[i].lcy, ox, oy) {
            out.push(list[i]);
        }
    }
}

fn hut_obstacle(s: &HouseSpec) -> Obstacle {
    let mut o = Obstacle::new(KIND_BOX);
    o.x = s.lcx;
    o.y = s.lcy;
    o.ux = -s.fy;
    o.uy = s.fx;
    o.hu = s.w * 0.5;
    o.hv = s.d * 0.5;
    o.z0 = s.base - 10.0;
    o.top = s.base + sites::height(s);
    if s.civic == sites::STORE {
        o.rise = sites::ARCH_RISE;
        o.ridge = RIDGE_V;
    } else {
        o.rise = 7.0;
    }
    sites::name(&mut o, s);
    o
}

// ---- the fence ------------------------------------------------------------------------------------------------------------

// A strand of wire from p to q, `w` game units high, seen from both sides.
fn wire(b: &mut Batch, p: Vec3, q: Vec3, w: f64, side: Vec3, col: Color) {
    let up = pt(0.0, w, 0.0);
    let mid = (p + q) * 0.5;
    quad_pts(b, p, q, q + up, p + up, mid - side, col);
    quad_pts(b, p, q, q + up, p + up, mid + side, col);
}

// A post: a square upright from `lo` to `hi` at (x, y) chunk-local.
fn upright(b: &mut Batch, x: f64, y: f64, lo: f64, hi: f64, half: f64, col: Color) {
    let fr = Frame { x: x, y: y, fx: 0.0, fy: 1.0 };
    fr.cuboid(b, -half, half, -half, half, lo, hi, col);
}

// One panel of the fence: its post, the mesh between rails (diamonds only near the camera) and three strands of barbed wire on arms
// that lean out. `g` and `h`: the ground and the fence's height at its two ends.
fn draw_panel(b: &mut Batch, pal: &Pal, p: &Panel, g: [f64; 2], h: [f64; 2], end_post: bool, torn: [f64; 2], ox: f64, oy: f64, detail: bool) {
    let steel = aged(pal, 0x8d948c);
    let post = aged(pal, 0x596059);
    let barb = aged(pal, 0x3f4441);
    // t along it, z at the full fence's height above the ground, `out` outwards
    // (beside one that lies, `torn` the way that fell: its end leans over that way and hangs)
    let pulled = |t: f64, z: f64| (torn[0] * (1.0 - t) * (1.0 - t) + torn[1] * t * t) * (z / plan::FENCE_H);
    let at = |t: f64, z: f64, out: f64| {
        let k = (h[0] + (h[1] - h[0]) * t) / plan::FENCE_H;
        let q = pulled(t, z);
        let (z, out) = (z * (1.0 - 0.2 * q.abs()), out + 34.0 * q);
        pt(p.x0 + (p.x1 - p.x0) * t + p.ox * out - ox, g[0] + (g[1] - g[0]) * t + z * k, p.y0 + (p.y1 - p.y0) * t + p.oy * out - oy)
    };
    let side = Vec3::new(p.ox as f32, 0.0, p.oy as f32);
    b.mat = MAT_PLAIN;
    for e in 0..(if end_post { 2 } else { 1 }) {
        let k = h[e] / plan::FENCE_H;
        let x = if e == 0 { p.x0 } else { p.x1 } - ox;
        let y = if e == 0 { p.y0 } else { p.y1 } - oy;
        if torn[e] != 0.0 {
            link(b, pt(x, g[e] - 10.0, y), at(e as f64, 70.0, 0.0), 4.2, 3.8, post);
        } else {
            upright(b, x, y, g[e] - 10.0, g[e] + 70.0 * k, 3.5, post);
        }
        link(b, at(e as f64, 68.0, 0.0), at(e as f64, 91.0, 14.0), 2.0, 2.0, post);
    }
    for z in [5.0, 36.0, 66.0] {
        wire(b, at(0.0, z, 0.0), at(1.0, z, 0.0), 2.2, side, steel);
    }
    for q in [[73.0, 3.0], [81.0, 8.0], [89.0, 13.0]] {
        wire(b, at(0.0, q[0], q[1]), at(1.0, q[0], q[1]), 1.6, side, barb);
    }
    if !detail {
        return;
    }
    for c in 0..5 {
        let t0 = (c as f64) / 5.0;
        let t1 = ((c + 1) as f64) / 5.0;
        wire(b, at(t0, 5.0, 0.0), at(t1, 64.0, 0.0), 1.3, side, steel);
        wire(b, at(t1, 5.0, 0.0), at(t0, 64.0, 0.0), 1.3, side, steel);
    }
    // the barbs
    for c in 0..7 {
        let t = ((c as f64) + 0.5) / 7.0;
        wire(b, at(t - 0.008, 85.0, 12.0), at(t + 0.008, 92.0, 14.0), 2.4, side, barb);
    }
}

fn panel_obstacle(p: &Panel, g: [f64; 2], h: [f64; 2]) -> Obstacle {
    let (dx, dy) = (p.x1 - p.x0, p.y1 - p.y0);
    let l = (dx * dx + dy * dy).sqrt().max(1.0);
    let mut o = Obstacle::new(KIND_FENCE);
    o.x = (p.x0 + p.x1) * 0.5;
    o.y = (p.y0 + p.y1) * 0.5;
    o.ux = dx / l;
    o.uy = dy / l;
    o.hu = l * 0.5 + 2.0;
    o.hv = 4.0;
    o.z0 = g[0].min(g[1]) - 10.0;
    o.top = (g[0] + h[0]).max(g[1] + h[1]);
    o.prop = true;
    o.size = WIRE;
    o
}

// A length that is run or beaten down, from upright to lying: it turns about its foot the way (nx, ny), its posts bent over there, its mesh
// thrown up in folds and its barbed wire sprung loose. Lying it is what the chunk draws (`fence`); on the way there it is survive_debris.rs's.
#[derive(Clone, Copy)]
pub(crate) struct Laid {
    ends: [[f64; 2]; 2], // its foot, in the world
    n: [f64; 2],
    posts: [bool; 2], // whose post comes down with it: one that holds the next length too stays, bent (`draw_panel`)
    under: [[f64; 3]; 3], // the ground at three places along it, and from its foot out to where its top comes to lie
    steel: Color,
    post: Color,
    barb: Color,
}

impl Laid {
    pub(crate) fn new(pal: &Pal, ends: [[f64; 2]; 2], n: [f64; 2], posts: [bool; 2], ground: &dyn Fn(f64, f64) -> f64) -> Laid {
        let mut l = Laid { ends: ends, n: n, posts: posts, under: [[0.0; 3]; 3], steel: aged(pal, 0x8d948c), post: aged(pal, 0x596059), barb: aged(pal, 0x3f4441) };
        for i in 0..3 {
            for j in 0..3 {
                let p = l.foot(i as f64 * 0.5, j as f64 * 0.5 * plan::FENCE_H);
                l.under[i][j] = ground(p[0], p[1]);
            }
        }
        l
    }

    fn foot(&self, t: f64, out: f64) -> [f64; 2] {
        let (a, b) = (self.ends[0], self.ends[1]);
        [a[0] + (b[0] - a[0]) * t + self.n[0] * out, a[1] + (b[1] - a[1]) * t + self.n[1] * out]
    }

    fn ground(&self, t: f64, out: f64) -> f64 {
        let (u, v) = ((t * 2.0).max(0.0).min(2.0), (out / plan::FENCE_H * 2.0).max(0.0).min(2.0));
        let (i, j) = ((u as usize).min(1), (v as usize).min(1));
        let (a, b) = (u - i as f64, v - j as f64);
        let g = &self.under;
        (g[i][j] * (1.0 - a) + g[i + 1][j] * a) * (1.0 - b) + (g[i][j + 1] * (1.0 - a) + g[i + 1][j + 1] * a) * b
    }

    // `lean`: 0 upright, 1 down (a little more or less as it whips). (ox, oy): the chunk's corner, or the origin.
    pub(crate) fn draw(&self, b: &mut Batch, lean: f64, ox: f64, oy: f64, detail: bool) {
        let (mx, my) = ((self.ends[0][0] + self.ends[1][0]) * 0.5, (self.ends[0][1] + self.ends[1][1]) * 0.5);
        let (dx, dy) = (self.ends[1][0] - self.ends[0][0], self.ends[1][1] - self.ends[0][1]);
        let long = (dx * dx + dy * dy).sqrt().max(1.0);
        let (ex, ey) = (dx / long, dy / long);
        let any = |k: i32, salt: i32| mixed(mx + 13.0 * k as f64, my - 7.0 * k as f64, salt);
        let skew = (any(0, 612) - 0.5) * 60.0 * lean;
        let bent = lean.max(0.0).min(1.0);
        // t along where it stood, h up it as it stood, `off` out of its plane; the posts lie flatter than the mesh between them
        let at = |t: f64, h: f64, off: f64| {
            let k = h / plan::FENCE_H;
            // (its middle comes down first, and farthest)
            let turn = (1.5 * lean * (1.0 - 0.10 * (2.0 * t - 1.0).abs() * (1.0 - bent))) as f32;
            let (s, c) = (sin(turn) as f64, cos(turn) as f64);
            let out = s * h - c * off;
            let p = self.foot(t, out);
            let (x, y) = (p[0] + ex * skew * k, p[1] + ey * skew * k);
            pt(x - ox, self.ground(t, out) + c * h + s * off, y - oy)
        };
        let fold = |i: usize, j: usize| {
            let edge = if i == 0 || i == 10 { 0.35 } else { 1.0 };
            bent * edge * (2.0 + 40.0 * any((i * 5 + j) as i32, 613) * any((i * 3 + j * 7) as i32, 617)) * if j == 0 { 0.4 } else { 1.0 }
        };
        let rows = [5.0, 35.0, 66.0];
        let node = |i: usize, j: usize| {
            let slip = if i == 0 || i == 10 { 0.0 } else { bent * (any((i * 11 + j) as i32, 619) - 0.5) * 0.06 };
            at(i as f64 / 10.0 + slip, rows[j], fold(i, j))
        };
        b.mat = MAT_PLAIN;
        for (e, t) in [0.0, 1.0].iter().enumerate() {
            if !self.posts[e] {
                continue;
            }
            // broken over near the ground, the rest of it at an angle of its own
            let lift = bent * (4.0 + 12.0 * any(e as i32, 621));
            let knee = pt(self.ends[e][0] - ox + self.n[0] * 3.0 * bent, self.ground(*t, 0.0) + 9.0, self.ends[e][1] - oy + self.n[1] * 3.0 * bent);
            link(b, pt(self.ends[e][0] - ox, self.ground(*t, 0.0) - 8.0, self.ends[e][1] - oy), knee, 3.8, 3.4, self.post);
            link(b, knee, at(*t, 70.0, lift), 3.2, 3.0, self.post);
            link(b, at(*t, 69.0, lift), at(*t, 90.0, lift + 13.0), 2.0, 1.6, self.post);
        }
        // a wire is two thin bands that cross, so that it is seen from every side
        let mut band = |p: Vec3, q: Vec3, wide: f64, col: Color| {
            let along = (q - p).normalized();
            let u = along.cross(if along.y.abs() < 0.9 { Vec3::new(0.0, 1.0, 0.0) } else { Vec3::new(1.0, 0.0, 0.0) }).normalized();
            let v = along.cross(u);
            let k = (wide * 0.005) as f32;
            for (s, n) in [(u * k, v), (v * k, u)] {
                quad_pts(b, p - s, q - s, q + s, p + s, (p + q) * 0.5 - n, col);
                quad_pts(b, p - s, q - s, q + s, p + s, (p + q) * 0.5 + n, col);
            }
        };
        for j in 0..3 {
            for i in 0..10 {
                band(node(i, j), node(i + 1, j), 2.4, self.steel);
            }
        }
        if !detail {
            return;
        }
        // (the mesh of one that stands, but each of its wires in two pieces, which the folds bend)
        for i in 0..5 {
            for (from, to) in [(2 * i, 2 * i + 2), (2 * i + 2, 2 * i)] {
                band(node(from, 0), node(2 * i + 1, 1), 1.5, self.steel);
                band(node(2 * i + 1, 1), node(to, 2), 1.5, self.steel);
            }
        }
        // the barbed wire: off its arms in the middle, in slack loops
        for k in 0..3 {
            let h = 74.0 + 8.0 * k as f64;
            let mut was = at(0.0, h, 5.0 + 4.0 * k as f64);
            for i in 1..13 {
                let t = i as f64 / 12.0;
                let slack = bent * (1.0 - (2.0 * t - 1.0) * (2.0 * t - 1.0));
                let turn = (t * 19.0 + k as f64 * 2.1) as f32;
                let now = at(t, h + slack * (10.0 * sin(turn) as f64 - 6.0 * k as f64), 5.0 + 4.0 * k as f64 + slack * (8.0 + 9.0 * cos(turn) as f64));
                band(was, now, 1.5, self.barb);
                was = now;
            }
        }
    }
}

// The radius of the removal that takes a length of fence away says which way it lies (World::thrown).
pub(crate) const LEFT: f64 = 1.25;
pub(crate) const RIGHT: f64 = 1.75;

// The side of a length of fence, whose run goes along (ux, uy), that a push the way (wx, wy) throws it to: 1 to the left of it, or -1.
pub(crate) fn side_of(ux: f64, uy: f64, wx: f64, wy: f64) -> f64 {
    if -uy * wx + ux * wy >= 0.0 { 1.0 } else { -1.0 }
}

// The way a length has fallen: 1 out of the compound, -1 into it, 0 it stands. The way it was thrown, if anybody saw that (World::thrown), else by its place.
fn fell_to(ctx: &Ctx, p: &Panel) -> f64 {
    let (mx, my) = ((p.x0 + p.x1) * 0.5, (p.y0 + p.y1) * 0.5);
    if !ctx.edits.gone(edits::FENCE, mx, my) {
        return 0.0;
    }
    let left = side_of(p.x1 - p.x0, p.y1 - p.y0, p.ox, p.oy);
    match ctx.edits.knocked(edits::FENCE, mx, my) {
        Some(r) if r == LEFT => left,
        Some(r) if r == RIGHT => -left,
        _ => if mixed(mx, my, 611) < 0.5 { 1.0 } else { -1.0 },
    }
}

fn fence(b: &mut Batch, ctx: &Ctx, falling: &[(f64, f64)], pal: &Pal, af: &Airfield, obs: &mut Vec<Obstacle>, ox: f64, oy: f64, detail: bool) {
    let mut list: Vec<Panel> = Vec::new();
    plan::panels(af, &mut list);
    for i in 0..list.len() {
        let p = list[i];
        let (mx, my) = ((p.x0 + p.x1) * 0.5, (p.y0 + p.y1) * 0.5);
        if !near(mx, my, ox, oy, NEAR) || !plan::panel_stands(ctx, af, &p) {
            continue;
        }
        let (before, next) = (list[(i + list.len() - 1) % list.len()], list[(i + 1) % list.len()]);
        let first = (before.x1 - p.x0).abs() + (before.y1 - p.y0).abs() > 1.0 || !plan::panel_stands(ctx, af, &before);
        let end = (next.x0 - p.x1).abs() + (next.y0 - p.y1).abs() > 1.0 || !plan::panel_stands(ctx, af, &next);
        if ctx.edits.gone(edits::FENCE, mx, my) {
            if owns(mx, my, ox, oy) && !falling.contains(&(mx, my)) {
                let side = fell_to(ctx, &p);
                Laid::new(pal, [[p.x0, p.y0], [p.x1, p.y1]], [p.ox * side, p.oy * side], [first || fell_to(ctx, &before) != 0.0, end], &|x, y| ground(ctx, x, y)).draw(b, 1.0, ox, oy, detail);
            }
            continue;
        }
        let g = [ground(ctx, p.x0, p.y0), ground(ctx, p.x1, p.y1)];
        let h = [plan::fence_height(&ctx.air, p.x0, p.y0, g[0]), plan::fence_height(&ctx.air, p.x1, p.y1, g[1])];
        obs.push(panel_obstacle(&p, g, h));
        if owns(mx, my, ox, oy) {
            // a post closes the run where the next panel does not begin: at the gate, at the water
            // one that lies beside it has pulled this end over
            let torn = [if first { 0.0 } else { fell_to(ctx, &before) }, if end { 0.0 } else { fell_to(ctx, &next) }];
            draw_panel(b, pal, &p, g, h, end || torn[1] != 0.0, torn, ox, oy, detail);
        }
    }
}

// ---- the gear -------------------------------------------------------------------------------------------------------------

// The frame of a solid: `a` along its axis, `f` across.
fn frame_of(s: &Solid, ox: f64, oy: f64) -> Frame {
    Frame { x: s.x - ox, y: s.y - oy, fx: s.uy, fy: -s.ux }
}

// СТОП, three by five, read from the side of +f.
fn stop_word(b: &mut Batch, fr: &Frame, f: f64, z: f64, col: Color) {
    let glyphs = [[7, 4, 4, 4, 7], [7, 2, 2, 2, 2], [7, 5, 5, 5, 7], [7, 5, 5, 5, 5]];
    let step = 3.6;
    let mut left = 27.0; // a reader facing -f has +a on the left
    for j in 0..glyphs.len() {
        for row in 0..5 {
            for c in 0..3 {
                if glyphs[j][row] & (4 >> c) != 0 {
                    let x = left - (c as f64) * step;
                    let y = z + ((4 - row) as f64) * step;
                    quad_pts(b, fr.at(x - step, f, y), fr.at(x, f, y), fr.at(x, f, y + step), fr.at(x - step, f, y + step), fr.at(x, f - 10.0, y), col);
                }
            }
        }
        left -= 4.0 * step;
    }
}

// A lying drum: a cylinder along `a` from -half to +half, its axis `z` up.
fn drum(b: &mut Batch, fr: &Frame, half: f64, r: f64, z: f64, col: Color, end: Color) {
    let n = 12;
    let rim = |k: usize, a: f64| {
        let t = (k as f32) * (6.2831855 / (n as f32));
        fr.at(a, r * (cos(t) as f64), z + r * (sin(t) as f64))
    };
    let inside = fr.at(0.0, 0.0, z);
    for k in 0..n {
        quad_pts(b, rim(k, -half), rim(k + 1, -half), rim(k + 1, half), rim(k, half), inside, col);
        for a in [-half, half] {
            disc_part(b, fr.at(a, 0.0, z), rim(k, a), rim(k + 1, a), inside, end);
        }
    }
}

fn disc_part(b: &mut Batch, c: Vec3, p: Vec3, q: Vec3, behind: Vec3, col: Color) {
    crate::shapes::tri_pts(b, c, p, q, behind, col);
}

// One solid as it stands on ground of height `g`.
fn draw_solid(b: &mut Batch, pal: &Pal, af: &Airfield, s: &Solid, g: f64, ox: f64, oy: f64, detail: bool) {
    let fr = frame_of(s, ox, oy);
    let (u, v) = (s.hu, s.hv);
    let steel = aged(pal, 0x596059);
    let concrete = aged(pal, 0xb4b1a6);
    let white = aged(pal, 0xe5ddc6);
    let red = aged(pal, 0xb44336);
    let dark = aged(pal, 0x33373a);
    b.mat = MAT_PLAIN;
    if s.kind == plan::GATE_POST {
        fr.cuboid(b, -u, u, -v, v, g - 10.0, g + s.h, white);
        for k in 0..3 {
            let z = g + 24.0 + (k as f64) * 34.0;
            fr.cuboid(b, -u - 1.0, u + 1.0, -v - 1.0, v + 1.0, z, z + 17.0, red);
        }
        fr.cuboid(b, -u - 2.0, u + 2.0, -v - 2.0, v + 2.0, g + s.h, g + s.h + 6.0, steel);
    } else if s.kind == plan::GATE_LEAF {
        // a frame with upright bars and a brace
        for z in [9.0, s.h - 6.0] {
            fr.cuboid(b, -u, u, -2.5, 2.5, g + z, g + z + 6.0, steel);
        }
        for k in 0..7 {
            let a = -u + 3.0 + (k as f64) * (u - 3.0) / 3.0;
            let t = if k == 0 || k == 6 { 3.0 } else { 1.5 };
            fr.cuboid(b, a - t, a + t, -t, t, g + 9.0, g + s.h, steel);
        }
        link(b, fr.at(-u, 0.0, g + 12.0), fr.at(u, 0.0, g + s.h - 4.0), 2.5, 2.5, steel);
    } else if s.kind == plan::BARRIER {
        b.mat = MAT_ENAMEL;
        fr.cuboid(b, -u, u, -v, v, g - 6.0, g + s.h, aged(pal, 0xd9a23a));
        // the arm, raised: it leans over towards the road
        let way = plan::dir_a(af);
        let foot = (s.x - ox, s.y - oy);
        let at = |t: f64| pt(foot.0 + way.0 * 110.0 * t, g + 48.0 + 310.0 * t, foot.1 + way.1 * 110.0 * t);
        for k in 0..6 {
            link(b, at((k as f64) / 6.0), at(((k + 1) as f64) / 6.0), 5.0, 5.0, if k % 2 == 0 { red } else { white });
        }
        link(b, at(0.0), at(-0.14), 9.0, 9.0, dark);
    } else if s.kind == plan::STOP_SIGN {
        let out = plan::dir_b(af);
        let (x, y) = (s.x - ox, s.y - oy);
        prism(b, x, y, g - 8.0, 3.0, 100.0, 5, false, steel);
        let across = Vec3::new(out.1 as f32, 0.0, -out.0 as f32);
        let face = |d: f64, col: Color, r: f32, b: &mut Batch| {
            let c = pt(x + out.0 * d, g + 112.0, y + out.1 * d);
            disc(b, c, across, Vec3::new(0.0, 1.0, 0.0), pt(x - out.0 * 20.0, g + 112.0, y - out.1 * 20.0), r, col);
        };
        b.mat = MAT_ENAMEL;
        face(3.0, white, 36.0, b);
        face(3.6, red, 32.0, b);
        let board = Frame { x: x, y: y, fx: out.0, fy: out.1 };
        stop_word(b, &board, 4.6, g + 103.0, white);
    } else if s.kind == plan::WARN_SIGN {
        b.mat = MAT_ENAMEL;
        fr.cuboid(b, -u, u, -v, v, g + 40.0, g + s.h, red);
        fr.cuboid(b, -u + 4.0, u - 4.0, -v - 0.5, v + 0.5, g + 44.0, g + s.h - 4.0, aged(pal, 0xe7c84a));
        // an exclamation mark between two lines of writing, on both faces
        fr.cuboid(b, -3.0, 3.0, -v - 1.0, v + 1.0, g + 58.0, g + 76.0, dark);
        fr.cuboid(b, -3.0, 3.0, -v - 1.0, v + 1.0, g + 49.0, g + 54.0, dark);
        for sg in [-1.0, 1.0] {
            for z in [68.0, 54.0] {
                fr.cuboid(b, sg * 10.0 - if sg < 0.0 { 24.0 } else { 0.0 }, sg * 10.0 + if sg > 0.0 { 24.0 } else { 0.0 }, -v - 1.0, v + 1.0, g + z, g + z + 5.0, dark);
            }
        }
    } else if s.kind == plan::BLOCK {
        b.mat = MAT_CONCRETE;
        fr.cuboid(b, -u, u, -v, v, g - 6.0, g + 14.0, concrete);
        for k in 0..4 {
            let a = -u + (k as f64) * u * 0.5;
            fr.cuboid(b, a, a + u * 0.5, -v * 0.55, v * 0.55, g + 14.0, g + s.h, if k % 2 == 0 { red } else { white });
        }
    } else if s.kind == plan::BUND {
        b.mat = MAT_CONCRETE;
        fr.cuboid(b, -u, u, -v, v, g - 6.0, g + s.h, concrete);
    } else if s.kind == plan::TANK {
        b.mat = MAT_CONCRETE;
        for a in [-u * 0.6, u * 0.6] {
            fr.cuboid(b, a - 14.0, a + 14.0, -v * 0.8, v * 0.8, g - 6.0, g + 56.0, concrete);
        }
        b.mat = MAT_ENAMEL;
        drum(b, &fr, u, v - 3.0, g + s.h - v, aged(pal, 0xc9cbc2), aged(pal, 0xa9aca3));
        fr.cuboid(b, -12.0, 12.0, -12.0, 12.0, g + s.h - 8.0, g + s.h + 5.0, steel);
        for a in [-u * 0.35, u * 0.35] {
            fr.cuboid(b, a - 6.0, a + 6.0, -v + 1.0, v - 1.0, g + s.h - v - 5.0, g + s.h - v + 5.0, aged(pal, 0x8d4732));
        }
        link(b, fr.at(-u - 2.0, 0.0, g + s.h - v), fr.at(-u - 2.0, 0.0, g + 8.0), 5.0, 5.0, dark);
    } else if s.kind == plan::PUMP {
        b.mat = MAT_ENAMEL;
        fr.cuboid(b, -u, u, -v, v, g - 4.0, g + s.h, aged(pal, 0x8d3a30));
        fr.cuboid(b, -u * 0.7, u * 0.7, -v - 1.0, v + 1.0, g + 34.0, g + s.h - 8.0, white);
        link(b, fr.at(u, 0.0, g + 40.0), fr.at(u + 14.0, 8.0, g + 6.0), 3.0, 3.0, dark);
        link(b, fr.at(u + 14.0, 8.0, g + 6.0), fr.at(u - 8.0, v + 6.0, g + 30.0), 3.0, 3.0, dark);
    } else if s.kind == plan::MAST {
        let (x, y) = (s.x - ox, s.y - oy);
        prism(b, x, y, g - 8.0, 8.0, s.h + 8.0, 6, true, steel);
        // the lamps lean towards the apron's middle
        let way = plan::dir_a(af);
        let towards = if plan::ab(af, s.x, s.y).0 > 0.0 { -1.0 } else { 1.0 };
        let (dx, dy) = (way.0 * towards, way.1 * towards);
        let head = Frame { x: x, y: y, fx: dx, fy: dy };
        head.cuboid(b, -30.0, 30.0, -4.0, 4.0, g + s.h - 8.0, g + s.h, steel);
        for a in [-21.0, 21.0] {
            head.cuboid(b, a - 12.0, a + 12.0, 0.0, 16.0, g + s.h - 22.0, g + s.h - 6.0, dark);
            b.mat = MAT_GLASS + MAT_LIT;
            head.cuboid(b, a - 10.0, a + 10.0, 16.0, 17.5, g + s.h - 20.0, g + s.h - 8.0, aged(pal, 0xd9d6b8));
            b.mat = MAT_PLAIN;
        }
    } else if s.kind == plan::CRATE {
        let wood = aged(pal, 0x8a7048);
        let batten = aged(pal, 0x5f4c32);
        let high = if s.h > 60.0 { 2 } else { 1 };
        for k in 0..high {
            let lo = g + (k as f64) * 46.0 - 4.0;
            let r = u - (k as f64) * 6.0;
            b.mat = MAT_WOOD;
            fr.cuboid(b, -r, r, -r, r, lo, lo + 48.0, wood);
            if detail {
                fr.cuboid(b, -r - 1.0, -r + 6.0, -r - 1.0, r + 1.0, lo + 2.0, lo + 46.0, batten);
                fr.cuboid(b, r - 6.0, r + 1.0, -r - 1.0, r + 1.0, lo + 2.0, lo + 46.0, batten);
                fr.cuboid(b, -r - 1.5, r + 1.5, -r - 1.5, r + 1.5, lo + 44.0, lo + 49.0, batten);
            }
        }
    } else if s.kind == plan::BAGS {
        let sand = aged(pal, 0x9a8c66);
        b.mat = MAT_CLOTH;
        let n = (u * 2.0 / 34.0).ceil().max(1.0) as i32;
        let len = u * 2.0 / (n as f64);
        for course in 0..3 {
            let z = g - 3.0 + (course as f64) * 15.0;
            // every other course is laid over the joints below
            let shift = if course % 2 == 1 { len * 0.5 } else { 0.0 };
            for k in 0..(if course % 2 == 1 { n - 1 } else { n }) {
                let a = -u + shift + (k as f64) * len;
                fr.cuboid(b, a + 1.0, a + len - 1.0, -v + (course as f64) * 2.0, v - (course as f64) * 2.0, z, z + 14.0, if (k + course) % 2 == 0 { sand } else { sand.scaled(0.9) });
            }
        }
    }
    b.mat = MAT_PLAIN;
}

fn solid_obstacle(s: &Solid, g: f64) -> Obstacle {
    let mut o = if s.kind == plan::MAST || s.kind == plan::STOP_SIGN {
        Obstacle::circle(KIND_POLE, s.x, s.y, s.hu, g - 8.0, g + s.h)
    } else {
        let mut o = Obstacle::new(KIND_FENCE);
        o.x = s.x;
        o.y = s.y;
        o.hu = s.hu;
        o.hv = s.hv;
        o.z0 = g - 8.0;
        o.top = g + s.h;
        o
    };
    o.ux = s.ux;
    o.uy = s.uy;
    if is_board(s) { signfall::gives(o) } else { o }
}

// The gate's two signs give way as those of the roads do.
fn is_board(s: &Solid) -> bool {
    s.kind == plan::STOP_SIGN || s.kind == plan::WARN_SIGN
}

// ---- all of it ------------------------------------------------------------------------------------------------------------

// Whether anything of an airfield's compound can reach the chunk at (ox, oy): nothing of it is farther than this from the runway or
// the apron.
fn compound_reaches(af: &Airfield, ox: f64, oy: f64) -> bool {
    af.fenced && af.footprint_distance(ox + 500.0, oy + 500.0) <= 1800.0
}

// The huts of the compound that the chunk at (ox, oy) draws, alone (farbuildings.rs).
pub(crate) fn add_huts(b: &mut Batch, ctx: &Ctx, af: &Airfield, pal: &Pal, ox: f64, oy: f64, ask: &Ask, open: &mut Vec<HouseWalk>) {
    if !compound_reaches(af, ox, oy) {
        return;
    }
    let mut specs: Vec<HouseSpec> = Vec::new();
    huts(&ctx.air, af, &mut specs);
    for i in 0..specs.len() {
        if owns(specs[i].lcx, specs[i].lcy, ox, oy) {
            let first = b.colors.len();
            let own = crate::upkeep::own(pal, specs[i].lcx, specs[i].lcy);
            let pal = own.as_ref().unwrap_or(pal);
            sites::add_hut(b, ctx, pal, ox, oy, &specs[i], ask, open);
            crate::upkeep::mark(b, first, pal);
        }
    }
}

// What the compounds of the airfields near the chunk put in it.
pub fn add(b: &mut Batch, ctx: &Ctx, falling: &[(f64, f64)], pal: &Pal, hn: &[f32; 121], lifts: &mut Vec<u8>, obs: &mut Vec<Obstacle>, lamps: &mut Vec<Lamp>, stood: &mut Vec<Stood>, cx: i32, cy: i32, detail: bool, ask: &Ask, open: &mut Vec<HouseWalk>) {
    let ox = (cx as f64) * 1000.0;
    let oy = (cy as f64) * 1000.0;
    for n in 0..ctx.air.len() {
        let af = ctx.air[n];
        if !compound_reaches(&af, ox, oy) {
            continue;
        }
        fence(b, ctx, falling, pal, &af, obs, ox, oy, detail);
        let mut list: Vec<Solid> = Vec::new();
        plan::solids(&af, &mut list);
        for i in 0..list.len() {
            let s = list[i];
            if !near(s.x, s.y, ox, oy, 400.0) || !plan::stands(ctx, &af, s.x, s.y) || !plan::room_for(&af, &ctx.air, s.x, s.y, 0.0, s.h + 10.0) {
                continue;
            }
            let g = ground(ctx, s.x, s.y);
            if is_board(&s) && signfall::down(ctx, s.x, s.y) {
                if s.kind == plan::STOP_SIGN && owns(s.x, s.y, ox, oy) {
                    signfall::stub(b, s.x - ox, s.y - oy, g, 3.0, aged(pal, 0x596059));
                }
                continue;
            }
            obs.push(solid_obstacle(&s, g));
            if owns(s.x, s.y, ox, oy) {
                let first = b.colors.len();
                draw_solid(b, pal, &af, &s, g, ox, oy, detail);
                if is_board(&s) && detail {
                    signfall::keep(stood, b, &[[s.x, s.y]], &[first, b.colors.len()]);
                }
                if s.kind == plan::MAST {
                    lamps.push([s.x, s.y, g + s.h, LAMP_STREET]);
                }
            }
        }
        let mut specs: Vec<HouseSpec> = Vec::new();
        huts(&ctx.air, &af, &mut specs);
        for i in 0..specs.len() {
            let s = specs[i];
            if !near(s.lcx, s.lcy, ox, oy, 500.0) {
                continue;
            }
            let o = hut_obstacle(&s);
            obs.push(o);
            if owns(s.lcx, s.lcy, ox, oy) {
                sites::add_hut(b, ctx, pal, ox, oy, &s, ask, open);
            }
        }
        // the bays of the car park, painted on the apron
        let (da, db) = (plan::dir_a(&af), plan::dir_b(&af));
        for k in 0..4 {
            let c = plan::at(&af, plan::PARK[0] + ((k as f64) - 1.5) * plan::BAY, plan::PARK[1]);
            if !near(c.0, c.1, ox, oy, 200.0) {
                continue;
            }
            let (x, y) = (c.0 - ox, c.1 - oy);
            let corner = |a: f64, f: f64| (x + da.0 * a + db.0 * f, y + da.1 * a + db.1 * f);
            b.mat = MAT_PAINT;
            road_poly(b, hn, lifts, &[corner(-4.0, -120.0), corner(4.0, -120.0), corner(4.0, 120.0), corner(-4.0, 120.0)], LIFT_BAY, pal.marker, false);
            b.mat = MAT_PLAIN;
        }
    }
    b.mat = MAT_PLAIN;
}
