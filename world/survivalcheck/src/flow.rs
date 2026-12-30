// flow - the falls of the rivers (docs/design/flow.md), played: over the lip and down, not up again, round by the bank; and the switch off.

use worldlib::game::Game;
use worldlib::obstacle::Obstacle;

use crate::harness::{new_game, Check, DT};

fn go(g: &mut Game, x: f64, y: f64) {
    g.world.stream((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, 2, 0);
    g.ch.place(x, y, 0.0);
    g.ch.ground(&g.world);
}

// Goes along (dx, dy) for at most `n` frames or until `far` from (x, y) that way; how far it came.
fn walk(g: &mut Game, x: f64, y: f64, dx: f64, dy: f64, far: f64, n: i32) -> f64 {
    let mut scratch: Vec<Obstacle> = Vec::new();
    let mut at = 0.0;
    for _i in 0..n {
        let (ox, oy) = (g.ch.x, g.ch.y);
        g.ch.step(DT, Some((dx as f32, dy as f32)), None, false, false);
        g.ch.collide(ox, oy, &g.world, &mut scratch);
        g.ch.ground(&g.world);
        at = (g.ch.x - x) * dx + (g.ch.y - y) * dy;
        if at > far {
            break;
        }
    }
    at
}

pub fn run(c: &mut Check) {
    let mut g = new_game();
    g.world.set_relief(true);
    g.set_sea(true);
    g.set_roads(true); // as the game has it
    let mut falls: Vec<([f64; 2], [f64; 2], f64, f64, f64)> = Vec::new();
    if let Some(net) = g.world.cache.network(&g.world.seed) {
        for s in net.segs.iter() {
            if s.lip > 0.0 {
                let (p, d) = s.brink();
                falls.push((p, d, s.lc, s.ld, s.brink_half()));
            }
        }
    }
    c.line(falls.len() >= 40, &format!("the island has {} falls", falls.len()));
    let (mut shallow, mut deep, mut over, mut held, mut level) = (0, 0, 0, 0, 0);
    let mut tried = 0;
    for k in 0..falls.len() {
        if k % 6 != 0 {
            continue;
        }
        tried += 1;
        let (p, d, from, to, _) = falls[k];
        go(&mut g, p[0], p[1]);
        // on the ledge a thin sheet, below it a pool
        let (lx, ly) = (p[0] - 30.0 * d[0], p[1] - 30.0 * d[1]);
        shallow += (g.world.water_over(lx, ly) < 25.0) as i32;
        let (bx, by) = (p[0] + 130.0 * d[0], p[1] + 130.0 * d[1]);
        deep += (g.world.water_over(bx, by) > 14.0) as i32;
        level += ((g.world.water(bx, by) - to).abs() < 12.0 && (g.world.water(p[0] - 160.0 * d[0], p[1] - 160.0 * d[1]) - from).abs() < 25.0) as i32;
        let said = [g.world.water_over(lx, ly), g.world.water_over(bx, by), g.world.water(bx, by) - to, g.world.water(p[0] - 160.0 * d[0], p[1] - 160.0 * d[1]) - from];
        go(&mut g, p[0] - 60.0 * d[0], p[1] - 60.0 * d[1]);
        let down = walk(&mut g, p[0], p[1], d[0], d[1], 150.0, 900);
        over += (down > 60.0 && g.ch.z < from - 0.5 * (from - to)) as i32;
        if said[0] >= 25.0 || said[1] <= 14.0 || said[2].abs() >= 12.0 || said[3].abs() >= 25.0 || down <= 60.0 {
            println!("      at {:.0} {:.0}, {:.0} high: {:.0} on the ledge, {:.0} in the pool, the levels {:.0} and {:.0} off; one comes {:.0} past it", p[0], p[1], from - to, said[0], said[1], said[3], said[2], down);
        }
        go(&mut g, p[0] + 150.0 * d[0], p[1] + 150.0 * d[1]);
        let up = -walk(&mut g, p[0], p[1], -d[0], -d[1], 40.0, 600);
        held += (up > 5.0 && g.ch.z < from - 0.5 * (from - to)) as i32;
    }
    c.line(shallow == tried, &format!("at {} of {} the water on the ledge is shallow", shallow, tried));
    c.line(deep == tried, &format!("at {} there is a pool below", deep));
    c.line(level == tried, &format!("at {} the water stands at its two levels", level));
    c.line(over == tried, &format!("one gets over {}", over));
    c.line(held == tried, &format!("and up none: {} hold", held));

    // river current carries a swimmer downstream when flow is on
    let mut drift_ok = false;
    let mut drift_dist = 0.0;
    if !falls.is_empty() {
        let (p, d, _, _, _) = falls[0];
        let (sx, sy) = (p[0] + 130.0 * d[0], p[1] + 130.0 * d[1]);
        go(&mut g, sx, sy);
        let (fx, fy) = g.world.flow(sx, sy);
        if fx * fx + fy * fy > 4.0 && g.ch.swimming {
            let mut scratch: Vec<Obstacle> = Vec::new();
            for _ in 0..60 {
                g.ch.drift_water(&g.world, DT, &mut scratch);
            }
            let mvx = g.ch.x - sx;
            let mvy = g.ch.y - sy;
            drift_dist = (mvx * mvx + mvy * mvy).sqrt();
            drift_ok = mvx * fx + mvy * fy > 0.0 && drift_dist > 1.0;
        }
    }
    c.line(drift_ok, &format!("river current carries a swimmer downstream ({:.1} units in 1 s)", drift_dist));

    // waterfauna spawns and draws finite geometry in freshwater and marine habitats
    let mut wf = worldlib::waterfauna::WaterFauna::new();
    if !falls.is_empty() {
        let (p, d, _, _, _) = falls[0];
        let (sx, sy) = (p[0] + 130.0 * d[0], p[1] + 130.0 * d[1]);
        g.world.stream((sx / 1000.0).floor() as i32, (sy / 1000.0).floor() as i32, 3, 0);
        for _ in 0..4 {
            wf.step(&g.world, (sx, sy), (sx, sy, g.ch.z), 1.0, DT as f64);
        }
    }
    let fresh_n = wf.critters.len();
    let sea_x = worldgen::island::shore_on_ray(&g.world.seed, 1.0, 0.0);
    g.world.stream((sea_x / 1000.0).floor() as i32, 0, 3, 0);
    for _ in 0..4 {
        wf.step(&g.world, (sea_x, 0.0), (sea_x, 0.0, 0.0), 2.0, DT as f64);
    }
    let total_n = wf.critters.len();
    let mut fb = fang::batch::Batch::new();
    wf.draw(sea_x - 500.0, -500.0, &mut fb);
    let mut finite = true;
    for v in fb.positions.iter() {
        finite = finite && v.x.is_finite() && v.y.is_finite() && v.z.is_finite();
    }
    c.line(total_n > 0 && fb.triangle_count() > 0 && finite, &format!("waterfauna populated {} freshwater, {} total critters with {} valid tris", fresh_n, total_n, fb.triangle_count()));

    // the rivers as they were
    g.world.set_flow(false);
    let (fx0, fy0) = if !falls.is_empty() {
        let (p, d, _, _, _) = falls[0];
        g.world.flow(p[0] + 130.0 * d[0], p[1] + 130.0 * d[1])
    } else {
        (0.0, 0.0)
    };
    c.line(fx0 == 0.0 && fy0 == 0.0, "with flow off the river current is zero");
    let mut left = 0;
    if let Some(net) = g.world.cache.network(&g.world.seed) {
        left = net.segs.iter().filter(|s| s.lip > 0.0).count();
    }
    c.line(left == 0, "with the switch off there are none");
}
