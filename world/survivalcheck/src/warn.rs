// What is said before a floor or a roof of one's own house comes down (worldlib's survive_warn.rs): when zombies beat on the walls that hold it
// up, or those burn, to who is in the house; not as long as other walls hold it, not of the player's own blows, and not again and again.

use survival::building::SIDE;
use survival::framing::{self, FLOOR, STOREY};
use survival::needs::Needs;
use worldlib::blocks::Built;
use worldlib::game::Game;

use crate::cabin::{calm, field, start};
use crate::gables::hut_of;
use crate::harness::{survival, survival_mut, Check};
use crate::storeys::{house, stand_at};

const YOURS: &str = "They are breaking what holds up your floor";
const ABOVE: &str = "They are breaking what holds up the floor above";
const THE_ROOF: &str = "They are breaking what holds up the roof";

fn begin() -> Game {
    let mut g = start();
    survival_mut(&mut g).foes.nobody = true;
    g
}

// What the screen says now; and then nothing.
fn said(g: &mut Game) -> &'static str {
    let f = &mut survival_mut(g).fort;
    let what = if f.notice_left > 0.0 { f.notice } else { "" };
    f.notice_left = 0.0;
    what
}

// A zombie's blow on the wall there, and what is said within a second.
fn beat(g: &mut Game, at: [f64; 3]) -> &'static str {
    let _ = said(g);
    survival_mut(g).building.thumps.push((at, 0.01)); // (a light one: the wall is to stand)
    calm(g, 0, 0, 0.0, 60);
    said(g)
}

fn wait(g: &mut Game, seconds: u32) {
    calm(g, 0, 0, 0.0, 60 * seconds);
    survival_mut(g).needs = Needs::new();
}

// A house of two storeys of which only these walls are left on the ground: each by its tile along the front, and whether at the far side.
fn stripped(g: &mut Game, x: f64, y: f64, keep: &[(i32, bool)]) -> Option<f64> {
    let (z, _, good) = house(g, x, y, 2);
    g.world.blocks.list.retain(|b| {
        let low = framing::upright(framing::kind_of(b.kind)) && b.z < z + 10.0;
        !low || keep.iter().any(|k| (b.x - x - SIDE * (k.0 as f64)).abs() < 1.0 && (b.y - y - if k.1 { 60.0 } else { -60.0 }).abs() < 1.0)
    });
    // (put in again, as the list was changed behind its back)
    let all: Vec<Built> = g.world.blocks.list.clone();
    g.world.blocks.clear();
    for b in all {
        let _ = g.world.blocks.add(b);
    }
    g.world.blocks.settle();
    (good && g.world.unborne().is_empty()).then_some(z)
}

// (the last two hold only the walls over them, beside the stairs, where there is no floor)
const ROW: [(i32, bool); 7] = [(-2, true), (-1, true), (0, true), (1, true), (2, true), (0, false), (-1, false)];

fn beaten(c: &mut Check, x: f64, y: f64) {
    let mut g = begin();
    let (z, _, good) = house(&mut g, x, y, 2);
    let end = [x - 80.0, y + 60.0, z];
    stand_at(&mut g, x + 40.0, y + 20.0, z + STOREY, 1.0, 0.0);
    let what = beat(&mut g, end);
    c.line(good && what == "", &format!("in a house whose other walls hold the floor nothing is said ({:?})", what));

    let mut g = begin();
    let z = match stripped(&mut g, x, y, &ROW) {
        Some(z) => z,
        None => return c.line(false, "a house on one row of walls"),
    };
    let end = [x - 80.0, y + 60.0, z];
    stand_at(&mut g, x + 40.0, y + 20.0, z + STOREY, 1.0, 0.0);
    // the player's own blows and shots
    let _ = said(&mut g);
    for _n in 0..3 {
        if let Some(i) = g.world.blocks.at(end[0], end[1], end[2]) {
            let _ = g.survival.as_mut().unwrap().wear_block(&mut g.world, i, 0.05, true);
        }
        calm(&mut g, 0, 0, 0.0, 60);
    }
    let own = said(&mut g);
    c.line(own == "", &format!("of the player's own blows on the last wall nothing is said ({:?})", own));
    let what = beat(&mut g, end);
    c.line(what == YOURS, &format!("upstairs, at a zombie's first blow on it: {:?}", what));
    let again: Vec<&str> = (0..15).map(|_n| beat(&mut g, end)).filter(|w| *w != "").collect();
    let later: Vec<&str> = (0..8).map(|_n| beat(&mut g, end)).filter(|w| *w != "").collect();
    c.line(again.is_empty() && later == [YOURS], &format!("not again for 20 s while it beats on ({:?}), and then once more ({:?})", again, later));
    wait(&mut g, 25);
    let rest = said(&mut g);
    c.line(rest == "", &format!("and nothing once it has stopped ({:?})", rest));
    stand_at(&mut g, x + 40.0, y + 20.0, z, 1.0, 0.0);
    let what = beat(&mut g, end);
    c.line(what == ABOVE, &format!("downstairs: {:?}", what));
    wait(&mut g, 25);
    let ground = g.world.footing(x, y + 90.0);
    stand_at(&mut g, x - 40.0, y + 90.0, ground, 0.0, -1.0);
    let what = beat(&mut g, end);
    let ground = g.world.footing(x + 460.0, y);
    stand_at(&mut g, x + 460.0, y, ground, -1.0, 0.0);
    let far = beat(&mut g, end);
    let stands = g.world.blocks.at(end[0], end[1], end[2]).is_some() && g.world.unborne().is_empty();
    stand_at(&mut g, x + 40.0, y + 20.0, z, 1.0, 0.0);
    let back = beat(&mut g, end);
    c.line(stands && what == "" && far == "" && back == ABOVE, &format!("to who is outside nothing is said ({:?}, {:?}), and as soon as he is back in it is ({:?})", what, far, back));

    // two walls, of which either would do: only when both are beaten on
    let mut g = begin();
    let mut keep = ROW.to_vec();
    keep.push((-2, false));
    match stripped(&mut g, x, y, &keep) {
        Some(z) => {
            stand_at(&mut g, x + 40.0, y + 20.0, z + STOREY, 1.0, 0.0);
            let one = beat(&mut g, [x - 80.0, y + 60.0, z]);
            wait(&mut g, 10);
            let other = beat(&mut g, [x - 80.0, y - 60.0, z]);
            let both = beat(&mut g, [x - 80.0, y + 60.0, z]);
            c.line(one == "" && other == "" && both == YOURS, &format!("of two walls that hold the same tile either may go ({:?}, {:?}), but not both ({:?})", one, other, both));
        }
        None => c.line(false, "a house on six walls"),
    }

    // a roof on one wall
    let mut g = begin();
    let _ = hut_of(&mut g, x, y);
    let low = g.world.blocks.list.iter().filter(|b| framing::kind_of(b.kind) == FLOOR).map(|b| b.top()).fold(-1.0e9, f64::max);
    let row: Vec<Built> = g.world.blocks.list.iter().filter(|b| !framing::upright(framing::kind_of(b.kind)) || (b.y - y - 60.0).abs() < 1.0).copied().collect();
    g.world.blocks.clear();
    for b in row {
        let _ = g.world.blocks.add(b);
    }
    g.world.blocks.settle();
    let good = g.world.unborne().is_empty();
    stand_at(&mut g, x, y, low, 0.0, 1.0);
    let what = beat(&mut g, [x - 40.0, y + 60.0, low]);
    c.line(good && what == THE_ROOF, &format!("under a roof on its last walls: {:?}", what));
}

