// civiccheck lodge [SEED]: the ski lodge and the dead cable car of the islands (docs/design/mountains.md).

use worldgen::hash::Seed;
use worldgen::island::DEFAULT_RADIUS;
use worldgen::terrain::Cache;

pub fn island(name: &str) -> (Seed, Cache) {
    let mut s = Seed::new(name);
    s.relief = true;
    s.civic = true;
    s.island = DEFAULT_RADIUS;
    s.rivers = true;
    s.roads = true;
    s.grown = true;
    let mut c = Cache::new();
    c.air.on = true;
    c.towns.organic = true;
    c.ready_isle(&s);
    (s, c)
}

pub fn run(name: &str) -> bool {
    let (seed, cache) = island(name);
    let net = cache.laid(&seed).unwrap();
    let lift = match &net.lift {
        Some(l) => l,
        None => {
            println!("FAIL {}: no ski lodge", name);
            return false;
        }
    };
    let l = net.lots[net.lots.len() - 1];
    println!("{}: lodge at {:.0} {:.0}, {:.0} m up, facing {:.2} {:.2}, tilt {:.0}; {} stands, the cabins on span {}", name, l.x, l.y, l.alt * 0.03, l.fx, l.fy, 0.0, lift.stands.len(), lift.span);
    for s in lift.stands.iter() {
        println!("  {:.0} {:.0} ground {:.0} rope {:.0}", s.x, s.y, s.z, s.rope);
    }
    true
}
