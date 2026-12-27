// Houses that come down, as they are drawn (worldlib's ruindraw.rs): ten houses of different kinds are taken to pieces. As they lie no piece hovers
// over the heap or the ground, none lies far from where the house stood or sticks up high out of the heap; what is drawn at the end of the fall is the
// same every time; and the cracks of a house that is about to give way grow.

use fang::batch::Batch;
use worldlib::game::Game;
use worldlib::ruindraw;
use worldlib::ruins::{stuff_of, Ruin};
use worldlib::things;
use worldlib::town::HouseSpec;

use crate::harness::Check;

const TOWN: (f64, f64) = (1614720.0, -275520.0);

// What a batch is, for telling two apart.
fn sum(b: &Batch) -> u64 {
    let mut s = 0u64;
    for p in b.positions.iter() {
        for v in [p.x, p.y, p.z] {
            s = s.wrapping_mul(0x0100_0000_01b3) ^ (v.to_bits() as u64);
        }
    }
    s
}

// Ten houses round the town, no two of one kind (walls, storeys, roof) until the kinds run out.
fn houses(g: &mut Game) -> Vec<HouseSpec> {
    let all = things::house_specs_near(&mut g.world, TOWN.0, TOWN.1, 3000.0);
    let mut out: Vec<HouseSpec> = Vec::new();
    let mut kinds: Vec<(u8, i32, bool, u8)> = Vec::new();
    for again in 0..2 {
        for h in all.iter() {
            let s = h.0;
            let stuff = match stuff_of(&s) {
                Some(k) => k,
                None => continue,
            };
            let kind = (stuff, s.storeys, s.pitched, s.civic);
            if out.len() < 10 && !out.iter().any(|o| o.lcx == s.lcx && o.lcy == s.lcy) && (again == 1 || !kinds.contains(&kind)) {
                kinds.push(kind);
                out.push(s);
            }
        }
    }
    out
}

fn drawn(b: &ruindraw::Broken, r: &Ruin) -> Batch {
    let mut out = Batch::new();
    b.draw(r, r.x, r.y, &mut out);
    b.small(r, r.x, r.y, &mut out);
    out
}

pub fn run(c: &mut Check) {
    let mut g = Game::with_options(6, true, true, true);
    let list = houses(&mut g);
    c.line(list.len() == 10, "ten houses to bring down");
    let (mut hover, mut outside, mut over) = (f32::MIN, 0.0f32, f32::MIN);
    let (mut same, mut whole, mut cracked, mut sliced) = (true, true, true, true);
    for n in 0..list.len() {
        let s = list[n];
        let mut lines = [0usize; 2];
        for k in 0..2 {
            let mut b = Batch::new();
            ruindraw::cracks(&s, &Vec::new(), &Vec::new(), if k == 0 { 0.3 } else { 1.0 }, &mut b);
            lines[k] = b.triangle_count();
        }
        cracked = cracked && lines[0] > 0 && lines[1] > lines[0];
        if !g.world.raze(&s, (s.lcx, s.lcy)) {
            whole = false;
            continue;
        }
        let at = g.world.ruins.list.len() - 1;
        let mut r = g.world.ruins.list.remove(at);
        r.age = survival::collapse::TAKES;
        let b = ruindraw::break_up(&mut g.world, &r);
        let again = ruindraw::break_up(&mut g.world, &r);
        let (h, o, v) = b.lies_how(&mut g.world, &r);
        let pic = drawn(&b, &r);
        // as the game cuts it while it cracks: a slice at a time
        let mut slow = ruindraw::begin(&r);
        let mut slices = 0;
        while !slow.step(&mut g.world, &r) {
            slices += 1;
        }
        sliced = sliced && slices > 8 && sum(&pic) == sum(&drawn(&slow, &r));
        same = same && sum(&pic) == sum(&drawn(&again, &r));
        whole = whole && b.pieces() > 40;
        hover = hover.max(h);
        outside = outside.max(o);
        over = over.max(v);
        println!(
            "      house {}: walls {} storeys {} roof {} civic {}, {}x{}: {} pieces, {} triangles as they lie",
            n, r.stuff, s.storeys, if s.pitched { "pitched" } else { "flat" }, s.civic, s.w as i32, s.d as i32, b.pieces(), pic.triangle_count()
        );
        g.world.ruins.list.push(r);
    }
    c.line(whole, "each comes down in more than 40 pieces");
    println!("      lowest corner over what is under it {}, farthest from the walls {}, highest over the heap {}", hover, outside, over);
    c.line(hover <= 0.0, "no piece hovers");
    c.line(outside <= 130.0, "none lies farther than 130 from where the house stood");
    c.line(over <= 90.0, "none sticks up more than 90 over the heap");
    c.line(same, "the same house lies the same way every time");
    c.line(sliced, "cut a slice at a time it is the same heap");
    c.line(cracked, "cracks grow with what a house has lost");
    // the software renderer's list: a mesh for each that lies within 300 m, none from farther
    for r in g.world.ruins.list.iter_mut() {
        r.age = survival::collapse::TAKES;
    }
    let (x, y) = (g.world.ruins.list[0].x, g.world.ruins.list[0].y);
    let mut plain = ruindraw::Plain::new();
    let here = plain.list(&mut g.world, x, y, x, y).len();
    let away = plain.list(&mut g.world, x + 40000.0, y, x, y).len();
    c.line(here > 0 && away == 0, "the software renderer is given the rubble near by, and none from far off");
}