// Fire at one wall of a whole house, with somebody in it: it is said before the first tile of the floor above comes down for want of walls.
fn burning(c: &mut Check, x: f64, y: f64) {
    for up in [false, true] {
        let mut g = begin();
        let (z, _, _) = house(&mut g, x, y, 2);
        let tiles = |g: &Game| g.world.blocks.list.iter().filter(|b| framing::kind_of(b.kind) == FLOOR && b.z > z + 40.0 && b.z < z + 100.0).count();
        let whole = tiles(&g);
        g.survival.as_mut().unwrap().warm(&g.world, [x - 40.0, y + 60.0, z + 2.0], 20.0, 10.0);
        let (mut told, mut fell, mut what, mut lit): (Option<u32>, Option<u32>, &str, Option<u32>) = (None, None, "", None);
        for t in 0..200 {
            stand_at(&mut g, x + 84.0, y - 44.0, if up { z + STOREY } else { z }, -1.0, 0.0);
            let s = survival_mut(&mut g);
            s.blaze.held = Some(([0.0, 0.0], 0.0));
            s.needs = Needs::new();
            s.dead = false;
            calm(&mut g, 0, 0, 0.0, 60);
            if lit.is_none() && survival(&g).blaze.alight() > 0 {
                lit = Some(t);
            }
            let now = said(&mut g);
            if told.is_none() && now.ends_with("is burning") {
                told = Some(t);
                what = now;
            }
            if tiles(&g) < whole {
                fell = Some(t);
                break;
            }
        }
        let early = told.zip(fell).map_or(-1, |q| q.1 as i32 - q.0 as i32);
        c.line(early >= 5 && what.starts_with("What holds up"), &format!("{}, a fire: lit after {:?} s, said after {:?} ({:?}), the first tile falls after {:?}", if up { "upstairs" } else { "downstairs" }, lit, told, what, fell));
    }
}

// What a look costs in the worst case, a large house that burns all over.
fn cost(c: &mut Check, x: f64, y: f64) {
    let mut g = begin();
    let (z, n, _) = house(&mut g, x, y, 2);
    g.survival.as_mut().unwrap().warm(&g.world, [x, y, z + 2.0], 200.0, 10.0);
    stand_at(&mut g, x + 84.0, y + 44.0, z, -1.0, 0.0);
    calm(&mut g, 0, 0, 0.0, 30);
    let t = std::time::Instant::now();
    for _k in 0..50 {
        let _ = survival(&g).warn_of(&g.world);
    }
    let ms = t.elapsed().as_secs_f64() * 1000.0 / 50.0;
    c.line(ms < 4.0, &format!("a look at a house of {} pieces of which {} burn takes {:.2} ms, twice a second", n, survival(&g).blaze.alight(), ms));
}

pub fn run(c: &mut Check) {
    println!("warn:");
    let at = field(&start());
    let (x, y) = match at {
        Some(p) => p,
        None => return c.line(false, "level ground to build on"),
    };
    beaten(c, x, y);
    burning(c, x, y);
    cost(c, x, y);
}
