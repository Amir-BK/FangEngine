// ground - what lies on the ground, and what becomes as it was, for netwalk. A stack that one drops is there for all, whoever reaches for it first has it, and
// nothing is ever there twice or not at all. And nothing comes back where somebody is; once they have been away for long enough all of it does.

use survival::bag::Stack;
use worldlib::led::Wish;
use worldlib::shelves::Stocks;
use worldlib::world::World;

use crate::loot::{go, have, want};
use crate::{bag_of, houses_near, open_all, way, Check, Client, Stage3, Task, PLAYERS, SPOTS};

// All that a client knows to lie there, in words, to compare.
pub fn lying_of(c: &Client) -> String {
    let mut v: Vec<String> = c.led.shelves.lying.iter().map(|l| format!("{}:{}x{}@{},{},{}", l.id, l.stack.item, l.stack.count, l.x, l.y, l.z)).collect();
    v.sort();
    v.join(" ")
}

// Every item that they have and that lies there as the first of them knows it.
fn in_all(s: &Stage3, who: &[usize]) -> Vec<u32> {
    let mut n = have(s, who);
    for l in s.clients[who[0]].led.shelves.lying.iter() {
        n[l.stack.item as usize] += l.stack.count as u32;
    }
    n
}

fn first_stack(s: &Stage3, k: usize) -> Option<(usize, Stack)> {
    s.clients[k].led.bag.slots.iter().enumerate().find_map(|(i, p)| p.map(|p| (i, p)))
}

fn drop_it(s: &mut Stage3, k: usize, from: usize) {
    s.clients[k].led.wishes.push(Wish::Drop { from: from as u8 });
}

// After the cupboard: the two who stand at it and have what was in it.
pub fn share(s: &mut Stage3, check: &mut Check, inside: &[usize]) {
    let (a, b) = (inside[0], inside[1]);
    let one = if first_stack(s, a).is_some() { a } else { b };
    let (slot, stack) = match first_stack(s, one) {
        Some(f) => f,
        None => return check.line(false, "one of them has something to drop"),
    };
    let all = in_all(s, &[a, b]);
    let was = bag_of(&s.clients[one]);
    let empty = s.clients[one].led.bag.slots.iter().position(|p| p.is_none()).unwrap_or(200);
    drop_it(s, one, empty);
    drop_it(s, one, 200);
    s.clients[one].led.wishes.push(Wish::Pick { id: 1 });
    s.run(1.0, false);
    check.line(bag_of(&s.clients[one]) == was && lying_of(&s.clients[one]).is_empty(), "an empty pocket is not dropped, and what is not there is not picked up");

    drop_it(s, one, slot);
    let near: Vec<usize> = inside.to_vec();
    let seen = s.until(3.0, |s| near.iter().all(|&k| s.clients[k].led.shelves.lying.len() == 1));
    let there = lying_of(&s.clients[one]);
    let (id, far) = match s.clients[one].led.shelves.lying.first() {
        Some(l) => { let p = s.clients[one].place(); (l.id, (l.x - p[0]).hypot(l.y - p[1])) }
        None => (0, 1.0e9),
    };
    let whole = s.clients[one].led.shelves.lying.first().map_or(false, |l| l.stack.item == stack.item && l.stack.count == stack.count) && s.clients[one].led.bag.slot(slot).is_none();
    check.line(seen && whole && far < 30.0 && near.iter().all(|&k| lying_of(&s.clients[k]) == there), &format!("what one drops ({} of item {}) lies by its feet for all {} there", stack.count, stack.item, near.len()));

    let outside = PLAYERS - 1;
    let had = have(s, &[outside]);
    s.clients[outside].led.wishes.push(Wish::Pick { id: id });
    s.run(1.0, false);
    check.line(have(s, &[outside]) == had && lying_of(&s.clients[one]) == there, "somebody who is not there cannot pick it up");
    for k in [a, b] {
        s.clients[k].led.wishes.push(Wish::Pick { id: id });
    }
    s.run(1.2, false);
    check.line(in_all(s, &[a, b]) == all && near.iter().all(|&k| s.clients[k].led.shelves.lying.is_empty()), "both reach for it at once: one of them has it, and it is gone for all");

    // all of it down and up again, one of the two dropping while the other picks up
    let mut moves = 0;
    for round in 0..3 {
        for k in [a, b] {
            while let Some((i, _)) = first_stack(s, k) {
                drop_it(s, k, i);
                moves += 1;
                s.run(0.5, false);
                if moves > 60 {
                    break;
                }
            }
        }
        let ids: Vec<u32> = s.clients[a].led.shelves.lying.iter().map(|l| l.id).collect();
        for (n, id) in ids.iter().enumerate() {
            for k in [a, b] {
                s.clients[k].led.wishes.push(Wish::Pick { id: *id });
            }
            moves += 1;
            if n % 2 == 1 {
                s.run(0.6, false);
            }
        }
        s.run(1.2, false);
        if round == 0 && !s.clients[a].led.shelves.lying.is_empty() {
            println!("     still there: {}", lying_of(&s.clients[a]));
        }
    }
    check.line(in_all(s, &[a, b]) == all, &format!("{} times down and up again: they have what they had", moves));
    // one thing stays there, for `netwalk back`
    let one = if first_stack(s, a).is_some() { a } else { b };
    if let Some((slot, _)) = first_stack(s, one) {
        drop_it(s, one, slot);
    }
    s.run(1.0, false);
    let there = lying_of(&s.clients[one]);
    check.line(!there.is_empty() && in_all(s, &[a, b]) == all && near.iter().all(|&k| lying_of(&s.clients[k]) == there), "and one thing is left lying");
}

