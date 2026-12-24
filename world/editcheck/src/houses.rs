// Houses removed (docs/design/edits.md, "Houses"): gone from their chunk, its far variant, the boxes the chunks round it keep, the
// houses that open and the distant tile, and nothing else moved. The world here has its public buildings (seed.civic), so that there are
// some to take and outposts to leave.

use fang::host::KEY_F2;
use worldgen::colour::Look;
use worldgen::edits::{self, chunk_of, Edits};
use worldgen::outposts;
use worldgen::roads::OMT_F;
use worldgen::terrain::Ctx;
use worldlib::chunk::Chunk;
use worldlib::editfile;
use worldlib::editor;
use worldlib::farforest::{TreeInst, TILE_GU};
use worldlib::farhouses::{self, MARGIN_GU, POS_STEP};
use worldlib::farmap::FarBaker;
use worldlib::game::Game;
use worldlib::housewalk;
use worldlib::nightlights;
use worldlib::premises;
use worldlib::shapes::SCALE;
use worldlib::town::{self, house_centre, organic_spec_of, HouseSpec};
use worldlib::world::World;

use crate::pointer;
use crate::same::{self, differ, equal, Print};
use crate::things;
use crate::Tally;

const REACH: f64 = 1500.0; // a chunk keeps the box of a house whose owner's place is this near (town.rs: HOUSE_REACH)
const AROUND: f64 = 70.0; // nothing a house is made of is farther from its footprint: steps, eaves, a canopy

// A house that stands and its owner's place.
pub type House = (HouseSpec, f64, f64);

pub struct Built {
    pub c: Chunk,
    pub p: Print,
    pub open: Vec<(f64, f64)>, // the lots of the houses that may be opened
}

pub fn built(w: &mut World, look: &Look, cx: i32, cy: i32, detail: bool) -> Built {
    let c = things::build(w, look, cx, cy, detail);
    let p = same::print(w, look, cx, cy, detail);
    let seed = w.seed;
    let ctx = Ctx::new(&seed, &mut w.cache, cx, cy);
    let mut lots = Vec::new();
    town::openable_lots(&ctx, cx, cy, &mut lots);
    let mut open = Vec::new();
    for i in 0..lots.len() {
        open.push((lots[i].lcx, lots[i].lcy));
    }
    Built { c: c, p: p, open: open }
}

fn in_chunk(w: &mut World, cx: i32, cy: i32) -> Vec<House> {
    let seed = w.seed;
    let ctx = Ctx::new(&seed, &mut w.cache, cx, cy);
    let mut out = Vec::new();
    town::houses(&ctx, cx, cy, 0.0, &mut out);
    out
}

// The first house near the start town that `want` takes.
pub fn find(w: &mut World, want: fn(&HouseSpec) -> bool) -> Option<House> {
    for ring in 0..13 {
        for dy in -ring..(ring + 1) {
            for dx in -ring..(ring + 1) {
                let (dx, dy): (i32, i32) = (dx, dy);
                if dx.abs() != ring && dy.abs() != ring {
                    continue;
                }
                let list = in_chunk(w, 1 + dx, -2 + dy);
                for i in 0..list.len() {
                    if want(&list[i].0) {
                        return Some(list[i]);
                    }
                }
            }
        }
    }
    None
}

// A home with a lamp lit by its door, the porch well inside one chunk (a porch on a chunk's edge is two).
fn lamp_home(s: &HouseSpec) -> bool {
    if s.civic != 0 || !housewalk::may_open(s) {
        return false;
    }
    let (lx, ly) = housewalk::to_world(s, s.door() + 29.0, s.front_b + 6.0);
    let mut one = true;
    let (x, y) = housewalk::to_world(s, s.door(), s.front_b + 24.0);
    for k in 0..4 {
        let px = x + if k & 1 == 0 { 70.0 } else { -70.0 };
        let py = y + if k & 2 == 0 { 70.0 } else { -70.0 };
        one = one && chunk_of(px) == chunk_of(x) && chunk_of(py) == chunk_of(y);
    }
    one && nightlights::porch_on(lx, ly)
}

