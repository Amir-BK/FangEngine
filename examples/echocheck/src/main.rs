// fangecho's own checks, on made-up walls: one PASS or FAIL a line, "ALL PASS" last, status 1 if anything failed. The text is the same in
// every run and every build. `echocheck time` also prints how long the work takes on this machine, and `echocheck bits` one number made of every
// bit of a few answers, which has to be the same from every compiler.

use fangecho::scene::{BRICK, GRASS, PLASTER, SOFT, STONE, WOOD};
use fangecho::{Answer, Opening, Scene, Tracer, Wall, Way, Ways, SPEED};
use std::time::Instant;

struct Tally {
    failed: u32,
}

impl Tally {
    // `seen` is what was found, shown when the check fails.
    fn check(&mut self, name: &str, ok: bool, seen: &str) {
        if ok {
            println!("PASS {}", name);
        } else {
            println!("FAIL {}  ({})", name, seen);
            self.failed += 1;
        }
    }
}

// A wall along x or y, or slanted, from one end to the other.
fn wall(x0: f32, y0: f32, x1: f32, y1: f32, thick: f32, z0: f32, z1: f32, stuff: u8) -> Wall {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let len = (dx * dx + dy * dy).sqrt();
    Wall { x: 0.5 * (x0 + x1), y: 0.5 * (y0 + y1), ux: dx / len, uy: dy / len, hu: 0.5 * len, hv: 0.5 * thick, z0, z1, stuff }
}

fn open_at(x: f32, y: f32, z: f32) -> Opening {
    Opening { at: [x, y, z] }
}

// A closed room of the inner size w x d x h with its corner at the origin; `door` leaves a way out 0.9 m wide and 2.1 m high in the wall at y = 0.
fn room(w: f32, d: f32, h: f32, walls: u8, floor: u8, door: bool) -> Vec<Wall> {
    let t = 0.2;
    let mut v: Vec<Wall> = Vec::new();
    v.push(wall(-t, d + 0.5 * t, w + t, d + 0.5 * t, t, 0.0, h, walls));
    v.push(wall(-0.5 * t, 0.0, -0.5 * t, d, t, 0.0, h, walls));
    v.push(wall(w + 0.5 * t, 0.0, w + 0.5 * t, d, t, 0.0, h, walls));
    if door {
        let at = 0.5 * w - 0.45;
        v.push(wall(-t, -0.5 * t, at, -0.5 * t, t, 0.0, h, walls));
        v.push(wall(at + 0.9, -0.5 * t, w + t, -0.5 * t, t, 0.0, h, walls));
        v.push(wall(at, -0.5 * t, at + 0.9, -0.5 * t, t, 2.1, h, walls));
    } else {
        v.push(wall(-t, -0.5 * t, w + t, -0.5 * t, t, 0.0, h, walls));
    }
    v.push(wall(-t, 0.5 * d, w + t, 0.5 * d, d + 2.0 * t, -t, 0.0, floor));
    v.push(wall(-t, 0.5 * d, w + t, 0.5 * d, d + 2.0 * t, h, h + t, walls));
    v
}

fn look(scene: &Scene, ear: [f32; 3], rays: usize, at_a_time: usize) -> Answer {
    let mut tracer = Tracer::new(rays);
    tracer.begin(ear);
    while !tracer.step(scene, at_a_time) {}
    tracer.answer()
}

fn told(a: &Answer) -> String {
    let mut s = format!("rest {:.4} after {:.3} long {:.3} damp {:.0} open {:.3} echoes", a.rest, a.after, a.long, a.damp, a.open);
    for e in a.echoes.iter().take(a.count) {
        s.push_str(&format!(" [{:.4} s {:.4} from {:.2} {:.2} {:.2} {:.0} Hz]", e.late, e.gain, e.from[0], e.from[1], e.from[2], e.hz));
    }
    s
}

// The loudest echo that arrives within 6 ms of `late` from within about 20 degrees of `from`.
fn echo_at(a: &Answer, late: f32, from: [f32; 3]) -> f32 {
    let mut best = 0.0f32;
    for e in a.echoes.iter().take(a.count) {
        if (e.late - late).abs() < 0.006 && e.from[0] * from[0] + e.from[1] * from[1] + e.from[2] * from[2] > 0.94 {
            best = best.max(e.gain);
        }
    }
    best
}

