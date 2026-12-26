// place_wreck - the wreck, the lighthouse and the fishermen's sheds as the player meets them (places.rs): walked into through every outer doorway,
// what stands out of doors stops people, and the wreck's hold is not empty.

use worldgen::civic;
use worldgen::places::Quay;
use worldlib::game::Game;
use worldlib::housewalk::{self, HouseWalk};
use worldlib::survive_haunt::Haunt;

use crate::harness::{frame, set_all_doors, survival_mut, Check};
use crate::places::{keys, left, put, run_to};

// The houses of a kind that have their rooms now.
fn houses(g: &Game, civic: u8) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            if g.world.slots[i].open[k].spec.civic == civic {
                out.push((i, k));
            }
        }
    }
    out
}

// The outer doorways of a house's ground floor: a place 45 before each, and one 55 in from it.
fn doorways(h: &HouseWalk) -> Vec<((f64, f64), (f64, f64))> {
    let s = h.spec;
    let mut out = Vec::new();
    for cut in h.cuts.iter().filter(|c| c.door && c.floor == 0) {
        let (u, v) = ((cut.lo + cut.hi) * 0.5, (cut.t0 + cut.t1) * 0.5);
        let (a, f) = if cut.along_i { (u, v) } else { (v, u) };
        let (mid, edge) = if cut.along_i { ((s.front_b - s.d * 0.5, s.d * 0.5), f) } else { ((s.shift, s.w * 0.5), a) };
        if (edge - mid.0).abs() < mid.1 - 24.0 {
            continue; // an inner door
        }
        let out_way = if edge > mid.0 { 1.0 } else { -1.0 };
        let (da, df) = if cut.along_i { (0.0, out_way) } else { (out_way, 0.0) };
        out.push((housewalk::to_world(&s, a + da * 45.0, f + df * 45.0), housewalk::to_world(&s, a - da * 55.0, f - df * 55.0)));
    }
    out
}

fn enter(c: &mut Check, g: &mut Game, civic: u8, near: (f64, f64), count: usize, name: &str) {
    put(g, near);
    for _ in 0..60 {
        frame(g, &keys(0));
    }
    let found = houses(g, civic);
    c.line(found.len() == count, &format!("{}: {} of {} with rooms", name, found.len(), count));
    for (i, k) in found {
        set_all_doors(g, true);
        let ways = doorways(&g.world.slots[i].open[k]);
        let base = g.world.slots[i].open[k].spec.base;
        let mut through = 0;
        for (from, to) in ways.iter() {
            g.ch.place(from.0, from.1, 0.0);
            g.ch.z = base + housewalk::GROUND_UP;
            frame(g, &keys(0));
            run_to(g, *to, 120);
            if left(g, *to) < 45.0 && g.world.indoors(g.ch.x, g.ch.y, g.ch.z + 30.0) {
                through += 1;
            }
        }
        let want = if civic == civic::BOATSHED { 2 } else { 1 };
        c.line(ways.len() == want && through == want, &format!("{}: in at {} of {} doorways", name, through, ways.len()));
    }
}

// Something out of doors: whoever stands in its middle is put out of it.
fn solid(c: &mut Check, g: &mut Game, p: (f64, f64), name: &str) {
    put(g, p);
    let (mut x, mut y) = p;
    let mut scratch = Vec::new();
    let z = g.world.footing(x, y);
    g.world.collide_circle(&mut x, &mut y, 12.0, z, &mut scratch);
    c.line((x - p.0).abs() + (y - p.1).abs() > 2.0, &format!("{} stops people", name));
}

// What the wreck, the lighthouse and the village are to who walks up to them.
pub fn built(c: &mut Check, g: &mut Game, port: &Quay, village: &Quay) {
    g.world.set_rich(true);
    g.enable_houses();
    let wreck = port.at.at(-520.0, 1900.0);
    enter(c, g, civic::FREIGHTER, wreck, 1, "the wreck");
    enter(c, g, civic::LIGHTHOUSE, port.at.at(3450.0, 60.0), 1, "the lighthouse");
    for at in houses(g, civic::LIGHTHOUSE) {
        crate::foes::climb(c, g, at, "the lighthouse");
    }
    enter(c, g, civic::SMOKEHOUSE, village.at.at(-1300.0, -550.0), 1, "the smokehouse");
    enter(c, g, civic::BOATSHED, village.at.at(-640.0, 750.0), 2, "the boat sheds");
    for (a, o, name) in [(-950.0, -760.0, "a fish rack"), (-1520.0, 425.0, "a line of nets"), (-1120.0, -720.0, "a barrel"), (-720.0, -300.0, "a turned boat"), (1825.0, 0.0, "the lamp post on the jetty's end")] {
        solid(c, g, village.at.at(a, o), name);
    }
    // the hull reaches past the lot at both ends, and is as hard there
    solid(c, g, port.at.at(-30.0, 2270.0), "the wreck's bow, past its lot,");
    solid(c, g, port.at.at(-1010.0, 2270.0), "the wreck's stern, past its lot,");
    // in the hold, a while: somebody is there, though this is not the first house of the life
    // (and with dice whose first throw, above survive_haunt's 0.6, would leave another house empty)
    let mut seed = 1u32;
    while fang::rng::Rng::new(seed).next_f32() < 0.6 {
        seed += 2;
    }
    survival_mut(g).haunt = Haunt::new(seed);
    survival_mut(g).haunt.count = 1;
    put(g, wreck);
    for _ in 0..60 {
        frame(g, &keys(0));
    }
    let hold = houses(g, civic::FREIGHTER);
    c.line(hold.len() == 1, "the wreck: there again when one comes back");
    for (i, k) in hold {
        set_all_doors(g, true);
        let ways = doorways(&g.world.slots[i].open[k]);
        let base = g.world.slots[i].open[k].spec.base;
        if let Some((_, to)) = ways.first() {
            survival_mut(g).foes.list.clear();
            g.ch.place(to.0, to.1, 0.0);
            g.ch.z = base + housewalk::GROUND_UP;
            for _ in 0..200 {
                frame(g, &keys(0));
            }
            let h = &g.world.slots[i].open[k];
            let waits = crate::harness::survival(g).foes.list.iter().any(|z| z.alive() && h.indoors(z.x, z.y, z.z + 30.0));
            c.line(waits, "the wreck: something waits in it");
        }
    }
}
