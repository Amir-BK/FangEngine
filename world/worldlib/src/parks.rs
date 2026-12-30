// Public lots face their street. Positions below are relative to the middle of
// the old building footprint, with +f towards the road, height above the pad.
use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_DIRT, MAT_ENAMEL};
use fang::math::{cos, sin, Vec3};
use worldgen::civic::{park, SQUARE};
use worldgen::hash::hash2;
use worldgen::terrain::Ctx;

use crate::beds::{self, Bed};
use crate::gfx::Pal;
use crate::obstacle::{Obstacle, KIND_FENCE, KIND_POLE};
use crate::shapes::{link, prism, quad_pts, tri_pts};
use crate::solids::{shell, Here};
use crate::town::{grid_spec_of, house_centre, organic_spec_of, Frame, HouseSpec};

pub fn lots(ctx: &Ctx, out: &mut Vec<HouseSpec>) {
    if !ctx.seed.civic {
        return;
    }
    for i in 0..ctx.nlots {
        if park(ctx.lots[i].civic) {
            out.push(grid_spec_of(&ctx.seed, &ctx.lots[i], ctx.lot_h[i]));
        }
    }
    for i in 0..ctx.olots.len() {
        if park(ctx.olots[i].civic) {
            out.push(organic_spec_of(&ctx.seed, &ctx.olots[i]));
        }
    }
}

pub fn add(b: &mut Batch, ctx: &Ctx, pal: &Pal, obs: &mut Vec<Obstacle>, keep: &mut Vec<[f64; 6]>, beds: &mut Vec<Bed>, cx: i32, cy: i32, detail: bool) {
    let mut list = Vec::new();
    lots(ctx, &mut list);
    let ox = cx as f64 * 1000.0;
    let oy = cy as f64 * 1000.0;
    for i in 0..list.len() {
        let s = list[i];
        let (x, y) = house_centre(&s);
        let fr = Frame { x: x - ox, y: y - oy, fx: s.fx, fy: s.fy };
        if (fr.x - 500.0).abs().max((fr.y - 500.0).abs()) > 1100.0 {
            continue;
        }
        let w = s.w * 0.5 - 6.0;
        let d = s.d * 0.5;
        let z = s.base;
        let square = s.civic == SQUARE;
        keep.push([x, y, -s.fy, s.fx, w, d]);
        // Collision follows the individual objects, leaving the aisles open.
        let mut solid = |u: f64, v: f64, hw: f64, hd: f64, h: f64| {
            let mut o = Obstacle::new(if hd == 0.0 { KIND_POLE } else { KIND_FENCE });
            o.x = x - s.fy * u + s.fx * v;
            o.y = y + s.fx * u + s.fy * v;
            o.ux = -s.fy;
            o.uy = s.fx;
            o.hu = hw;
            o.hv = hd;
            o.z0 = z - 3.0;
            o.top = z + h;
            obs.push(o);
        };
        let variant = (hash2(s.lcx.floor() as i32, s.lcy.floor() as i32, 1580) * 6.0) as i32;
        let center = w * 0.44;
        if square {
            solid(62.0 - w, d - 38.0, 36.0, 18.0, 26.0);
            solid(w - 62.0, d - 38.0, 9.0, 0.0, 50.0);
            solid(-center, 0.0, 45.0, 45.0, 216.0);
            solid(center, 0.0, 87.0, 0.0, 28.0);
            solid(center, 0.0, 19.0, 0.0, if variant % 3 == 0 { 96.0 } else { 54.0 });
        } else {
            solid(-128.0, -26.0, 38.0, 34.0, 162.0);
            solid(-128.0, 55.0, 17.0, 49.0, 54.0);
            solid(108.0, 72.0, 51.0, 0.0, 39.0);
            for u in [78.0, 146.0] {
                solid(u, -77.0, 19.0, 9.0, 22.0);
            }
            for u in [38.0, 186.0] {
                for v in [-117.0, -37.0] {
                    solid(u, v, 4.0, 0.0, 80.0);
                }
            }
        }
        for side in [-1.0, 1.0] {
            solid(side * 108.0, -d + 20.0, 46.0, 12.0, 35.0);
        }
        // Draw once even where a rotated lot spans four chunks.
        if fr.x < 0.0 || fr.x >= 1000.0 || fr.y < 0.0 || fr.y >= 1000.0 {
            continue;
        }
        b.mat = MAT_CONCRETE;
        let paving = if square { 0xb8aea0 } else { 0xc1a574 };
        fr.cuboid(b, -w, w, -d, d, z - 7.0, z + 2.0, pal.hex(paving));
        for side in [-1.0, 1.0] {
            let u = side * (w - 6.0);
            // (a little over the paving's edge, not in line with it)
            fr.cuboid(b, u - 6.6, u + 6.6, -d - 0.6, d + 0.6, z + 1.0, z + 5.0, pal.hex(0x817a70));
            bench(b, pal, &fr, side * 108.0, -d + 20.0, z);
        }
        if square {
            for k in -2..3 {
                let v = d * k as f64 / 3.0;
                fr.cuboid(b, -w + 12.0, w - 12.0, v - 1.5, v + 1.5, z + 1.5, z + 2.5, pal.hex(0x83776c));
            }
            planter(b, pal, &fr, 62.0 - w, d - 38.0, z);
            if detail && pal.rich {
                beds.push(earth(&fr, 62.0 - w, d - 38.0, z, s.lcx.floor() as i32));
            }
            let pump = Frame {
                x: x - ox - s.fy * (w - 62.0) + s.fx * (d - 38.0),
                y: y - oy + s.fx * (w - 62.0) + s.fy * (d - 38.0),
                fx: s.fx, fy: s.fy,
            };
            crate::waterpoints::pump(b, pal, &pump, z + 2.0, variant % 2 == 0);
            b.mat = MAT_CONCRETE;
            monument(b, pal, &fr, -center, z, variant >= 3);
            fountain(b, pal, &fr, center, z, variant % 3, detail);
        } else {
            playground(b, pal, &fr, z, variant % 2 == 0);
        }
        b.mat = MAT_PLAIN;
    }
}

