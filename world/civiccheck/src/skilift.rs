// civiccheck lodge [SEED]: the ski lodge and the dead cable car of the islands (docs/design/mountains.md), on every seed: the lodge is the last
// of the island's lots and level, its rooms are planned and furnished; the cable car's stations and towers stand on the ground, its tracks and
// the cabin that hangs are clear of it, each of them stops what goes into it in the chunk it stands in, and the view from afar draws what
// the chunks draw. And there is snow where the line ends, near and far by one rule.

use fang::batch::Batch;
use worldgen::civic::LODGE;
use worldgen::colour::{snow_cover, snow_of, Look};
use worldgen::hash::Seed;
use worldgen::island::DEFAULT_RADIUS;
use worldgen::skilift::{Skilift, CABIN, HANG, STATION, TRACK};
use worldgen::terrain::{Cache, Ctx};
use worldlib::chunk;
use worldlib::gfx::Pal;
use worldlib::lodge;
use worldlib::obstacle::Obstacle;
use worldlib::skilift;
use worldlib::town::openable_lots;

pub fn island(name: &str) -> (Seed, Cache) {
    let mut s = Seed::new(name);
    s.relief = true;
    s.civic = true;
    s.island = DEFAULT_RADIUS;
    s.rivers = true;
    s.roads = true;
    s.grown = true;
    let s = worldgen::roads::with_large(&s);
    let mut c = Cache::new();
    c.air.on = true;
    c.towns.organic = true;
    c.ready_isle(&s);
    (s, c)
}

fn chunk_of(x: f64, y: f64) -> (i32, i32) {
    ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32)
}

fn ground(seed: &Seed, cache: &mut Cache, x: f64, y: f64) -> f64 {
    let (cx, cy) = chunk_of(x, y);
    Ctx::new(seed, cache, cx, cy).ground(x, y)
}

// Is there something solid at (x, y) from z0 to z1, among a chunk's obstacles?
fn stops(obs: &Vec<Obstacle>, x: f64, y: f64, z0: f64, z1: f64) -> bool {
    obs.iter().any(|o| {
        let (dx, dy) = (x - o.x, y - o.y);
        (dx * o.ux + dy * o.uy).abs() <= o.hu && (dy * o.ux - dx * o.uy).abs() <= o.hv && o.z0 <= z0 && o.top >= z1
    })
}

// The vertices of the view from afar that are not in the chunk they belong to, and how many there are.
fn afar(seed: &Seed, cache: &mut Cache, lift: &Skilift) -> (usize, usize) {
    let pal = Pal::new();
    let (mut all, mut lost) = (0, 0);
    for p in skilift::pieces(seed, lift, &pal).iter() {
        // (the whole chunk is too much to build for all of them: what it adds for the cable car is one call)
        let mut own = Batch::new();
        skilift::add(&mut own, &mut Vec::new(), &mut Vec::new(), seed, lift, &pal, p.cx, p.cy);
        if all == 0 {
            own = chunk::build(seed, cache, &Look::new(), &pal, p.cx, p.cy, false).land;
        }
        let mut have: Vec<(u32, u32, u32)> = own.positions.iter().map(|v| (v.x.to_bits(), v.y.to_bits(), v.z.to_bits())).collect();
        have.sort();
        for v in p.batch.positions.iter() {
            all += 1;
            if have.binary_search(&(v.x.to_bits(), v.y.to_bits(), v.z.to_bits())).is_err() {
                lost += 1;
            }
        }
    }
    (all, lost)
}

