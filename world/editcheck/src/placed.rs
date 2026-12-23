// Houses placed (docs/design/edits.md, "Houses"): the line read, the house drawn near and far and kept by the chunks round it, level
// ground of its own that moves no road and no neighbour, what stood there gone, a plan in every size, and a walker in at the door.

use fang::host::{Input, KEY_THRUST, KEY_UP};
use fang::math::atan2;
use worldgen::colour::Look;
use worldgen::edits::{self, chunk_of, Edits, Place};
use worldgen::hash::Seed;
use worldgen::roads::ROAD_HALF;
use worldgen::terrain::{house_level, pad_distance, Ctx, HOUSE_BANK, HOUSE_ROUND, STOREY};
use worldlib::airfield;
use worldlib::character::Boom;
use worldlib::chunk::{surf, Chunk};
use worldlib::doors::Doors;
use worldlib::editfile;
use worldlib::editor;
use worldlib::farforest::{self, SPAN_GU, TILE_GU};
use worldlib::farmap::FarBaker;
use worldlib::game::Game;
use worldlib::housewalk::{self, HouseWalk, PlanSlot, GROUND_UP};
use worldlib::shapes::SCALE;
use worldlib::sites;
use worldlib::town::{self, house_centre, placed_spec};
use worldlib::townprops;
use worldlib::world::World;

use crate::houses::{boxes, built, edit, find, tile};
use crate::report;
use crate::same::{self, differ, equal};
use crate::things::{self, Chunks, Thing};
use crate::Tally;

const REACH: f64 = 1500.0; // a chunk keeps the box of a house whose owner's place is this near (town.rs: HOUSE_REACH)
const FULL: f64 = ROAD_HALF + 140.0; // from here on a road leaves a placed house's ground alone
const ON_IT: f64 = HOUSE_ROUND * 1.42 + HOUSE_BANK; // and a house's ground ends this far from its footprint (farthest off a corner)
const BOXED: f64 = 45.0 * 1.42; // how far a house's box keeps bushes off, farthest off a corner

fn line_of(size: usize, x: f64, y: f64, turn: f64, more: &str) -> String {
    format!("place house {} {} {} turn {}{}\n", edits::SIZES[size], x, y, turn, more)
}

// The one place of a text's house.
fn placing(line: &str) -> Place {
    match editfile::parse(&format!("world dead-signal grid\n{}\n", line.trim())) {
        Ok(e) => e.places[0],
        Err(list) => {
            println!("FAIL the check's own edits: {}", list.join(" / "));
            std::process::exit(1);
        }
    }
}

fn parser(t: &mut Tally) {
    let p = placing("place house small 10 20");
    let q = placing("place house medium 10 20");
    let r = placing("place house large 10 20");
    t.check(p.kind == edits::HOUSE && p.variant == 0 && p.x == 10.0 && p.y == 20.0 && p.turn == 0.0 && p.storeys == 1 && p.walls == 0 && p.roof == 0 && p.shape == edits::SHAPE_LONG && p.door == 1 && p.fx == 1.0 && p.fy == 0.0 && q.variant == 1 && q.storeys == 2 && r.variant == 2 && r.storeys == 2, "place house: the three sizes and the defaults");
    let p = placing("place house large -5 7 door right shape flat roof 3 walls 2 storeys 3 turn 90");
    t.check(p.turn == 90.0 && p.storeys == 3 && p.walls == 2 && p.roof == 3 && p.shape == edits::SHAPE_FLAT && p.door == -1 && p.fy == 1.0 && p.fx.abs() < 1.0e-9 && placing("place house small 1 2 shape front").shape == edits::SHAPE_FRONT, "place house: every option, in any order");
    let bad = [
        ("place house 1 2", "expected small, medium or large after 'house', found '1'"),
        ("place house medium 1", "expected a number for Y"),
        ("place house medium 1 2 storeys 0", "expected storeys from 1 to 3, found '0'"),
        ("place house medium 1 2 storeys 4", "expected storeys from 1 to 3, found '4'"),
        ("place house medium 1 2 walls 4", "expected walls from 0 to 3"),
        ("place house medium 1 2 roof -1", "expected roof from 0 to 3"),
        ("place house medium 1 2 shape round", "expected long, front or flat after 'shape', found 'round'"),
        ("place house medium 1 2 door", "expected left or right after 'door', found the end of the line"),
        ("place house medium 1 2 size 2", "expected turn, storeys, walls, roof, shape or door or the end of the line for a house, found 'size'"),
        ("place house medium 1 2 roof 1 roof 2", "expected 'roof' once"),
        ("remove house 1 2 door left", "expected 'within R'"),
    ];
    for i in 0..bad.len() {
        let (line, says) = bad[i];
        let ok = match editfile::parse(&format!("world dead-signal grid\n{}\n", line)) {
            Ok(_) => false,
            Err(list) => list.len() == 1 && list[0].starts_with("line 2: ") && list[0].contains(says),
        };
        t.check(ok, &format!("'{}' is refused: {}", line, says));
    }
    let e = match editfile::parse("world dead-signal grid\nplace house small 0 0 turn 90\n") {
        Ok(e) => e,
        Err(_) => Edits::none(),
    };
    // turned a quarter, the 512 of its width runs east to west and the 416 of its depth north to south
    let taken = |x: f64, y: f64| e.gone(edits::TREE, x, y);
    t.check(taken(0.0, 0.0) && taken(256.0 + 39.0, 0.0) && !taken(256.0 + 41.0, 0.0) && taken(0.0, 208.0 + 39.0) && !taken(0.0, 208.0 + 41.0) && !taken(256.0 + 30.0, 208.0 + 30.0), "a placed house takes what stands in its footprint or within 40 of it");
    t.check(e.gone(edits::BUSH, 0.0, 0.0) && e.gone(edits::CAR, 0.0, 0.0) && e.gone(edits::POLE, 0.0, 0.0) && !e.gone(edits::HOUSE, 0.0, 0.0), "bushes, cars and dressing too, and no house");
    t.check(e.near(900.0, 0.0, 950.0, 10.0).places.len() == 1 && e.near(1100.0, 0.0, 1200.0, 10.0).places.len() == 0, "a placed house counts near a rectangle by its reach");
    // while playing it is slice C's
    let mut g = Game::new();
    g.world.set_rich(true);
    let mut refused = true;
    for line in ["place house medium 1 2", "place house medium", "place house", "place house large 1 2 turn 90"] {
        let said = match editor::command(&mut g, line, [0.0, 0.0, 3000.0], [0.0, 0.0, -1.0]) {
            Some(lines) => lines[0].clone(),
            None => String::new(),
        };
        refused = refused && said.contains("a house cannot be placed from here yet");
    }
    t.check(refused && g.world.edits.is_empty(), "the console refuses 'place house' for now, with or without the rest");
}