pub const SAMPLES: [&str; 8] = ["bench", "planter", "worker monument", "rocket monument", "cascade fountain", "crown fountain", "octagonal fountain", "playground"];

// One of a square's or a playground's things by itself at the batch's origin, for the tools that look at them (world/propview).
pub fn sample(b: &mut Batch, pal: &Pal, what: usize) -> Option<Bed> {
    let fr = Frame { x: 0.0, y: 0.0, fx: 0.0, fy: 1.0 };
    match what {
        0 => bench(b, pal, &fr, 0.0, 0.0, 0.0),
        1 => planter(b, pal, &fr, 0.0, 0.0, 0.0),
        2 | 3 => monument(b, pal, &fr, 0.0, 0.0, what == 3),
        4..=6 => fountain(b, pal, &fr, 0.0, 0.0, what as i32 - 4, true),
        _ => playground(b, pal, &fr, 0.0, true),
    }
    b.mat = MAT_PLAIN;
    if what == 1 { Some(earth(&fr, 0.0, 0.0, 0.0, 3)) } else { None }
}

// The bench of all streets and gardens, longer (oldyard.rs). Its back is to the edge of the square.
fn bench(b: &mut Batch, pal: &Pal, fr: &Frame, a: f64, f: f64, z: f64) {
    let (x, y) = (fr.x - fr.fy * a + fr.fx * f, fr.y + fr.fx * a + fr.fy * f);
    crate::oldyard::bench(b, pal, &Here::new(x, y, z + 1.6, -fr.fy, fr.fx), 46.0, 3, (a * 7.0 + z + fr.x) as i32);
    b.mat = MAT_CONCRETE;
}

// A trough of washed concrete on two feet, its sides leaning out to a smooth rim, a corner of it chipped; full of earth. The flowers in it
// are beds.rs' (`earth`).
fn planter(b: &mut Batch, pal: &Pal, fr: &Frame, a: f64, f: f64, z: f64) {
    let h = Here::new(fr.x - fr.fy * a + fr.fx * f, fr.y + fr.fx * a + fr.fy * f, z, -fr.fy, fr.fx);
    let ring = |u: f64, w: f64, t: f64| vec![h.at(-u, -w, t), h.at(u, -w, t), h.at(u, w, t), h.at(-u, w, t)];
    let (washed, smooth) = (pal.hex(0x827c70), pal.hex(0x99958a));
    b.mat = MAT_CONCRETE;
    for u in [-20.0, 20.0] {
        h.stump(b, u - 5.0, u + 5.0, -11.0, 11.0, 0.0, 6.0, smooth.scaled(0.7));
    }
    shell(b, &vec![ring(28.0, 11.5, 5.0), ring(33.5, 16.0, 21.0)], true, false, washed);
    // the panels between plain ribs
    for i in 0..5 {
        let u = -28.0 + 14.0 * i as f64;
        for s in [-1.0, 1.0] {
            h.board(b, [u * 0.90, s * 11.9, 5.4], [u * 1.06, s * 16.2, 21.0], [1.3, 0.0, 0.0], 0.7, smooth.scaled(0.92));
        }
    }
    // the rim, up its outside, over its top and down to the earth
    shell(b, &vec![ring(34.0, 16.4, 20.6), ring(36.0, 18.0, 21.4), ring(36.0, 18.0, 25.4), ring(32.6, 14.8, 25.8), ring(32.2, 14.4, 23.0)], true, false, smooth);
    h.block(b, 32.4, 36.3, 14.6, 18.3, 23.4, 26.0, pal.hex(0x6d675d));
    b.mat = MAT_DIRT;
    let g = ring(32.4, 14.6, 23.6);
    crate::solids::face(b, [g[0], g[1], g[2], g[3]], h.at(0.0, 0.0, 0.0), pal.hex(0x4c4034));
    b.mat = MAT_CONCRETE;
}