// Such a home on an organic town's own lot (the country's lattice lots are there with organic towns too: theirs are a road cell apart).
fn organic_home(s: &HouseSpec) -> bool {
    lamp_home(s) && (s.lcx % OMT_F != 0.0 || s.lcy % OMT_F != 0.0)
}

fn has_roof_box(s: &HouseSpec) -> bool {
    s.civic == worldgen::civic::POLICE || s.civic == worldgen::civic::FIRE || s.civic == worldgen::civic::POWER
}

// Puts `lines` into the world, whose towns may be organic.
pub fn edit(w: &mut World, lines: &str) {
    let text = format!("world dead-signal {}\n{}", if w.organic { "organic" } else { "grid" }, lines);
    match editfile::parse(&text) {
        Ok(e) => w.set_edits(e),
        Err(errors) => {
            for m in errors.iter() {
                println!("FAIL the check's own edits: {}", m);
            }
            std::process::exit(1);
        }
    }
}

fn remove_at(s: &HouseSpec, more: &str) -> String {
    let (x, y) = house_centre(s);
    format!("remove house {} {}{}\n", x.round(), y.round(), more)
}

// The house's own boxes among a chunk's obstacles.
pub fn boxes(c: &Chunk, s: &HouseSpec) -> usize {
    let mut n = 0;
    for o in c.obs.iter() {
        if o.house && o.lot_x == s.lcx && o.lot_y == s.lcy {
            n += 1;
        }
    }
    n
}

// The triangles of a chunk that reach farther than AROUND from the house's footprint, sorted.
fn outside(c: &Chunk, s: &HouseSpec) -> Vec<u64> {
    let (ox, oy) = ((c.cx as f64) * 1000.0, (c.cy as f64) * 1000.0);
    let mut out = Vec::new();
    for t in 0..c.land.colors.len() {
        let mut near = true;
        for k in 0..3 {
            let p = c.land.positions[c.land.indices[t * 3 + k] as usize];
            let (a, f) = housewalk::to_local(s, (p.x as f64) / SCALE + ox, (p.z as f64) / SCALE + oy);
            near = near && (a - s.shift).abs() <= s.w * 0.5 + AROUND && f >= s.front_b - s.d - AROUND && f <= s.front_b + AROUND;
        }
        if !near {
            out.push(same::tri_print(c, t));
        }
    }
    out.sort();
    out
}

// The distant tile's houses: a fingerprint of each record with its chunk, sorted, and the records.
pub fn tile(w: &mut World, baker: &FarBaker, tx: i32, ty: i32) -> (Vec<u64>, Vec<(u64, TreeInst, u8)>) {
    let seed = w.seed;
    let mut list: Vec<TreeInst> = Vec::new();
    let mut owners: Vec<u8> = Vec::new();
    farhouses::build_tile(&seed, &mut w.cache, &baker.front, &w.pal, tx, ty, &mut list, &mut owners);
    let mut prints = Vec::new();
    let mut all = Vec::new();
    for i in 0..list.len() {
        let r = list[i];
        let mut h: u64 = 0xcbf29ce484222325;
        for v in [r.x as u64, r.z as u64, r.y as u64, r.w as u64, r.r as u64, r.g as u64, r.b as u64, r.size as u64, owners[i] as u64] {
            h = same::mix(h, v);
        }
        prints.push(h);
        all.push((h, r, owners[i]));
    }
    prints.sort();
    (prints, all)
}