// The houses whose footprint is within `clear` of the footprint of one of `size` at (x, y), about.
pub fn crowded(ctx: &Ctx, x: f64, y: f64, clear: f64) -> bool {
    let mut list = Vec::new();
    town::houses(ctx, ctx.cx, ctx.cy, REACH, &mut list);
    for i in 0..list.len() {
        let s = list[i].0;
        let (hx, hy) = house_centre(&s);
        let need = clear + (s.w * s.w + s.d * s.d).sqrt() * 0.5;
        if (hx - x) * (hx - x) + (hy - y) * (hy - y) < need * need {
            return true;
        }
    }
    false
}

// The first place round the start town, in chunk-wide steps at (dx, dy) inside the chunk, that is dry, free of houses within `clear`
// and at least `off_road` from a road.
fn open_spot(w: &mut World, dx: f64, dy: f64, clear: f64, off_road: f64, skip: usize) -> (f64, f64) {
    let seed = w.seed;
    let mut left = skip;
    for ring in 0..20 {
        for j in -ring..(ring + 1) {
            for i in -ring..(ring + 1) {
                let (i, j): (i32, i32) = (i, j);
                if i.abs() != ring && j.abs() != ring {
                    continue;
                }
                let x = (i as f64) * 1000.0 + dx;
                let y = (j as f64) * 1000.0 + dy;
                let ctx = Ctx::new(&seed, &mut w.cache, chunk_of(x), chunk_of(y));
                if ctx.road_near(x, y) < off_road || ctx.water_dist(x, y) < 800.0 || crowded(&ctx, x, y, clear) {
                    continue;
                }
                if left == 0 {
                    return (x, y);
                }
                left -= 1;
            }
        }
    }
    println!("FAIL no open ground for the check");
    std::process::exit(1);
}

// One placed house, near, far, in its neighbours' boxes, among the houses that open and in the distant tile.
fn one(t: &mut Tally, w: &mut World, look: &Look, baker: &FarBaker, what: &str, line: &str) {
    let p = placing(line);
    let (ocx, ocy) = (chunk_of(p.x), chunk_of(p.y));
    let spec = placed_spec(&p, 0.0);
    let (mut boxed, mut drawn, mut open, mut back) = (true, true, true, true);
    let mut keepers = 0;
    let (mut grown, mut grown_far) = (0, 0);
    for dy in -2..3 {
        for dx in -2..3 {
            let (cx, cy) = (ocx + dx, ocy + dy);
            let (ox, oy) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
            let lists = p.x >= ox - REACH && p.x < ox + 1000.0 + REACH && p.y >= oy - REACH && p.y < oy + 1000.0 + REACH;
            edit(w, line);
            let b = built(w, look, cx, cy, true);
            let bf = built(w, look, cx, cy, false);
            keepers += lists as usize;
            boxed = boxed && boxes(&b.c, &spec) == lists as usize && boxes(&bf.c, &spec) == lists as usize;
            let listed = b.open.iter().any(|o| *o == (p.x, p.y));
            open = open && listed == (dx == 0 && dy == 0);
            if dx == 0 && dy == 0 {
                w.set_edits(Edits::none());
                let a = built(w, look, cx, cy, true);
                let af = built(w, look, cx, cy, false);
                let seed = w.seed;
                edit(w, line);
                let top = house_level(&seed, &mut w.cache, p.x, p.y) + (p.storeys as f64) * STOREY;
                w.set_edits(Edits::none());
                grown = roof_tris(&b.c, &p, top);
                grown_far = roof_tris(&bf.c, &p, top);
                drawn = differ(&a.p.tris, &b.p.tris).1 >= grown && differ(&af.p.tris, &bf.p.tris).1 >= grown_far;
                edit(w, line);
                w.set_edits(Edits::none());
                let again = built(w, look, cx, cy, true);
                back = equal(&a.p, &again.p) && a.open == again.open;
            }
        }
    }
    t.check(boxed, &format!("{}: the {} chunks within reach keep its box, near and far", what, keepers));
    t.check(drawn && grown > 0 && grown_far > 0, &format!("{}: its chunk draws it ({} triangles of its roof, {} far)", what, grown, grown_far));
    t.check(open, &format!("{}: it is among the houses its chunk may open", what));
    t.check(back, &format!("{}: without the line the chunk is as before", what));

    let (tx, ty) = ((p.x / TILE_GU).floor() as i32, (p.y / TILE_GU).floor() as i32);
    w.set_edits(Edits::none());
    let a = tile(w, baker, tx, ty);
    edit(w, line);
    let b = tile(w, baker, tx, ty);
    let (ox, oy) = ((tx as f64) * TILE_GU, (ty as f64) * TILE_GU);
    let chunk = (chunk_of(p.x - ox) + 8 * chunk_of(p.y - oy)) as u8;
    let mut there = false;
    for i in 0..b.1.len() {
        if !a.0.contains(&b.1[i].0) {
            let r = b.1[i].1;
            let rx = ((r.x >> 4) as f64) * worldlib::farhouses::POS_STEP + ox - worldlib::farhouses::MARGIN_GU;
            let ry = ((r.z >> 4) as f64) * worldlib::farhouses::POS_STEP + oy - worldlib::farhouses::MARGIN_GU;
            there = (rx - p.x).abs() <= worldlib::farhouses::POS_STEP && (ry - p.y).abs() <= worldlib::farhouses::POS_STEP && b.1[i].2 == chunk;
        }
    }
    t.check(differ(&a.0, &b.0) == (0, 1) && there, &format!("{}: the distant tile gains its record and keeps the other {}", what, a.0.len()));
}

// The triangles of a chunk wholly over the house's footprint at the height of its roof.
fn roof_tris(c: &Chunk, p: &Place, top: f64) -> usize {
    let (ox, oy) = ((c.cx as f64) * 1000.0, (c.cy as f64) * 1000.0);
    let mut n = 0;
    for t in 0..c.land.colors.len() {
        let mut roof = true;
        for k in 0..3 {
            let v = c.land.positions[c.land.indices[t * 3 + k] as usize];
            roof = roof && p.from_footprint((v.x as f64) / SCALE + ox, (v.z as f64) / SCALE + oy) <= 60.0 && (v.y as f64) / SCALE >= top - 1.0;
        }
        if roof {
            n += 1;
        }
    }
    n
}