// The earth in that planter.
fn earth(fr: &Frame, a: f64, f: f64, z: f64, seed: i32) -> Bed {
    Bed { kind: beds::PLANTER, tint: (seed & 3) as u8, x: fr.x - fr.fy * a + fr.fx * f, y: fr.y + fr.fx * a + fr.fy * f, ux: -fr.fy, uy: fr.fx, len: 60.0, wid: 26.0, level: z + 23.4, seed: seed }
}

// A bronze foundry worker and a space-age memorial on the same granite steps.
fn monument(b: &mut Batch, pal: &Pal, fr: &Frame, a: f64, z: f64, space: bool) {
    let stone = pal.hex(0x874f44);
    let trim = pal.hex(0x55433f);
    let gold = pal.hex(0xd8ad56);
    for (r, h, top, c) in [(53.0, 2.0, 9.0, trim), (46.0, 9.0, 16.0, stone), (37.0, 16.0, 23.0, trim), (29.0, 23.0, 78.0, stone), (34.0, 78.0, 84.0, trim)] {
        fr.cuboid(b, a - r, a + r, -r, r, z + h, z + top, c);
    }
    let p = |u, f, h| fr.at(a + u, f, z + h);
    b.mat = MAT_PLAIN;
    fr.cuboid(b, a - 19.0, a + 19.0, 28.0, 31.0, z + 36.0, z + 66.0, pal.hex(0x333531));
    for i in 0..5 {
        let at = |n: i32| {
            let t = n as f32 * 0.62831855;
            let r = if n % 2 == 0 { 10.0 } else { 4.4 };
            p(sin(t) as f64 * r, 31.6, 53.0 + cos(t) as f64 * r)
        };
        let n = i * 2;
        quad_pts(b, p(0.0, 31.6, 53.0), at(n - 1), at(n), at(n + 1), p(0.0, 29.0, 53.0), gold);
    }
    for h in [40.0, 43.0] {
        fr.cuboid(b, a - 12.0, a + 12.0, 31.0, 31.5, z + h, z + h + 1.0, gold);
    }
    if space {
        let alloy = pal.hex(0xbac9cb);
        let p = |u, f, h| p(u + (h - 84.0) * 0.26, f, h);
        for side in [-1.0, 1.0] {
            link(b, p(16.0 * side, 0.0, 84.0), p(0.0, 0.0, 160.0), 10.0, 3.0, alloy);
        }
        link(b, p(0.0, 0.0, 83.0), p(0.0, 0.0, 160.0), 15.0, 6.0, pal.hex(0x727f85));
        link(b, p(0.0, 0.0, 149.0), p(0.0, 0.0, 181.0), 9.0, 9.0, alloy);
        link(b, p(0.0, 0.0, 181.0), p(0.0, 0.0, 206.0), 9.0, 0.7, pal.hex(0xb3442d));
        for side in [-1.0, 1.0] {
            let tip = p(side * 21.0, 0.0, 140.0);
            for f in [-3.0, 3.0] {
                tri_pts(b, p(0.0, 0.0, 171.0), p(0.0, 0.0, 146.0), tip, p(0.0, f, 146.0), alloy);
            }
        }
        return;
    }
    // Cast the worker in verdigris bronze. The flat cap, jacket, boots and
    // moustache come from the same parts the survivors wear.
    let worker = crate::statues::Cast {
        pose: crate::statues::WORKER, origin: p(0.0,0.0,84.0),
        front: Vec3::new(fr.fx as f32,0.0,fr.fy as f32), scale: 0.0064,
        base: pal.hex(0x82a293), shadow: pal.hex(0x253932),
    };
    worker.draw(b);
    let iron = pal.hex(0x3b544c);
    let handle = |h| worker.at(Vec3::new(-53.0,h,32.0));
    link(b,handle(138.0),handle(202.0),1.65,1.45,iron);
    link(b,handle(137.0),handle(141.0),2.0,2.0,pal.hex(0x698979));
    // The hammer has a broad striking face and two bevelled ends.
    let at = |x: f32| worker.at(Vec3::new(-53.0+x,198.0,32.0));
    let worn = pal.hex(0x658175);
    link(b,at(-17.0),at(-14.0),4.2,5.2,worn);
    link(b,at(-14.0),at(14.0),5.2,5.2,iron);
    link(b,at(14.0),at(17.0),5.2,4.2,worn);
}

