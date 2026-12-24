// farroads - roads, runways and aprons beyond the chunks: the flat strips that lie on the distant ground (worldvk's FANG_VK_TREES=1, drawn as
// instances of one flat quad by the same pipeline as the distant trees and houses, in tree.vert's third mode). No drawing and no Vulkan in here,
// and no clock: a tile's strips are a pure function of the seed, the tile, the towns option, the far map and the `roads` switch.
//
// Why: the far ground is marched through a map of 60 m texels, which cannot hold a 6 m road, so past the chunks (720 m) every road, runway and
// apron vanished. The strips are drawn where the real ones are: the same centre lines and widths as the chunks' own asphalt (town.rs: add_roads
// for the lattice, add_organic_roads for an organic town's streets, its junction discs and its gate stubs; airfield.rs: the runway, the apron
// and the track), in the colour the chunks give them in the far variant ("asphalt only": no kerbs, dashes or markings; the asphalt's
// patches are the mean of the two palette entries).
//
// The tiles are the forest's (8 x 8 chunks, farforest::TILE_GU). A strip belongs to the chunk its middle is in, because tree.vert hides it
// by that chunk (the chunks that are built draw their own roads); so every strip lies inside one chunk and the tiles' strips are disjoint:
//  * the lattice's roads and the gate stubs run along the axes, so their rectangles are cut exactly by the chunk lines (a road whose centre
//    line is on a chunk line is two strips, one in each chunk, as the chunks draw it);
//  * an organic street, the airfield's track: the centre line is cut where it crosses a chunk line (and into pieces of at most 1,000
//    units), so a strip is as wide as the street and square at its ends; against the chunks' slanted cut the seam is out by at most the
//    street's half width;
//  * the runway and the apron are wide, so they are cut into cells of about 250 units in their own frame, which stay until every chunk
//    they reach into is drawn (worldvk's trees.rs), so that no ground shows between them and the chunks' own tarmac. The chunks level an
//    airfield, the far map only on the island with its own roads (farmap.rs, levelled): elsewhere, where its ground is higher, it meets the chunks' tarmac in a green step, and a look along the ground
//    sees the step's face. So a cell on such ground is there twice, on the ground and at the height of the chunks' tarmac: the far pass
//    writes no depth inside the chunk view, so the second one shows in the step's face, and beyond it is hidden under the ground.
// Every strip is a little larger than its exact size (a unit, rounded up to 4), so neighbours overlap and nothing between them shows (all
// the strips of a kind have one colour and one normal's direction, so an overlap shows nothing; where tree.vert widens a thin strip and
// draws it see-through, an overlap can be a little stronger).
//
// A runway's markings (centre dashes and threshold bars) are strips too, within the radius of the ordinary roads only.
//
// The record (farforest::TreeInst, the same twelve bytes as a tree's; tree.vert's road mode reads it): x and z the middle in the tile's
// frame in steps of 2 units (12 bits each; the four bits above are the low and the high half of the half width in steps of 4 units, 8 bits:
// 4 to 1,020), y the height of the middle in game units (rounded up), `turn * 256 + length` with the turn the direction of the strip's long
// axis in 256 steps and the half length in steps of 4 units (1 to 127, plus 128 for a cell of a runway or an apron, which tree.vert fades
// less when it widens it), the colour, and `size` the rise from the strip's start to its end
// along that axis in steps of 3 units, as a signed byte.
//
// The heights are the far map's (Layer::ground_at, the surface the far pass marches), because that is what is on the screen: at each end of a
// strip the highest of the ground under the end's middle and its two corners, so a cross slope cannot bury an edge; the strip's middle is then
// where a straight line through the two ends puts it. The chunks' roads follow the real terrain, which the map (60 m texels) only
// approximates, so the join at the chunks' edge can step by the difference between the two grounds, as the ground does. The strip lies on
// the ground it was measured on (tree.vert sees to the depth test); the roads' layers (asphalt over the airfield's track, the apron over
// the runway) are kept apart by a few units added here (LIFT_*), since no two layers may share a plane.
// A strip whose middle is on water (the map's height below zero) is left out.

