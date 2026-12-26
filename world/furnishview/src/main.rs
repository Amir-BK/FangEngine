// furnishview - a picture of furnished floors with the roof off, or of the pieces one by one, to look at what furnish.rs and
// furniture.rs make. Software renderer, FANG v2 frames (bridge/snapshot.mjs writes them to a PNG).
//   furnishview plan SEED MODULES STOREYS WIDTH DEPTH [PITCH [FLOOR]]   the house of that plan seed: all storeys side by side, or one
//   furnishview kind NAME N [PITCH [FLOOR]]                       the Nth sample of a kind of building (worldlib's samples.rs; roomcheck prints both)
//   furnishview row HOUSE [PITCH]                               every kind of piece in rows, in the colours of house HOUSE
// From Git Bash (build first: bash tools/wsl.sh EXAMPLES=furnishview tools/build-rustc.sh):
//   MSYS_NO_PATHCONV=1 node bridge/snapshot.mjs --frames 1 --out build/p.png -- wsl -d rattle -u root -- /mnt/.../build/furnishview-rustc plan 7 3 2 800 560
// Walls are cut low (the back one of the house is left higher) so that one sees in.

use fang::batch::{Batch, MAT_PLAIN};
use fang::color::Color;
use fang::host::Host;
use fang::math::{Quat, Vec3, PI};
use fang::render::Renderer;
use worldgen::furnish::{
    floor_geo, furnish, kind_name, Piece, Rect, KINDS, OF_SEED,
};
use worldgen::hash::Seed;
use worldgen::houseplan::{HousePlan, ROOM_BATHROOM, ROOM_BEDROOM, ROOM_KITCHEN, ROOM_LIVING};
use worldgen::houseplanner::house_plan;
use worldgen::terrain::HOME_STOREY;
use worldlib::furniture::{add_piece, Place};
use worldlib::gfx::Pal;
use worldlib::housewalk::{PlanSlot, GROUND_UP};
use worldlib::samples::{inside, samples};
use worldlib::sites::storey;
use worldlib::town::HouseSpec;
use worldlib::shapes::{pt, quad_pts};

const W: i32 = 1280;
const H: i32 = 900;

fn slab(b: &mut Batch, r: &Rect, ox: f64, h0: f64, h1: f64, col: Color) {
    let inside = pt(ox + (r.x0 + r.x1) * 0.5, (h0 + h1) * 0.5, (r.y0 + r.y1) * 0.5);
    let p = [
        pt(ox + r.x0, h0, r.y0), pt(ox + r.x1, h0, r.y0), pt(ox + r.x1, h0, r.y1), pt(ox + r.x0, h0, r.y1),
        pt(ox + r.x0, h1, r.y0), pt(ox + r.x1, h1, r.y0), pt(ox + r.x1, h1, r.y1), pt(ox + r.x0, h1, r.y1),
    ];
    quad_pts(b, p[4], p[5], p[6], p[7], inside, col);
    for i in 0..4 {
        let j = (i + 1) % 4;
        quad_pts(b, p[i], p[j], p[j + 4], p[i + 4], inside, col);
    }
}

