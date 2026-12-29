// roadsigns - the meshes of an island's road signs (worldgen::signs says where they stand and what they say): the signposts of junctions, the
// warnings before the compounds and the kilometre posts. The town signs are townsign.rs's. Near chunks only, for the letters.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::MAT_ENAMEL;
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::outposts::NUCLEAR;
use worldgen::signs::{distance, number, plate_height, text_width, words, Place, Sign, CELL_H, KM, KM_HW, PLATE_FOOT, PLATE_GAP, POST, POST_R, TIP, TO_TOWN, WARN, WARN_HW};
use worldgen::terrain::Ctx;
use worldgen::townname::town_name;

use crate::chunk::surf;
use crate::cyrillic;
use crate::gfx::Pal;
use crate::obstacle::{Obstacle, KIND_POLE};
use crate::signfall::{self, Stood};
use crate::shapes::{disc, prism, pt, quad_pts, tri_pts, SCALE};
use crate::townsign::add_box_oriented;

const SC: f32 = SCALE as f32;
const THICK: f64 = 1.5; // half a plate
const STROKE: f32 = 0.9 * SC;

// A plate's own frame: its middle, to the right and up as who reads it sees them, and out towards him.
#[derive(Clone, Copy)]
struct Face {
    c: Vec3,
    right: Vec3,
    up: Vec3,
    out: Vec3,
}

impl Face {
    // `u` to the right, `v` up, `w` towards the reader, game units.
    fn at(&self, u: f64, v: f64, w: f64) -> Vec3 {
        self.c + self.right * (u as f32 * SC) + self.up * (v as f32 * SC) + self.out * (w as f32 * SC)
    }

    // The face that looks the game's way (nx, ny).
    fn of(c: Vec3, nx: f64, ny: f64) -> Face {
        Face { c: c, right: Vec3::new(ny as f32, 0.0, -nx as f32), up: Vec3::new(0.0, 1.0, 0.0), out: Vec3::new(nx as f32, 0.0, ny as f32) }
    }

    fn rect(&self, b: &mut Batch, u0: f64, v0: f64, u1: f64, v1: f64, w: f64, col: Color) {
        quad_pts(b, self.at(u0, v0, w), self.at(u1, v0, w), self.at(u1, v1, w), self.at(u0, v1, w), self.c, col);
    }

    // `ids` with their middle at (u, v), no wider than `max`.
    fn text(&self, b: &mut Batch, u: f64, v: f64, ids: &[u8], max: f64, h: f64, col: Color) {
        cyrillic::add_text(b, self.at(u, v, THICK + 0.8), self.right, self.up, self.out, ids, max as f32 * SC, h as f32 * SC, STROKE, col);
    }
}

// An arrow plate of length `l` and height `h`, its point at `side` (1 to the reader's right, -1 to the left), `edge` wide of it left off.
fn arrow(b: &mut Batch, f: &Face, l: f64, h: f64, side: f64, edge: f64, w: f64, col: Color) {
    let back = -l * 0.5 + edge;
    let neck = l * 0.5 - TIP - edge * 0.4;
    let tip = l * 0.5 - edge * 1.4;
    let top = h * 0.5 - edge;
    let p = [f.at(back * side, -top, w), f.at(neck * side, -top, w), f.at(tip * side, 0.0, w), f.at(neck * side, top, w), f.at(back * side, top, w)];
    for i in 1..4 {
        tri_pts(b, p[0], p[i], p[i + 1], f.c, col);
    }
}

fn line(b: &mut Batch, ctx: &Ctx, f: &Face, p: &Place, v: f64, l: f64, side: f64, col: Color) {
    let mut name: Vec<u8> = Vec::new();
    if p.to == TO_TOWN {
        let t = town_name(&ctx.seed, p.tx, p.ty);
        for i in 0..t.len {
            name.push(t.cyr[i]);
        }
    } else {
        let w = words(p.to);
        for i in 0..w.len() {
            name.push(w[i]);
        }
    }
    let mut d = [0u8; 8];
    let n = distance(p.dist, &mut d);
    // the body, without the arrow's point
    let left = -l * 0.5 + if side < 0.0 { TIP } else { 0.0 };
    let right = l * 0.5 - if side > 0.0 { TIP } else { 0.0 };
    let far = text_width(n, CELL_H);
    let room = right - left - far - 24.0;
    let wide = text_width(name.len(), CELL_H).min(room);
    f.text(b, left + 7.0 + wide * 0.5, v, &name, room, CELL_H, col);
    f.text(b, right - 7.0 - far * 0.5, v, &d[..n], far + 2.0, CELL_H, col);
}

// False: it has been knocked down, and only a stub stands there.
fn post(b: &mut Batch, ctx: &Ctx, obs: &mut Vec<Obstacle>, pal: &Pal, hn: &[f32; 121], x: f64, y: f64, ox: f64, oy: f64, r: f64, top: f64) -> bool {
    let g = surf(hn, x, y);
    b.mat = MAT_PLAIN;
    if signfall::down(ctx, ox + x, oy + y) {
        signfall::stub(b, x, y, g, r, pal.hex(0x7e848a));
        return false;
    }
    prism(b, x, y, g - 8.0, r, (top - g + 8.0).max(20.0), 6, true, pal.hex(0x7e848a));
    obs.push(signfall::gives(Obstacle::circle(KIND_POLE, ox + x, oy + y, 5.0, g - 2.0, top)));
    true
}

