// stepcheck - the step on foot that the multiplayer server and its clients share (worldlib's walker.rs), taken by both kinds of world: the one that
// keeps chunks for many (the server's) and the ring round one eye (a client's). Figures start in towns, in houses, on the coast and in the sea and are
// pressed about by dice. After every step the two have to agree to the last bit, and so does a third, which walks on without ever being put
// into bits and back. The text is the same from every build (tools/check-step.sh compares four), since a client's step has to be the server's.
// Cars, boats, the An-2 and the helicopter are ridden in the same way (rides.rs), and somebody jumps out. The cars and bicycles that a
// shared world keeps for everybody are checked in fleet.rs.
// What lies in the houses is laid out by both as well (survive_loot.rs): the server has to know the thing that a client sees.
//   stepcheck          PASS / FAIL lines, "ALL PASS" last, exit status 1 on a failure
//   stepcheck times    also what a step costs, and the chunks a vehicle asks for (stderr)

mod air;
mod boats;
mod fences;
mod fleet;
mod rides;

use std::time::Instant;

use worldlib::character::Character;
use worldgen::civic::{BARN, BUNKER_SHED};
use worldgen::terrain::Ctx;
use worldlib::doorways::DoorName;
use worldlib::fingerprint::Mix;
use worldlib::game::SEEDS;
use worldlib::housewalk::{self, to_world};
use worldlib::ladders;
use worldlib::obstacle::Obstacle;
use worldlib::shelves::Thing;
use worldlib::spots::Bounds;
use worldlib::survive_loot;
use worldlib::town::openable_lots;
use worldlib::walker::{self, Feet, Press};
use worldlib::world::World;

const VIEW: i32 = 4;
const SEEDS_A_HOUSE: u32 = 6;

struct Dice {
    s: u64,
}

impl Dice {
    fn next(&mut self) -> u32 {
        self.s = self.s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.s >> 33) as u32
    }
    fn below(&mut self, n: u32) -> u32 {
        self.next() % n
    }
}

struct Check {
    failures: u32,
}

impl Check {
    fn line(&mut self, ok: bool, what: &str) {
        println!("{}  {}", if ok { "PASS" } else { "FAIL" }, what);
        if !ok {
            self.failures += 1;
        }
    }
}

struct Three {
    many: World,
    ring: World,
    server: Character,
    client: Character,
    straight: Character,
    near: Vec<Obstacle>,
    micros: u64,
    steps: u64,
}

// What the figures met on a tour.
struct Tour {
    hash: u64,
    apart: u32, // steps after which the two worlds did not agree
    bent: u32,  // steps after which the one that is never put into bits was elsewhere
    lost: u32,
    indoors: u32,
    swum: u32,
    waded: u32,
    chunks: u32,
    climbed: u32, // on a ladder,
    aloft: u32,   // and on the roof or the loft it leads to
    hung: u32,    // steps on a ladder and in the water at which something let go of would not lie where it should
    way: f64,
}

impl Tour {
    fn new() -> Tour {
        Tour { hash: 0, apart: 0, bent: 0, lost: 0, indoors: 0, swum: 0, waded: 0, chunks: 0, climbed: 0, aloft: 0, hung: 0, way: 0.0 }
    }
}

fn settle(t: &mut Three, at: &Feet) {
    let c = at.chunk();
    t.many.set_eyes(&[c]);
    t.many.settle(c[0], c[1], walker::NEAR);
    t.ring.settle(c[0], c[1], walker::NEAR);
}

