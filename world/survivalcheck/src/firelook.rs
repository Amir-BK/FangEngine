// firelook - what is seen of a fire (worldlib blazeshow.rs, soot.rs): the flames of a house lie where it burns, in its holes, over its roof and
// in its rooms; there are none without fire; soot lies only on what has burnt, open house and closed alike, and a house with nothing burnt is
// built as before; and however much burns, no more is drawn than the bounds say.

use survival::blaze;
use survival::needs::Needs;
use worldlib::blazeshow::{Show, MOST_BALLS, MOST_FLAMES, MOST_SPARKS, OPENING, ROOF, WITHIN};
use worldlib::doors::Burnt;
use worldlib::game::Game;
use worldlib::housewalk::{to_local, to_world};
use worldlib::town::{self, HouseSpec};

use crate::harness::{frame, input, new_game, survival, survival_mut, Check};

fn wait(g: &mut Game, frames: u32) {
    for _n in 0..frames {
        survival_mut(g).needs = Needs::new();
        survival_mut(g).foes.list.clear();
        frame(g, &input(0, 0));
    }
}

fn game() -> Game {
    let mut g = new_game();
    g.world.set_rich(true);
    survival_mut(&mut g).foes.nobody = true;
    survival_mut(&mut g).newcomer = false;
    wait(&mut g, 60);
    // no wind and no rain: flames stand straight
    survival_mut(&mut g).blaze.held = Some(([0.0, 0.0], 0.0));
    g
}

// The house with rooms of two storeys (or one, with none) nearest the player.
fn house(g: &Game) -> Option<HouseSpec> {
    let mut best: Option<(f64, HouseSpec)> = None;
    for slot in g.world.slots.iter().filter(|s| s.live) {
        for h in slot.open.iter() {
            let (x, y) = town::house_centre(&h.spec);
            let far = (x - g.ch.x).abs() + (y - g.ch.y).abs() + if h.spec.storeys == 2 && h.spec.civic == 0 { 0.0 } else { 100000.0 };
            if best.map_or(true, |b| far < b.0) {
                best = Some((far, h.spec));
            }
        }
    }
    best.map(|b| b.1)
}

fn light(g: &mut Game, at: [f64; 3], wide: f64) {
    let s = g.survival.as_mut().unwrap();
    s.warm(&g.world, at, wide, 10.0);
}

fn flames(c: &mut Check) {
    let mut g = game();
    let spec = match house(&g) {
        Some(s) => s,
        None => return c.line(false, "there is a house with rooms"),
    };
    let (x, y) = town::house_centre(&spec);
    let mut show = Show::new();
    show.frame(&g, [x, y - 600.0, spec.base + 200.0]);
    c.line(show.flames.is_empty() && show.smoke.is_empty() && show.lamps.is_empty() && show.sparks.is_empty() && show.veil == 0.0, "nothing is seen of a fire where nothing burns");

    let (a, f) = (spec.shift - spec.w * 0.5 + 40.0, spec.front_b - 40.0);
    let (lx, ly) = to_world(&spec, a, f);
    light(&mut g, [lx, ly, spec.base + 60.0], 30.0);
    wait(&mut g, 60 * 60);
    show.frame(&g, [x, y - 600.0, spec.base + 200.0]);
    let mine = |p: [f64; 3]| -> Option<(f64, f64)> {
        let (a, f) = to_local(&spec, p[0], p[1]);
        if (a - spec.shift).abs() < spec.w * 0.5 + 60.0 && f > spec.front_b - spec.d - 60.0 && f < spec.front_b + 60.0 { Some((a, f)) } else { None }
    };
    let walk = g.world.slots.iter().filter(|s| s.live).flat_map(|s| s.open.iter()).find(|h| h.spec.lcx == spec.lcx && h.spec.lcy == spec.lcy);
    let walk = match walk {
        Some(w) => w,
        None => return c.line(false, "the house is still there"),
    };
    let (mut out, mut roof, mut within, mut astray) = (0, 0, 0, 0);
    for fl in show.flames.iter() {
        let (a, f) = match mine(fl.at) {
            Some(v) => v,
            None => continue,
        };
        if fl.from == OPENING {
            out += 1;
            // at a hole of an outer wall: along it, no farther out than a flame licks, and from its sill to over it
            let at_hole = walk.holes.iter().filter(|h| h.side >= 0).any(|h| {
                let (u, v) = if h.along_i { (a, f) } else { (f, a) };
                u > h.lo - 4.0 && u < h.hi + 4.0 && v > h.t0 - 40.0 && v < h.t1 + 40.0 && fl.at[2] > h.z0 - 2.0 && fl.at[2] < h.z1 + 40.0
            });
            if !at_hole {
                astray += 1;
            }
        } else if fl.from == ROOF {
            roof += 1;
            if fl.at[2] < spec.top() - 20.0 {
                astray += 1;
            }
        } else if fl.from == WITHIN {
            within += 1;
            if !walk.inside_footprint(a, f) {
                astray += 1;
            }
        }
    }
    c.line(out > 0 && roof > 0 && within > 0 && astray == 0, &format!("a house's flames lie in its holes ({}), over its roof ({}) and in its rooms ({}), and nowhere else ({} astray)", out, roof, within, astray));
    c.line(!show.smoke.is_empty() && !show.lamps.is_empty(), "it smokes and it gives light");

    let t = std::time::Instant::now();
    for _n in 0..100 {
        show.frame(&g, [x, y - 600.0, spec.base + 200.0]);
    }
    let ms = t.elapsed().as_secs_f64() * 10.0;
    c.time(ms < 2.0, &format!("finding what is seen of a burning house takes {:.2} ms a frame", ms));

    // much more at once: as much as may burn (blaze::MOST), in the houses about, too
    let near: Vec<HouseSpec> = g.world.slots.iter().filter(|s| s.live).flat_map(|s| s.open.iter()).map(|h| h.spec).collect();
    for _round in 0..4 {
        for s in near.iter().take(10) {
            let (hx, hy) = town::house_centre(s);
            for k in 0..s.storeys {
                light(&mut g, [hx, hy, s.level(k) + 60.0], 500.0);
            }
        }
        wait(&mut g, 10 * 60);
    }
    let lit = survival(&g).blaze.alight();
    let mut most = [0usize; 3];
    for far in [200.0, 1500.0, 6000.0] {
        show.frame(&g, [x, y - far, spec.base + 200.0]);
        most = [most[0].max(show.flames.len()), most[1].max(show.flames.len() + show.smoke.len()), most[2].max(show.sparks.len())];
    }
    let t = std::time::Instant::now();
    for _n in 0..100 {
        show.frame(&g, [x, y - 600.0, spec.base + 200.0]);
    }
    let ms = t.elapsed().as_secs_f64() * 10.0;
    c.time(ms < 4.0, &format!("and of as much as may burn {:.2} ms", ms));
    c.line(lit >= blaze::MOST && most[0] <= MOST_FLAMES && most[1] <= MOST_BALLS && most[2] <= MOST_SPARKS, &format!("with {} parts alight no more is drawn than the bounds say: {} flames, {} with the smoke, {} sparks", lit, most[0], most[1], most[2]));
}