fn signpost(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], obs: &mut Vec<Obstacle>, stood: &mut Vec<Stood>, s: &Sign, ox: f64, oy: f64) {
    let (x, y) = (s.x - ox, s.y - oy);
    let g = surf(hn, x, y);
    let first = b.colors.len();
    if signfall::down(ctx, ox + x, oy + y) {
        post(b, ctx, obs, pal, hn, x, y, ox, oy, POST_R, g);
        return;
    }
    let white = pal.hex(0xf3ebd6);
    let blue = pal.hex(0x1d4e89);
    let brown = pal.hex(0x6b4024);
    let mut foot = PLATE_FOOT;
    for i in 0..s.n {
        let p = s.plates[i];
        let l = p.len;
        let h = plate_height(&p);
        let c = POST_R + l * 0.5;
        let mid = pt(x + p.dx * c, g + foot + h * 0.5, y + p.dy * c);
        let ground = if p.first.to == TO_TOWN { blue } else { brown };
        // (not enamel: its glare washed the white letters out)
        b.mat = MAT_PLAIN;
        for k in 0..2 {
            // the two faces look to the two sides of the way the plate points: on one its point is at the right
            let side = if k == 0 { 1.0 } else { -1.0 };
            let f = Face::of(mid, -p.dy * side, p.dx * side);
            arrow(b, &f, l, h, side, 0.0, THICK, white);
            arrow(b, &f, l, h, side, 1.8, THICK + 0.35, ground);
            let v = if p.more { h * 0.5 - 12.0 } else { 0.0 };
            line(b, ctx, &f, &p.first, v, l, side, white);
            if p.more {
                let left = -l * 0.5 + if side < 0.0 { TIP } else { 1.8 };
                let right = l * 0.5 - if side > 0.0 { TIP } else { 1.8 };
                f.rect(b, left, -h * 0.5 + 1.8, right, v - 11.0, THICK + 0.5, blue);
                f.rect(b, left, v - 11.0, right, v - 10.0, THICK + 0.6, white);
                line(b, ctx, &f, &p.second, -h * 0.5 + 10.5, l, side, white);
            }
            // its upper and lower edge, so that it has thickness from any side
        }
        let a = Face::of(mid, -p.dy, p.dx);
        let back = -l * 0.5;
        let neck = l * 0.5 - TIP;
        let rim = [(back, -h * 0.5), (neck, -h * 0.5), (l * 0.5, 0.0), (neck, h * 0.5), (back, h * 0.5)];
        for k in 0..5 {
            let (u, v) = rim[k];
            let (s2, t) = rim[(k + 1) % 5];
            quad_pts(b, a.at(u, v, -THICK), a.at(s2, t, -THICK), a.at(s2, t, THICK), a.at(u, v, THICK), mid, white);
        }
        foot += h + PLATE_GAP;
    }
    post(b, ctx, obs, pal, hn, x, y, ox, oy, POST_R, g + foot);
    signfall::keep(stood, b, &[[ox + x, oy + y]], &[first, b.colors.len()]);
}