// `straight`: so many steps ahead before the dice have it.
fn tour(t: &mut Three, start: Feet, dice: &mut Dice, steps: u32, straight: u32, tour: &mut Tour) {
    let mut a = start;
    let mut b = start;
    let mut m = Mix::new();
    m.word(tour.hash);
    settle(t, &a);
    t.straight.stand_as(&start, &t.ring);
    let mut press = Press { ahead: 255, aside: 128, held: 0, yaw: walker::turn_of(start.heading()), pitch: 16384 };
    let mut left = straight;
    let mut swing: i32 = 0;
    for _s in 0..steps {
        if left == 0 {
            left = 5 + dice.below(60);
            swing = (dice.below(1200) as i32) - 600;
            press.ahead = [255, 255, 255, 255, 200, 128, 0, 60][dice.below(8) as usize];
            press.aside = [128, 128, 128, 128, 255, 0, 170, 90][dice.below(8) as usize];
            press.held = [0, 0, walker::SPRINT, walker::SPRINT, walker::SNEAK, walker::FACE, walker::SPRINT | walker::FACE, 0xffff][dice.below(8) as usize];
            press.pitch = dice.below(65536) as u16;
            if dice.below(4) == 0 {
                press.yaw = dice.below(65536) as u16;
            }
        }
        left -= 1;
        press.yaw = ((press.yaw as i32) + swing) as u32 as u16;
        let was = a;
        settle(t, &a);
        let t0 = Instant::now();
        let ok = walker::walk(&t.many, &mut t.server, &mut a, &press, &mut t.near);
        t.micros += t0.elapsed().as_nanos() as u64 / 100;
        t.steps += 1;
        let ok2 = walker::walk(&t.ring, &mut t.client, &mut b, &press, &mut t.near);
        walker::go(&t.ring, &mut t.straight, &press, &mut t.near);
        if a != b {
            tour.apart += 1;
            b = a;
        }
        if t.straight.feet() != a {
            tour.bent += 1;
            t.straight.stand_as(&a, &t.ring);
        }
        if !ok || !ok2 {
            tour.lost += 1;
        }
        let (p, q) = (was.place(), a.place());
        tour.way += ((q[0] - p[0]) * (q[0] - p[0]) + (q[1] - p[1]) * (q[1] - p[1])).sqrt();
        if a.chunk() != was.chunk() {
            tour.chunks += 1;
        }
        if a.state & walker::SWIMS != 0 {
            tour.swum += 1;
            tour.hung += walker::lay(&t.many, &a, tour.swum, &mut t.near).is_some() as u32;
        }
        if a.state & walker::CLIMBS != 0 {
            tour.climbed += 1;
            // what is let go of there lies at the foot, for who stands before it to pick up
            let lies = walker::lay(&t.many, &a, tour.climbed, &mut t.near);
            let well = match (lies, t.many.ladder_by(q[0], q[1], q[2])) {
                (Some(l), Some(h)) => {
                    let (x, y) = h.at(0.0, 24.0);
                    let mut foot = a;
                    foot.x = x.to_bits();
                    foot.y = y.to_bits();
                    foot.z = h.foot.to_bits();
                    foot.state = 0;
                    (walker::lies_at(l).2 - h.foot).abs() < 0.1 && walker::lay(&t.ring, &a, tour.climbed, &mut t.near) == lies && walker::reaches_lying(&t.many, &foot, l, &mut t.near)
                }
                _ => false,
            };
            tour.hung += !well as u32;
        } else if t.many.a_ladder(q[0], q[1], q[2], true).is_some() {
            tour.aloft += 1;
        }
        if a.state & walker::WADES != 0 {
            tour.waded += 1;
        }
        if t.many.indoors(q[0], q[1], q[2] + 1.0) {
            tour.indoors += 1;
        }
        for v in [a.x, a.y, a.z, a.road, a.depth, a.yaw as u64, a.speed as u64, a.aside as u64, a.legs as u64, a.state as u64] {
            m.word(v);
        }
        let s = a.seen();
        for v in [s.x as u64, s.y as u64, s.z as u64, s.yaw as u64, s.speed as u64, s.aside as u64, s.state as u64] {
            m.word(v);
        }
    }
    tour.hash = m.get();
}

fn report(check: &mut Check, name: &str, n: u32, t: &Tour) {
    println!(
        "      {}: {} tours, {:.0} m, {} chunk borders, steps in houses {}, wading {}, swimming {}, hash {:016x}",
        name,
        n,
        t.way * 0.03,
        t.chunks,
        t.indoors,
        t.waded,
        t.swum,
        t.hash
    );
    check.line(n > 0 && t.apart == 0, &format!("{}: the server's world and a client's agree on every step ({} apart)", name, t.apart));
    check.line(t.bent == 0, &format!("{}: a figure put into bits and back walks as one that never was ({} apart)", name, t.bent));
    check.line(t.lost == 0, &format!("{}: every step ends in a place", name));
    if t.climbed + t.swum > 0 {
        check.line(t.hung == 0, &format!("{}: what is let go of on a ladder lies at its foot, and in the water nothing is ({} of {} steps not so)", name, t.hung, t.climbed + t.swum));
    }
}

// The figure stood at (x, y) as it comes, whatever is there.
fn dropped(t: &mut Three, x: f64, y: f64, yaw: f32) -> Feet {
    let mut f = Feet::nowhere();
    f.x = x.to_bits();
    f.y = y.to_bits();
    settle(t, &f);
    t.server.place(x, y, yaw);
    t.server.z = t.many.footing(x, y);
    t.server.ground(&t.many);
    t.server.ground(&t.many);
    t.server.feet()
}