// The wall less the holes in it.
fn draw_floor(b: &mut Batch, pal: &Pal, plan: &HousePlan, pieces: &Vec<Piece>, w: f64, d: f64, storey: f64, only: Option<usize>) -> f64 {
    let mut shown = 0;
    for k in 0..plan.floors.len() {
        if only.is_some() && only != Some(k) {
            continue;
        }
        let ox = (shown as f64) * (w + 60.0);
        shown += 1;
        let geo = floor_geo(plan, w, d, k);
        let cx = w / plan.cw as f64;
        let cy = d / plan.ch as f64;
        for room in plan.floors[k].rooms.iter() {
            let col = if room.kind == ROOM_LIVING {
                pal.hex(0xb08d62)
            } else if room.kind == ROOM_KITCHEN {
                pal.hex(0xb3ad9c)
            } else if room.kind == ROOM_BEDROOM {
                pal.hex(0x9d8466)
            } else if room.kind == ROOM_BATHROOM {
                pal.hex(0x93aaac)
            } else {
                pal.hex(0x8f7a5e)
            };
            for q in room.rects.iter() {
                // the floor runs on to the middle of the wall half a cell beyond
                let x1 = ((q[2] + 0.5) * cx).min(w);
                let y1 = ((q[3] + 0.5) * cy).min(d);
                let x0 = if q[0] < 0.5 { 0.0 } else { (q[0] + 0.5) * cx };
                let y0 = if q[1] < 0.5 { 0.0 } else { (q[1] + 0.5) * cy };
                let p = [pt(ox + x0, 0.0, y0), pt(ox + x1, 0.0, y0), pt(ox + x1, 0.0, y1), pt(ox + x0, 0.0, y1)];
                quad_pts(b, p[0], p[1], p[2], p[3], pt(ox + (x0 + x1) * 0.5, -10.0, (y0 + y1) * 0.5), col);
            }
        }
        let plaster = pal.hex(0xd8d2c4);
        for wall in geo.walls.iter() {
            let high = if wall.along_x && wall.r.y0 < 1.0 { 58.0 } else { 26.0 };
            let (mut lo, end) = if wall.along_x { (wall.r.x0, wall.r.x1) } else { (wall.r.y0, wall.r.y1) };
            while lo < end - 0.01 {
                // the next hole in this wall after lo
                let mut next = end;
                let mut hole = None;
                for h in geo.holes.iter() {
                    let (v0, v1) = if wall.along_x { (wall.r.y0, wall.r.y1) } else { (wall.r.x0, wall.r.x1) };
                    if h.along_x == wall.along_x && h.t0 < v1 - 0.5 && h.t1 > v0 + 0.5 && h.hi > lo + 0.01 && h.lo.max(lo) < next {
                        next = h.lo.max(lo);
                        hole = Some(*h);
                    }
                }
                let part = |u0: f64, u1: f64| {
                    if wall.along_x {
                        Rect { x0: u0, y0: wall.r.y0, x1: u1, y1: wall.r.y1 }
                    } else {
                        Rect { x0: wall.r.x0, y0: u0, x1: wall.r.x1, y1: u1 }
                    }
                };
                if next > lo + 0.01 {
                    slab(b, &part(lo, next), ox, 0.0, high, plaster);
                }
                match hole {
                    Some(h) => {
                        let u1 = h.hi.min(end);
                        if !h.door {
                            slab(b, &part(next, u1), ox, 0.0, 14.0, plaster);
                            slab(b, &part(next, u1), ox, 14.0, 18.0, pal.hex(0x8fc0e8));
                        }
                        lo = u1;
                    }
                    None => lo = end,
                }
            }
        }
        for s in geo.stairs.iter() {
            for t in 0..6 {
                let f = t as f64 / 6.0;
                let mut r = s.r;
                // the steps rise away from the foot
                if s.foot.y0 >= s.r.y1 - 0.1 {
                    r.y1 = s.r.y1 - (s.r.y1 - s.r.y0) * f;
                } else if s.foot.y1 <= s.r.y0 + 0.1 {
                    r.y0 = s.r.y0 + (s.r.y1 - s.r.y0) * f;
                } else if s.foot.x0 >= s.r.x1 - 0.1 {
                    r.x1 = s.r.x1 - (s.r.x1 - s.r.x0) * f;
                } else {
                    r.x0 = s.r.x0 + (s.r.x1 - s.r.x0) * f;
                }
                let base = pal.hex(if s.from_here { 0x6e5138 } else { 0x2e2a28 });
                slab(b, &r, ox, f * 30.0, f * 30.0 + 5.0, base.scaled(1.0 + f as f32 * 0.6));
            }
        }
        for p in pieces.iter() {
            if p.floor != k {
                continue;
            }
            let at = Place { x: ox, y: 0.0, ux: 1.0, uy: 0.0, vx: 0.0, vy: 1.0, z: -(k as f64) * storey, storey: storey };
            add_piece(b, p, &at, pal);
        }
    }
    for p in pieces.iter() {
        eprintln!("f{} room {} {:<13} at {:6.1} {:6.1} half {:5.1} {:5.1} turn {}", p.floor, p.room, kind_name(p.kind), p.x, p.y, p.hx, p.hy, p.turn);
    }
    (shown as f64) * (w + 60.0) - 60.0
}