// How a house, a door and a thing are that A has touched: what the server says of them to one who has just joined.
struct Touched {
    seed: u32,
    marks: Vec<(u64, u16)>,
    open: bool,
    lies: bool,
}

// netwalk again URL WORD, on a server with `--sooner 540`: loot 5 s, doors 13.3 s, things 3.3 s. A minute.
pub fn again(world: World, stamp: u32, url: &str, word: &str) {
    let mut check = Check { failures: 0 };
    let mut s = Stage3::new(world, 20.0, 5.0);
    s.clients.push(Client::new(url, "A", word, Vec::new(), stamp));
    s.until(20.0, |s| s.clients[0].here());
    s.clients.push(Client::new(url, "C", word, Vec::new(), stamp));
    if !s.until(20.0, |s| s.clients[1].here()) {
        check.line(false, "two players are let in");
        std::process::exit(1);
    }
    s.run(0.5, false);
    // ---- A goes into the nearest house, and C a long way off
    let p = s.clients[0].place();
    s.settle_round(p[0], p[1], 6);
    open_all(&mut s.world);
    let mut target = None;
    'houses: for h in houses_near(&s.world, p).iter().take(12) {
        for d in SPOTS {
            if let Some(w) = way(&s.world, p, (h.1 + d.0, h.2 + d.1)) {
                target = Some((h.1, h.2));
                s.clients[0].way = w;
                break 'houses;
            }
        }
    }
    s.world.reset_doors();
    let (hx, hy) = match target {
        Some(t) => t,
        None => {
            check.line(false, "a house that one has a way into");
            std::process::exit(1);
        }
    };
    let q = s.clients[1].place();
    s.settle_round(q[0], q[1], 8);
    let away = |x: f64, y: f64| (chunk(x) - chunk(hx)).abs().max((chunk(y) - chunk(hy)).abs());
    // (outdoors all the way, so that it opens no door; to the nearest of some places that are 7 chunks from the house, more than what keeps things as they are)
    let mut places: Vec<(f64, f64, f64)> = Vec::new();
    for k in 0..48 {
        let a = (k as f64) * std::f64::consts::PI / 24.0;
        let r = 8000.0 / a.cos().abs().max(a.sin().abs());
        let (x, y) = (hx + r * a.cos(), hy + r * a.sin());
        if s.world.water_over(x, y) <= 0.0 && away(x, y) >= 7 {
            places.push(((x - q[0]).hypot(y - q[1]), x, y));
        }
    }
    places.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let gone = places.iter().take(10).find_map(|t| way(&s.world, q, (t.1, t.2)));
    let far = gone.is_some();
    if let Some(w) = gone {
        println!("     {} houses' way for A, {:.0} m for C", s.clients[0].way.len(), (w.len() as f64) * 0.35);
        s.clients[1].way = w;
        s.clients[1].task = Task::Follow;
    }
    check.line(far, "one goes into a house, another a long way off");
    s.last = s.now();
    s.clients[0].task = Task::Follow;
    s.until(25.0, |s| s.clients[0].way.len() < 2 && s.clients[0].led.shown().speed < 1.0);
    s.until(6.0, |s| s.clients[0].led.shelves.houses.iter().any(|h| s.clients[0].led.shelves.known(h.lot()).is_some()));

    // ---- it opens a cupboard, takes a thing, and drops it
    let p = s.clients[0].place();
    let mut lots: Vec<(f64, (u64, u64))> = s.clients[0].led.shelves.houses.iter().map(|h| h.lot()).map(|l| ((f64::from_bits(l.0) - p[0]).hypot(f64::from_bits(l.1) - p[1]), l)).collect();
    lots.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let mut stocks = Stocks::new();
    let mut been = Vec::new();
    let mut found = None;
    for (_, l) in lots.into_iter().take(6) {
        if let Some((seed, _)) = s.clients[0].led.shelves.known(l) {
            if let Some(f) = go(&mut s, &mut stocks, l, seed, (0, 0), &mut been) {
                found = Some((l, seed, f));
                break;
            }
        }
    }
    let (lot, seed, (id, front, _)) = match found {
        Some(f) => f,
        None => {
            check.line(false, "a cupboard with something in it that one has a way to");
            std::process::exit(1);
        }
    };
    want(&mut s, 0, lot, front, 1);
    s.run(0.6, false);
    want(&mut s, 0, lot, id, 1);
    s.until(3.0, |s| first_stack(s, 0).is_some());
    if let Some((slot, _)) = first_stack(&s, 0) {
        drop_it(&mut s, 0, slot);
    }
    s.until(3.0, |s| s.clients[0].led.shelves.lying.len() == 1);
    s.clients[0].task = Task::Stand;
    // the doors that it has opened on its way
    let doors: Vec<(u64, u64, usize)> = s.world.doors.list.iter().filter(|d| d.open).map(|d| (d.lot_x.to_bits(), d.lot_y.to_bits(), d.n)).collect();
    let marks = s.clients[0].led.shelves.known(lot).map_or(0, |k| k.1.len());
    check.line(marks == 2 && doors.len() > 0 && s.clients[0].led.shelves.lying.len() == 1, &format!("it leaves {} doors and a cupboard open, and what was in there on the ground", doors.len()));
    if check.failures > 0 {
        std::process::exit(1);
    }

    // ---- as long as it stands there, longer than all three times, nothing comes back. It asks as one who has just joined: the server says it all again
    let look = |s: &mut Stage3| -> Touched {
        s.clients[0].cut();
        let me = s.clients[0].session.player.clone();
        let other = Client::new(url, "A", word, me.key, stamp);
        s.clients[0].socket = other.socket;
        s.clients[0].session = other.session;
        s.until(10.0, |s| s.clients[0].here() && s.clients[0].led.shelves.known(lot).is_some());
        s.run(1.5, false);
        let (seed, marks) = s.clients[0].led.shelves.known(lot).unwrap_or((0, Vec::new()));
        let open = doors.iter().all(|n| s.world.doors.list.iter().any(|d| d.open && (d.lot_x.to_bits(), d.lot_y.to_bits(), d.n) == *n));
        Touched { seed: seed, marks: marks, open: open, lies: s.clients[0].led.shelves.lying.len() == 1 }
    };
    s.run(16.0, false);
    let t = look(&mut s);
    check.line(t.seed == seed && t.marks.len() == 2, "16 s later the house is as it left it, for somebody stands in it");
    check.line(t.open && t.lies, "the doors are open, and the thing lies there");

    // ---- it goes, and its figure 15 s later. C has gone on meanwhile
    s.clients[0].cut();
    let told = s.clients[1].session.doors;
    let all_shut = |s: &Stage3| doors.iter().all(|n| s.world.doors.list.iter().all(|d| !d.open || (d.lot_x.to_bits(), d.lot_y.to_bits(), d.n) != *n));
    s.run(12.0, false);
    let c = s.clients[1].place();
    let off = away(c[0], c[1]);
    check.line(!all_shut(&s), "nor is anything else while its figure stands on");
    let shut = s.until(12.0, |s| all_shut(s));
    check.line(off > 5 && shut && s.clients[1].session.doors >= told + doors.len() as u32, &format!("then the doors are shut again, and one who is {} chunks away hears of it", off));
    s.run(1.0, false);
    let t = look(&mut s);
    check.line(t.seed != seed && t.seed != 0 && t.marks.is_empty(), "the house is full again, and other things are in it");
    check.line(!t.lies, "and what lay on the ground is gone");
    check.line(!t.open, "and the doors are shut for one who comes back");
    let wrong: u32 = s.clients.iter().map(|c| c.led.corrected).sum();
    check.line(wrong == 0, &format!("nobody was put elsewhere by it ({})", wrong));
    if check.failures == 0 {
        println!("ALL PASS");
    } else {
        std::process::exit(1);
    }
}

fn chunk(v: f64) -> i32 {
    (v / 1000.0).floor() as i32
}