// The nodes of the chunk's ground mesh in the world.
fn node(c: &Chunk, i: usize, j: usize) -> (f64, f64) {
    ((c.cx as f64) * 1000.0 + (i as f64) * 100.0, (c.cy as f64) * 1000.0 + (j as f64) * 100.0)
}

// A hillside in the country: dry, away from roads and lots, and the ground under a medium house differs by 40 or more.
fn hillside(w: &mut World) -> (f64, f64) {
    let seed = w.seed;
    for ring in 3..40 {
        for j in -ring..(ring + 1) {
            for i in -ring..(ring + 1) {
                let (i, j): (i32, i32) = (i, j);
                if i.abs() != ring && j.abs() != ring {
                    continue;
                }
                let x = (i as f64) * 1000.0 + 500.0;
                let y = (j as f64) * 1000.0 + 500.0;
                let ctx = Ctx::new(&seed, &mut w.cache, chunk_of(x), chunk_of(y));
                if ctx.road_near(x, y) < FULL + 700.0 || ctx.water_dist(x, y) < 1500.0 || crowded(&ctx, x, y, 700.0) {
                    continue;
                }
                // (and off every lot's pad, which keeps its own height)
                if (0..121).any(|k| ctx.on_pad(x + ((k % 11) as f64 - 5.0) * 120.0, y + ((k / 11) as f64 - 5.0) * 120.0)) {
                    continue;
                }
                let (mut low, mut high) = (1.0e9f64, -1.0e9f64);
                for k in 0..25 {
                    let px = x + ((k % 5) as f64 - 2.0) * 150.0;
                    let py = y + ((k / 5) as f64 - 2.0) * 120.0;
                    let g = ctx.seed_ground(px, py);
                    low = low.min(g);
                    high = high.max(g);
                }
                if high - low >= 40.0 {
                    return (x, y);
                }
            }
        }
    }
    println!("FAIL no hillside for the check");
    std::process::exit(1);
}

// The ground of one house on a slope: level under it and round it, the same from every chunk, and nothing moved beyond the bank.
fn level(t: &mut Tally, w: &mut World, look: &Look) {
    w.set_edits(Edits::none());
    let (x, y) = hillside(w);
    let line = line_of(1, x, y, 23.0, "");
    let p = placing(&line);
    let (ocx, ocy) = (chunk_of(x), chunk_of(y));
    let mut before: Vec<Chunk> = Vec::new();
    for dy in -2..3 {
        for dx in -2..3 {
            before.push(built(w, look, ocx + dx, ocy + dy, true).c);
        }
    }
    let seed = w.seed;
    let want = Ctx::new(&seed, &mut w.cache, ocx, ocy).seed_ground(x, y);
    edit(w, &line);
    let got = house_level(&seed, &mut w.cache, x, y);
    let mut after: Vec<Chunk> = Vec::new();
    for dy in -2..3 {
        for dx in -2..3 {
            after.push(built(w, look, ocx + dx, ocy + dy, true).c);
        }
    }
    t.check(got == want, &format!("on a hillside at {} {}: its level is the seed's ground at its middle, {:.1}", x, y, got));
    let (mut flat, mut worst, mut beyond, mut moved, mut bank) = (0, 0.0f64, 0, 0, 0.0f64);
    let mut still = true;
    for k in 0..after.len() {
        for j in 0..11 {
            for i in 0..11 {
                let (px, py) = node(&after[k], i, j);
                let d = p.from_footprint(px, py);
                let (a, b) = (before[k].hn[j * 11 + i], after[k].hn[j * 11 + i]);
                if d <= HOUSE_ROUND {
                    flat += 1;
                    worst = worst.max((b as f64 - got).abs());
                    bank = bank.max((a as f64 - got).abs());
                } else if d >= ON_IT {
                    beyond += 1;
                    still = still && a.to_bits() == b.to_bits();
                } else if a != b {
                    moved += 1;
                }
            }
        }
    }
    t.check(flat > 10 && worst < 1.0e-3 && bank > 20.0, &format!("the {} mesh nodes under it and {} round it are level, where the land was {:.0} off", flat, HOUSE_ROUND, bank));
    t.check(still && beyond > 500 && moved > 0, &format!("its bank moves {} nodes, and none of the {} beyond it", moved, beyond));
    // the shared edges of the chunks, and what every context says at a point of its own border
    let mut seams = true;
    for j in 0..5 {
        for i in 0..5 {
            for q in 0..11 {
                if i < 4 {
                    seams = seams && after[j * 5 + i].hn[q * 11 + 10] == after[j * 5 + i + 1].hn[q * 11];
                }
                if j < 4 {
                    seams = seams && after[j * 5 + i].hn[10 * 11 + q] == after[(j + 1) * 5 + i].hn[q];
                }
            }
        }
    }
    let mut same_level = 0;
    for dy in -1..2 {
        for dx in -1..2 {
            let ctx = Ctx::new(&seed, &mut w.cache, ocx + dx, ocy + dy);
            seams = seams && ctx.hpads.len() == 1 && ctx.hpads[0][6] == got;
            same_level += 1;
        }
    }
    t.check(seams, &format!("every chunk that sees it has its level ({} asked) and the same heights along shared edges", same_level));
    // the mesh under the floor: the ground never comes through it
    let ctx = Ctx::new(&seed, &mut w.cache, ocx, ocy);
    let (mut top, mut under) = (-1.0e9f64, 0.0f64);
    for k in 0..121 {
        let (w2, d2) = p.dimensions();
        let a = w2 * ((k % 11) as f64 / 10.0 - 0.5);
        let f = d2 * ((k / 11) as f64 / 10.0 - 0.5);
        let (px, py) = (x - p.fy * a + p.fx * f, y + p.fx * a + p.fy * f);
        under = under.max((ctx.ground(px, py) - got).abs());
        let (cx, cy) = (chunk_of(px), chunk_of(py));
        let c = &after[((cy - ocy + 2) * 5 + cx - ocx + 2) as usize];
        top = top.max(surf(&c.hn, px - (cx as f64) * 1000.0, py - (cy as f64) * 1000.0) - got);
    }
    t.check(under < 1.0e-6 && top < GROUND_UP, &format!("under it the ground is level, and the mesh of 100 rises {:.1} above that at most, below the floor", top));
}