// One house taken by one line: everything that shows or holds it, and everything else.
fn one(t: &mut Tally, w: &mut World, look: &Look, baker: &FarBaker, what: &str, house: House) {
    let (s, px, py) = house;
    let (ocx, ocy) = (chunk_of(px), chunk_of(py));
    let line = remove_at(&s, "");
    let kept = 1 + has_roof_box(&s) as usize; // the box, and what stands on the roof
    let porch = if s.civic == 0 { 1 } else { 0 };
    let (mut own, mut round, mut far, mut rest, mut open) = (true, true, true, true, true);
    let (mut lost_tris, mut lost_far, mut props, mut lamps, mut far_lamps, mut keepers) = (0, 0, 0, 0, 0, 0);
    for dy in -2..3 {
        for dx in -2..3 {
            let (cx, cy) = (ocx + dx, ocy + dy);
            w.set_edits(Edits::none());
            let a = built(w, look, cx, cy, true);
            let af = built(w, look, cx, cy, false);
            edit(w, &line);
            let b = built(w, look, cx, cy, true);
            let bf = built(w, look, cx, cy, false);
            let (ox, oy) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
            let lists = px >= ox - REACH && px < ox + 1000.0 + REACH && py >= oy - REACH && py < oy + 1000.0 + REACH;
            let gone = if lists { kept } else { 0 };
            keepers += lists as usize;
            round = round && differ(&a.p.obs, &b.p.obs) == (gone, 0) && differ(&af.p.obs, &bf.p.obs) == (gone, 0) && boxes(&a.c, &s) == lists as usize && boxes(&b.c, &s) == 0 && boxes(&bf.c, &s) == 0;
            let (l, n) = differ(&a.p.tris, &b.p.tris);
            let (fl, fn_) = differ(&af.p.tris, &bf.p.tris);
            if dx == 0 && dy == 0 {
                lost_tris = l;
                lost_far = fl;
                own = l > 0 && n == 0 && outside(&a.c, &s) == outside(&b.c, &s);
                far = far && fl > 0 && fn_ == 0 && outside(&af.c, &s) == outside(&bf.c, &s);
                let mut less = Vec::new();
                for i in 0..a.open.len() {
                    if a.open[i] != (s.lcx, s.lcy) {
                        less.push(a.open[i]);
                    }
                }
                open = open && less == b.open && a.open.len() - b.open.len() == housewalk::may_open(&s) as usize;
            } else {
                round = round && l == 0 && n == 0;
                far = far && fl == 0 && fn_ == 0;
                open = open && a.open == b.open;
            }
            let (l, n) = differ(&a.p.props, &b.p.props);
            props += l;
            rest = rest && n == 0 && a.p.cars == b.p.cars && a.p.keep == b.p.keep && a.c.hn == b.c.hn && a.c.lift == b.c.lift && af.c.hn == bf.c.hn;
            let (l, n) = differ(&a.p.lamps, &b.p.lamps);
            lamps += l;
            rest = rest && n == 0;
            let (l, n) = differ(&af.p.lamps, &bf.p.lamps);
            far_lamps += l;
            far = far && n == 0;
        }
    }
    t.check(own, &format!("{}: its chunk loses {} triangles, all the house's own, and gains nothing (no bush)", what, lost_tris));
    t.check(round, &format!("{}: the {} chunks that keep its box lose it ({} obstacle{}) and nothing else", what, keepers, kept, if kept == 1 { "" } else { "s" }));
    t.check(far && far_lamps == porch, &format!("{}: the far variant loses it too ({} triangles)", what, lost_far));
    t.check(rest && props == porch && lamps == porch, &format!("{}: {} porch and {} porch lamp go; the ground, the cars and the rest of the dressing stay", what, porch, porch));
    t.check(open, &format!("{}: it is not among the houses that open", what));

    let (tx, ty) = ((px / TILE_GU).floor() as i32, (py / TILE_GU).floor() as i32);
    w.set_edits(Edits::none());
    let a = tile(w, baker, tx, ty);
    edit(w, &line);
    let b = tile(w, baker, tx, ty);
    let (ox, oy) = ((tx as f64) * TILE_GU, (ty as f64) * TILE_GU);
    let (x, y) = house_centre(&s);
    let chunk = (chunk_of(px - ox) + 8 * chunk_of(py - oy)) as u8;
    let mut is_it = false;
    for i in 0..a.1.len() {
        if !b.0.contains(&a.1[i].0) {
            let r = a.1[i].1;
            let rx = ((r.x >> 4) as f64) * POS_STEP + ox - MARGIN_GU;
            let ry = ((r.z >> 4) as f64) * POS_STEP + oy - MARGIN_GU;
            is_it = (rx - x).abs() <= POS_STEP && (ry - y).abs() <= POS_STEP && a.1[i].2 == chunk;
        }
    }
    t.check(differ(&a.0, &b.0) == (1, 0) && is_it, &format!("{}: the distant tile loses its record and keeps the other {}", what, b.0.len()));
}

