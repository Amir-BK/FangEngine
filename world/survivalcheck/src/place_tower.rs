// place_tower - the radio tower as the player meets it (places.rs): its lamp's pace, its lattice, and the way to the switch in its hall.

use fang::math::PI;
use worldgen::places::{Tower, HALL};
use worldlib::game::Game;
use worldlib::{tower, transmitter};

use crate::harness::{frame, set_all_doors, Check};
use crate::places::{keys, left, put, walk};

// The tower's lamp: once in five seconds, two of them lit, never a sudden step, and dark by day. Flashing harms people, so this is checked.
pub fn lamp(c: &mut Check) {
    let (mut rises, mut lit, mut most, mut before) = (0, 0, 0.0f32, tower::lamp(23.0, 0.0, false));
    const FRAMES: usize = 60 * 60; // a minute
    for k in 1..(FRAMES + 1) {
        let v = tower::lamp(23.0, (k as f64) / 60.0, false);
        if before < 0.5 && v >= 0.5 {
            rises += 1;
        }
        if v >= 0.5 {
            lit += 1;
        }
        most = most.max((v - before).abs());
        before = v;
    }
    let second = (lit as f64) / 60.0;
    c.line(rises == 12 && (second - 24.0).abs() < 0.3 && most < 0.04, &format!("the tower's lamp: {} times a minute, lit {:.1} s of it, at most {:.3} of the way in a frame", rises, second, most));
    let mut day = 0.0f32;
    let mut steady = 1.0f32;
    for k in 0..300 {
        day = day.max(tower::lamp(12.0, (k as f64) / 60.0, false)).max(tower::lamp(12.0, (k as f64) / 60.0, true));
        steady = steady.min(tower::lamp(1.0, (k as f64) / 60.0, true));
    }
    c.line(day == 0.0 && steady == 1.0, "the lamp is dark by day, and steady by night at full power");
}

pub fn lattice(c: &mut Check, g: &mut Game, t: &Tower) {
    // in between the feet, on foot, and into the hut in the middle
    let went = put(g, t.at.at(870.0, 233.0));
    let (short, _) = walk(g, &t.at, &[(220.0, 0.0), (20.0, 0.0)]);
    c.line(went && short < 40.0, &format!("tower: one walks in between its feet and into the hut ({:.0} short)", short));
    // what flies into the lattice hits it, at any height; in the middle of it there is air
    let mut missed = 0;
    let mut tried = 0;
    for h in [400.0, 1000.0, 1500.0, 2400.0, 3200.0, 3900.0, 4500.0, 4800.0, 4990.0] {
        for k in 0..16 {
            let a = (k as f32) * (PI / 8.0) + 0.07;
            let (u, v) = (worldgen::water::cos64(a as f64), worldgen::water::sin64(a as f64));
            let (from, to) = (t.at.at(1100.0 * u, 1100.0 * v), t.at.at(0.0, 0.0));
            tried += 1;
            let hit = g.world.obstacle_sweep([from.0, from.1, t.at.z + h], [to.0, to.1, t.at.z + h], 20.0);
            if hit.is_none() {
                missed += 1;
            }
        }
    }
    c.line(missed == 0, &format!("tower: an aeroplane hits it from every side at every height ({} of {} went through)", missed, tried));
    let mid = t.at.at(0.0, 0.0);
    let air = g.world.obstacle_sweep([mid.0, mid.1, t.at.z + 300.0], [mid.0, mid.1, t.at.z + 4600.0], 20.0);
    c.line(air.is_none(), "tower: up its middle there is only air");
}

// In at the hall's door to the main switch, and up its stair.
pub fn hall(c: &mut Check, g: &mut Game, t: &Tower) {
    // the plan's x and y (transmitter.rs) in the yard's frame
    let plan = |x: f64, y: f64| (HALL[0] - HALL[2] * 0.5 + x, HALL[1] + HALL[3] * 0.5 - y);
    let outside = plan(240.0, 560.0);
    let went = put(g, t.at.at(outside.0, outside.1));
    for _ in 0..90 {
        frame(g, &keys(0));
    }
    set_all_doors(g, true);
    let (short, _) = walk(g, &t.at, &[plan(240.0, 470.0), plan(240.0, 380.0), plan(345.0, 300.0), plan(385.0, 80.0), plan(transmitter::SWITCH[0], 45.0)]);
    let sw = plan(transmitter::SWITCH[0], transmitter::SWITCH[1]);
    let away = left(g, t.at.at(sw.0, sw.1));
    let up = g.ch.z - t.at.z;
    c.line(went && short < 20.0 && away < 45.0 && up < 30.0, &format!("hall: in at the door and up to the switch ({:.0} short, {:.0} from it)", short, away));
    let (short, high) = walk(g, &t.at, &[plan(385.0, 80.0), plan(345.0, 300.0), plan(200.0, 360.0), plan(42.0, 366.0), plan(42.0, 320.0), plan(42.0, 60.0), plan(160.0, 60.0), plan(200.0, 250.0)]);
    c.line(short < 30.0 && high - t.at.z > 150.0 && g.ch.z - t.at.z > 150.0, &format!("hall: up the stair to the operator's room ({:.0} short, {:.0} up)", short, g.ch.z - t.at.z));
}