fn loudest(a: &Answer) -> f32 {
    let mut best = 0.0f32;
    for e in a.echoes.iter().take(a.count) {
        best = best.max(e.gain);
    }
    best
}

// Every number of an answer, bit for bit.
fn bits(a: &Answer) -> Vec<u32> {
    let mut v = vec![a.count as u32, a.rest.to_bits(), a.after.to_bits(), a.long.to_bits(), a.damp.to_bits(), a.open.to_bits()];
    for e in a.echoes.iter() {
        v.push(e.late.to_bits());
        v.push(e.gain.to_bits());
        v.push(e.hz.to_bits());
        for c in 0..3 {
            v.push(e.from[c].to_bits());
        }
    }
    v
}

fn sound(a: &Answer) -> bool {
    let mut ok = a.count <= a.echoes.len();
    for x in [a.rest, a.after, a.long, a.damp, a.open] {
        ok = ok && x.is_finite();
    }
    for e in a.echoes.iter() {
        ok = ok && e.late.is_finite() && e.gain.is_finite() && e.hz.is_finite() && e.from[0].is_finite() && e.from[1].is_finite() && e.from[2].is_finite();
    }
    ok
}

fn sound_way(w: &Way) -> bool {
    w.from[0].is_finite() && w.from[1].is_finite() && w.from[2].is_finite() && w.long.is_finite() && w.gain.is_finite() && w.hz.is_finite()
}