// `remove all` over a house: what is round it goes, the house stays.
fn not_by_all(t: &mut Tally, w: &mut World, look: &Look, house: House) {
    let (s, px, py) = house;
    let (cx, cy) = (chunk_of(px), chunk_of(py));
    let (x, y) = house_centre(&s);
    w.set_edits(Edits::none());
    let a = built(w, look, cx, cy, true);
    let near = things::houses_within(w, x, y, 1000.0).len();
    edit(w, &format!("remove all {} {} within 1000\n", x.round(), y.round()));
    let b = built(w, look, cx, cy, true);
    let (lost, _) = differ(&a.p.obs, &b.p.obs);
    t.check(lost > 0 && boxes(&b.c, &s) == 1 && a.open == b.open && things::houses_within(w, x, y, 1000.0).len() == near, &format!("remove all over a house takes {} obstacles round it and no house", lost));
}

// A removal with a radius takes the houses whose middle is in it, and no other.
fn radius(t: &mut Tally, w: &mut World, look: &Look, baker: &FarBaker, house: House) {
    let (cx0, cy0) = house_centre(&house.0);
    let (x, y) = (cx0.round(), cy0.round());
    let r = 1500.0;
    let inside = |ax: f64, ay: f64| (ax - x) * (ax - x) + (ay - y) * (ay - y) <= r * r;
    w.set_edits(Edits::none());
    let before = things::houses_within(w, x, y, r + 1500.0);
    let tx = (house.1 / TILE_GU).floor() as i32;
    let ty = (house.2 / TILE_GU).floor() as i32;
    let a_tile = tile(w, baker, tx, ty);
    // how many of those taken have their record in that tile
    let mut in_tile = 0;
    for cy in (chunk_of(y) - 3)..(chunk_of(y) + 4) {
        for cx in (chunk_of(x) - 3)..(chunk_of(x) + 4) {
            let list = in_chunk(w, cx, cy);
            for i in 0..list.len() {
                let (hx, hy) = house_centre(&list[i].0);
                if inside(hx, hy) && (list[i].1 / TILE_GU).floor() as i32 == tx && (list[i].2 / TILE_GU).floor() as i32 == ty {
                    in_tile += if worldlib::premises::is(list[i].0.civic) { 2 } else { 1 }; // a shop and a diner are two records each
                }
            }
        }
    }
    let line = format!("remove house {} {} within {}\n", x, y, r);
    edit(w, &line);
    let after = things::houses_within(w, x, y, r + 1500.0);
    let b_tile = tile(w, baker, tx, ty);
    let mut left = Vec::new();
    let mut taken = 0;
    for i in 0..before.len() {
        if inside(before[i].1.x, before[i].1.y) {
            taken += 1;
        } else {
            left.push((before[i].1.x, before[i].1.y));
        }
    }
    let mut now = Vec::new();
    for i in 0..after.len() {
        now.push((after[i].1.x, after[i].1.y));
    }
    t.check(taken > 1 && left.len() > 0 && left == now, &format!("within {}: {} houses go, the {} farther ones stay", r, taken, left.len()));
    t.check(differ(&a_tile.0, &b_tile.0) == (in_tile, 0) && in_tile > 0, &format!("within {}: the distant tile loses {} records", r, in_tile));
    let mut same = true;
    let mut lost = 0;
    for cy in (chunk_of(y) - 2)..(chunk_of(y) + 3) {
        for cx in (chunk_of(x) - 2)..(chunk_of(x) + 3) {
            w.set_edits(Edits::none());
            let a = built(w, look, cx, cy, true);
            edit(w, &line);
            let b = built(w, look, cx, cy, true);
            let mut stay = Vec::new();
            for o in a.c.obs.iter() {
                if o.house && !inside(o.x, o.y) {
                    stay.push((o.x, o.y));
                } else if o.house {
                    lost += 1;
                }
            }
            let mut there = Vec::new();
            for o in b.c.obs.iter() {
                if o.house {
                    there.push((o.x, o.y));
                }
            }
            let (_, grown) = differ(&a.p.tris, &b.p.tris);
            same = same && stay == there && grown == 0 && differ(&a.p.obs, &b.p.obs).1 == 0 && a.p.cars == b.p.cars && a.c.hn == b.c.hn;
        }
    }
    t.check(same && lost > 0, &format!("within {}: the chunks lose those boxes ({}) and grow nothing", r, lost));
}