use fang::color::Color;
use worldgen::airfield::{Airfield, HALF_LEN, HALF_WID};
use worldgen::hash::Seed;
use worldgen::organic::{GRAVEL, MAJOR, PAVED, TRACK};
use worldgen::organic_rng::js_atan2;
use worldgen::roads::{build_lattice, floor_div, OMT, OMT_F, ROAD_HW};
use worldgen::terrain::Cache;

use crate::farforest::{town_reaches, towns_near, TreeInst, TILE_GU};
use crate::farmap::Layer;
use crate::gfx::Pal;
use crate::street::surface_colour;

pub const POS_STEP: f64 = 2.0; // units a step of x and z
pub const DIM_STEP: f64 = 4.0; // units a step of the half width and the half length
pub const RISE_STEP: f64 = 3.0; // units a step of the rise
pub const TRACK_HW: f64 = 60.0; // half the airfield track (airfield.rs)
const CHUNK: f64 = 1000.0;
const MAX_LEN: f64 = 1000.0; // the longest strip along a centre line
const CELL: f64 = 250.0; // the size of the cells the runway and the apron are cut into
const OVERLAP: f64 = 1.0; // what every strip is larger than its exact size, each way, before rounding up
const LIFT_ASPHALT: f64 = 3.0; // game units over the track and the runway (the chunks have 5 over 3)
const LIFT_APRON: f64 = 6.0; // over the runway, which it overlaps (the chunks have 4 over 3)
const LIFT_MARK: f64 = 4.0; // over the runway
pub const PLAN_MARGIN: f64 = 1500.0; // an organic town's plan is read by the tiles its circle, widened by this, reaches
const NODE_SHARE: f64 = 0.9; // a junction's disc (radius hw * 1.0196) is drawn as a square this much of the radius to a side
const TAU: f64 = 6.283185307179586;

// One strip: its middle (cx, cy), the unit vector (ux, uy) of its long axis, half length, half width, colour, and the extra height of its
// layer. Left out when its middle is outside the tile, within 1.5 units of a chunk line (a sliver; the shader would put it in the
// neighbour's chunk), off the map or on water.
fn emit(layer: &Layer, out: &mut Vec<TreeInst>, ox: f64, oy: f64, cx: f64, cy: f64, ux: f64, uy: f64, hl: f64, hw: f64, col: [u8; 3], extra: f64, area: bool) {
    if cx < ox || cx >= ox + TILE_GU || cy < oy || cy >= oy + TILE_GU {
        return;
    }
    let fx = cx - (cx / CHUNK).floor() * CHUNK;
    let fy = cy - (cy / CHUNK).floor() * CHUNK;
    if fx < 1.5 || fx > CHUNK - 1.5 || fy < 1.5 || fy > CHUNK - 1.5 || hl < 1.5 || hw < 1.5 {
        return;
    }
    let hlq = ((hl + OVERLAP) / DIM_STEP).ceil().max(1.0).min(127.0); // the byte's top bit says `area`
    let hwq = ((hw + OVERLAP) / DIM_STEP).ceil().max(1.0).min(255.0);
    let hlr = hlq * DIM_STEP;
    let hwr = hwq * DIM_STEP;
    let gm = match layer.ground_at(cx, cy) {
        Some(g) => g,
        None => return,
    };
    if gm.h < 0.0 {
        return;
    }
    // the ground under the two ends: the highest of the middle and the two corners of each
    let nx = -uy;
    let ny = ux;
    let mut ha = -1.0e9f64;
    let mut hb = -1.0e9f64;
    for s in 0..3 {
        let k = ((s as f64) - 1.0) * hwr;
        let ga = match layer.ground_at(cx - ux * hlr + nx * k, cy - uy * hlr + ny * k) {
            Some(g) => g.h,
            None => return,
        };
        let gb = match layer.ground_at(cx + ux * hlr + nx * k, cy + uy * hlr + ny * k) {
            Some(g) => g.h,
            None => return,
        };
        ha = ha.max(ga);
        hb = hb.max(gb);
    }
    let dc = ((hb - ha) / RISE_STEP + 0.5).floor().max(-127.0).min(127.0);
    let d = dc * RISE_STEP;
    // the middle's height such that neither end is under its ground, whatever the rise was rounded to
    let ymid = (ha + d * 0.5).max(hb - d * 0.5) + extra;
    let yq = ymid.ceil().max(0.0).min(65535.0);
    let t = js_atan2(-uy, ux);
    let mut turn = (t / TAU * 256.0 + 0.5).floor() as i32;
    turn = ((turn % 256) + 256) % 256;
    let xq = ((cx - ox) / POS_STEP + 0.5).floor().max(0.0).min(4095.0) as u32;
    let zq = ((cy - oy) / POS_STEP + 0.5).floor().max(0.0).min(4095.0) as u32;
    let wc = hwq as u32;
    let flag: u32 = if area { 128 } else { 0 };
    out.push(TreeInst {
        x: (xq + (wc % 16) * 4096) as u16,
        z: (zq + (wc / 16) * 4096) as u16,
        y: yq as u16,
        w: ((turn as u32) * 256 + (hlq as u32) + flag) as u16,
        r: col[0],
        g: col[1],
        b: col[2],
        size: ((dc as i32) & 255) as u8,
    });
}