fn shown(w: &Way) -> String {
    format!("from {:.2} {:.2} {:.2} long {:.3} gain {:.4} hz {:.0} direct {}", w.from[0], w.from[1], w.from[2], w.long, w.gain, w.hz, w.direct)
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    let v = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn towards(a: [f32; 3], b: [f32; 3], from: [f32; 3]) -> bool {
    let d = dist(a, b);
    ((b[0] - a[0]) * from[0] + (b[1] - a[1]) * from[1] + (b[2] - a[2]) * from[2]) / d > 0.999
}

// An even number between 0 and 1, the same in every run.
fn next(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    (*seed >> 8) as f32 / 16777216.0
}

fn heap(count: usize, spread: f32, seed: &mut u32) -> Vec<Wall> {
    let mut v: Vec<Wall> = Vec::new();
    for i in 0..count {
        let x = (next(seed) - 0.5) * 2.0 * spread;
        let y = (next(seed) - 0.5) * 2.0 * spread;
        let (dx, dy) = (next(seed) - 0.5, next(seed) - 0.5);
        let len = (dx * dx + dy * dy).sqrt().max(0.01);
        let long = 1.0 + next(seed) * next(seed) * 29.0;
        let thick = 0.1 + next(seed) * 0.3;
        let z0 = if i % 9 == 0 { 2.5 } else { 0.0 };
        v.push(wall(x, y, x + long * dx / len, y + long * dy / len, thick, z0, z0 + 0.5 + next(seed) * 8.0, (i % 5) as u8));
    }
    v
}

// The same question as `Scene::hit`, asked of every wall one by one.
fn every_wall(walls: &[Wall], ground: f32, o: [f32; 3], d: [f32; 3], far: f32) -> f32 {
    let mut best = far;
    if d[2] < 0.0 && o[2] > ground {
        best = best.min((ground - o[2]) / d[2]);
    }
    for w in walls {
        let (px, py) = (o[0] - w.x, o[1] - w.y);
        let at = [px * w.ux + py * w.uy, py * w.ux - px * w.uy, o[2] - 0.5 * (w.z0 + w.z1)];
        let go = [d[0] * w.ux + d[1] * w.uy, d[1] * w.ux - d[0] * w.uy, d[2]];
        let half = [w.hu, w.hv, 0.5 * (w.z1 - w.z0)];
        let (mut near, mut out) = (-1.0e30f32, 1.0e30f32);
        for k in 0..3 {
            let a = (-half[k] - at[k]) / go[k];
            let b = (half[k] - at[k]) / go[k];
            near = near.max(a.min(b));
            out = out.min(a.max(b));
        }
        if near <= out && near > 0.0 && near < best {
            best = near;
        }
    }
    best
}

fn walls_and_rays(t: &mut Tally) {
    let mut seed = 7u32;
    let walls = heap(500, 180.0, &mut seed);
    let scene = Scene::new(walls.clone(), Vec::new(), 0.0, GRASS);
    let mut wrong = 0u32;
    let mut met = 0u32;
    for i in 0..4000 {
        let o = [(next(&mut seed) - 0.5) * 400.0, (next(&mut seed) - 0.5) * 400.0, 0.2 + next(&mut seed) * 6.0];
        let mut d = [next(&mut seed) - 0.5, next(&mut seed) - 0.5, (next(&mut seed) - 0.5) * 0.4];
        if i % 50 == 0 {
            d = [0.0, 0.0, if i % 100 == 0 { -1.0 } else { 1.0 }];
        }
        let len = dist([0.0; 3], d).max(0.001);
        let d = [d[0] / len, d[1] / len, d[2] / len];
        let slow = every_wall(&walls, 0.0, o, d, 180.0);
        let fast = scene.hit(o, d, 180.0).map_or(180.0, |h| h.far);
        if (slow - fast).abs() > 0.01 {
            wrong += 1;
        }
        if slow < 180.0 {
            met += 1;
        }
    }
    t.check("hit: the grid finds what asking every wall finds", wrong == 0 && met > 1000, &format!("{} wrong, {} met", wrong, met));
}

fn echoes(t: &mut Tally) {
    let ear = [0.0, 0.0, 1.7];
    let one = Scene::new(vec![wall(50.15, -60.0, 50.15, 60.0, 0.3, 0.0, 10.0, BRICK)], Vec::new(), 0.0, GRASS);
    let a = look(&one, ear, 600, 600);
    let there = echo_at(&a, 100.0 / SPEED, [1.0, 0.0, 0.0]);
    t.check("one wall at 50 m: an echo after 0.292 s from its side", there > 0.004 && there < 0.02, &told(&a));
    t.check("one wall at 50 m: none louder than that one", there > 0.0 && loudest(&a) <= there, &told(&a));
    t.check("one wall at 50 m: much sky", a.open > 0.4, &told(&a));

    let two = Scene::new(
        vec![wall(-15.15, -30.0, -15.15, 30.0, 0.3, 0.0, 10.0, BRICK), wall(40.15, -60.0, 40.15, 60.0, 0.3, 0.0, 10.0, BRICK)],
        Vec::new(),
        0.0,
        GRASS,
    );
    let a = look(&two, ear, 600, 600);
    let near = echo_at(&a, 30.0 / SPEED, [-1.0, 0.0, 0.0]);
    let farther = echo_at(&a, 80.0 / SPEED, [1.0, 0.0, 0.0]);
    t.check("two walls: an echo from each, at its time and from its side", near > 0.0 && farther > 0.0, &told(&a));
    t.check("two walls: the nearer one is louder", near > farther, &told(&a));
}

// Eyring's figure for a room: seconds to -60 dB from its size and what its faces swallow.
fn eyring(w: f32, d: f32, h: f32, walls: f32, floor: f32) -> f32 {
    let all = 2.0 * (w * d + w * h + d * h);
    let mean = (walls * (all - w * d) + floor * w * d) / all;
    0.161 * w * d * h / (-all * fang::math::log2(1.0 - mean) * 0.693147)
}

fn rooms(t: &mut Tally) {
    let in_room = |w: f32, d: f32, h: f32, walls: u8, floor: u8, door: bool| {
        let s = Scene::new(room(w, d, h, walls, floor, door), Vec::new(), -1.0, GRASS);
        look(&s, [0.4 * w, 0.45 * d, 1.6], 600, 600)
    };
    let small = in_room(4.0, 5.0, 2.6, PLASTER, WOOD, false);
    let large = in_room(12.0, 20.0, 5.0, PLASTER, WOOD, false);
    let by_hand = [eyring(4.0, 5.0, 2.6, 0.12, 0.11), eyring(12.0, 20.0, 5.0, 0.12, 0.11)];
    t.check("rooms: the larger one rings longer", large.long > small.long * 1.5, &format!("{:.3} {:.3}", small.long, large.long));
    t.check("rooms: 4 x 5 m rings as long as Eyring has it, within 35 %", (small.long / by_hand[0] - 1.0).abs() < 0.35, &format!("{:.3} for {:.3}", small.long, by_hand[0]));
    t.check("rooms: 12 x 20 m likewise", (large.long / by_hand[1] - 1.0).abs() < 0.35, &format!("{:.3} for {:.3}", large.long, by_hand[1]));
    t.check("rooms: no sky in a closed one", small.open == 0.0 && large.open == 0.0, &format!("{} {}", small.open, large.open));
    t.check("rooms: much comes back", small.rest > 0.1 && small.count > 0 && large.rest > 0.03, &format!("{}\n{}", told(&small), told(&large)));
    let hall = in_room(12.0, 20.0, 5.0, STONE, STONE, false);
    t.check("rooms: a hall of stone rings longer and brighter than one of plaster", hall.long > large.long * 1.3 && hall.damp > large.damp, &format!("{:.3} {:.0}, {:.3} {:.0}", hall.long, hall.damp, large.long, large.damp));
    let door = in_room(4.0, 5.0, 2.6, PLASTER, WOOD, true);
    t.check("rooms: a doorway lets a little sky in", door.open > 0.0 && door.open < 0.2, &told(&door));
    t.check("rooms: and it rings no longer for it", door.long <= small.long * 1.02, &format!("{:.3} {:.3}", door.long, small.long));

    // A bed, a cupboard and a sofa.
    let mut full = room(4.0, 5.0, 2.6, PLASTER, WOOD, false);
    full.push(wall(0.1, 4.0, 2.1, 4.0, 1.6, 0.0, 0.6, SOFT));
    full.push(wall(3.6, 0.3, 3.6, 1.8, 0.6, 0.0, 2.0, SOFT));
    full.push(wall(0.6, 0.4, 0.6, 2.4, 0.9, 0.0, 0.9, SOFT));
    let furnished = look(&Scene::new(full, Vec::new(), -1.0, GRASS), [1.6, 2.25, 1.6], 600, 600);
    t.check("rooms: furniture makes it ring clearly shorter", furnished.long < small.long * 0.8, &format!("{:.3} {:.3}", furnished.long, small.long));

    let empty = Scene::new(Vec::new(), Vec::new(), 0.0, GRASS);
    let a = look(&empty, [0.0, 0.0, 1.7], 600, 600);
    t.check("open field: hardly anything comes back", a.count == 0 && a.rest < 0.01 && a.open > 0.5 && a.long < 0.2, &told(&a));
}

// Rooms side by side, each 4 m along x and 5 m along y, from x = -4 on; in each wall between two a doorway from y = 1 to 2.
fn row(rooms: usize, stuff: u8) -> (Vec<Wall>, Vec<Opening>) {
    let end = -4.0 + 4.0 * rooms as f32;
    let mut walls = vec![wall(-4.0, 0.0, end, 0.0, 0.2, 0.0, 2.6, BRICK), wall(-4.0, 5.0, end, 5.0, 0.2, 0.0, 2.6, BRICK), wall(-4.0, 0.0, -4.0, 5.0, 0.2, 0.0, 2.6, BRICK), wall(end, 0.0, end, 5.0, 0.2, 0.0, 2.6, BRICK)];
    let mut openings = Vec::new();
    for i in 1..rooms {
        let x = -4.0 + 4.0 * i as f32;
        walls.push(wall(x, 0.0, x, 1.0, 0.2, 0.0, 2.6, stuff));
        walls.push(wall(x, 2.0, x, 5.0, 0.2, 0.0, 2.6, stuff));
        walls.push(wall(x, 1.0, x, 2.0, 0.2, 2.1, 2.6, stuff));
        openings.push(open_at(x, 1.5, 1.05));
    }
    (walls, openings)
}

fn way(walls: Vec<Wall>, openings: Vec<Opening>, ear: [f32; 3], source: [f32; 3]) -> Way {
    let scene = Scene::new(walls, openings, 0.0, GRASS);
    Ways::new(&scene).find(&scene, ear, source)
}

fn ways(t: &mut Tally) {
    let (walls, openings) = row(2, BRICK);
    let (ear, source, door) = ([-2.0, 3.5, 1.5], [2.0, 3.5, 1.5], [0.0, 1.5, 1.05]);
    let open = way(walls.clone(), openings.clone(), ear, source);
    let by_hand = dist(ear, door) + dist(door, source);
    t.check("way: through an open door, heard from the doorway", !open.direct && towards(ear, door, open.from), &shown(&open));
    t.check("way: as long as measured by hand", (open.long - by_hand).abs() < 0.01 && open.gain < 1.0 && open.hz < 18000.0, &format!("{} for {:.3}", shown(&open), by_hand));
    let mut shut_walls = walls.clone();
    shut_walls.push(wall(0.0, 1.0, 0.0, 2.0, 0.04, 0.0, 2.1, WOOD));
    let shut = way(shut_walls, openings.clone(), ear, source);
    t.check("way: with the door shut, through the wall, from the source's side", !shut.direct && towards(ear, source, shut.from) && (shut.long - 4.0).abs() < 0.01, &shown(&shut));
    t.check("way: and duller and fainter than by the open door", shut.hz < open.hz && shut.gain / shut.long < open.gain / open.long, &format!("{} / {}", shown(&shut), shown(&open)));

    let same = way(walls.clone(), openings.clone(), ear, [-3.0, 1.0, 1.5]);
    t.check("way: nothing between: straight", same.direct && same.gain == 1.0 && towards(ear, [-3.0, 1.0, 1.5], same.from), &shown(&same));

    let sofa = vec![wall(-2.0, 1.0, -2.0, 4.0, 0.8, 0.0, 2.0, SOFT)];
    let past = way(sofa, Vec::new(), [-3.5, 2.5, 1.0], [-0.5, 2.5, 1.0]);
    t.check("way: furniture between: still straight", past.direct && past.gain == 1.0, &shown(&past));

    let house = vec![wall(0.0, 0.15, 10.0, 0.15, 0.3, 0.0, 5.0, BRICK), wall(0.0, 7.85, 10.0, 7.85, 0.3, 0.0, 5.0, BRICK), wall(0.15, 0.0, 0.15, 8.0, 0.3, 0.0, 5.0, BRICK), wall(9.85, 0.0, 9.85, 8.0, 0.3, 0.0, 5.0, BRICK)];
    let corners = vec![open_at(-0.3, -0.3, 1.7), open_at(10.3, -0.3, 1.7), open_at(10.3, 8.3, 1.7), open_at(-0.3, 8.3, 1.7)];
    let (ear, source, c) = ([5.0, -3.0, 1.7], [13.0, 4.0, 1.7], [10.3, -0.3, 1.7]);
    let round = way(house.clone(), corners.clone(), ear, source);
    t.check("way: round the corner of a house", towards(ear, c, round.from) && (round.long - dist(ear, c) - dist(c, source)).abs() < 0.01, &shown(&round));
    let behind = way(house, corners, [5.0, -3.0, 1.7], [5.0, 11.0, 1.7]);
    let by_hand = dist([5.0, -3.0, 1.7], [-0.3, -0.3, 1.7]) + 8.6 + dist([-0.3, 8.3, 1.7], [5.0, 11.0, 1.7]);
    t.check("way: round two corners to the far side", (behind.long - by_hand).abs() < 0.01 && !behind.direct, &format!("{} for {:.3}", shown(&behind), by_hand));

    let (walls, openings) = row(3, BRICK);
    let (ear, source) = ([-2.0, 3.5, 1.5], [6.0, 3.5, 1.5]);
    let two = way(walls.clone(), openings, ear, source);
    let (first, second) = ([0.0, 1.5, 1.05], [4.0, 1.5, 1.05]);
    let by_hand = dist(ear, first) + dist(first, second) + dist(second, source);
    t.check("way: two doorways in a row", towards(ear, first, two.from) && (two.long - by_hand).abs() < 0.01, &format!("{} for {:.3}", shown(&two), by_hand));
    let none = way(walls, Vec::new(), ear, source);
    t.check("way: no opening at all: through the walls", !none.direct && towards(ear, source, none.from) && (none.gain - 0.0144).abs() < 0.001 && none.hz == 500.0, &shown(&none));
}

fn odd(t: &mut Tally) {
    let (walls, openings) = row(3, PLASTER);
    let scene = Scene::new(walls.clone(), openings.clone(), 0.0, WOOD);
    let ear = [-2.0, 3.5, 1.5];
    let a = look(&scene, ear, 600, 7);
    let b = look(&scene, ear, 600, 500);
    t.check("same answer 7 rays at a time as 500", bits(&a) == bits(&b) && a.count > 0, &format!("{}\n{}", told(&a), told(&b)));
    let mut tracer = Tracer::new(100);
    tracer.begin(ear);
    while !tracer.step(&scene, 100) {}
    let before = bits(&tracer.answer());
    tracer.begin([2.0, 1.0, 1.5]);
    let done = tracer.step(&scene, 10);
    t.check("the last answer stands while the next look is under way", !done && bits(&tracer.answer()) == before, "");

    let nan = f32::NAN;
    let mut bad = walls.clone();
    bad.push(Wall { x: 1.0, y: 1.0, ux: 0.0, uy: 0.0, hu: 0.0, hv: 0.0, z0: 0.0, z1: 0.0, stuff: 200 });
    bad.push(Wall { x: nan, y: 1.0, ux: 1.0, uy: 0.0, hu: 1.0, hv: 1.0, z0: 0.0, z1: 2.0, stuff: BRICK });
    bad.push(Wall { x: 1.0e30, y: 0.0, ux: 1.0, uy: 0.0, hu: 1.0e30, hv: 1.0, z0: 0.0, z1: 2.0, stuff: BRICK });
    bad.push(wall(-3.0, 3.0, -1.0, 3.0, 0.5, 0.0, 2.6, 99));
    let mut holes = openings;
    holes.push(open_at(nan, 0.0, 0.0));
    let scene = Scene::new(bad, holes, 0.0, 250);
    let mut ok = true;
    for ear in [[nan, 0.0, 0.0], [-2.0, 3.0, 1.5], [1.0e30, 0.0, 0.0], [0.0, 0.0, 0.0]] {
        ok = ok && sound(&look(&scene, ear, 50, 9));
    }
    let mut ways = Ways::new(&scene);
    for (a, b) in [([nan, 0.0, 0.0], [1.0, 1.0, 1.0]), ([-2.0, 3.0, 1.5], [6.0, 3.0, 1.5]), ([1.0, 1.0, 1.0], [1.0, 1.0, 1.0])] {
        ok = ok && sound_way(&ways.find(&scene, a, b));
    }
    ok = ok && scene.hit([nan, 0.0, 0.0], [1.0, 0.0, 0.0], 10.0).is_none() && scene.hit([0.0, 0.0, 1.0], [nan, 0.0, 0.0], 10.0).is_none();
    ok = ok && !scene.blocked([nan, 0.0, 0.0], [1.0, 0.0, 0.0]) && scene.through([0.0, 0.0, 0.0], [nan, 0.0, 0.0]).0 == 1.0;
    ok = ok && sound(&look(&Scene::new(Vec::new(), Vec::new(), nan, GRASS), [0.0, 0.0, 1.0], 0, 1)) && sound(&Tracer::new(0).answer());
    t.check("odd input gives numbers", ok, "");
}

// How long the work takes here, among so many walls within 180 m; and the worst of it, packed close with the ear shut in a room, where no ray gets away.
fn times() {
    for (count, spread, indoors) in [(40usize, 150.0, false), (200, 150.0, false), (800, 150.0, false), (500, 40.0, false), (500, 150.0, true)] {
        let mut seed = 11u32;
        let mut walls = heap(count, spread, &mut seed);
        if indoors {
            // Round the places the ear is put below.
            for mut w in room(30.0, 20.0, 4.0, PLASTER, WOOD, false) {
                w.x -= 5.0;
                w.y -= 5.0;
                walls.push(w);
            }
        }
        let mut openings = Vec::new();
        for i in 0..count.min(300) {
            let w = walls[i];
            openings.push(open_at(w.x - w.ux * (w.hu + 0.3), w.y - w.uy * (w.hu + 0.3), 1.5));
        }
        let start = Instant::now();
        let scene = Scene::new(walls, openings, 0.0, GRASS);
        let made = start.elapsed().as_secs_f64();
        let mut dirs = Vec::new();
        for _ in 0..1000 {
            let d = [next(&mut seed) - 0.5, next(&mut seed) - 0.5, (next(&mut seed) - 0.5) * 0.6];
            let len = dist([0.0; 3], d).max(0.001);
            dirs.push(([(next(&mut seed) - 0.5) * 100.0, (next(&mut seed) - 0.5) * 100.0, 1.7], [d[0] / len, d[1] / len, d[2] / len]));
        }
        let start = Instant::now();
        let mut met = 0u32;
        for _ in 0..300 {
            for (o, d) in &dirs {
                if std::hint::black_box(scene.hit(*o, *d, 180.0)).is_some() {
                    met += 1;
                }
            }
        }
        let hit = start.elapsed().as_secs_f64() / 300000.0;
        let start = Instant::now();
        let mut tracer = Tracer::new(600);
        for i in 0..20 {
            tracer.begin([i as f32, 0.5 * i as f32, 1.7]);
            while !tracer.step(&scene, 60) {}
        }
        let looked = start.elapsed().as_secs_f64() / 20.0;
        let start = Instant::now();
        let mut ways = Ways::new(&scene);
        let mut walled = 0u32;
        let first = ways.find(&scene, [0.0, 0.0, 1.7], [60.0, 40.0, 1.7]);
        let cold = start.elapsed().as_secs_f64();
        let start = Instant::now();
        for i in 0..200 {
            let w = ways.find(&scene, [(i % 7) as f32, (i % 5) as f32, 1.7], [60.0, 40.0 - (i % 11) as f32, 1.7]);
            if !w.direct {
                walled += 1;
            }
        }
        let found = start.elapsed().as_secs_f64() / 200.0;
        std::hint::black_box((first.long, met));
        let kind = if indoors { ", ear in a closed room" } else if spread < 100.0 { ", packed within 40 m" } else { "" };
        println!("time: {} walls{}: scene {:.2} ms, hit {:.3} us, look of 600 rays {:.2} ms, first find {:.2} ms, find {:.1} us ({} of 200 walled off)", count, kind, made * 1e3, hit * 1e6, looked * 1e3, cold * 1e3, found * 1e6, walled);
    }
}

// Every number of a few looks and ways folded into one, for comparing builds: the lines above carry none.
fn fold() {
    let mut seed = 5u32;
    let mut h = 0x811c_9dc5u32;
    let mut add = |v: u32| h = (h ^ v).wrapping_mul(0x0100_0193);
    for k in 0..6 {
        let mut walls = heap(300, 30.0 + 20.0 * k as f32, &mut seed);
        for i in 0..walls.len() {
            walls[i].stuff = (i % 8) as u8;
        }
        if k % 2 == 1 {
            walls.extend(room(12.0, 9.0, 3.0, PLASTER, WOOD, true));
        }
        let mut openings = Vec::new();
        for i in 0..40 {
            let w = walls[i];
            openings.push(open_at(w.x - w.ux * (w.hu + 0.3), w.y - w.uy * (w.hu + 0.3), 1.5));
        }
        let scene = Scene::new(walls, openings, 0.0, GRASS);
        let mut ways = Ways::new(&scene);
        for i in 0..4 {
            let ear = [2.0 + i as f32, 3.0, 1.7];
            for v in bits(&look(&scene, ear, 600, 100)) {
                add(v);
            }
            let w = ways.find(&scene, ear, [20.0 - 9.0 * i as f32, 15.0, 1.7]);
            for v in [w.from[0], w.from[1], w.from[2], w.long, w.gain, w.hz] {
                add(v.to_bits());
            }
        }
    }
    println!("bits {:08x}", h);
}

fn main() {
    let mut t = Tally { failed: 0 };
    walls_and_rays(&mut t);
    echoes(&mut t);
    rooms(&mut t);
    ways(&mut t);
    odd(&mut t);
    let asked = std::env::args().nth(1).unwrap_or_default();
    if asked == "time" {
        times();
    }
    if asked == "bits" {
        fold();
    }
    if t.failed == 0 {
        println!("ALL PASS");
    } else {
        println!("{} FAILED", t.failed);
        std::process::exit(1);
    }
}