pub fn run(name: &str) -> bool {
    let (seed, mut cache) = island(name);
    let (lots, lift) = {
        let net = cache.laid(&seed).unwrap();
        (net.lots.clone(), net.lift.clone())
    };
    let lift = match lift {
        Some(l) => l,
        None => {
            println!("FAIL {}: no ski lodge", name);
            return false;
        }
    };
    let mut wrong: Vec<String> = Vec::new();
    let at = lots.iter().position(|l| l.civic == LODGE).unwrap_or(0);
    let l = lots[at];
    println!("{}: lodge at {:.0} {:.0}, {:.0} m up, facing {:.2} {:.2}; {} stands, the cabins on span {}", name, l.x, l.y, l.alt * 0.03, l.fx, l.fy, lift.stands.len(), lift.span);
    let (v, e, h) = (lift.stands[0], lift.stands[lift.stands.len() - 1], skilift::hung(&lift));
    println!("  the line from {:.0} {:.0} {:.0} to {:.0} {:.0} {:.0}, the hanging cabin at {:.0} {:.0} {:.0}", v.x, v.y, v.z, e.x, e.y, e.z, h[0], h[1], h[2]);
    if l.civic != LODGE || lots.iter().filter(|o| o.civic == LODGE).count() != 1 {
        wrong.push("there is no lodge, or more than one".to_string());
    }
    // the lodge: level ground under it and a step around, its rooms and what is in them
    for i in 0..5 {
        for j in 0..5 {
            let (a, f) = ((i as f64 / 4.0 - 0.5) * (l.w + 40.0), (j as f64 / 4.0 - 0.5) * (l.d + 40.0));
            let g = ground(&seed, &mut cache, l.x - l.fy * a + l.fx * f, l.y + l.fx * a + l.fy * f);
            if (g - l.alt).abs() > 0.5 {
                wrong.push(format!("the ground under the lodge is {:.1} off", g - l.alt));
            }
        }
    }
    let (cx, cy) = chunk_of(l.px, l.py);
    let mut list = Vec::new();
    openable_lots(&Ctx::new(&seed, &mut cache, cx, cy), cx, cy, &mut list);
    match list.iter().find(|s| s.civic == LODGE) {
        Some(s) => {
            // (every place on its floors is in a room, or a wall there has nobody's colour)
            let plan = lodge::plan(s);
            for f in plan.floors.iter() {
                let nobody = (0..144 * 160).filter(|n| f.room_at((n % 144) as f64 * 0.25 + 0.12, (n / 144) as f64 * 0.25 + 0.12, plan.cw, plan.ch) < 0).count();
                if nobody > 0 {
                    wrong.push(format!("{} places of a floor of the lodge are in no room", nobody));
                }
            }
            if !crate::check(&seed, &mut cache, s, cx, cy) {
                wrong.push("the lodge is not built as it should be".to_string());
            }
        }
        None => wrong.push("the lodge is not among the openable lots".to_string()),
    }
    // a walker goes from its back door to the valley station, and round the station
    let v = lift.stands[0];
    let mut last = l.alt;
    let long = (v.x - l.x).hypot(v.y - l.y);
    let mut steepest: f64 = 0.0;
    for i in 0..((long - l.d * 0.5) / 20.0) as i32 + 1 {
        let d = l.d * 0.5 + (i as f64) * 20.0;
        let g = ground(&seed, &mut cache, l.x + lift.ux * d, l.y + lift.uy * d);
        steepest = steepest.max((g - last).abs());
        last = g;
    }
    if steepest > 14.0 {
        wrong.push(format!("the way to the station climbs {:.0} in a step of 20", steepest));
    }
    // and up to its front door
    let mut before: f64 = 0.0;
    let mut last = l.alt;
    for i in 0..60 {
        let d = l.d * 0.5 + (i as f64) * 20.0;
        let g = ground(&seed, &mut cache, l.x + l.fx * d, l.y + l.fy * d);
        before = before.max((g - last).abs());
        last = g;
    }
    if before > 16.0 {
        wrong.push(format!("the way to the front door climbs {:.0} in a step of 20", before));
    }
    // the stands
    let end = lift.stands.len() - 1;
    let mut most: f64 = 0.0;
    for k in 0..end + 1 {
        let s = lift.stands[k];
        let (hl, hw) = if k == 0 || k == end { STATION } else { (0.0, 0.0) };
        for (a, w) in [(0.0, 0.0), (hl, hw), (-hl, hw), (hl, -hw), (-hl, -hw)] {
            let g = ground(&seed, &mut cache, s.x + lift.ux * a - lift.uy * w, s.y + lift.uy * a + lift.ux * w);
            most = most.max((g - s.z).abs());
        }
        let (cx, cy) = chunk_of(s.x, s.y);
        let mut obs = Vec::new();
        skilift::add(&mut Batch::new(), &mut obs, &mut Vec::new(), &seed, &lift, &Pal::new(), cx, cy);
        let high = if k == 0 || k == end { s.rope - 20.0 } else { s.rope - 40.0 };
        if !stops(&obs, s.x, s.y, s.z, high) {
            wrong.push(format!("stand {} does not stop what goes into it", k));
        }
        let (sx, sy) = (s.x - lift.uy * (hw - 7.0), s.y + lift.ux * (hw - 7.0));
        if hw > 0.0 && !stops(&obs, sx, sy, s.z, s.z + 200.0) {
            wrong.push(format!("the wall of station {} does not stop anybody", k));
        }
    }
    if most > 2.0 {
        wrong.push(format!("a stand is {:.1} off the ground", most));
    }
    // both tracks over the ground, away from the stations, and the cabin that hangs over whoever walks under it
    let mut least: f64 = 1.0e9;
    for k in 0..end {
        let (p, q) = (lift.stands[k], lift.stands[k + 1]);
        for i in 0..41 {
            let t = (i as f64) / 40.0;
            let (x, y) = (p.x + (q.x - p.x) * t, p.y + (q.y - p.y) * t);
            if (x - v.x).hypot(y - v.y).min((x - lift.stands[end].x).hypot(y - lift.stands[end].y)) < 1300.0 {
                continue;
            }
            for side in [-TRACK, TRACK] {
                let g = ground(&seed, &mut cache, x - lift.uy * side, y + lift.ux * side);
                least = least.min(lift.rope(k, t) - g);
            }
        }
    }
    if least < HANG + 60.0 {
        wrong.push(format!("the tracks come down to {:.0} over the ground", least));
    }
    let hung = skilift::hung(&lift);
    let below = hung[2] - ground(&seed, &mut cache, hung[0], hung[1]);
    let (cx, cy) = chunk_of(hung[0], hung[1]);
    let mut obs = Vec::new();
    skilift::add(&mut Batch::new(), &mut obs, &mut Vec::new(), &seed, &lift, &Pal::new(), cx, cy);
    if below < 100.0 || !stops(&obs, hung[0], hung[1], hung[2], hung[2] + CABIN.2) || stops(&obs, hung[0], hung[1], hung[2] - 60.0, hung[2] - 30.0) {
        wrong.push(format!("the hanging cabin is {:.0} over the ground, or not solid, or not only it", below));
    }
    // snow: all white on level ground at the summit station, none at the sea, nothing where it is a cliff
    let snow = snow_of(&seed);
    let top = lift.stands[end].z;
    if snow_cover(&snow, top + 1500.0, 0.2, 0.5, 0.5) < 0.6 || snow_cover(&snow, 3000.0, 0.2, 0.0, 0.0) > 0.0 || snow_cover(&snow, top + 1500.0, 1.3, 0.5, 0.5) > 0.15 {
        wrong.push("the snow is not where it should be".to_string());
    }
    let (all, lost) = afar(&seed, &mut cache, &lift);
    if all == 0 || lost > 0 {
        wrong.push(format!("{} of {} vertices from afar are not the chunks' own", lost, all));
    }
    println!("  the ways to it climb {:.0} and {:.0} in 20 at the most; the stands within {:.1} of the ground, the tracks {:.0} over it at the least, the cabin {:.0}; {} vertices from afar; {} wrong", steepest, before, most, least, below, all, wrong.len());
    for w in wrong.iter().take(6) {
        println!("  {}", w);
    }
    wrong.is_empty()
}