// Where a chunk's border crosses a house's bank on the rise from a road, both chunks say the same height at every node they share.
// Found on a mountain-layer world, where there is slope beside roads.
fn seam_by_road(t: &mut Tally, w: &mut World) {
    w.set_edits(Edits::none());
    let seed = w.seed;
    for k in 0..6000 {
        // a house a little west of a border between two chunks
        let cx: i32 = (k % 60) - 30;
        let cy: i32 = (k / 60) - 50;
        let border = ((cx + 1) as f64) * 1000.0;
        let x = border - 320.0;
        let y = (cy as f64) * 1000.0 + 500.0;
        let b = Ctx::new(&seed, &mut w.cache, cx + 1, cy);
        // a node of the border on the road's rise, where the road is nearer or farther than a node to the west
        let mut row = -1;
        for q in 3..8 {
            let py = (cy as f64) * 1000.0 + (q as f64) * 100.0;
            let here = b.road_near(border, py);
            let ramp = |d: f64| ((d - ROAD_HALF - 40.0) / 100.0).max(0.0).min(1.0);
            let a = Ctx::new(&seed, &mut w.cache, cx, cy);
            if (ramp(here) - ramp(a.road_near(border - 100.0, py))).abs() > 0.3 && (a.seed_ground(x, y) - a.seed_ground(border, py)).abs() > 8.0 {
                row = q;
                break;
            }
        }
        if row < 0 {
            continue;
        }
        edit(w, &line_of(1, x, y, 0.0, ""));
        let a = Ctx::new(&seed, &mut w.cache, cx, cy);
        let b = Ctx::new(&seed, &mut w.cache, cx + 1, cy);
        let (mut differ_by, mut raised) = (0.0f64, 0);
        for q in 0..11 {
            let py = (cy as f64) * 1000.0 + (q as f64) * 100.0;
            differ_by = differ_by.max((a.ground(border, py) - b.ground(border, py)).abs());
            raised += (a.ground(border, py) != a.seed_ground(border, py)) as usize;
        }
        if raised == 0 {
            w.set_edits(Edits::none());
            continue;
        }
        t.check(differ_by == 0.0, &format!("at {} {}, a border through its bank by a road: {} shared nodes moved, the two chunks {:.3} apart", x.round(), y.round(), raised, differ_by));
        return;
    }
    t.check(false, "a border through a house's bank by a road");
}

// Steep ground on a mountain-layer world, where the tree line goes by height and slope: a bank changes both, and what stands there is
// still judged by the seed's mesh, so nothing beyond the walls' reach comes or goes.
fn on_slopes(t: &mut Tally, w: &mut World) {
    let seed = w.seed;
    let mut chunks = Chunks::new();
    let (mut spots, mut things, mut moved, mut same) = (0, 0, 0, true);
    for k in 0..40000 {
        let x = (((k % 201) - 100) as f64) * 330.0 + 5000.0;
        let y = (((k / 201) - 100) as f64) * 330.0 - 45000.0;
        w.set_edits(Edits::none());
        let ctx = Ctx::new(&seed, &mut w.cache, chunk_of(x), chunk_of(y));
        if ctx.road_near(x, y) < FULL + 700.0 || ctx.water_dist(x, y) < 1500.0 || crowded(&ctx, x, y, 700.0) {
            continue;
        }
        let (mut low, mut high) = (1.0e9f64, -1.0e9f64);
        for n in 0..25 {
            let g = ctx.seed_ground(x + ((n % 5) as f64 - 2.0) * 150.0, y + ((n / 5) as f64 - 2.0) * 120.0);
            low = low.min(g);
            high = high.max(g);
        }
        if high - low < 80.0 {
            continue;
        }
        let line = line_of(2, x, y, 23.0, "");
        let p = placing(&line);
        let list = chunks.within(w, edits::ALL, x, y, 700.0);
        let (_, a) = split(&list, &p, BOXED);
        if a.len() < 5 {
            continue;
        }
        edit(w, &line);
        let after = chunks.within(w, edits::ALL, x, y, 700.0);
        let (_, b) = split(&after, &p, BOXED);
        same = same && a == b;
        things += a.len();
        for n in 0..a.len() {
            let (tx, ty) = (f64::from_bits(a[n].1), f64::from_bits(a[n].2));
            let c = Ctx::new(&seed, &mut w.cache, chunk_of(tx), chunk_of(ty));
            moved += ((c.ground(tx, ty) - c.seed_ground(tx, ty)).abs() > 5.0) as usize;
        }
        spots += 1;
        if spots == 8 {
            break;
        }
    }
    w.set_edits(Edits::none());
    t.check(spots == 8 && same && moved > 20, &format!("at {} steep places with the mountain layer the {} things beyond the walls stay, {} of them on moved ground", spots, things, moved));
}

// A small house on a pole: the pole goes and every wire that ends at it, at whichever end of the wire it stands.
fn on_a_pole(t: &mut Tally, w: &mut World) {
    w.set_edits(Edits::none());
    for cy in -6..7 {
        for cx in -6..7 {
            let list = things::props_of(w, cx, cy);
            for i in 0..list.len() {
                let wire = list[i];
                if wire.kind != townprops::PROP_WIRE {
                    continue;
                }
                let mut ok = true;
                let mut gone = [0usize; 2];
                for end in 0..2 {
                    let far = if end == 0 { 0.0 } else { wire.len };
                    let line = line_of(0, wire.x + wire.ux * far, wire.y + wire.uy * far, 0.0, "");
                    let p = placing(&line);
                    let taken = |x: f64, y: f64| p.from_footprint(x, y) <= edits::TAKEN_ROUND;
                    let mut want = Vec::new();
                    for n in 0..list.len() {
                        let q = list[n];
                        let goes = if q.kind == townprops::PROP_WIRE { taken(q.x, q.y) || taken(q.x + q.ux * q.len, q.y + q.uy * q.len) } else { taken(q.x, q.y) };
                        if !goes {
                            want.push((q.kind, q.x, q.y));
                        } else if q.kind == townprops::PROP_WIRE && q.x == wire.x && q.y == wire.y && q.ux == wire.ux && q.uy == wire.uy {
                            gone[end] += 1;
                        }
                    }
                    edit(w, &line);
                    let got: Vec<(u8, f64, f64)> = things::props_of(w, cx, cy).iter().map(|q| (q.kind, q.x, q.y)).collect();
                    w.set_edits(Edits::none());
                    ok = ok && got == want;
                }
                t.check(ok && gone[0] == 1 && gone[1] == 1, &format!("a house on a pole at either end of the wire from {} {} takes the pole, the wire and nothing beyond its walls' reach", wire.x.round(), wire.y.round()));
                return;
            }
        }
    }
    t.check(false, "a wire in the town");
}