// What was laid out in the houses of some places.
struct Laying {
    names: Mix,  // what lies there: a client and the server must agree on it
    places: Mix, // and where, to the last bit
    houses: u32,
    laid: u32,
    inside: u32,
    lean: u32,
    kinds: Vec<u8>, // of the houses
    micros: u64,
}

fn lay(world: &World, c: [i32; 2], bounds: &Vec<Bounds>, out: &mut Laying) {
    let mut things: Vec<Thing> = Vec::new();
    for q in 0..9 {
        let slot = match world.get(c[0] + q % 3 - 1, c[1] + q / 3 - 1) {
            Some(i) => i,
            None => continue,
        };
        for h in world.slots[slot].open.iter() {
            let at = match housewalk::find_plan(&world.plans, &h.spec) {
                Some(p) if world.plans[p].ready() => p,
                _ => continue,
            };
            out.houses += 1;
            if !out.kinds.contains(&h.spec.civic) {
                out.kinds.push(h.spec.civic);
            }
            for n in 0..SEEDS_A_HOUSE {
                let seed = (n + 1).wrapping_mul(0x9E3779B1) ^ out.houses;
                let t0 = Instant::now();
                survive_loot::lay_house(seed, h, &world.plans[at].plan, &world.plans[at].pieces, bounds, &mut things);
                out.micros += t0.elapsed().as_micros() as u64;
                out.names.word(things.len() as u64);
                for t in things.iter() {
                    out.laid += 1;
                    out.inside += t.inside as u32;
                    out.lean += t.lean as u32;
                    for v in [t.id, t.stack.item as u64, t.stack.count as u64, t.piece as u64, t.inside as u64] {
                        out.names.word(v);
                    }
                    for v in [t.x, t.y, t.z, t.scale, t.tall, t.slide.0, t.slide.1, t.front.0, t.front.1] {
                        out.places.long(v);
                    }
                    out.places.real(t.turn);
                }
            }
        }
    }
}