// A rectangle along the axes (x0, y0)-(x1, y1), cut by the tile and the chunk lines: one strip for each chunk it is in. The strips'
// long axis is the road's (`along_x`), also where a cut leaves a piece shorter than the road is wide: tree.vert widens across it.
fn rect_axis(layer: &Layer, out: &mut Vec<TreeInst>, ox: f64, oy: f64, x0: f64, x1: f64, y0: f64, y1: f64, along_x: bool, col: [u8; 3], extra: f64) {
    let a0 = x0.max(ox);
    let a1 = x1.min(ox + TILE_GU);
    let b0 = y0.max(oy);
    let b1 = y1.min(oy + TILE_GU);
    if a1 - a0 < 3.0 || b1 - b0 < 3.0 {
        return;
    }
    let i0 = (a0 / CHUNK).floor() as i32;
    let i1 = ((a1 / CHUNK).ceil() as i32) - 1;
    let j0 = (b0 / CHUNK).floor() as i32;
    let j1 = ((b1 / CHUNK).ceil() as i32) - 1;
    for j in j0..(j1 + 1) {
        for i in i0..(i1 + 1) {
            let c0 = (i as f64) * CHUNK;
            let d0 = (j as f64) * CHUNK;
            let s0 = a0.max(c0);
            let s1 = a1.min(c0 + CHUNK);
            let t0 = b0.max(d0);
            let t1 = b1.min(d0 + CHUNK);
            if s1 - s0 < 3.0 || t1 - t0 < 3.0 {
                continue;
            }
            let w = s1 - s0;
            let h = t1 - t0;
            if along_x {
                emit(layer, out, ox, oy, (s0 + s1) * 0.5, (t0 + t1) * 0.5, 1.0, 0.0, w * 0.5, h * 0.5, col, extra, false);
            } else {
                emit(layer, out, ox, oy, (s0 + s1) * 0.5, (t0 + t1) * 0.5, 0.0, 1.0, h * 0.5, w * 0.5, col, extra, false);
            }
        }
    }
}