// A house put between a street and a neighbour: neither moves.
fn neighbours(t: &mut Tally, w: &mut World) {
    w.set_edits(Edits::none());
    let seed = w.seed;
    for k in 0..4000 {
        let x = ((k % 80) as f64 - 40.0) * 110.0 + 7.0;
        let y = ((k / 80) as f64 - 25.0) * 130.0 + 3.0;
        let ctx = Ctx::new(&seed, &mut w.cache, chunk_of(x), chunk_of(y));
        let road = ctx.road_near(x, y);
        if road < ROAD_HALF + 200.0 || road > ROAD_HALF + 420.0 || crowded(&ctx, x, y, 320.0) {
            continue;
        }
        let near_pad = (0..ctx.npads).any(|i| pad_distance(&ctx.pads[i], x + 400.0, y) == 0.0 || pad_distance(&ctx.pads[i], x - 400.0, y) == 0.0 || pad_distance(&ctx.pads[i], x, y + 350.0) == 0.0 || pad_distance(&ctx.pads[i], x, y - 350.0) == 0.0);
        if !near_pad {
            continue;
        }
        let line = line_of(1, x, y, 0.0, "");
        edit(w, &line);
        let ctx = Ctx::new(&seed, &mut w.cache, chunk_of(x), chunk_of(y));
        let (mut street, mut plot, mut moved) = (0, 0, 0);
        let mut still = true;
        for j in 0..61 {
            for i in 0..61 {
                let px = x + ((i as f64) - 30.0) * 20.0;
                let py = y + ((j as f64) - 30.0) * 20.0;
                if chunk_of(px) != ctx.cx || chunk_of(py) != ctx.cy {
                    continue;
                }
                let same = ctx.ground(px, py) == ctx.seed_ground(px, py);
                if ctx.road_near(px, py) <= ROAD_HALF + 40.0 {
                    street += 1;
                    still = still && same;
                } else if (0..ctx.npads).any(|n| pad_distance(&ctx.pads[n], px, py) == 0.0) {
                    plot += 1;
                    still = still && same;
                } else if !same {
                    moved += 1;
                }
            }
        }
        if street == 0 || plot == 0 || moved == 0 {
            continue;
        }
        t.check(still, &format!("at {} {} {:.0} from a road: {} points of the street and {} of a neighbour's plot do not move, {} others do", x.round(), y.round(), road, street, plot, moved));
        return;
    }
    t.check(false, "a place with a street and a neighbour's plot near");
}

// One put where a generated house was removed stands on that one's level.
fn in_its_place(t: &mut Tally, w: &mut World) {
    w.set_edits(Edits::none());
    let house = find(w, |s| s.civic == 0 && s.base > 1.0);
    let (s, _px, _py) = match house {
        Some(h) => h,
        None => {
            t.check(false, "a house off the flat");
            return;
        }
    };
    let (x, y) = house_centre(&s);
    let (x, y) = (x.round(), y.round());
    let seed = w.seed;
    edit(w, &format!("remove house {} {}\n{}", x, y, line_of(0, x, y, 0.0, "")));
    let base = house_level(&seed, &mut w.cache, x, y);
    let ctx = Ctx::new(&seed, &mut w.cache, chunk_of(x), chunk_of(y));
    let mut list = Vec::new();
    town::houses(&ctx, ctx.cx, ctx.cy, 0.0, &mut list);
    let only = !list.iter().any(|h| h.0.lcx == s.lcx && h.0.lcy == s.lcy) && list.iter().any(|h| h.0.lcx == x && h.0.lcy == y && h.0.base == base);
    t.check(only && (base - s.base).abs() < 1.0e-9 && (ctx.ground(x, y) - s.base).abs() < 1.0e-9, &format!("in a removed house's place it stands on that one's level, {:.1}", base));
}

// How many of `list` stand within `out` of the house's footprint, and the others as numbers to compare.
fn split(list: &Vec<(f64, Thing)>, p: &Place, out: f64) -> (usize, Vec<(u8, u64, u64)>) {
    let mut near = 0;
    let mut far = Vec::new();
    for (_d, t) in list.iter() {
        if p.from_footprint(t.x, t.y) <= out {
            near += 1;
        } else {
            far.push((t.kind, t.x.to_bits(), t.y.to_bits()));
        }
    }
    far.sort();
    (near, far)
}

// The distant trees of a tile as places.
fn stands(w: &mut World, baker: &FarBaker, tx: i32, ty: i32) -> Vec<(f64, f64)> {
    let seed = w.seed;
    let mut list = Vec::new();
    farforest::build_tile(&seed, &mut w.cache, &baker.front, &w.pal, tx, ty, 0, w.organic, true, &mut list);
    let mut out = Vec::new();
    for i in 0..list.len() {
        out.push(((list[i].x as f64) / 65535.0 * SPAN_GU + (tx as f64) * TILE_GU, (list[i].z as f64) / 65535.0 * SPAN_GU + (ty as f64) * TILE_GU));
    }
    out
}

