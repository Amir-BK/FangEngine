// The ski lodge of the island and its dead cable car (worldlib's lodge.rs and skilift.rs): the figure goes through the lodge as through any
// house, every room and both storeys, out at its back door and up to the valley station, through that, and against a tower. The hanging
// cabin is over its head, the fallen one in its way.
//   walkcheck lodge      only these

use worldgen::civic::LODGE;
use worldgen::skilift::{Skilift, CABIN, STATION, TRACK};
use worldlib::skilift;

use crate::*;

// The survival game's island, without the game.
pub fn game(rich: bool) -> Game {
    let mut g = Game::with_options(6, true, true, true);
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_roads(true);
    g.world.seed.civic = true;
    g.enable_houses();
    let seed = g.world.seed;
    g.world.cache.ready_isle(&seed);
    g.world.set_rich(rich);
    g
}

fn found(g: &mut Game) -> Option<(HouseSpec, Skilift)> {
    let (lot, lift) = {
        let net = g.world.cache.roads.as_ref()?;
        (*net.lots.iter().find(|l| l.civic == LODGE)?, net.lift.clone()?)
    };
    g.teleport(lot.x + lot.fx * 500.0, lot.y + lot.fy * 500.0, 0.0);
    for _i in 0..300 {
        g.update(&input(0));
    }
    let s = *g.world.slots.iter().filter(|c| c.live).flat_map(|c| c.lots.iter()).find(|s| s.civic == LODGE)?;
    Some((s, lift))
}

// Straight on from (x, y) towards (tx, ty) for some frames; answers where it got, and the largest change of height in a frame.
fn walk_on(g: &mut Game, from: (f64, f64), to: (f64, f64), frames: u32) -> (f64, f64, f64) {
    let yaw = atan2((from.0 - to.0) as f32, (from.1 - to.1) as f32);
    g.teleport(from.0, from.1, 0.0);
    g.ch.place(from.0, from.1, yaw);
    g.ch.z = g.world.footing(from.0, from.1);
    g.boom = Boom::new(yaw);
    for _i in 0..90 {
        g.update(&input(0));
    }
    let mut jump: f64 = 0.0;
    for _i in 0..frames {
        let z = g.ch.z;
        g.update(&input(KEY_UP | KEY_THRUST));
        jump = jump.max((g.ch.z - z).abs());
        if (g.ch.x - to.0).hypot(g.ch.y - to.1) < 20.0 {
            break;
        }
    }
    (g.ch.x, g.ch.y, jump)
}

fn check_lift(rep: &mut Report, s: &HouseSpec, lift: &Skilift) {
    let mut g = game(true);
    println!("-- the cable car");
    let (ux, uy) = (lift.ux, lift.uy);
    let at = |k: usize, a: f64, w: f64| (lift.stands[k].x + ux * a - uy * w, lift.stands[k].y + uy * a + ux * w);
    // along the line and across it from stand k
    let local = |k: usize, p: (f64, f64, f64)| {
        let (dx, dy) = (p.0 - lift.stands[k].x, p.1 - lift.stands[k].y);
        (dx * ux + dy * uy, dy * ux - dx * uy)
    };
    let back = (s.lcx - s.fx * (s.d * 0.5 + 60.0), s.lcy - s.fy * (s.d * 0.5 + 60.0));
    let p = walk_on(&mut g, back, at(0, -100.0, 0.0), 900);
    let q = local(0, p);
    rep.line((q.0 + 100.0).abs() < 25.0 && q.1.abs() < 25.0 && p.2 < 12.0 && (g.ch.z - lift.stands[0].z).abs() < 4.0, &format!("from the lodge's back door up to the station's floor (at {:.0} {:.0}, steps of {:.0} at most)", q.0, q.1, p.2));
    let p = walk_on(&mut g, at(0, -STATION.0 - 80.0, 100.0), at(0, STATION.0 + 80.0, 100.0), 1000);
    rep.line(local(0, p).0 > STATION.0 + 40.0, "through the station, past its pillar");
    let p = walk_on(&mut g, at(0, -100.0, 0.0), at(0, 300.0, 0.0), 300);
    rep.line(local(0, p).0 < -20.0, &format!("its pillar holds (at {:.0})", local(0, p).0));
    let mut held = true;
    for side in [-1.0, 1.0] {
        let p = walk_on(&mut g, at(0, 60.0, side * 100.0), at(0, 60.0, side * 700.0), 300);
        held = held && local(0, p).1.abs() < STATION.1 - 14.0;
        let p = walk_on(&mut g, at(0, 60.0, side * 300.0), at(0, 60.0, 0.0), 300);
        held = held && local(0, p).1.abs() > STATION.1;
    }
    rep.line(held, "its side walls hold, from inside and from outside");
    let mut held = true;
    for k in 1..lift.stands.len() - 1 {
        let p = walk_on(&mut g, at(k, -260.0, 0.0), at(k, 260.0, 0.0), 300);
        held = held && local(k, p).0 < -34.0 && (p.2 < 30.0);
    }
    rep.line(held, &format!("none of the {} towers lets one through", lift.stands.len() - 2));
    let end = lift.stands.len() - 1;
    let p = walk_on(&mut g, at(end, -120.0, 100.0), at(end, 120.0, 100.0), 300);
    rep.line(local(end, p).0 > 80.0 && (g.ch.z - lift.stands[end].z).abs() < 4.0, "on the floor of the summit's station");
    let (h, k) = (skilift::hung(lift), lift.span);
    let there = (h[0] + uy * TRACK, h[1] - ux * TRACK);
    let along = local(k, (there.0, there.1, 0.0)).0;
    let p = walk_on(&mut g, at(k, along, TRACK - 250.0), at(k, along, TRACK + 250.0), 600);
    let q = local(k, p).1;
    rep.line(q > TRACK + 200.0 && p.2 < 14.0, &format!("under the hanging cabin (to {:.0} beyond it, its floor {:.0} over the ground there)", q - TRACK, h[2] - g.world.footing(h[0], h[1])));
    let (a, b) = (&lift.stands[k], &lift.stands[k + 1]);
    let fallen = (b.x - a.x).hypot(b.y - a.y) - along;
    let p = walk_on(&mut g, at(k, fallen, -TRACK - 260.0), at(k, fallen, -TRACK + 260.0), 400);
    rep.line(local(k, p).1 < -TRACK - CABIN.1 + 5.0, &format!("the fallen cabin is in the way ({:.0} before its middle)", -TRACK - local(k, p).1));
}

pub fn run(rep: &mut Report) {
    let mut g = game(false);
    let (s, lift) = match found(&mut g) {
        Some(f) => f,
        None => return rep.line(false, "the island has a ski lodge with a cable car"),
    };
    println!("-- the ski lodge below");
    let p = Pick { organic: true, spec: s };
    check_house(rep, &p);
    check_door(rep, &p);
    check_zombies(rep, &p);
    check_lift(rep, &s, &lift);
}