// A strip of half width `hw` along the line (ax, ay)-(bx, by), cut where the line crosses a chunk line and into pieces of at most MAX_LEN.
fn strip_line(layer: &Layer, out: &mut Vec<TreeInst>, ox: f64, oy: f64, ax: f64, ay: f64, bx: f64, by: f64, hw: f64, col: [u8; 3], extra: f64) {
    let dx = bx - ax;
    let dy = by - ay;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 4.0 || ax.max(bx) < ox || ax.min(bx) >= ox + TILE_GU || ay.max(by) < oy || ay.min(by) >= oy + TILE_GU {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    // where along the line (distance from its start) it meets the chunk lines, in order
    let mut ts: Vec<f64> = Vec::new();
    ts.push(0.0);
    for axis in 0..2 {
        let (p0, dp) = if axis == 0 { (ax, dx) } else { (ay, dy) };
        if dp.abs() < 1.0e-9 {
            continue;
        }
        let lo = p0.min(p0 + dp);
        let hi = p0.max(p0 + dp);
        let mut k = (lo / CHUNK).floor() + 1.0;
        while k * CHUNK < hi {
            let t = (k * CHUNK - p0) / dp * len;
            if t > 0.0 && t < len {
                ts.push(t);
            }
            k += 1.0;
        }
    }
    ts.push(len);
    for i in 1..ts.len() {
        let mut j = i;
        while j > 0 && ts[j - 1] > ts[j] {
            let v = ts[j];
            ts[j] = ts[j - 1];
            ts[j - 1] = v;
            j -= 1;
        }
    }
    for i in 0..(ts.len() - 1) {
        let t0 = ts[i];
        let t1 = ts[i + 1];
        let seg = t1 - t0;
        if seg < 4.0 {
            continue;
        }
        let n = (seg / MAX_LEN).ceil().max(1.0) as i32;
        for j in 0..n {
            let a = t0 + seg * (j as f64) / (n as f64);
            let b = t0 + seg * ((j + 1) as f64) / (n as f64);
            let m = (a + b) * 0.5;
            emit(layer, out, ox, oy, ax + ux * m, ay + uy * m, ux, uy, (b - a) * 0.5, hw, col, extra, false);
        }
    }
}

// A rectangle in the frame of an axis (ux, uy): centre (cx, cy), half length hl along it, half width hw across, cut into cells of about CELL. `alt`:
// the height the chunks level it to.
fn cells(layer: &Layer, out: &mut Vec<TreeInst>, ox: f64, oy: f64, cx: f64, cy: f64, ux: f64, uy: f64, hl: f64, hw: f64, alt: f64, col: [u8; 3], extra: f64) {
    let r = (hl * hl + hw * hw).sqrt();
    if cx + r < ox || cx - r >= ox + TILE_GU || cy + r < oy || cy - r >= oy + TILE_GU {
        return;
    }
    let nu = ((2.0 * hl) / CELL).ceil().max(1.0) as i32;
    let nv = ((2.0 * hw) / CELL).ceil().max(1.0) as i32;
    let cl = hl / (nu as f64);
    let cw = hw / (nv as f64);
    for j in 0..nv {
        for i in 0..nu {
            let u = -hl + cl * (2.0 * (i as f64) + 1.0);
            let v = -hw + cw * (2.0 * (j as f64) + 1.0);
            let n = out.len();
            emit(layer, out, ox, oy, cx + ux * u - uy * v, cy + uy * u + ux * v, ux, uy, cl, cw, col, extra, true);
            // and again at the height the chunks have it, right after, where the far ground is above that (`is_level`)
            if out.len() > n {
                let mut t = out[n];
                let level = (alt + extra * 0.5).max(0.0).min(65535.0) as u16;
                if t.y > level {
                    t.y = level;
                    t.size = 0;
                    out.push(t);
                }
            }
        }
    }
}

// Is record k the copy of the cell before it at the height the chunks have it (`cells`)?
pub fn is_level(recs: &[TreeInst], k: usize) -> bool {
    k > 0 && recs[k].w & 128 != 0 && recs[k].x == recs[k - 1].x && recs[k].z == recs[k - 1].z && recs[k].w == recs[k - 1].w
}

// The colour of a road of isleroads.rs far off in the richer look: what look.frag's near surfaces come to on average, shoulders and
// all. tree.vert tells a strip's material by its colour: grey is asphalt and red over green is earth.
fn laid_colour(road: u8) -> [u8; 3] {
    if road == MAJOR {
        [112, 114, 119]
    } else if road == PAVED {
        [132, 128, 122]
    } else if road == GRAVEL {
        [146, 134, 112]
    } else {
        [120, 108, 74]
    }
}

fn rgb(c: Color) -> [u8; 3] {
    [c.r, c.g, c.b]
}

// A runway's centre dashes and threshold bars, where airfield.rs has them (not the edge markers: a metre each, too small out here).
fn markings(layer: &Layer, out: &mut Vec<TreeInst>, ox: f64, oy: f64, af: &Airfield, col: [u8; 3]) {
    let mut u = -HALF_LEN + 1000.0;
    while u + 800.0 < HALF_LEN - 1000.0 {
        let a = af.world(u, 0.0);
        let b = af.world(u + 800.0, 0.0);
        strip_line(layer, out, ox, oy, a.0, a.1, b.0, b.1, 30.0, col, LIFT_MARK);
        u += 2000.0;
    }
    for end in 0..2 {
        let (u0, u1) = if end == 0 { (-HALF_LEN + 200.0, -HALF_LEN + 700.0) } else { (HALF_LEN - 700.0, HALF_LEN - 200.0) };
        for q in 0..6 {
            let v = ((q as f64) - 2.5) * 200.0;
            let a = af.world(u0, v);
            let b = af.world(u1, v);
            strip_line(layer, out, ox, oy, a.0, a.1, b.0, b.1, 40.0, col, LIFT_MARK);
        }
    }
}

// The strips of tile (tx, ty), appended to `out` (cleared first). `roads` false leaves the streets and country roads out and keeps the
// airfields' surfaces, without their markings (the far tiles, where only what a pilot looks for is drawn). `cache` is the world's, as for the houses.
pub fn build_tile(seed: &Seed, cache: &mut Cache, layer: &Layer, pal: &Pal, tx: i32, ty: i32, roads: bool, out: &mut Vec<TreeInst>) {
    out.clear();
    let ox = (tx as f64) * TILE_GU;
    let oy = (ty as f64) * TILE_GU;
    let x1 = ox + TILE_GU;
    let y1 = oy + TILE_GU;
    let organic = cache.towns.organic;

    // the airfields' surfaces (the same frame, sizes and tracks as airfield.rs: the runway, the apron, the track of the world's mode)
    let mut airfields: Vec<Airfield> = Vec::new();
    cache.air.near(seed, &mut cache.towns, &mut cache.lakes, ox, oy, x1, y1, &mut airfields);
    for k in 0..airfields.len() {
        let af = airfields[k];
        cells(layer, out, ox, oy, af.cx, af.cy, af.dx, af.dy, HALF_LEN, HALF_WID, af.alt, rgb(pal.runway), 0.0);
        let ap = af.apron();
        let ac = af.world(ap[0], ap[1]);
        cells(layer, out, ox, oy, ac.0, ac.1, af.dx, af.dy, ap[2], ap[3], af.alt, rgb(pal.apron), LIFT_APRON);
        let m = if organic { 1 } else { 0 };
        if af.has_track[m] {
            let t = af.track[m];
            strip_line(layer, out, ox, oy, t[0], t[1], t[2], t[3], TRACK_HW, rgb(pal.track), 0.0);
        }
        // the markings only as far as the roads: further out the shader's widening would whiten the runway
        if roads {
            markings(layer, out, ox, oy, &af, rgb(pal.marker));
        }
    }
    if !roads {
        return;
    }

    // the asphalt as the chunks draw it, patches and all, on average
    let a = pal.asphalt;
    let p = pal.asphalt_patch;
    let asphalt = [
        (((a.r as u32) * 82 + (p.r as u32) * 18) / 100) as u8,
        (((a.g as u32) * 82 + (p.g as u32) * 18) / 100) as u8,
        (((a.b as u32) * 82 + (p.b as u32) * 18) / 100) as u8,
    ];

    // the lattice's roads (grid towns' streets and country roads): the segments between road cells, node to node
    let ix0 = floor_div(ox as i32, OMT);
    let iy0 = floor_div(oy as i32, OMT);
    let lat = build_lattice(seed, &mut cache.towns, ix0 - 1, iy0 - 1);
    let o = OMT as f64;
    for k in 0..lat.nseg {
        let s = lat.seg[k];
        let sx = (s[0] as f64) * o;
        let sy = (s[1] as f64) * o;
        let ex = (s[2] as f64) * o;
        let ey = (s[3] as f64) * o;
        if sx.max(ex) + ROAD_HW < ox || sx.min(ex) - ROAD_HW >= x1 || sy.max(ey) + ROAD_HW < oy || sy.min(ey) - ROAD_HW >= y1 {
            continue;
        }
        let along_x = s[0] != s[2];
        rect_axis(layer, out, ox, oy, sx.min(ex) - ROAD_HW, sx.max(ex) + ROAD_HW, sy.min(ey) - ROAD_HW, sy.max(ey) + ROAD_HW, along_x, asphalt, LIFT_ASPHALT);
    }

    // an organic town's streets, junction discs and gate stubs (there is no lattice inside the town's circle)
    if organic {
        let mut towns = Vec::new();
        towns_near(seed, ox, oy, x1, y1, &mut towns);
        for k in 0..towns.len() {
            let t = towns[k];
            if !town_reaches(&t, tx, ty, PLAN_MARGIN) {
                continue;
            }
            let si = cache.org.slot(seed, &mut cache.lakes, &t);
            let plan = &cache.org.slots[si];
            for m in 0..plan.pieces.len() {
                let pc = plan.pieces[m];
                strip_line(layer, out, ox, oy, pc.x1, pc.y1, pc.x2, pc.y2, pc.hw, asphalt, LIFT_ASPHALT);
            }
            for m in 0..plan.nodes.len() {
                let n = plan.nodes[m];
                if n.kind != 2 {
                    continue;
                }
                let h = n.hw * 1.0196 * NODE_SHARE;
                rect_axis(layer, out, ox, oy, n.x - h, n.x + h, n.y - h, n.y + h, true, asphalt, LIFT_ASPHALT);
            }
            for m in 0..plan.gates.len() {
                let g = plan.gates[m];
                strip_line(layer, out, ox, oy, (g.kx as f64) * OMT_F, (g.ky as f64) * OMT_F, g.gx, g.gy, ROAD_HW, asphalt, LIFT_ASPHALT);
            }
        }
    }

    // the roads between the towns of an island that has its own (isleroads.rs)
    if let Some(net) = cache.laid(seed) {
        let mut pieces = Vec::new();
        let mut nodes = Vec::new();
        net.pieces_near(ox, oy, x1, y1, 0.0, &mut pieces);
        net.nodes_near(ox, oy, x1, y1, 0.0, &mut nodes);
        for m in 0..pieces.len() {
            let p = pieces[m];
            let col = if pal.rich { laid_colour(p.road) } else if p.road <= PAVED { asphalt } else { rgb(surface_colour(pal, p.road)) };
            // (of a track only the two ruts show from afar, with the grass between them in the colour)
            let hw = if pal.rich && p.road == TRACK { p.hw * 0.7 } else { p.hw };
            strip_line(layer, out, ox, oy, p.x1, p.y1, p.x2, p.y2, hw, col, LIFT_ASPHALT);
        }
        for m in 0..nodes.len() {
            let n = nodes[m];
            if n.kind == 2 {
                let h = n.hw * 1.0196 * NODE_SHARE;
                let col = if pal.rich { laid_colour(n.road) } else if n.road <= PAVED { asphalt } else { rgb(surface_colour(pal, n.road)) };
                rect_axis(layer, out, ox, oy, n.x - h, n.x + h, n.y - h, n.y + h, true, col, LIFT_ASPHALT);
            }
        }
    }
}