// What stands where a house is put goes: in the listing and the chunk, far from near, and among the distant trees. It is back without
// the line.
fn takes(t: &mut Tally, w: &mut World, look: &Look, baker: &FarBaker) {
    w.set_edits(Edits::none());
    let mut chunks = Chunks::new();
    // a place with trees, cars and dressing where a large house would be
    let mut spot = (0.0, 0.0);
    let mut best = 0;
    for k in 0..900 {
        let x = ((k % 30) as f64 - 15.0) * 170.0 + 11.0;
        let y = ((k / 30) as f64 - 15.0) * 170.0 + 13.0;
        let p = placing(&line_of(2, x, y, 37.0, ""));
        let list = chunks.within(w, edits::ALL, x, y, 700.0);
        let (mut trees, mut cars, mut props) = (0, 0, 0);
        for (_d, th) in list.iter() {
            if p.from_footprint(th.x, th.y) <= edits::TAKEN_ROUND {
                trees += (th.kind == edits::TREE) as usize;
                cars += (th.kind == edits::CAR) as usize;
                props += (th.kind != edits::TREE && th.kind != edits::CAR && th.kind != edits::BUSH && th.kind != edits::ROCK) as usize;
            }
        }
        let score = trees.min(3) * 4 + cars.min(2) * 4 + props.min(8);
        if trees > 0 && cars > 0 && props > 0 && score > best {
            best = score;
            spot = (x, y);
        }
    }
    let (x, y) = spot;
    if best == 0 {
        t.check(false, "a place with trees, cars and dressing");
        return;
    }
    let line = line_of(2, x, y, 37.0, "");
    let p = placing(&line);
    let (ocx, ocy) = (chunk_of(x), chunk_of(y));
    let (tx, ty) = ((x / TILE_GU).floor() as i32, (y / TILE_GU).floor() as i32);
    let list = chunks.within(w, edits::ALL, x, y, 1200.0);
    let (near, far) = split(&list, &p, edits::TAKEN_ROUND);
    // (a bush keeps 45 from a house's box as it does from any house)
    let (_, others) = split(&list, &p, 45.0);
    let a_trees = stands(w, baker, tx, ty);
    let mut a = Vec::new();
    let mut af = Vec::new();
    for dy in -1..2 {
        for dx in -1..2 {
            a.push(built(w, look, ocx + dx, ocy + dy, true));
            af.push(built(w, look, ocx + dx, ocy + dy, false));
        }
    }
    edit(w, &line);
    let after = chunks.within(w, edits::ALL, x, y, 1200.0);
    let (left, now) = split(&after, &p, edits::TAKEN_ROUND);
    let (_, rest) = split(&after, &p, 45.0);
    t.check(near > 5 && left == 0 && rest == others && now.len() <= far.len(), &format!("at {} {}: {} things listed there go, the {} others stay", x.round(), y.round(), near, rest.len()));
    let (mut gone_near, mut gone_far, mut kept) = (0, 0, true);
    for dy in 0..3 {
        for dx in 0..3 {
            let (cx, cy) = (ocx + dx as i32 - 1, ocy + dy as i32 - 1);
            let b = built(w, look, cx, cy, true);
            let bf = built(w, look, cx, cy, false);
            for o in a[dy * 3 + dx].c.obs.iter() {
                if !o.house && !o.rooftop && p.from_footprint(o.x, o.y) <= edits::TAKEN_ROUND {
                    gone_near += 1;
                }
            }
            gone_far += differ(&af[dy * 3 + dx].p.tris, &bf.p.tris).0;
            for c in [&b.c, &bf.c] {
                for o in c.obs.iter() {
                    kept = kept && (o.house || o.rooftop || p.from_footprint(o.x, o.y) > edits::TAKEN_ROUND);
                }
            }
        }
    }
    t.check(gone_near > 0 && gone_far > 0 && kept, &format!("the chunks lose the {} obstacles that stood there, their far variants {} triangles", gone_near, gone_far));
    let b_trees = stands(w, baker, tx, ty);
    let mut there = 0;
    for i in 0..a_trees.len() {
        there += (p.from_footprint(a_trees[i].0, a_trees[i].1) <= edits::TAKEN_ROUND - 0.5) as usize;
    }
    let clear = !b_trees.iter().any(|q| p.from_footprint(q.0, q.1) <= edits::TAKEN_ROUND - 0.5);
    t.check(there > 0 && clear && a_trees.len() - b_trees.len() >= there && a_trees.len() - b_trees.len() <= there + 1, &format!("the distant tile loses the {} trees that stood there", a_trees.len() - b_trees.len()));
    w.set_edits(Edits::none());
    let mut back = stands(w, baker, tx, ty) == a_trees;
    for dy in 0..3 {
        for dx in 0..3 {
            let b = built(w, look, ocx + dx as i32 - 1, ocy + dy as i32 - 1, true);
            back = back && equal(&a[dy * 3 + dx].p, &b.p);
        }
    }
    t.check(back, "without the line all of it is back");
    // every other triangle beyond the bank is as it was
    edit(w, &line);
    let (mut same, mut n) = (true, 0);
    for dy in 0..3 {
        for dx in 0..3 {
            let b = built(w, look, ocx + dx as i32 - 1, ocy + dy as i32 - 1, true);
            // (a mesh cell of 100 next to the bank still has a corner that moved)
            let beyond = outside(&a[dy * 3 + dx].c, &p);
            n += beyond.len();
            same = same && beyond == outside(&b.c, &p);
        }
    }
    t.check(same && n > 1000, &format!("every other triangle beyond the bank is as before ({} of them)", n));
}

// The triangles of a chunk whose corners are all farther than the bank and a mesh cell from the footprint, sorted.
fn outside(c: &Chunk, p: &Place) -> Vec<u64> {
    let (ox, oy) = ((c.cx as f64) * 1000.0, (c.cy as f64) * 1000.0);
    let mut out = Vec::new();
    for t in 0..c.land.colors.len() {
        let mut far = true;
        for k in 0..3 {
            let v = c.land.positions[c.land.indices[t * 3 + k] as usize];
            far = far && p.from_footprint((v.x as f64) / SCALE + ox, (v.z as f64) / SCALE + oy) > ON_IT + 150.0;
        }
        if far {
            out.push(same::tri_print(c, t));
        }
    }
    out.sort();
    out
}