fn main() {
    let times = std::env::args().nth(1).unwrap_or_default() == "times";
    let mut check = Check { failures: 0 };
    let mut many = World::for_many(SEEDS[walker::SEED], VIEW);
    many.pictures = false;
    walker::dress(&mut many);
    let mut ring = World::with_max(SEEDS[walker::SEED], VIEW);
    ring.radius = VIEW;
    walker::dress(&mut ring);
    let (s1, s2) = (walker::stamp(&mut many), walker::stamp(&mut ring));
    check.line(s1 == s2, &format!("the world's stamp: {:08x} for many, {:08x} for one", s1, s2));
    let (r1, r2) = (walker::rules(&many), walker::rules(&ring));
    check.line(r1 == r2, &format!("and its rules, for what lies in the houses and for the ladders: {:08x} for many, {:08x} for one", r1, r2));
    // (a page and a server that differed only in the ski lodge had the same number once)
    let mut bare = World::for_many(SEEDS[walker::SEED], VIEW);
    bare.pictures = false;
    walker::dress(&mut bare);
    bare.seed.civic = false;
    check.line(walker::stamp(&mut bare) != s1, "an island without its public buildings and lodge has another");
    let mut t = Three { many: many, ring: ring, server: Character::new(), client: Character::new(), straight: Character::new(), near: Vec::new(), micros: 0, steps: 0 };
    let mut dice = Dice { s: 20261224 };

    // the first arrivals: round the landing, and round the island's middle
    let land = walker::landing(&t.many);
    if std::env::args().nth(1).unwrap_or_default() == "fences" {
        // (that part alone, while one works on it)
        fences::alone(&mut check, land);
        return;
    }
    println!("      the landing: {:.0} {:.0}", land.0, land.1);
    let mut walks = Tour::new();
    let mut n = 0;
    for k in 0..60 {
        let c = if k % 2 == 0 { land } else { (0.0, 0.0) };
        let x = c.0 + (dice.below(6000) as f64) - 3000.0;
        let y = c.1 + (dice.below(6000) as f64) - 3000.0;
        let mut at = Feet::nowhere();
        at.x = x.to_bits();
        at.y = y.to_bits();
        settle(&mut t, &at);
        if let Some(f) = walker::arrive(&t.many, &mut t.server, &at, dice.below(65536) as u16, &mut t.near) {
            tour(&mut t, f, &mut dice, 900, 20, &mut walks);
            n += 1;
        }
    }
    check.line(n >= 20, &format!("of 60 places tried {} are fit to arrive at", n));
    report(&mut check, "streets", n, &walks);

    // from the middle of every house round there, both floors' worth of furniture and stairs in the way
    let mut rooms = Tour::new();
    let mut n = 0;
    for c in [[0, 0], [(land.0 / 1000.0).floor() as i32, (land.1 / 1000.0).floor() as i32], [2, 1], [-2, -1]] {
        let mut at = Feet::nowhere();
        at.x = ((c[0] as f64 + 0.5) * 1000.0).to_bits();
        at.y = ((c[1] as f64 + 0.5) * 1000.0).to_bits();
        settle(&mut t, &at);
        let mut starts: Vec<(f64, f64, f32)> = Vec::new();
        for dy in -1..2 {
            for dx in -1..2 {
                if let Some(i) = t.many.get(c[0] + dx, c[1] + dy) {
                    for h in t.many.slots[i].open.iter() {
                        let p = to_world(&h.spec, h.spec.shift, h.spec.front_b - h.spec.d * 0.5);
                        starts.push((p.0, p.1, (dice.below(6283) as f32) * 0.001));
                    }
                }
            }
        }
        for s in starts.iter().take(12) {
            let f = dropped(&mut t, s.0, s.1, s.2);
            tour(&mut t, f, &mut dice, 600, 20, &mut rooms);
            n += 1;
        }
    }
    report(&mut check, "houses", n, &rooms);
    check.line(rooms.indoors > 3000, "and they were in them");

    // the ladders of one building of every kind that has one, from the foot up and from the deck down
    let mut climbs = Tour::new();
    let mut dice_up = Dice { s: 20261225 }; // (its own, so that the tours after it stay what they were)
    let mut n = 0;
    let seed = t.many.seed;
    let mut lots = Vec::new();
    let mut chunks: Vec<(i32, i32)> = Vec::new();
    for y in -7..8 {
        for x in -7..8 {
            chunks.push((x, y));
        }
    }
    if let Some(net) = t.many.cache.roads.as_ref() {
        if let Some(l) = net.lots.iter().find(|l| l.civic == BARN) {
            chunks.push(((l.x / 1000.0).floor() as i32, (l.y / 1000.0).floor() as i32));
        }
    }
    // (and the hut over the bunker, its trap door open: down there the hill is over their heads)
    if let Some(d) = t.many.deep {
        chunks.push(((d.at.0 / 1000.0).floor() as i32, (d.at.1 / 1000.0).floor() as i32));
    }
    for c in chunks.iter() {
        openable_lots(&Ctx::new(&seed, &mut t.many.cache, c.0, c.1), c.0, c.1, &mut lots);
    }
    let mut kinds: Vec<u8> = Vec::new();
    for s in lots.iter() {
        let m = match ladders::mount(s) {
            Some(m) if !kinds.contains(&s.civic) => m,
            _ => continue,
        };
        kinds.push(s.civic);
        let p = to_world(s, m.a, m.f);
        let mut at = Feet::nowhere();
        at.x = p.0.to_bits();
        at.y = p.1.to_bits();
        settle(&mut t, &at);
        let hold = match t.many.slots.iter().filter(|c| c.live).flat_map(|c| c.open.iter()).find(|h| h.spec.lcx == s.lcx && h.spec.lcy == s.lcy && h.ladders.len() > 0) {
            Some(h) => h.hold(0),
            None => continue,
        };
        if s.civic == BUNKER_SHED {
            for w in [&mut t.many, &mut t.ring] {
                for n in 0..8 {
                    if let Some(at) = w.door_named(&DoorName { lot_x: s.lcx.to_bits(), lot_y: s.lcy.to_bits(), n: n }) {
                        w.set_door(at, true);
                    }
                }
            }
        }
        for k in 0..6i32 {
            let down = k % 2 == 1;
            let p = if down { hold.at(0.0, -hold.over - 8.0) } else { hold.at((k - 2) as f64 * 2.0, 24.0) };
            t.server.place(p.0, p.1, if down { hold.facing() + 3.1415927 } else { hold.facing() });
            t.server.z = if down { hold.deck } else { hold.foot };
            t.server.ground(&t.many);
            let f = t.server.feet();
            tour(&mut t, f, &mut dice_up, 900, 150 + 120 * k as u32, &mut climbs);
            n += 1;
        }
    }
    report(&mut check, "ladders", n, &climbs);
    check.line(kinds.len() >= 6 && climbs.climbed > 3000 && climbs.aloft > 3000, &format!("and they were on the ladders of {} kinds ({} steps), and up where those lead ({})", kinds.len(), climbs.climbed, climbs.aloft));

    // the beach and the sea: out from the landing until it is deep
    let mut sea = Tour::new();
    let mut n = 0;
    let (mut x, mut y) = land;
    for _k in 0..400 {
        let up = worldgen::island::inland(&t.many.seed, x, y);
        x -= up.0 * 100.0;
        y -= up.1 * 100.0;
        let deep = worldgen::island::sea_depth(&t.many.seed, x, y);
        if deep < 0.0 {
            continue;
        }
        if n == 24 {
            break;
        }
        let f = dropped(&mut t, x, y, dice.below(6283) as f32 * 0.001);
        tour(&mut t, f, &mut dice, 900, 20, &mut sea);
        n += 1;
    }
    report(&mut check, "coast", n, &sea);
    check.line(sea.swum > 300 && sea.waded > 100, "and they swam and waded");

    // what lies in the houses, of towns all over the island: the server knows it as a client does
    let (_, bounds) = survive_loot::item_meshes();
    let new = || Laying { names: Mix::new(), places: Mix::new(), houses: 0, laid: 0, inside: 0, lean: 0, kinds: Vec::new(), micros: 0 };
    let (mut a, mut b) = (new(), new());
    let mut middles: Vec<[i32; 2]> = Vec::new();
    for q in worldgen::isleroads::towns_of(&t.many.seed).iter().take(40) {
        middles.push([((q.cx as f64) * worldgen::roads::OMT_F / 1000.0).floor() as i32, ((q.cy as f64) * worldgen::roads::OMT_F / 1000.0).floor() as i32]);
    }
    for c in middles.iter() {
        t.many.set_eyes(&[*c]);
        t.many.settle(c[0], c[1], 1);
        t.ring.settle(c[0], c[1], 1);
        lay(&t.many, *c, &bounds, &mut a);
        lay(&t.ring, *c, &bounds, &mut b);
    }
    println!("      houses {}, of {} kinds; laid {} things, {} behind fronts, {} leaning; names {:016x}, places {:016x}", a.houses, a.kinds.len(), a.laid, a.inside, a.lean, a.names.get(), a.places.get());
    println!("      for one: houses {}, names {:016x}, places {:016x}", b.houses, b.names.get(), b.places.get());
    check.line(a.houses > 150 && a.inside > 2000, "and there is a lot, also behind fronts");
    check.line(a.houses == b.houses && a.names.get() == b.names.get() && a.places.get() == b.places.get(), "houses: the server's world and a client's have the same things in the same places");
    if times {
        eprintln!("laying a house: {:.0} us", a.micros as f64 / ((a.houses * SEEDS_A_HOUSE) as f64));
    }

    // a client that comes after hours of play has to say the same as one that has just begun
    let (s3, r3) = (walker::stamp(&mut t.many), walker::rules(&t.many));
    check.line(s3 == s1 && r3 == r1, "after all this the stamp and the rules are what they were");

    // no numbers: a step from there is not taken
    let mut bad = Feet::nowhere();
    bad.x = f64::NAN.to_bits();
    let kept = bad;
    let press = Press { ahead: 255, aside: 128, held: 0, yaw: 0, pitch: 0 };
    check.line(!walker::walk(&t.many, &mut t.server, &mut bad, &press, &mut t.near) && bad == kept, "a step from no number is not taken");
    let ridden = rides::run(&mut check, &mut t.many, &mut t.ring, land);
    rides::dives(&mut check, &mut t.many, &mut t.ring, land);
    rides::bicycles(&mut check, &mut t.many, &mut t.ring, land);
    rides::adrift(&mut check, &mut t.many, &mut t.ring, land);
    air::run(&mut check, &mut t.many, &mut t.ring, land);
    // (worlds of its own: what is above stays as it was)
    fleet::run(&mut check, land, s1, r1);
    if times {
        rides::times(&ridden, SEEDS[walker::SEED], VIEW);
        fleet::times();
        eprintln!("a step: {:.1} us over {} steps", t.micros as f64 / 10.0 / (t.steps as f64), t.steps);
    }
    if check.failures == 0 {
        println!("ALL PASS");
    } else {
        println!("{} FAILED", check.failures);
        std::process::exit(1);
    }
}