// A chunk may keep the box of a house whose middle is farther out than it looks for edits: the removal must reach it all the same.
fn from_afar(t: &mut Tally, w: &mut World, look: &Look) {
    w.set_edits(Edits::none());
    for k in 0..400 {
        let (hx, hy): (i32, i32) = (1 + k % 20 - 10, -2 + k / 20 - 10);
        let list = in_chunk(w, hx, hy);
        for i in 0..list.len() {
            let (s, px, py) = list[i];
            let (x, y) = house_centre(&s);
            for d in 0..25 {
                let (cx, cy) = (chunk_of(px) + d % 5 - 2, chunk_of(py) + d / 5 - 2);
                let (ox, oy) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
                let lists = px >= ox - REACH && px < ox + 1000.0 + REACH && py >= oy - REACH && py < oy + 1000.0 + REACH;
                let out = x < ox - REACH - 3.0 || x > ox + 1000.0 + REACH + 3.0 || y < oy - REACH - 3.0 || y > oy + 1000.0 + REACH + 3.0;
                if lists && out {
                    let a = built(w, look, cx, cy, true);
                    edit(w, &remove_at(&s, " within 1"));
                    let b = built(w, look, cx, cy, true);
                    t.check(boxes(&a.c, &s) == 1 && boxes(&b.c, &s) == 0, "a chunk that keeps a house's box from beyond its edits' reach loses it too");
                    return;
                }
            }
        }
    }
    t.check(false, "a house whose box a chunk keeps from beyond its edits' reach");
}

// What the rest rests on, for every house in 400 chunks: a removal needs no rule against bushes, since the lot's pad already keeps them
// off the box and the 45 round it that they keep from a house (scatter.rs: bush_spot); and HOUSE_OFF is far enough.
fn bounds(t: &mut Tally, w: &mut World, what: &str) {
    w.set_edits(Edits::none());
    let seed = w.seed;
    let (mut n, mut bare, mut far) = (0, 0, 0);
    for k in 0..400 {
        let (cx, cy): (i32, i32) = (1 + k % 20 - 10, -2 + k / 20 - 10);
        let list = in_chunk(w, cx, cy);
        for i in 0..list.len() {
            let (s, px, py) = list[i];
            let (x, y) = house_centre(&s);
            n += 1;
            if (x - px) * (x - px) + (y - py) * (y - py) > edits::HOUSE_OFF * edits::HOUSE_OFF {
                far += 1;
            }
            let mut open = false;
            for q in 0..9 {
                let a = s.shift + ((q % 3) as f64 - 1.0) * (s.w * 0.5 + 45.0);
                let f = s.front_b - s.d * 0.5 + ((q / 3) as f64 - 1.0) * (s.d * 0.5 + 45.0);
                let (bx, by) = housewalk::to_world(&s, a, f);
                let ctx = Ctx::new(&seed, &mut w.cache, chunk_of(bx), chunk_of(by));
                open = open || !ctx.on_pad(bx, by);
            }
            if open {
                bare += 1;
            }
        }
    }
    t.check(n > 20 && bare == 0, &format!("{}: of {} houses, {} where a bush could grow if it were taken", what, n, bare));
    t.check(far == 0, &format!("{}: of {} houses, {} whose middle is beyond HOUSE_OFF of the owner's place", what, n, far));
}

