// sea - the deep sea (FANG_SEA=1, docs/design/water.md): its floor, who is stopped in it and who is not, the swell of waves.rs, and the switch off.

use worldgen::island;
use worldlib::chunk::WATER_Y;
use worldlib::game::Game;
use worldlib::obstacle::Obstacle;
use worldlib::waves;

use crate::harness::{new_game, Check};

// Out along the ray to the east, to where the shore is `d` units behind.
pub fn at_sea(g: &Game, d: f64) -> f64 {
    let mut x = island::shore_on_ray(&g.world.seed, 1.0, 0.0);
    while island::sea_depth(&g.world.seed, x, 0.0) < d {
        x += 10.0;
    }
    x
}

fn depth(g: &mut Game, d: f64) -> f64 {
    let x = at_sea(g, d);
    g.world.stream((x / 1000.0).floor() as i32, 0, 1, 0);
    g.world.water_over(x, 0.0)
}

pub fn run(c: &mut Check) {
    let mut g = new_game();
    let mut scratch: Vec<Obstacle> = Vec::new();
    let before = [depth(&mut g, 200.0), depth(&mut g, 900.0), depth(&mut g, 7000.0)];
    c.line(before[2] < 36.0, &format!("switch off: the sea is {:.0}, {:.0} and {:.0} deep 200, 900 and 7000 out", before[0], before[1], before[2]));
    g.set_sea(true);
    let now = [depth(&mut g, 200.0), depth(&mut g, 900.0), depth(&mut g, 7000.0)];
    c.line(now[0] < 40.0 && now[1] > 60.0 && now[2] > 380.0, &format!("switch on: {:.0}, {:.0} and {:.0} deep", now[0], now[1], now[2]));
    let mut steps = true;
    for i in 0..700 {
        let d = (i * 10) as f64;
        let step = island::sea_floor(d + 10.0) - island::sea_floor(d);
        steps = steps && step >= 0.0 && step < 3.0;
    }
    c.line(steps, "the floor only goes down, and nowhere steeply");

    // a foe is turned back where he always was, a swimmer is not
    let x0 = at_sea(&g, 1500.0);
    g.world.stream((x0 / 1000.0).floor() as i32, 0, 1, 0);
    let (mut x, mut y) = (x0, 0.0);
    let hit = g.world.collide_circle(&mut x, &mut y, 12.0, WATER_Y - 5.0, &mut scratch);
    c.line(hit && island::sea_depth(&g.world.seed, x, y) < island::DEEP_STOP + 20.0, "the sea still stops foes");
    let (mut x, mut y) = (x0, 0.0);
    c.line(!g.world.collide_solid(&mut x, &mut y, 12.0, WATER_Y - 5.0, &mut scratch) && x == x0 && y == 0.0, "and not who can swim");
    let mut inside = true;
    for i in 0..island::ISLETS {
        let e = island::islet(g.world.seed.sh, g.world.seed.island, i);
        inside = inside && (e.kind == island::ISLET_NONE || island::sea_end(&g.world.seed, e.x, e.y) < -e.r - 10000.0);
    }
    c.line(inside, "every islet lies inside the sea that can be sailed");

    // the swell
    let most = waves::RISE[0] + waves::RISE[1] + waves::RISE[2] + waves::RISE[3];
    let mut top = 0.0f64;
    let mut same = 0.0f64;
    for i in 0..400 {
        let (px, py, t) = ((i * 137) as f64, (i * 61) as f64, (i as f64) * 0.37);
        let h = waves::height(px, py, t, 400.0, 1.0);
        top = top.max(h.abs());
        same = same.max((h - waves::height(px + waves::FRAME, py - waves::FRAME, t + waves::CLOCK, 400.0, 1.0)).abs());
    }
    c.line(top > most * 0.5 && top <= most, &format!("the swell rises {:.1} at most", top));
    c.line(same < 0.01, "and is the same one frame and one clock further on");
    c.line(waves::height(5.0, 7.0, 3.0, 0.0, 1.0) == 0.0 && waves::height(5.0, 7.0, 3.0, 400.0, waves::LAKE).abs() < 2.1, "there is none at the shore and little on a lake");

    g.set_sea(false);
    let again = [depth(&mut g, 200.0), depth(&mut g, 900.0), depth(&mut g, 7000.0)];
    c.line(again == before, "switched off again, it is as before");
}