// Three cast-concrete fountains. A stepped cascade, a crown of angled
// nozzles and a drained octagonal basin with the original pipework exposed.
fn fountain(b: &mut Batch, pal: &Pal, fr: &Frame, a: f64, z: f64, kind: i32, detail: bool) {
    let x = fr.x - fr.fy * a;
    let y = fr.y + fr.fx * a;
    let p = |u, f, h| fr.at(a + u, f, z + h);
    let stone = pal.hex(0xd1c4aa);
    let tile = pal.hex(0x316d77);
    let metal = pal.hex(0x7c704c);
    let octagonal = kind == 2;
    let n = if octagonal { 8 } else { 20 };
    b.mat = MAT_CONCRETE;
    prism(b, x, y, z + 2.0, 89.0, 7.0, n, true, stone);
    prism(b, x, y, z + 9.0, 84.0, 12.0, n, false, tile);
    let at = |i: usize, r: f64, h| {
        let t = (i % n) as f32 * 6.2831855 / n as f32;
        p(r * cos(t) as f64, r * sin(t) as f64, h)
    };
    for i in 0..n {
        let mid = (at(i, 81.0, 19.0) + at(i + 1, 81.0, 19.0)) * 0.5;
        for (r, h, rr, hh) in [(84.0, 21.0, 88.0, 26.0), (88.0, 26.0, 74.0, 26.0), (74.0, 26.0, 74.0, 9.0)] {
            quad_pts(b, at(i, r, h), at(i + 1, r, h), at(i + 1, rr, hh), at(i, rr, hh), mid, stone);
        }
    }
    // Exposed lime scale and silt on the floor of the empty pool.
    prism(b, x, y, z + 9.0, 68.0, 0.25, n, true, pal.hex(0xaca28a));
    prism(b, x, y, z + 9.2, 60.0, 0.25, n, true, pal.hex(0x958062));
    if detail {
        // A rusted drain and spalled concrete make the dry bottom legible.
        fr.cuboid(b,a+28.0,a+42.0,10.0,23.0,z+9.4,z+9.8,pal.hex(0x382e26));
        for j in 0..5 {
            let u = a+29.0+3.0*j as f64;
            fr.cuboid(b,u,u+1.3,10.0,23.0,z+9.8,z+10.2,metal);
        }
        for i in 0..8 {
            let u = (i*13 % 39) as f64 - 35.0;
            let v = (i*11 % 19) as f64 + 30.0;
            link(b,p(u,v,9.4),p(u+3.0,v+1.0,10.0),3.3,1.8,stone);
        }
    }
    let shaft = if kind == 0 { 91.0 } else { 54.0 };
    prism(b, x, y, z + 9.0, 12.0, shaft - 9.0, 10, true, metal);
    if kind == 0 {
        for (h, r) in [(49.0, 49.0), (80.0, 29.0)] {
            link(b, p(0.0, 0.0, h - 12.0), p(0.0, 0.0, h), 11.0, r, stone);
            prism(b, x, y, z + h, r as f64, 5.0, 15, true, stone);
            prism(b, x, y, z + h + 5.0, r as f64 - 4.0, 0.4, 15, true, pal.hex(0x988568));
        }
    }
    if !detail {
        return;
    }
    for i in 0..8 {
        let t = i as f32 * 0.7853982;
        let radial = |r: f64, h| p(r * cos(t) as f64, r * sin(t) as f64, h);
        if octagonal {
            link(b, radial(0.0, 11.0), radial(58.0, 11.0), 2.4, 2.4, metal);
            link(b, radial(58.0, 11.0), radial(56.0, 22.0), 2.4, 1.7, metal);
            continue;
        }
        let start = if kind == 0 { 94.0 } else { 44.0 };
        let r = if kind == 0 { 12.0 } else { 22.0 };
        link(b, radial(0.0, start - 11.0), radial(r, start), 3.8, 2.3, metal);
        link(b, radial(r, start), radial(r+0.8, start+0.6), 1.6, 1.6, pal.hex(0x312f2a));
    }
}