// The first building of an outpost round the start.
pub fn outpost(w: &mut World) -> Option<House> {
    let seed = w.seed;
    for ring in 0..9 {
        for ty in -ring..(ring + 1) {
            for tx in -ring..(ring + 1) {
                let (tx, ty): (i32, i32) = (tx, ty);
                if tx.abs() != ring && ty.abs() != ring {
                    continue;
                }
                if let Some(site) = outposts::site(&seed, &mut w.cache, tx, ty) {
                    let mut lots = Vec::new();
                    site.buildings(&mut lots);
                    if lots.len() > 0 {
                        return Some((organic_spec_of(&seed, &lots[0]), lots[0].px, lots[0].py));
                    }
                }
            }
        }
    }
    None
}

fn stays(t: &mut Tally, w: &mut World, look: &Look, house: House) {
    let (s, px, py) = house;
    let (cx, cy) = (chunk_of(px), chunk_of(py));
    let (x, y) = house_centre(&s);
    let mut baker = FarBaker::new();
    let seed = w.seed;
    baker.bake_now(&w.pal, &seed, px, py);
    let (tx, ty) = ((px / TILE_GU).floor() as i32, (py / TILE_GU).floor() as i32);
    w.set_edits(Edits::none());
    let a = built(w, look, cx, cy, true);
    let af = built(w, look, cx, cy, false);
    let at = tile(w, &baker, tx, ty);
    edit(w, &remove_at(&s, " within 100"));
    let b = built(w, look, cx, cy, true);
    let bf = built(w, look, cx, cy, false);
    let bt = tile(w, &baker, tx, ty);
    let none = things::houses_within(w, x, y, 100.0).len() == 0;
    t.check(boxes(&b.c, &s) == 1 && equal(&a.p, &b.p) && equal(&af.p, &bf.p) && at.0 == bt.0 && none && things::outpost_within(w, x, y, 100.0), &format!("an outpost's building (kind {} at {} {}) stays, near and far, and is told apart", s.civic, x.round(), y.round()));
}

fn told(t: &mut Tally) {
    let gone = |line: &str, kind: u8| match editfile::parse(&format!("world dead-signal grid\n{}\n", line)) {
        Ok(e) => e.gone(kind, 0.0, 0.0),
        Err(_) => false,
    };
    t.check(gone("remove house 0 0", edits::HOUSE) && !gone("remove house 0 0", edits::TREE) && !gone("remove house 0 0", edits::BUSH), "remove house takes a house and nothing else");
    t.check(!gone("remove all 0 0 within 2000", edits::HOUSE) && gone("remove all 0 0 within 2000", edits::TREE), "remove all takes no house");
    let right = match editfile::parse("world dead-signal grid\nremove house 1480 -640 within 30\n") {
        Ok(e) => e.removals.len() == 1 && e.removals[0].kind == edits::HOUSE && e.removals[0].r == 30.0,
        Err(_) => false,
    };
    t.check(right, "remove house X Y within R is read");
    let bad = [("remove house 1", "found the end of the line"), ("remove house 1 2 within 3000", "expected R from 0 to 2000"), ("remove barn 1 2", "house")];
    for i in 0..bad.len() {
        let (line, says) = bad[i];
        let ok = match editfile::parse(&format!("world dead-signal grid\n{}\n", line)) {
            Ok(_) => false,
            Err(list) => list.len() == 1 && list[0].starts_with("line 2: ") && list[0].contains(says),
        };
        t.check(ok, &format!("'{}' is refused: {}", line, says));
    }
    // where there is no house the console adds no line
    let mut g = crate::things::grid_game();
    g.world.set_rich(true);
    let said = match editor::command(&mut g, "remove house 1 2", [0.0, 0.0, 3000.0], [0.0, 0.0, -1.0]) {
        Some(lines) => lines[0].clone(),
        None => String::new(),
    };
    t.check(said.starts_with("remove house 1 2: takes nothing, no line added; the nearest house: ") && g.world.edits.is_empty(), &format!("the console: {}", said));
}

