// civiccheck bunker [SEED]: the bunker under the mountains of the islands (docs/design/bunker.md), on every seed: its hut is the last of the
// island's lots, stands level and away from everything, and the ground as the chunks have it covers the whole of what is under it.

use worldgen::bunker::{under, DOWN};
use worldgen::civic::BUNKER_SHED;
use worldgen::terrain::Ctx;

use crate::skilift::island;

pub fn run(name: &str) -> bool {
    let (seed, mut cache) = island(name);
    let (lots, lodge) = {
        let net = cache.laid(&seed).unwrap();
        (net.lots.clone(), net.lift.as_ref().map(|l| (l.stands[0].x, l.stands[0].y)))
    };
    let l = match lots.last() {
        Some(l) if l.civic == BUNKER_SHED => *l,
        _ => {
            println!("FAIL {}: no bunker", name);
            return false;
        }
    };
    let mut wrong: Vec<String> = Vec::new();
    if lots.iter().filter(|o| o.civic == BUNKER_SHED).count() != 1 {
        wrong.push("there is more than one".to_string());
    }
    let mut ground = |a: f64, f: f64| {
        let (x, y) = (l.x - l.fy * a + l.fx * f, l.y + l.fx * a + l.fy * f);
        Ctx::new(&seed, &mut cache, (x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32).ground(x, y)
    };
    let mut off: f64 = 0.0;
    for i in 0..5 {
        for j in 0..5 {
            off = off.max((ground((i as f64 / 4.0 - 0.5) * (l.w + 40.0), (j as f64 / 4.0 - 0.5) * (l.d + 40.0)) - l.alt).abs());
        }
    }
    if off > 0.5 {
        wrong.push(format!("the ground under the hut is {:.1} off", off));
    }
    let r = under(20.0);
    let (mut least, mut most) = (1.0e9f64, -1.0e9f64);
    for i in 0..((r[1] - r[0]) / 20.0) as i32 + 1 {
        for j in 0..((r[3] - r[2]) / 20.0) as i32 + 1 {
            let over = ground(r[0] + (i as f64) * 20.0, r[2] + (j as f64) * 20.0) - (l.alt - DOWN);
            least = least.min(over);
            most = most.max(over);
        }
    }
    if least < 30.0 {
        wrong.push(format!("only {:.0} of ground over the bunker", least));
    }
    // a walker comes to its door
    let (mut climb, mut last) = (0.0f64, l.alt);
    for i in 0..30 {
        let g = ground(0.0, l.d * 0.5 + (i as f64) * 20.0);
        climb = climb.max((g - last).abs());
        last = g;
    }
    if climb > 16.0 {
        wrong.push(format!("the way to its door climbs {:.0} in a step of 20", climb));
    }
    let far = lodge.map_or(0.0, |p| (p.0 - l.x).hypot(p.1 - l.y));
    println!("{}: the hut over the bunker at {:.0} {:.0}, {:.0} m up, facing {:.2} {:.2}, {:.0} m from the lodge; {:.0} to {:.0} of ground over it, the way to the door climbs {:.0} in 20; {} wrong", name, l.x, l.y, l.alt * 0.03, l.fx, l.fy, far * 0.03, least, most, climb, wrong.len());
    for w in wrong.iter().take(6) {
        println!("  {}", w);
    }
    wrong.is_empty()
}