// "СТОЙ! ЗАПРЕТНАЯ ЗОНА", and for the station the trefoil over it.
fn warning(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], obs: &mut Vec<Obstacle>, stood: &mut Vec<Stood>, s: &Sign, ox: f64, oy: f64) {
    const LOW: f64 = 46.0;
    const HIGH: f64 = 54.0;
    let (x, y) = (s.x - ox, s.y - oy);
    let g = surf(hn, x, y);
    let yellow = pal.hex(0xf2c32f);
    let red = pal.hex(0xb32b21);
    let ink = pal.hex(0x1c1e20);
    let steel = pal.hex(0x7e848a);
    let mid = pt(x, g + LOW + HIGH * 0.5, y);
    let f = Face::of(mid, -s.dx, -s.dy);
    // (across the road: its posts stand at the two ends)
    let (rx, ry) = (-s.dy, s.dx);
    let mut whole = true;
    let mut marks = [b.colors.len(); 4];
    let mut posts = [[0.0; 2]; 2];
    for (k, side) in [-1.0, 1.0].iter().enumerate() {
        let at = side * WARN_HW * 0.66;
        let (px, py) = (x + rx * at + s.dx * 3.0, y + ry * at + s.dy * 3.0);
        whole = post(b, ctx, obs, pal, hn, px, py, ox, oy, 2.4, g + LOW + HIGH - 4.0) && whole;
        marks[k + 1] = b.colors.len();
        posts[k] = [ox + px, oy + py];
    }
    if !whole {
        signfall::keep(stood, b, &posts, &marks[..3]); // (the plate has gone with the first of them)
        return;
    }
    b.mat = MAT_ENAMEL;
    add_box_oriented(b, mid, f.right, f.up, f.out, WARN_HW as f32 * SC, (HIGH * 0.5) as f32 * SC, THICK as f32 * SC, steel);
    let (hw, hh) = (WARN_HW, HIGH * 0.5);
    f.rect(b, -hw, -hh, hw, hh, THICK + 0.2, red);
    f.rect(b, -hw + 4.0, -hh + 4.0, hw - 4.0, hh - 4.0, THICK + 0.45, yellow);
    f.text(b, 0.0, 10.0, &[20, 21, 17, 12, 46], 2.0 * hw - 16.0, 19.0, red);
    f.text(b, 0.0, -12.0, &[10, 3, 18, 19, 8, 21, 16, 3, 34, 1, 10, 17, 16, 3], 2.0 * hw - 12.0, 11.5, ink);
    if s.num == NUCLEAR as u32 {
        let c = mid + f.up * ((HIGH * 0.5 + 25.0) as f32 * SC);
        let t = Face { c: c, right: f.right, up: f.up, out: f.out };
        add_box_oriented(b, c, t.right, t.up, t.out, 24.0 * SC, 24.0 * SC, THICK as f32 * SC, ink);
        t.rect(b, -22.0, -22.0, 22.0, 22.0, THICK + 0.3, yellow);
        // three blades and the hub
        for blade in 0..3 {
            let from = 1.0471976 + blade as f32 * 2.0943952;
            for k in 0..4 {
                let a = from + k as f32 * 0.2617994;
                let d = a + 0.2617994;
                let at = |r: f64, a: f32| t.at(r * cos(a) as f64, r * sin(a) as f64, THICK + 0.6);
                quad_pts(b, at(6.5, a), at(19.0, a), at(19.0, d), at(6.5, d), t.c, ink);
            }
        }
        disc(b, t.at(0.0, 0.0, THICK + 0.6), t.right, t.up, t.c, 4.0, ink);
    }
    marks[3] = b.colors.len();
    signfall::keep(stood, b, &posts, &marks);
}

// A low white post with a black band and the kilometre, on both faces.
fn kilometre(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], obs: &mut Vec<Obstacle>, stood: &mut Vec<Stood>, s: &Sign, ox: f64, oy: f64) {
    let (x, y) = (s.x - ox, s.y - oy);
    let g = surf(hn, x, y);
    let white = pal.hex(0xf3ebd6);
    let first = b.colors.len();
    if signfall::down(ctx, s.x, s.y) {
        signfall::stub(b, x, y, g, 5.0, white);
        return;
    }
    let ink = pal.hex(0x1c1e20);
    let mid = pt(x, g + 18.0, y);
    let f = Face::of(mid, -s.dx, -s.dy);
    b.mat = MAT_ENAMEL;
    add_box_oriented(b, mid, f.right, f.up, f.out, KM_HW as f32 * SC, 22.0 * SC, 3.0 * SC, white);
    add_box_oriented(b, mid + f.up * (17.0 * SC), f.right, f.up, f.out, (KM_HW as f32 + 0.3) * SC, 4.0 * SC, 3.3 * SC, ink);
    let mut d = [0u8; 8];
    let n = number(s.num, &mut d);
    for side in [1.0, -1.0] {
        let face = Face::of(mid, -s.dx * side, -s.dy * side);
        // (text() stands off a plate THICK deep: this post is deeper)
        let front = Face { c: face.c + face.out * ((3.0 - THICK) as f32 * SC), right: face.right, up: face.up, out: face.out };
        front.text(b, 0.0, 2.0, &d[..n], 2.0 * KM_HW - 5.0, 13.0, ink);
    }
    b.mat = MAT_PLAIN;
    obs.push(signfall::gives(Obstacle::circle(KIND_POLE, s.x, s.y, KM_HW * 0.7, g - 2.0, g + 40.0)));
    signfall::keep(stood, b, &[[s.x, s.y]], &[first, b.colors.len()]);
}

pub fn add(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], obs: &mut Vec<Obstacle>, keep: &mut Vec<[f64; 6]>, stood: &mut Vec<Stood>, cx: i32, cy: i32) {
    let (ox, oy) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
    for i in 0..ctx.signs.len() {
        let s = ctx.signs[i];
        if s.kind == POST {
            signpost(b, ctx, pal, hn, obs, stood, &s, ox, oy);
            keep.push([s.x, s.y, 1.0, 0.0, 30.0, 30.0]);
        } else if s.kind == WARN {
            warning(b, ctx, pal, hn, obs, stood, &s, ox, oy);
            keep.push([s.x, s.y, -s.dy, s.dx, WARN_HW + 18.0, 28.0]);
        } else if s.kind == KM {
            kilometre(b, ctx, pal, hn, obs, stood, &s, ox, oy);
            keep.push([s.x, s.y, -s.dy, s.dx, KM_HW + 14.0, 20.0]);
        }
    }
    b.mat = MAT_PLAIN;
}
