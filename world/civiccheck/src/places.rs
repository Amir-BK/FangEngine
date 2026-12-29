// civiccheck: the houses of the places an island has one of (docs/design/landmarks.md), on every seed: each is the lot it was given, on level and
// dry ground, clear of every other lot and road, among those with rooms, and built as it should be, with a way in, rooms one can reach and supplies.

use worldgen::civic::{FISH_HALL, FREIGHTER, HARBOUR_OFFICE, LIGHTHOUSE, LIGHT_KEEPER, BOATSHED, SMOKEHOUSE, TERMINAL, TRANSMITTER, WAREHOUSE};
use worldgen::hash::Seed;
use worldgen::island::DEFAULT_RADIUS;
use worldgen::organic::rects_overlap;
use worldgen::terrain::{Cache, Ctx};
use worldlib::town::openable_lots;

// Every kind that has to be there, and how many.
const ALL: [(u8, usize, &str); 10] = [
    (TRANSMITTER, 1, "the transmitter hall"),
    (HARBOUR_OFFICE, 1, "the harbour master's office"),
    (WAREHOUSE, 1, "the warehouse"),
    (FISH_HALL, 1, "the fish hall"),
    (LIGHT_KEEPER, 1, "the light keeper's house"),
    (FREIGHTER, 1, "the freighter"),
    (LIGHTHOUSE, 1, "the lighthouse"),
    (SMOKEHOUSE, 1, "the smokehouse"),
    (BOATSHED, 2, "the boat sheds"),
    (TERMINAL, 2, "the ferry's terminals"),
];

pub fn run(name: &str) -> bool {
    let mut seed = Seed::new(name);
    seed.relief = true;
    seed.civic = true;
    seed.island = DEFAULT_RADIUS;
    seed.rivers = true;
    seed.roads = true;
    seed.grown = true;
    let seed = worldgen::roads::with_large(&seed);
    let mut cache = Cache::new();
    cache.air.on = true;
    cache.towns.organic = true;
    cache.ready_isle(&seed);
    let (all, own) = {
        let net = cache.laid(&seed).unwrap();
        (net.lots.clone(), net.places.lots())
    };
    let from = all.len() - own.len();
    let mut wrong: Vec<String> = Vec::new();
    for (kind, n, what) in ALL.iter() {
        let there = own.iter().filter(|l| l.civic == *kind).count();
        if there != *n {
            wrong.push(format!("{}: {} instead of {}", what, there, n));
        }
    }
    let mut built = 0;
    for k in from..all.len() {
        let l = all[k];
        let what = ALL.iter().find(|a| a.0 == l.civic).map(|a| a.2).unwrap_or("a house at the port");
        let mut say = |text: String| wrong.push(format!("{} at {:.0} {:.0}: {}", what, l.x, l.y, text));
        if l.idx != k as i32 {
            say(format!("its number is {} and not {}", l.idx, k));
        }
        for (j, o) in all.iter().enumerate() {
            if j != k && (o.x - l.x).abs() < 2000.0 && (o.y - l.y).abs() < 2000.0 && rects_overlap(&[l.x, l.y, -l.fy, l.fx, l.w * 0.5, l.d * 0.5], &[o.x, o.y, -o.fy, o.fx, o.w * 0.5, o.d * 0.5]) {
                say(format!("on another lot, {}", j));
            }
        }
        let (x, y) = ((l.px / 1000.0).floor() as i32, (l.py / 1000.0).floor() as i32);
        // (the ship lies on the sand and the light stands on the mole: neither has a pad of its own)
        if l.civic != FREIGHTER && l.civic != LIGHTHOUSE {
            for i in 0..5 {
                for j in 0..5 {
                    let (a, f) = ((i as f64 / 4.0 - 0.5) * l.w, (j as f64 / 4.0 - 0.5) * l.d);
                    let (gx, gy) = (l.x - l.fy * a + l.fx * f, l.y + l.fx * a + l.fy * f);
                    let g = Ctx::new(&seed, &mut cache, (gx / 1000.0).floor() as i32, (gy / 1000.0).floor() as i32).ground(gx, gy);
                    if (g - l.alt).abs() > 0.5 {
                        say(format!("the ground is {:.1} off its level", g - l.alt));
                    }
                }
            }
        }
        let mut list = Vec::new();
        openable_lots(&Ctx::new(&seed, &mut cache, x, y), x, y, &mut list);
        match list.iter().find(|s| s.lcx == l.x && s.lcy == l.y) {
            Some(s) => {
                if crate::check(&seed, &mut cache, s, x, y) {
                    built += 1;
                } else {
                    say("not built as it should be".to_string());
                }
            }
            None => say("not among the lots with rooms".to_string()),
        }
    }
    println!("{}: {} houses on the places, {} of them with rooms as they should be; {} wrong", name, own.len(), built, wrong.len());
    for w in wrong.iter().take(12) {
        println!("  {}", w);
    }
    wrong.is_empty()
}