// The sizes furnish.rs gives each kind: width, depth, height, bottom.
fn sizes(kind: u8) -> (f64, f64, f64, f64) {
    const S: [(f64, f64, f64, f64); KINDS] = [
        (54.0, 70.0, 34.0, 0.0), (16.0, 15.0, 17.0, 0.0), (10.0, 10.0, 15.0, 0.0), (52.0, 20.0, 62.0, 0.0), (40.0, 17.0, 25.0, 0.0), (40.0, 21.0, 25.0, 0.0),
        (15.0, 15.0, 30.0, 0.0), (46.0, 12.0, 60.0, 0.0), (68.0, 30.0, 28.0, 0.0), (30.0, 28.0, 28.0, 0.0), (34.0, 20.0, 13.0, 0.0), (40.0, 13.0, 36.0, 0.0),
        (70.0, 50.0, 1.0, 0.0), (62.0, 34.0, 25.0, 0.0), (30.0, 20.0, 30.0, 0.0), (22.0, 20.0, 30.0, 0.0), (22.0, 21.0, 58.0, 0.0), (30.0, 20.0, 36.0, 0.0),
        (58.0, 28.0, 18.0, 0.0), (17.0, 24.0, 25.0, 0.0), (24.0, 17.0, 28.0, 0.0), (14.0, 14.0, 52.0, 0.0), (14.0, 14.0, 30.0, 0.0), (30.0, 1.5, 17.0, 14.0),
        (24.0, 1.5, 20.0, 14.0), (32.0, 13.0, 19.0, 0.0), (12.0, 12.0, 54.0, 0.0),
    ];
    S[kind as usize]
}

fn draw_row(b: &mut Batch, pal: &Pal, house: u32) -> (f64, f64) {
    let per_row = 7;
    for kind in 0..KINDS {
        let (w, d, h, base) = sizes(kind as u8);
        let x = (kind % per_row) as f64 * 90.0 + 45.0;
        let y = (kind / per_row) as f64 * 100.0 + 50.0;
        let p = Piece { kind: kind as u8, floor: 0, room: 0, x: x, y: y, hx: w * 0.5, hy: d * 0.5, base: base, height: h, turn: 0, blocks: true, house: house, tint: house.wrapping_mul(31).wrapping_add(kind as u32), state: OF_SEED };
        add_piece(b, &p, &Place::flat(), pal);
    }
    let w = per_row as f64 * 90.0;
    let d = ((KINDS + per_row - 1) / per_row) as f64 * 100.0;
    let q = [pt(0.0, -0.1, 0.0), pt(w, -0.1, 0.0), pt(w, -0.1, d), pt(0.0, -0.1, d)];
    quad_pts(b, q[0], q[1], q[2], q[3], pt(w * 0.5, -10.0, d * 0.5), pal.hex(0x9b978c));
    (w, d)
}

