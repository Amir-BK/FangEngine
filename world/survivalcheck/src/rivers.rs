// rivers - plays the rolling land (FANG_RIVERS=1): over a bridge on foot, its railing, wading and leaving a lake, cars at the water, some seconds of
// survival beside it, and the switch off again. Places are those of the first seed (rivercheck bridges dead-signal+organic, rivercheck places).

use fang::math::{cos, sin};
use survival::foe;
use survival::senses::Mind;
use worldlib::cardrive::{blocked, drive, ground_pose, CarState};
use worldlib::chunk::WATER_Y;
use worldlib::game::Game;
use worldlib::obstacle::Obstacle;

use crate::harness::{frame, input, new_game, survival_mut, Check, DT};

const BRIDGES: [[f64; 4]; 3] = [[-126720.0, -35827.0, 0.0, 1.0], [111360.0, -138946.0, 0.0, 1.0], [113724.0, -145920.0, 1.0, 0.0]]; // x, y, along
const LAKE: [f64; 2] = [19000.0, 8000.0];

fn go(g: &mut Game, x: f64, y: f64) {
    g.world.stream((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, 2, 0);
    g.ch.place(x, y, 0.0);
    g.ch.ground(&g.world);
}

// Walks along (dx, dy) for `n` frames; the most the feet rose or fell in a frame, and whether they were ever in the water.
fn walk(g: &mut Game, dx: f64, dy: f64, n: i32) -> (f64, bool) {
    let mut scratch: Vec<Obstacle> = Vec::new();
    let mut worst = 0.0f64;
    let mut wet = false;
    for _i in 0..n {
        let (ox, oy, oz) = (g.ch.x, g.ch.y, g.ch.z);
        g.ch.step(DT, Some((dx as f32, dy as f32)), None, false, false);
        g.ch.collide(ox, oy, &g.world, &mut scratch);
        g.ch.ground(&g.world);
        worst = worst.max((g.ch.z - oz).abs());
        wet = wet || g.ch.wading;
    }
    (worst, wet)
}

pub fn run(c: &mut Check) {
    let mut g = new_game();
    g.world.set_relief(true);
    g.set_rivers(true);
    let mut scratch: Vec<Obstacle> = Vec::new();
    for k in 0..BRIDGES.len() {
        let [x, y, dx, dy] = BRIDGES[k];
        go(&mut g, x, y);
        let over = g.world.footing(x, y) - g.world.water(x, y);
        let deep = g.world.water(x, y) - g.world.surface(x, y);
        c.line(over > 40.0 && deep > 5.0, &format!("bridge {}: the road stands {:.0} over the water, which is {:.0} deep", k, over, deep));
        c.line(!blocked(&CarState::at(x + 40.0 * dy, y + 40.0 * dx, if dx > 0.0 { 0.0 } else { 1.5707963 }), &g.world, None, &mut scratch), "  a car may stand on it");
        go(&mut g, x - 700.0 * dx, y - 700.0 * dy);
        let mut worst = 0.0f64;
        let mut wet = false;
        let mut frames = 0;
        while (g.ch.x - x) * dx + (g.ch.y - y) * dy < 700.0 && frames < 1200 {
            let r = walk(&mut g, dx, dy, 1);
            worst = worst.max(r.0);
            wet = wet || r.1;
            frames += 1;
        }
        c.line(frames < 1200 && !wet && worst < 8.0, &format!("  walked over with dry feet in {} frames, at most {:.1} up or down in one", frames, worst));
        go(&mut g, x, y);
        walk(&mut g, dy, dx, 240);
        let off = ((g.ch.x - x) * dy + (g.ch.y - y) * dx).abs();
        let deck = g.world.footing(g.ch.x, g.ch.y);
        c.line(!g.ch.wading && off < 160.0 && off > 100.0 && (g.ch.z - deck).abs() < 2.0 && deck - g.world.surface(g.ch.x, g.ch.y) > 40.0, &format!("  the railing holds {:.0} from the middle, on the deck", off));
        go(&mut g, x, y);
        let mut car = CarState::at(x - 700.0 * dx + 50.0 * dy, y - 700.0 * dy + 50.0 * dx, if dx > 0.0 { 0.0 } else { 1.5707963267948966 });
        let mut low = 1.0e9f64;
        let mut jump = 0.0f64;
        let mut over = 0;
        let mut last = ground_pose(&g.world, &car, 40.0, 20.0).0;
        let mut frames = 0;
        while (car.x - x) * dx + (car.y - y) * dy < 700.0 && frames < 1200 {
            car = drive(&car, 1.0, 0.0, false, DT, &g.world, None, &mut scratch);
            let z = ground_pose(&g.world, &car, 40.0, 20.0).0;
            if g.world.surface(car.x, car.y) < g.world.water(car.x, car.y) {
                low = low.min(z - g.world.water(car.x, car.y)); // over the river
                over += 1;
            }
            jump = jump.max((z - last).abs());
            last = z;
            frames += 1;
        }
        c.line(frames < 1200 && over > 5 && low > 40.0 && jump < 12.0, &format!("  a car drives over in {} frames, {} of them over the river, {:.0} or more above it, at most {:.1} up or down in one", frames, over, low, jump));
    }

    go(&mut g, LAKE[0], LAKE[1]);
    let level = g.world.water(LAKE[0], LAKE[1]);
    c.line(level > 100.0 && g.ch.wading && (g.ch.z - (level - 25.0)).abs() < 0.01, &format!("a lake at {:.0}, in which one wades", level));
    c.line(blocked(&CarState::at(LAKE[0], LAKE[1], 0.0), &g.world, None, &mut scratch), "no car drives into it");
    let mut flat = true;
    for i in -8..9 {
        for j in -8..9 {
            let (x, y) = (LAKE[0] + (i as f64) * 130.0, LAKE[1] + (j as f64) * 130.0);
            if g.world.surface(x, y) < g.world.water(x, y) - 30.0 {
                flat = flat && (g.world.water(x, y) - level).abs() < 0.01;
            }
        }
    }
    c.line(flat, "its water is level");
    let mut frames = 0;
    while g.ch.wading && frames < 6000 {
        walk(&mut g, 0.0, 1.0, 1);
        frames += 1;
        if frames % 120 == 0 {
            g.world.stream((g.ch.x / 1000.0).floor() as i32, (g.ch.y / 1000.0).floor() as i32, 2, 0);
        }
    }
    c.line(frames < 6000 && g.ch.z >= level - 3.0, &format!("and one walks out of it after {} frames", frames));

    // survival beside the water: nothing stands under it or over the ground
    // (nobody lives by this lake: some are put on its shore, and come for the player)
    let (px, py) = (g.ch.x, g.ch.y);
    for k in 0..24 {
        let a = k as f32 * 0.2618;
        let (x, y) = (px + cos(a) as f64 * 500.0, py + sin(a) as f64 * 500.0);
        let z = g.world.footing(x, y);
        if z >= g.world.water(x, y) {
            let _ = survival_mut(&mut g).foes.spawn(foe::WALKER, x, y, z, 0.0, Mind::Hunt, true);
        }
    }
    let mut ok = true;
    let mut most = 0;
    for i in 0..900 {
        frame(&mut g, &input(0, 0));
        if i % 30 == 0 {
            if let Some(s) = &g.survival {
                let mut n = 0;
                for z in s.foes.list.iter() {
                    if z.alive() && g.world.has((z.x / 1000.0).floor() as i32, (z.y / 1000.0).floor() as i32) {
                        n += 1;
                        ok = ok && z.z >= g.world.water(z.x, z.y) - 40.0;
                    }
                }
                most = most.max(n);
            }
        }
    }
    c.line(ok && most > 5, &format!("15 s of survival beside it: up to {} zombies, none under the water", most));

    g.set_rivers(false);
    go(&mut g, LAKE[0], LAKE[1]);
    c.line(g.world.water(LAKE[0], LAKE[1]) == WATER_Y && !g.ch.wading, "with the switch off the lake is gone and all water is at the sea's height");
}