// A petrol station is one thing to the editor: a click on its canopy takes the kiosk, the canopy, the posts, the pumps and the board.
fn station(t: &mut Tally) {
    let mut g = crate::things::grid_game();
    g.world.set_rich(true);
    g.world.seed.civic = true;
    let s = match find(&mut g.world, |s| s.civic == worldgen::civic::FUEL) {
        Some((s, _px, _py)) => s,
        None => {
            t.check(false, "a petrol station");
            return;
        }
    };
    // what of it is in the way: the obstacles that name its lot (a chunk keeps all of those of a lot that reaches near it)
    let parts = |g: &mut Game| {
        let (x, y) = house_centre(&s);
        let c = built(&mut g.world, &Look::new(), chunk_of(x), chunk_of(y), true);
        c.c.obs.iter().filter(|o| o.lot_x == s.lcx && o.lot_y == s.lcy).count()
    };
    let had = parts(&mut g);
    let (x, y) = housewalk::to_world(&s, s.shift, s.front_b + (premises::CANOPY_BACK + premises::CANOPY_FRONT) * 0.5);
    let (hx, hy) = house_centre(&s);
    pointer::press(&mut g, KEY_F2);
    pointer::camera(&mut g, [x, y, s.base + 600.0], [x + 1.0, y, s.base]);
    pointer::settle(&mut g);
    let aimed = g.pointer.frame().map(|f| (f.x - hx).abs() < 0.01 && (f.y - hy).abs() < 0.01) == Some(true);
    pointer::right(&mut g);
    let line = format!("remove house {} {}\n", hx.round(), hy.round());
    let left = parts(&mut g);
    t.check(had == 8 && aimed && g.editor.text().contains(&line) && left == 0, &format!("a petrol station: aimed at by its canopy, a right click removes all of it ({} obstacles, {} left)", had, left));
}

pub fn run(t: &mut Tally) {
    told(t);
    station(t);
    let look = Look::new();
    let mut w = things::world_for(0, false, false);
    w.seed.civic = true;
    let home = find(&mut w, lamp_home);
    let civic = find(&mut w, has_roof_box);
    let post = outpost(&mut w);
    let mut o = things::world_for(0, true, false);
    o.seed.civic = true;
    let organic = find(&mut o, organic_home);
    let (home, civic, post, organic) = match (home, civic, post, organic) {
        (Some(a), Some(b), Some(c), Some(d)) => (a, b, c, d),
        _ => {
            t.check(false, "a home, a public building, an outpost and an organic town's home");
            return;
        }
    };
    // one far map for all that is near the start: a texel is the same in every map that holds it
    let mut baker = FarBaker::new();
    let seed = w.seed;
    baker.bake_now(&w.pal, &seed, 0.0, 0.0);
    one(t, &mut w, &look, &baker, "a lattice house", home);
    one(t, &mut w, &look, &baker, "a town's public building", civic);
    one(t, &mut o, &look, &baker, "an organic town's house", organic);
    not_by_all(t, &mut w, &look, home);
    radius(t, &mut w, &look, &baker, civic);
    from_afar(t, &mut w, &look);
    stays(t, &mut w, &look, post);
    crate::placed::run(t, &baker);
    crate::live::run(t, &baker);
    bounds(t, &mut w, "grid towns");
    bounds(t, &mut o, "organic towns");
}