// Every size with 1, 2 and 3 storeys at 40 places: it may be opened, its plan fits and is furnished, and the front door is on the side
// the line says, closed and open.
fn plans(t: &mut Tally, w: &mut World) {
    w.set_edits(Edits::none());
    let seed: Seed = w.seed;
    let ctx = Ctx::new(&seed, &mut w.cache, 0, 0);
    for size in 0..3 {
        for storeys in 1..4 {
            let (mut fit, mut closed, mut open, mut pieces) = (0, 0, 0, 0);
            for k in 0..40 {
                let x = 137.0 + (k as f64) * 311.0;
                let y = -450.0 + (k as f64) * 97.0;
                let side = if k % 2 == 0 { "left" } else { "right" };
                let p = placing(&line_of(size, x, y, (k * 9) as f64, &format!(" storeys {} door {}", storeys, side)));
                let s = placed_spec(&p, 0.0);
                if !housewalk::may_open(&s) {
                    continue;
                }
                closed += ((s.door() - s.shift) * (p.door as f64) > 0.0) as usize;
                let mut slot = PlanSlot::new(&seed, &s, 0, 0);
                if !housewalk::fits(&s, &slot.plan) {
                    continue;
                }
                while !slot.ready() {
                    slot.furnish_next(&seed, &s);
                }
                pieces += slot.pieces.len();
                fit += 1;
                let house = HouseWalk::new(&ctx, &s, &slot.plan, -10.0, true, &Doors::none());
                for c in house.cuts.iter() {
                    if c.door && c.front {
                        open += (c.along_i && ((c.lo + c.hi) * 0.5 - s.shift) * (p.door as f64) > 0.0) as usize;
                    }
                }
            }
            t.check(fit == 40 && closed == 40 && open == 40 && pieces > 0, &format!("{} with {} storeys: at 40 places a plan that fits and furnishes ({}), the door on its side closed ({}) and open ({})", edits::SIZES[size], storeys, fit, closed, open));
        }
    }
}

// A walker goes in at the front door of a placed house, turned by an odd angle and on a slope.
fn walker(t: &mut Tally, x: f64, y: f64, turn: f64) {
    let line = line_of(1, x, y, turn, " door right");
    let p = placing(&line);
    let mut g = Game::with_options(6, true, true, false);
    g.enable_houses();
    let e = match editfile::parse(&format!("world dead-signal grid\n{}", line)) {
        Ok(e) => e,
        Err(_) => Edits::none(),
    };
    g.set_edits(e);
    g.world.stream(chunk_of(x), chunk_of(y), 1, 0);
    let spec = placed_spec(&p, 0.0);
    // straight at the door from 130 before the wall
    let (sx, sy) = housewalk::to_world(&spec, spec.door(), spec.front_b + 130.0);
    let yaw = atan2(p.fx as f32, p.fy as f32);
    g.world.stream(chunk_of(sx), chunk_of(sy), 2, 0);
    g.ch.place(sx, sy, yaw);
    g.ch.z = g.world.footing(sx, sy);
    g.ch.ground(&g.world);
    g.boom = Boom::new(yaw);
    g.cam.x = sx;
    g.cam.y = sy;
    let start = g.ch.z;
    let mut inside = false;
    let mut frames = 0;
    let mut z = 0.0;
    while frames < 600 && !inside {
        let mut i = Input::idle(1.0 / 60.0);
        i.keys = KEY_UP | KEY_THRUST;
        g.update(&i);
        g.update_horde(&i);
        frames += 1;
        let (_a, f) = housewalk::to_local(&spec, g.ch.x, g.ch.y);
        inside = f < spec.front_b - 80.0;
        z = g.ch.z;
    }
    let seed = g.world.seed;
    let base = house_level(&seed, &mut g.world.cache, x, y);
    t.check(inside && (z - base - GROUND_UP).abs() < 1.0, &format!("a walker goes in at its door: {} frames from {:.0} below the floor to it", frames, base + GROUND_UP - start));
}

// What `check` says of a placed house.
fn warned(t: &mut Tally, w: &mut World) {
    w.set_edits(Edits::none());
    let mut chunks = Chunks::new();
    let mut said = |w: &mut World, text: &str| {
        let e = match editfile::parse(&format!("world dead-signal grid\n{}", text)) {
            Ok(e) => e,
            Err(_) => Edits::none(),
        };
        report::house_trouble(w, &mut chunks, &e, &e.places[e.places.len() - 1]).join(", ")
    };
    let (x, y) = open_spot(w, 500.0, 500.0, 900.0, 900.0, 0);
    let free = said(w, &line_of(0, x, y, 0.0, ""));
    let twice = said(w, &format!("{}{}", line_of(0, x, y, 0.0, ""), line_of(0, x, y, 90.0, "")));
    let over = said(w, &format!("{}{}", line_of(0, x, y, 0.0, ""), line_of(0, x + 400.0, y, 0.0, "")));
    let apart = said(w, &format!("{}{}", line_of(0, x, y, 0.0, ""), line_of(0, x + 420.0, y, 0.0, "")));
    t.check(!free.contains("house") && !free.contains("road") && !free.contains("water"), &format!("open ground at {} {}: {}", x, y, if free.is_empty() { "nothing to warn of" } else { &free }));
    t.check(twice.contains("at the same place as the house of line 2") && over.contains("on the house of line 2") && !apart.contains("line 2"), "two at one place, one over another, and two that only come near");
    let (s, _px, _py) = match find(w, |s| s.civic == 0) {
        Some(h) => h,
        None => return,
    };
    let (hx, hy) = house_centre(&s);
    let on = said(w, &line_of(0, hx.round() + 100.0, hy.round(), 30.0, ""));
    let named = said(w, &line_of(0, s.lcx, s.lcy, 0.0, ""));
    t.check(on.contains("on another house") && named.contains("named as the house of the lot there is"), "on a house of the seed's, and at the origin of a lot, which names its house");
    let seed = w.seed;
    let mut road = String::new();
    for k in 0..400 {
        let px = x + (k as f64) * 50.0;
        let ctx = Ctx::new(&seed, &mut w.cache, chunk_of(px), chunk_of(y));
        if ctx.road_near(px, y) < 20.0 {
            road = said(w, &line_of(0, px.round(), y, 0.0, ""));
            break;
        }
    }
    t.check(road.contains("on a road"), "on a road");
    let mut water = String::new();
    for k in 0..4000 {
        let px = ((k % 80) as f64 - 40.0) * 800.0;
        let py = ((k / 80) as f64 - 25.0) * 800.0;
        let ctx = Ctx::new(&seed, &mut w.cache, chunk_of(px), chunk_of(py));
        if ctx.depth(px, py) > 100.0 {
            water = said(w, &line_of(0, px, py, 0.0, ""));
            break;
        }
    }
    t.check(water.contains("in water"), "in water");

    // the hangar and the control tower stay, as houses do; a garden shed is dressing, and goes
    let mut built = Vec::new();
    for ring in 0..40 {
        for k in 0..(8 * ring + 1) {
            let (cx, cy) = match k * 4 / (8 * ring + 1) {
                0 => (-ring + k % (2 * ring + 1), -ring),
                1 => (ring, -ring + k % (2 * ring + 1)),
                2 => (ring - k % (2 * ring + 1), ring),
                _ => (-ring, ring - k % (2 * ring + 1)),
            };
            let ctx = Ctx::new(&seed, &mut w.cache, cx, cy);
            if built.len() < 2 {
                airfield::add_lots(&ctx, cx, cy, &mut built);
            }
        }
        if built.len() >= 2 {
            break;
        }
    }
    let mut both = built.len() >= 2;
    for h in built.iter() {
        let (hx, hy) = house_centre(h);
        both = both && said(w, &line_of(0, hx.round(), hy.round(), 0.0, "")).contains("on another house");
    }
    t.check(both && built.iter().any(|h| h.civic == sites::HANGAR) && built.iter().any(|h| h.civic == sites::CONTROL), "on the hangar, and on the control tower");
    // a shed with no house under the one that is put on it
    let mut alone = None;
    for ring in 0..12 {
        for cy in -ring..(ring + 1) {
            for cx in -ring..(ring + 1) {
                if alone.is_some() {
                    continue;
                }
                for q in things::props_of(w, cx, cy).iter() {
                    let ctx = Ctx::new(&seed, &mut w.cache, cx, cy);
                    if alone.is_none() && q.kind == townprops::PROP_SHED && !crowded(&ctx, q.x.round(), q.y.round(), 100.0) {
                        alone = Some((q.x.round(), q.y.round()));
                    }
                }
            }
        }
    }
    let on_shed = match alone {
        Some((sx, sy)) => said(w, &line_of(0, sx, sy, 0.0, "")),
        None => String::from("no shed"),
    };
    t.check(alone.is_some() && !on_shed.contains("house"), &format!("on a garden shed: {}", if on_shed.is_empty() { "nothing to warn of" } else { &on_shed }));
}

