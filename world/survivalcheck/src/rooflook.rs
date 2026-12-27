// How the holes in roofs look (roofcut.rs): no roof or ceiling is left in one and none is lost beside it, the closed house and the open one have it
// in the same place, every kind of building that takes a hole shows it, and no other house has one triangle more or less.

use fang::batch::{Batch, MAT_PLASTER, MAT_SHINGLE, MAT_TILE};
use survival::needs::Needs;
use worldgen::terrain::Ctx;
use worldlib::game::Game;
use worldlib::housewalk::{to_local, to_world};
use worldlib::roofcut;
use worldlib::roofs::{self, RoofHole};
use worldlib::town::{self, house_centre, HouseSpec};
use worldlib::{farbuildings, samples};

use crate::harness::{frame, input, new_game, survival_mut, Check};

const MARGIN: f64 = 14.0; // how far from the outline a point is sure to be in or out: the broken tiles reach a little over the edge
const STEP: f64 = 7.0; // from one point that is looked at to the next

// A triangle in a house's frame (a, f, height), with what it is made of.
type Tri = ([[f64; 3]; 3], u8);

fn wait(g: &mut Game, frames: u32) {
    for _n in 0..frames {
        survival_mut(g).foes.list.clear();
        survival_mut(g).needs = Needs::new();
        frame(g, &input(0, 0));
    }
}

// The batch's triangles within the house's footprint and `beyond` it; the batch's corner at (ox, oy) of the world.
fn gather(b: &Batch, s: &HouseSpec, ox: f64, oy: f64, beyond: f64, out: &mut Vec<Tri>) {
    for t in 0..b.indices.len() / 3 {
        let mut p = [[0.0f64; 3]; 3];
        for k in 0..3 {
            let v = b.positions[b.indices[t * 3 + k] as usize];
            let (a, f) = to_local(s, ox + v.x as f64 * 100.0, oy + v.z as f64 * 100.0);
            p[k] = [a, f, v.y as f64 * 100.0];
        }
        let near = |i: usize, lo: f64, hi: f64| p.iter().any(|q| q[i] > lo - beyond) && p.iter().any(|q| q[i] < hi + beyond);
        if near(0, s.shift - s.w * 0.5, s.shift + s.w * 0.5) && near(1, s.front_b - s.d, s.front_b) {
            out.push((p, b.mats[t]));
        }
    }
}

// Is this chunk one of those round the house? (Others still come into view while the check runs.)
fn round(cx: i32, cy: i32, s: &HouseSpec) -> bool {
    let (x, y) = house_centre(s);
    (cx - (x / 1000.0).floor() as i32).abs() <= 1 && (cy - (y / 1000.0).floor() as i32).abs() <= 1
}

// The house's triangles as the world has it: the chunks round it.
fn open_house(g: &Game, s: &HouseSpec, beyond: f64) -> Vec<Tri> {
    let mut out = Vec::new();
    for c in g.world.slots.iter() {
        if c.live && round(c.cx, c.cy, s) {
            gather(&c.land, s, c.cx as f64 * 1000.0, c.cy as f64 * 1000.0, beyond, &mut out);
        }
    }
    out
}

// The same house closed, as it is drawn beyond the chunks (farbuildings.rs).
fn closed_house(g: &mut Game, s: &HouseSpec) -> Vec<Tri> {
    let mut out = Vec::new();
    let (x, y) = house_centre(s);
    let (cx, cy) = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
    for dy in -1..2 {
        for dx in -1..2 {
            let far = farbuildings::of_chunk(&g.world.seed, &mut g.world.cache, &g.world.pal, cx + dx, cy + dy, g.world.houses, &g.world.doors);
            if far.lots.iter().any(|q| q.lcx == s.lcx && q.lcy == s.lcy) {
                gather(&far.batch, s, (cx + dx) as f64 * 1000.0, (cy + dy) as f64 * 1000.0, 0.0, &mut out);
            }
        }
    }
    out
}