// The triangles of the chunk at (cx, cy): the sum of their corners, game units of the world, and their colour.
fn faces(g: &Game, cx: i32, cy: i32) -> Vec<([i64; 3], [u8; 3])> {
    let mut out = Vec::new();
    for s in g.world.slots.iter().filter(|s| s.live && s.cx == cx && s.cy == cy) {
        for t in 0..s.land.triangle_count() {
            let mut at = [0.0f32; 3];
            for k in 0..3 {
                let p = s.land.positions[s.land.indices[t * 3 + k] as usize];
                at = [at[0] + p.x, at[1] + p.y, at[2] + p.z];
            }
            let col = s.land.colors[t];
            out.push(([(at[0] * 100.0 / 3.0) as i64 + cx as i64 * 1000, (at[2] * 100.0 / 3.0) as i64 + cy as i64 * 1000, (at[1] * 100.0 / 3.0) as i64], [col.r, col.g, col.b]));
        }
    }
    out
}

fn remake(g: &mut Game, cx: i32, cy: i32) {
    for s in g.world.slots.iter_mut() {
        if s.live && s.cx == cx && s.cy == cy {
            s.stale = true;
        }
    }
    wait(g, 30);
}

// Burns one part of the house and looks at what of its chunk is other than before; then takes that back.
fn sooted(c: &mut Check, g: &mut Game, spec: &HouseSpec, cx: i32, cy: i32, how: &str) {
    remake(g, cx, cy);
    let before = faces(g, cx, cy);
    g.world.doors.burnt.push(Burnt { lot_x: spec.lcx, lot_y: spec.lcy, floor: 0, i: 0, j: 0 });
    remake(g, cx, cy);
    let after = faces(g, cx, cy);
    g.world.doors.burnt.clear();
    remake(g, cx, cy);
    let again = faces(g, cx, cy);
    // a sooted face has a colour of its own; one that was only cut smaller keeps the colour it had
    let mut old: Vec<[u8; 3]> = before.iter().map(|t| t.1).collect();
    old.sort();
    old.dedup();
    let (mut darker, mut astray) = (0, 0);
    for t in after.iter().filter(|t| old.binary_search(&t.1).is_err()) {
        let (a, f) = to_local(spec, t.0[0] as f64, t.0[1] as f64);
        let (a0, f0) = (spec.shift - spec.w * 0.5, spec.front_b - spec.d);
        let near = a < a0 + spec.w / (spec.w / 130.0).round().max(1.0) + 100.0 && f < f0 + spec.d / (spec.d / 130.0).round().max(1.0) + 100.0 && a > a0 - 100.0 && f > f0 - 100.0;
        darker += 1;
        if !near {
            astray += 1;
        }
    }
    c.line(darker > 20 && astray == 0, &format!("{} house with a burnt part: soot on it ({} faces) and nowhere else ({} astray)", how, darker, astray));
    c.line(!before.is_empty() && before == again, &format!("{} house with nothing burnt is built as before: {} faces", how, before.len()));
}

fn soot(c: &mut Check) {
    let mut g = game();
    let spec = match house(&g) {
        Some(s) => s,
        None => return c.line(false, "there is a house with rooms"),
    };
    let chunk = g.world.slots.iter().filter(|s| s.live && s.open.iter().any(|h| h.spec.lcx == spec.lcx && h.spec.lcy == spec.lcy)).map(|s| (s.cx, s.cy)).next();
    let (cx, cy) = match chunk {
        Some(v) => v,
        None => return c.line(false, "a chunk draws it"),
    };
    sooted(c, &mut g, &spec, cx, cy, "an open");
    // from far enough that its chunk draws it closed
    g.world.rooms_keep = worldlib::world::INNER_R;
    let (x, y) = town::house_centre(&spec);
    let mut closed = false;
    for away in [4200.0, 5000.0] {
        if !closed {
            g.teleport(x, y + away, 0.0);
            wait(&mut g, 90);
            closed = g.world.slots.iter().any(|s| s.live && s.cx == cx && s.cy == cy && s.detail && !s.inner);
        }
    }
    if !closed {
        return c.line(false, "a closed house to look at");
    }
    sooted(c, &mut g, &spec, cx, cy, "a closed");
}

pub fn run(c: &mut Check) {
    flames(c);
    soot(c);
}