pub fn run(t: &mut Tally, baker: &FarBaker) {
    parser(t);
    let look = Look::new();
    let mut w = things::world_for(0, false, false);
    w.set_edits(Edits::none());
    // beside a chunk's edge in the town, on both of its sides, and by odd angles
    let (x, y) = open_spot(&mut w, 5.0, 500.0, 500.0, 500.0, 0);
    one(t, &mut w, &look, baker, "a small house of one storey beside a chunk's edge", &line_of(0, x, y, 143.0, ""));
    let (x, y) = open_spot(&mut w, 998.0, 640.0, 500.0, 500.0, 0);
    one(t, &mut w, &look, baker, "a large one of three storeys beside the other edge", &line_of(2, x, y, 251.0, " storeys 3 shape front walls 2 roof 1"));
    let (x, y) = open_spot(&mut w, 430.0, 270.0, 500.0, 500.0, 3);
    one(t, &mut w, &look, baker, "a medium one with a flat roof", &line_of(1, x, y, 312.0, " shape flat door right"));
    level(t, &mut w, &look);
    neighbours(t, &mut w);
    let mut hills = things::world_for(0, false, true);
    seam_by_road(t, &mut hills);
    on_slopes(t, &mut hills);
    on_a_pole(t, &mut w);
    // and in a world with organic towns, whose lots and streets are kept apart from the grid's
    let mut organic = things::world_for(0, true, false);
    organic.set_edits(Edits::none());
    let (x, y) = open_spot(&mut organic, 430.0, 270.0, 500.0, 500.0, 0);
    one(t, &mut organic, &look, baker, "a medium one among organic towns", &line_of(1, x, y, 66.0, ""));
    in_its_place(t, &mut w);
    takes(t, &mut w, &look, baker);
    plans(t, &mut w);
    w.set_edits(Edits::none());
    let (x, y) = hillside(&mut w);
    walker(t, x, y, 23.0);
    let (x, y) = open_spot(&mut w, 430.0, 270.0, 500.0, 500.0, 1);
    walker(t, x, y, 251.0);
    warned(t, &mut w);
}

// What the plan and furniture of one placed house cost, which a chunk with rooms makes at once when it is built again for an edit.
fn plan_times(seed: &Seed) {
    for size in 0..3 {
        let start = std::time::Instant::now();
        let mut pieces = 0;
        for k in 0..600 {
            let p = placing(&line_of(size, (k as f64) * 311.0, (k as f64) * 97.0, (k * 9) as f64, &format!(" storeys {}", 1 + k % 3)));
            let s = placed_spec(&p, 0.0);
            let mut slot = PlanSlot::new(seed, &s, 0, 0);
            while !slot.ready() {
                slot.furnish_next(seed, &s);
            }
            pieces += slot.pieces.len();
        }
        println!("plan and furniture of a {} house, 1 to 3 storeys: {:.3} ms ({} pieces each)", edits::SIZES[size], start.elapsed().as_secs_f64() * 1000.0 / 600.0, pieces / 600);
    }
}

// What a chunk's context costs with no placed house near and with 50 (`editcheck times`).
pub fn times() {
    let mut w = things::world_for(0, false, false);
    let seed = w.seed;
    plan_times(&seed);
    let mut lines = String::new();
    for k in 0..50 {
        lines.push_str(&line_of(1, ((k % 10) as f64) * 700.0 - 3000.0, ((k / 10) as f64) * 700.0 - 1500.0, (k * 37) as f64, ""));
    }
    let cost = |w: &mut World| {
        let mut n = 0;
        let start = std::time::Instant::now();
        for _round in 0..20 {
            for cy in -1..2 {
                for cx in -1..2 {
                    n += Ctx::new(&seed, &mut w.cache, cx, cy).hpads.len();
                }
            }
        }
        (start.elapsed().as_secs_f64() * 1000.0 / 180.0, n / 180)
    };
    for k in 0..2 {
        w.set_edits(Edits::none());
        if k == 1 {
            let text = format!("world dead-signal grid\n{}", lines);
            if let Ok(e) = editfile::parse(&text) {
                w.set_edits(e);
            }
            let start = std::time::Instant::now();
            let mut n = 0;
            for cy in -1..2 {
                for cx in -1..2 {
                    n += Ctx::new(&seed, &mut w.cache, cx, cy).hpads.len();
                }
            }
            println!("Ctx::new, the first of 9 with their levels not yet found ({} pads in all): {:.2} ms each", n, start.elapsed().as_secs_f64() * 1000.0 / 9.0);
        }
        cost(&mut w);
        let (ms, pads) = cost(&mut w);
        println!("Ctx::new with {} placed houses in the file, {} pads in a context: {:.3} ms", if k == 0 { 0 } else { 50 }, pads, ms);
    }
}