// The heights at which the point (a, f) has one of these triangles over it, of those that are not upright.
fn heights(tris: &[Tri], a: f64, f: f64) -> Vec<(f64, u8)> {
    let mut out = Vec::new();
    for (p, mat) in tris.iter() {
        let d = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
        if d.abs() < 1.0e-6 {
            continue;
        }
        let v = ((a - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (f - p[0][1])) / d;
        let w = ((p[1][0] - p[0][0]) * (f - p[0][1]) - (a - p[0][0]) * (p[1][1] - p[0][1])) / d;
        if v >= -1.0e-6 && w >= -1.0e-6 && v + w <= 1.0 + 1.0e-6 {
            out.push((p[0][2] + v * (p[1][2] - p[0][2]) + w * (p[2][2] - p[0][2]), *mat));
        }
    }
    out
}

// The roof's underside over (a, f), as town.rs draws it; and whether (a, f) is where the covering surely is.
fn surface(s: &HouseSpec, a: f64, f: f64) -> (f64, bool) {
    let (am, fm) = (s.shift, s.front_b - s.d * 0.5);
    let top = s.top();
    if !s.pitched {
        return (top, (a - am).abs() < s.w * 0.5 - 12.0 && (f - fm).abs() < s.d * 0.5 - 12.0);
    }
    let rise = town::far_rise(s);
    let (u, v, span, len) = if s.ridge_lat { (a - am, f - fm, s.d * 0.5, s.w * 0.5) } else { (f - fm, a - am, s.w * 0.5, s.d * 0.5) };
    (top + rise * (1.0 - v.abs() / span), u.abs() < len + 16.0 && v.abs() < span + 6.0)
}

// Is there covering over (a, f)? Something that is not upright where the roof's upper side is; `tiles`: of what that is made of (the boards and laths
// that stick out into a hole lie lower, and what is under a missing tile is not one).
fn covered(tris: &[Tri], s: &HouseSpec, a: f64, f: f64, tiles: bool) -> bool {
    let (z, _) = surface(s, a, f);
    let (lo, hi) = if s.pitched { (z + 3.5, z + 9.0) } else { (z + 3.7, z + 8.0) };
    heights(tris, a, f).iter().any(|h| h.0 > lo && h.0 < hi && (!tiles || !s.pitched || h.1 & 31 == MAT_SHINGLE || h.1 & 31 == MAT_TILE))
}

// And ceiling: something level one unit under the walls' top, or the dust on it.
fn ceiled(tris: &[Tri], s: &HouseSpec, a: f64, f: f64) -> bool {
    heights(tris, a, f).iter().any(|h| (h.0 - (s.top() - 1.0)).abs() < 0.02 && h.1 & 31 == MAT_PLASTER)
}

// Where is (a, f) to the hole's outline: 1 well in it, -1 well outside, 0 near the edge. `part` as in RoofHole::covers.
fn place(h: &RoofHole, a: f64, f: f64, part: f64, margin: f64) -> i32 {
    let mut in_all = true;
    let mut in_any = false;
    for (da, df) in [(0.0, 0.0), (margin, 0.0), (-margin, 0.0), (0.0, margin), (0.0, -margin)] {
        let c = h.covers(a + da, f + df, part);
        in_all = in_all && c;
        in_any = in_any || c;
    }
    if in_all { 1 } else if !in_any { -1 } else { 0 }
}

struct Sampled {
    inside: u32,  // points well in the hole,
    left: u32,    // of which these still have roof over them;
    beside: u32,  // points well outside it,
    lost: u32,    // of which these have none
}

fn sample(tris: &[Tri], s: &HouseSpec, h: &RoofHole, ceiling: bool) -> Sampled {
    let mut r = Sampled { inside: 0, left: 0, beside: 0, lost: 0 };
    let mut a = s.shift - s.w * 0.5 + 3.3;
    while a < s.shift + s.w * 0.5 {
        let mut f = s.front_b - s.d + 3.7;
        while f < s.front_b {
            let (_, there) = surface(s, a, f);
            let part = if ceiling { roofcut::CEIL } else { 1.0 };
            // (a ceiling is only between the walls: the rooms' own are asked before and after)
            let inner = !ceiling || (a - s.shift).abs() < s.w * 0.5 - 14.0 && (f - s.front_b + s.d * 0.5).abs() < s.d * 0.5 - 14.0;
            if there && inner {
                match place(h, a, f, part, if ceiling { 2.0 } else { MARGIN }) {
                    1 => {
                        r.inside += 1;
                        r.left += if if ceiling { ceiled(tris, s, a, f) } else { covered(tris, s, a, f, true) } { 1 } else { 0 };
                    }
                    -1 => {
                        r.beside += 1;
                        r.lost += if if ceiling { ceiled(tris, s, a, f) } else { covered(tris, s, a, f, false) } { 0 } else { 1 };
                    }
                    _ => {}
                }
            }
            f += STEP;
        }
        a += STEP;
    }
    r
}

// A hole across the roof of this house, a third of the way along and over.
fn hole_of(s: &HouseSpec) -> RoofHole {
    let (x, y) = to_world(s, s.shift - s.w * 0.12, s.front_b - s.d * 0.34);
    let (dx, dy) = to_world(s, 0.8, 0.6);
    RoofHole::new(s, x, y, dx - s.lcx, dy - s.lcy, (s.w.min(s.d) * 0.22).min(90.0), 27.0)
}

// Everything of the batch that is not within the house's footprint and `beyond` it, as a count and a sum over its corners.
fn elsewhere(g: &Game, s: &HouseSpec, beyond: f64, skip: &[(i32, i32)]) -> (u64, i64) {
    let (mut n, mut sum) = (0u64, 0i64);
    for c in g.world.slots.iter() {
        if !c.live || !round(c.cx, c.cy, s) || skip.contains(&(c.cx, c.cy)) {
            continue;
        }
        let (ox, oy) = (c.cx as f64 * 1000.0, c.cy as f64 * 1000.0);
        let b = &c.land;
        for t in 0..b.indices.len() / 3 {
            let mut far = false;
            let mut mark = 0i64;
            for k in 0..3 {
                let v = b.positions[b.indices[t * 3 + k] as usize];
                let (a, f) = to_local(s, ox + v.x as f64 * 100.0, oy + v.z as f64 * 100.0);
                far = far || (a - s.shift).abs() > s.w * 0.5 + beyond || (f - s.front_b + s.d * 0.5).abs() > s.d * 0.5 + beyond;
                mark = mark.wrapping_mul(1_000_003).wrapping_add((v.x * 997.0) as i64 + (v.y * 1009.0) as i64 * 31 + (v.z * 991.0) as i64 * 961);
            }
            if far {
                n += 1;
                sum = sum.wrapping_add(mark.wrapping_add(b.colors[t].r as i64 * 65536 + b.colors[t].g as i64 * 256 + b.colors[t].b as i64));
            }
        }
    }
    (n, sum)
}

fn triangles(g: &Game, s: &HouseSpec, skip: &[(i32, i32)]) -> usize {
    g.world.slots.iter().filter(|c| c.live && round(c.cx, c.cy, s) && !skip.contains(&(c.cx, c.cy))).map(|c| c.land.indices.len() / 3).sum()
}

fn what(s: &HouseSpec) -> String {
    format!("{}storey{} {} {:.1} x {:.1} m", s.storeys, if s.storeys == 1 { "" } else { "s" }, if !s.pitched { "flat" } else if s.ridge_lat { "gable along" } else { "gable across" }, s.w * 0.03, s.d * 0.03)
}

// The chunks round the house that wait to be made again when we look first: what they have changes by itself.
fn waiting(g: &Game, s: &HouseSpec) -> Vec<(i32, i32)> {
    g.world.slots.iter().filter(|c| c.live && round(c.cx, c.cy, s) && c.stale).map(|c| (c.cx, c.cy)).collect()
}

// Each home of the list: open, closed, and what else there is.
fn home(c: &mut Check, g: &mut Game, s: &HouseSpec) {
    let h = hole_of(s);
    // (its chunk is made again first, as it will be after: what a chunk has can depend on how far its houses' plans were when it was made)
    let _ = g.world.open_roof(s, h);
    wait(g, 4);
    g.world.renew();
    wait(g, 4);
    let before = open_house(g, s, 0.0);
    let was = sample(&before, s, &h, false);
    let ceil_was = sample(&before, s, &h, true);
    let skip = waiting(g, s);
    let others = elsewhere(g, s, 80.0, &skip);
    let count = triangles(g, s, &skip);
    if !g.world.open_roof(s, h) {
        c.line(false, &format!("{}: no hole in it", what(s)));
        return;
    }
    wait(g, 4);
    let after = open_house(g, s, 0.0);
    let is = sample(&after, s, &h, false);
    let ceil_is = sample(&after, s, &h, true);
    let whole = was.inside - was.left == 0 && was.lost == 0 && was.inside > 8;
    c.line(whole && is.left == 0 && is.lost == 0, &format!("{}: of {} points well in the hole {} still have roof, of {} beside it {} have none", what(s), is.inside, is.left, is.beside, is.lost));
    c.line(ceil_is.left == 0 && ceil_is.lost == ceil_was.lost && ceil_is.inside > 4, &format!("  its ceiling: of {} points in the smaller hole {} still have one, of {} beside it {} lost theirs", ceil_is.inside, ceil_is.left, ceil_is.beside, ceil_is.lost.wrapping_sub(ceil_was.lost) as i32));
    let shut = closed_house(g, s);
    let far = sample(&shut, s, &h, false);
    c.line(far.inside == is.inside && far.left == 0 && far.lost == 0, &format!("  closed, as from farther off: the same hole ({} of {} points still with roof, {} without beside it)", far.left, far.inside, far.lost));
    let same = elsewhere(g, s, 80.0, &skip) == others;
    let more = triangles(g, s, &skip) as i64 - count as i64;
    g.world.renew(); // (a new life mends it)
    wait(g, 4);
    let mended = sample(&open_house(g, s, 0.0), s, &h, false);
    let again = triangles(g, s, &skip);
    c.line(same && more > 0 && again == count && mended.left == mended.inside, &format!("  the hole costs {} triangles; of the {} others none changes ({}), mended the chunks have {} more than before", more, others.0, same, again as i64 - count as i64));
}

// Every kind of building there is that takes a hole: the roof over it goes.
fn kinds(c: &mut Check, g: &mut Game) {
    let ctx = Ctx::new(&g.world.seed, &mut g.world.cache, 0, 0);
    let (mut done, mut bad) = (Vec::new(), Vec::new());
    let mut hold: Vec<&str> = Vec::new();
    for q in samples::samples(1).iter() {
        let mut s = q.spec;
        // (samples have flat roofs unless their kind says otherwise; homes get both)
        for pitched in [s.pitched, !s.pitched] {
            if pitched != s.pitched && s.civic != 0 {
                continue;
            }
            s.pitched = pitched;
            if s.civic == 0 {
                s.ridge_lat = true;
            }
            s.base = 0.0;
            if !roofs::may_open(&s) {
                if !hold.contains(&q.name) {
                    hold.push(q.name);
                }
                continue;
            }
            let h = hole_of(&s);
            let mut b = Batch::new();
            town::ghost_house(&mut b, &ctx, &g.world.pal, 0.0, 0.0, &s, true);
            let mut before = Vec::new();
            gather(&b, &s, 0.0, 0.0, 0.0, &mut before);
            roofcut::cut_at(&mut b, 0, &s, s.lcx, s.lcy, &vec![h]);
            let mut after = Vec::new();
            gather(&b, &s, 0.0, 0.0, 0.0, &mut after);
            // (no margin: nothing is added here)
            let (mut inside, mut left, mut lost, mut had) = (0, 0, 0, 0);
            let mut a = s.shift - s.w * 0.5 + 3.3;
            while a < s.shift + s.w * 0.5 {
                let mut f = s.front_b - s.d + 3.7;
                while f < s.front_b {
                    let (p, was, is) = (place(&h, a, f, 1.0, 0.6), covering(&before, &s, a, f), covering(&after, &s, a, f));
                    if p == 1 && was {
                        inside += 1;
                        left += if is { 1 } else { 0 };
                    } else if p == -1 && was {
                        had += 1;
                        lost += if is { 0 } else { 1 };
                    }
                    f += STEP;
                }
                a += STEP;
            }
            let name = format!("{}{}", q.name, if s.civic == 0 { if s.pitched { " (pitched)" } else { " (flat)" } } else { "" });
            if inside < 8 || left > 0 || lost > 0 || had == 0 {
                bad.push(format!("{}: {} of {} left, {} of {} lost", name, left, inside, lost, had));
            } else if !done.contains(&name) {
                done.push(name);
            }
        }
    }
    c.line(bad.is_empty() && done.len() > 4, &format!("every roof that takes a hole shows it: {}{}{}", done.join(", "), if bad.is_empty() { "" } else { "; NOT " }, bad.join("; ")));
    println!("      (these hold: {})", hold.join(", "));
}

// Covering over (a, f) whatever the building draws it with: anything that is not upright about where the roof is.
fn covering(tris: &[Tri], s: &HouseSpec, a: f64, f: f64) -> bool {
    let (z, there) = surface(s, a, f);
    let (lo, hi) = if s.pitched { (z - 2.0, z + 9.0) } else { (z + 1.0, z + 8.0) };
    there && heights(tris, a, f).iter().any(|h| h.0 > lo && h.0 < hi && (!s.pitched || h.1 & 31 == MAT_SHINGLE || h.1 & 31 == MAT_TILE))
}

pub fn run(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).foes.nobody = true;
    survival_mut(&mut g).newcomer = false;
    g.world.pal.rich = true; // as the game is seen
    wait(&mut g, 600);
    if std::env::var("ROOFLOOK_LIST").is_ok() {
        for (x, y, civic) in [(1614600.0, -276000.0, false), (1614600.0, -276000.0, true), (1615332.0, -277000.0, false)] {
            let mut q = Game::with_options(6, true, true, false);
            q.world.seed.civic = civic;
            q.enable_houses();
            q.put_camera(x, y, 800.0, 270.0, -20.0);
            for _n in 0..90 {
                frame(&mut q, &input(0, 0));
            }
            for slot in q.world.slots.iter() {
                if slot.live {
                    for h in slot.open.iter() {
                        let s = h.spec;
                        let (cx, cy) = house_centre(&s);
                        println!("      {:.0} {:.0} civic {} {} may {} base {:.0} top {:.0} front ({:.2} {:.2}) wall {}", cx, cy, s.civic, what(&s), roofs::may_open(&s), s.base, s.top(), s.fx, s.fy, town::wall_material(&s));
                    }
                }
            }
            println!("      --");
        }
    }
    let mut homes: Vec<HouseSpec> = Vec::new();
    for slot in g.world.slots.iter() {
        if slot.live {
            for h in slot.open.iter() {
                if roofs::may_open(&h.spec) {
                    homes.push(h.spec);
                }
            }
        }
    }
    if std::env::var("ROOFLOOK_LIST").is_ok() {
        for s in homes.iter() {
            let (x, y) = house_centre(s);
            println!("      {:.0} {:.0} civic {} {} base {:.0} top {:.0} front ({:.2} {:.2})", x, y, s.civic, what(s), s.base, s.top(), s.fx, s.fy);
        }
    }
    let mut kinds_of: Vec<(bool, bool)> = Vec::new();
    for s in homes.iter() {
        let k = (s.pitched, s.pitched && s.ridge_lat);
        if s.civic == 0 && !kinds_of.contains(&k) {
            kinds_of.push(k);
            home(c, &mut g, s);
        }
    }
    c.line(kinds_of.len() == 3, &format!("homes with a gable along, a gable across and a flat roof were looked at ({} of 3)", kinds_of.len()));
    kinds(c, &mut g);
}