fn playground(b: &mut Batch, pal: &Pal, fr: &Frame, z: f64, blue: bool) {
    let red = pal.hex(0x94493a);
    let teal = pal.hex(0x3f6f74);
    let yellow = pal.hex(0xb0914e);
    let steel = pal.hex(0x8b8d87);
    let paint = if blue { teal } else { red };
    let accent = if blue { red } else { teal };
    let p = |x, y, h| fr.at(x, y, z + h);
    b.mat = MAT_ENAMEL;
    // A two-seat swing on welded A frames.
    for x in [38.0, 186.0] {
        for y in [-117.0, -37.0] {
            link(b, p(x, y, 1.0), p(x, -77.0, 91.0), 3.8, 3.2, accent);
        }
        link(b, p(x, -106.0, 26.0), p(x, -48.0, 26.0), 2.3, 2.3, yellow);
    }
    link(b, p(32.0, -77.0, 91.0), p(192.0, -77.0, 91.0), 4.0, 4.0, yellow);
    for x in [78.0, 146.0] {
        for side in [-17.0, 17.0] {
            link(b, p(x + side, -77.0, 91.0), p(x + side, -77.0, 21.0), 1.2, 1.2, steel);
        }
        fr.cuboid(b, x - 19.0, x + 19.0, -86.0, -68.0, z + 18.0, z + 22.0, paint);
    }
    // Rocket climbing frame, access ladder and flared metal chute.
    let q = |x, y, h| p(-128.0 + x, -26.0 + y, h);
    for x in [-29.0, 29.0] {
        for y in [-29.0, 29.0] {
            link(b, q(x, y, 1.0), q(x, y, 110.0), 3.5, 3.5, paint);
            link(b, q(x, y, 110.0), q(0.0, 0.0, 155.0), 3.0, 3.0, yellow);
        }
        for h in [19.0, 36.0, 53.0, 89.0, 107.0] {
            link(b, q(x, -29.0, h), q(x, 29.0, h), 2.3, 2.3, yellow);
        }
    }
    for k in 1..6 {
        let h = k as f64 * 12.0;
        link(b, q(-29.0, -29.0, h), q(29.0, -29.0, h), 2.0, 2.0, accent);
    }
    link(b, q(0.0, 0.0, 107.0), q(0.0, 0.0, 155.0), 43.0, 1.0, red);
    link(b, q(0.0, 0.0, 155.0), q(0.0, 0.0, 162.0), 4.0, 4.0, yellow);
    fr.cuboid(b, -160.0, -96.0, -58.0, 6.0, z + 65.0, z + 70.0, paint);
    for (v, h, end, low) in [(31.0, 70.0, 111.0, 13.0), (111.0, 13.0, 135.0, 8.0)] {
        for side in [-1.0, 1.0] {
            quad_pts(b, q(-16.0, v, h), q(16.0, v, h), q(16.0, end, low), q(-16.0, end, low), q(0.0, v, h + side), steel);
            link(b, q(side * 16.0, v, h + 3.0), q(side * 16.0, end, low + 3.0), 3.0, 3.0, red);
        }
    }
    for x in [-13.0, 13.0] {
        link(b, q(x, 116.0, 1.0), q(x, 116.0, 12.0), 2.5, 2.5, paint);
    }
    // Four sectors with hoop handles.
    let mid = p(108.0, 72.0, 12.0);
    let at = |i: i32, r: f64, h| {
        let t = i as f32 * 0.3926991;
        p(108.0 + r * cos(t) as f64, 72.0 + r * sin(t) as f64, h)
    };
    link(b, p(108.0, 72.0, 0.0), p(108.0, 72.0, 39.0), 7.0, 5.0, steel);
    for i in 0..16 {
        let col = if (i / 4) % 2 == 0 { paint } else { yellow };
        tri_pts(b, mid, at(i, 51.0, 12.0), at(i + 1, 51.0, 12.0), p(108.0, 72.0, 0.0), col);
        link(b, at(i, 51.0, 11.0), at(i + 1, 51.0, 11.0), 2.3, 2.3, accent);
        if i % 4 == 0 {
            link(b, mid, at(i, 43.0, 12.0), 2.0, 2.0, accent);
            link(b, at(i, 43.0, 12.0), at(i, 43.0, 38.0), 2.0, 2.0, accent);
            link(b, at(i, 43.0, 38.0), p(108.0, 72.0, 38.0), 2.0, 2.0, accent);
        }
    }
}