// What is built into storey k besides its furniture, moved from the world's frame (`all`, samples::inside) to the picture's, whose x runs
// the other way: so the triangles are turned round.
fn draw_fittings(b: &mut Batch, all: &Batch, s: &HouseSpec, k: usize, ox: f64) {
    let (z0, z1) = ((s.level(k as i32) + GROUND_UP) * 0.01, (s.level(k as i32 + 1) + GROUND_UP) * 0.01);
    for t in 0..all.colors.len() {
        let p: Vec<Vec3> = (0..3).map(|c| all.positions[all.indices[t * 3 + c] as usize]).collect();
        let mid = (p[0].y + p[1].y + p[2].y) as f64 / 3.0;
        if mid < z0 - 0.02 || mid >= z1 - 0.02 {
            continue;
        }
        let at: Vec<u32> = p.iter().map(|v| {
            let to = Vec3::new(((ox + s.w * 0.5 - s.shift) * 0.01) as f32 - v.x, v.y - z0 as f32, v.z + ((s.d - s.front_b) * 0.01) as f32);
            b.add_vertex(to)
        }).collect();
        b.mat = all.mats[t];
        b.add_tri(at[0], at[2], at[1], all.colors[t]);
    }
    b.mat = MAT_PLAIN;
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut num: Vec<f64> = Vec::new();
    let kind = args.len() > 3 && args[1] == "kind";
    for a in args.iter().skip(if kind { 3 } else { 2 }) {
        num.push(a.parse().expect("a number"));
    }
    let row = args.len() > 1 && args[1] == "row";
    if !kind && !(row && num.len() >= 1) && !(args.len() > 1 && args[1] == "plan" && num.len() >= 5) {
        eprintln!("usage: furnishview plan SEED MODULES STOREYS WIDTH DEPTH [PITCH] | furnishview kind NAME N [PITCH [FLOOR]] | furnishview row HOUSE [PITCH]");
        std::process::exit(2);
    }
    let pal = Pal::new();
    let mut b = Batch::new();
    b.mat = MAT_PLAIN;
    let (span_x, span_y, pitch) = if row {
        let (w, d) = draw_row(&mut b, &pal, num[0] as u32);
        (w, d, if num.len() > 1 { num[1] } else { 32.0 })
    } else if kind {
        let all = samples(60);
        let s = all.iter().filter(|s| s.name == args[2]).nth((num[0] as usize).max(1) - 1).expect("no such sample").spec;
        let seed = Seed::new("dda");
        let mut slot = PlanSlot::new(&seed, &s, 0, 0);
        while !slot.ready() {
            slot.furnish_next(&seed, &s);
        }
        let w = draw_floor(&mut b, &pal, &slot.plan, &slot.pieces, s.w, s.d, storey(s.civic), if num.len() > 2 { Some(num[2] as usize) } else { None });
        let mut fittings = Batch::new();
        inside(&mut fittings, &pal, &s);
        let mut shown = 0;
        for k in 0..slot.plan.floors.len() {
            if num.len() <= 2 || num[2] as usize == k {
                draw_fittings(&mut b, &fittings, &s, k, (shown as f64) * (s.w + 60.0));
                shown += 1;
            }
        }
        (w, s.d, if num.len() > 1 { num[1] } else { 62.0 })
    } else {
        let plan = house_plan(num[0] as u32, num[1] as i32, num[2] as i32);
        let pieces = furnish(&plan, num[3], num[4], num[0] as u32);
        let w = draw_floor(&mut b, &pal, &plan, &pieces, num[3], num[4], HOME_STOREY, if num.len() > 6 { Some(num[6] as usize) } else { None });
        (w, num[4], if num.len() > 5 { num[5] } else { 62.0 })
    };
    b.finish();
    eprintln!("triangles {}", b.triangle_count());
    let mut r = Renderer::new(W, H);
    r.light_dir = Vec3::new(-0.35, 0.8, 0.5);
    r.ambient = 0.45;
    r.fog_color = Color::rgb(40, 44, 52);
    r.fog_start = 900.0;
    r.fog_end = 1000.0;
    let fov = 24.0f32 * PI / 180.0;
    let pitch = pitch as f32 * PI / 180.0;
    let tan_y = fang::math::tan(fov * 0.5);
    let tan_x = tan_y * (W as f32) / (H as f32);
    let half_x = (span_x as f32) * 0.005 * 1.06;
    let half_y = (span_y as f32) * 0.005 * fang::math::sin(pitch) * 1.1 + 0.4;
    let dist = (half_x / tan_x).max(half_y / tan_y) + (span_y as f32) * 0.005 * fang::math::cos(pitch);
    let target = Vec3::new((span_x * 0.005) as f32, 0.1, (span_y * 0.005) as f32);
    r.camera.fov_y = fov;
    r.camera.near = 0.2;
    r.camera.far = 900.0;
    r.camera.orientation = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), -pitch);
    r.camera.position = target + Vec3::new(0.0, fang::math::sin(pitch), fang::math::cos(pitch)) * dist;
    let mut host = Host::new(W, H);
    while host.poll().is_some() {
        r.begin_frame(Color::rgb(40, 44, 52));
        r.draw_batch(&b, Vec3::ZERO);
        host.present(&r.fb);
    }
}
