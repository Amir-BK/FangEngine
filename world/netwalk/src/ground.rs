// ground - what lies on the ground, and what becomes as it was, for netwalk. A stack that one drops is there for all, whoever reaches for it first has it, and
// nothing is ever there twice or not at all. And nothing comes back where somebody is; once they have been away for long enough all of it does.

use survival::bag::Cell;
use worldlib::led::Wish;
use worldlib::shelves::Stocks;
use worldlib::world::World;

use crate::loot::{first_thing, free_cell, go, have, want};
use crate::{bag_of, houses_near, open_all, put_back, way, Check, Client, Stage3, Task, PLAYERS, SPOTS};

const NEAR: i32 = 5; // chunks: the server leaves a door as it is while somebody is so near (areas/src/resets.rt)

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

fn drop_it(s: &mut Stage3, k: usize, from: Cell) {
    s.clients[k].led.wishes.push(Wish::Drop { from: from });
}

// After the cupboard: the two who stand at it and have what was in it.
pub fn share(s: &mut Stage3, check: &mut Check, inside: &[usize]) {
    let (a, b) = (inside[0], inside[1]);
    let one = if first_thing(s, a).is_some() { a } else { b };
    let stack = match first_thing(s, one) {
        Some(e) => e,
        None => return check.line(false, "one of them has something to drop"),
    };
    let all = in_all(s, &[a, b]);
    let was = bag_of(&s.clients[one]);
    let empty = free_cell(&s.clients[one].led.bag.list, &stack).map_or(Cell::new(200, 0, 0), |c| c.0);
    drop_it(s, one, empty);
    drop_it(s, one, Cell::new(200, 0, 0));
    s.clients[one].led.wishes.push(Wish::Pick { id: 1, to: None });
    s.run(1.0, false);
    check.line(bag_of(&s.clients[one]) == was && lying_of(&s.clients[one]).is_empty(), "an empty cell is not dropped, and what is not there is not picked up");

    drop_it(s, one, Cell::of(&stack));
    let near: Vec<usize> = inside.to_vec();
    // (that it lies there and that it is out of the bag are two messages)
    let seen = s.until(3.0, |s| near.iter().all(|&k| s.clients[k].led.shelves.lying.len() == 1) && s.clients[one].led.bag.get(Cell::of(&stack)).is_none());
    let there = lying_of(&s.clients[one]);
    let (id, far) = match s.clients[one].led.shelves.lying.first() {
        Some(l) => { let p = s.clients[one].place(); (l.id, (l.x - p[0]).hypot(l.y - p[1])) }
        None => (0, 1.0e9),
    };
    let whole = s.clients[one].led.shelves.lying.first().map_or(false, |l| l.stack.item == stack.item && l.stack.count == stack.count) && s.clients[one].led.bag.get(Cell::of(&stack)).is_none();
    check.line(seen && whole && far < 30.0 && near.iter().all(|&k| lying_of(&s.clients[k]) == there), &format!("what one drops ({} of item {}) lies by its feet for all {} there", stack.count, stack.item, near.len()));
    if !(seen && whole && far < 30.0) {
        println!("     {:.2} m off; {}", far * 0.03, near.iter().map(|&k| format!("P{} has {}; lying {}", k, bag_of(&s.clients[k]), lying_of(&s.clients[k]))).collect::<Vec<_>>().join(" | "));
    }

    let outside = PLAYERS - 1;
    let had = have(s, &[outside]);
    s.clients[outside].led.wishes.push(Wish::Pick { id: id, to: None });
    s.run(1.0, false);
    check.line(have(s, &[outside]) == had && lying_of(&s.clients[one]) == there, "somebody who is not there cannot pick it up");
    for k in [a, b] {
        s.clients[k].led.wishes.push(Wish::Pick { id: id, to: None });
    }
    s.run(1.2, false);
    check.line(in_all(s, &[a, b]) == all && near.iter().all(|&k| s.clients[k].led.shelves.lying.is_empty()), "both reach for it at once: one of them has it, and it is gone for all");

    // all of it down and up again, one of the two dropping while the other picks up
    let mut moves = 0;
    for round in 0..3 {
        for k in [a, b] {
            while let Some(e) = first_thing(s, k) {
                drop_it(s, k, Cell::of(&e));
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
                s.clients[k].led.wishes.push(Wish::Pick { id: *id, to: None });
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
    let one = if first_thing(s, a).is_some() { a } else { b };
    if let Some(e) = first_thing(s, one) {
        drop_it(s, one, Cell::of(&e));
    }
    s.run(1.0, false);
    let there = lying_of(&s.clients[one]);
    check.line(!there.is_empty() && in_all(s, &[a, b]) == all && near.iter().all(|&k| lying_of(&s.clients[k]) == there), "and one thing is left lying");
}

// What the server says of the house, the doors and the thing to one who has just joined.
struct Touched {
    seed: u32,
    marks: Vec<(u64, u16)>,
    open: bool,
    lies: bool,
}

fn chunk(v: f64) -> i32 {
    (v / 1000.0).floor() as i32
}

// netwalk again URL WORD, on a server with `--sooner 540`: loot 5 s, doors 13.3 s, things 3.3 s. Two and a half minutes, most of it on foot: C stays on the
// line all the while, and goes farther than anything is told of and back.
pub fn again(world: World, stamp: u32, url: &str, word: &str) {
    let mut check = Check::new();
    let mut s = Stage3::new(world, 20.0, 5.0);
    let give_up = |check: &mut Check, what: &str| {
        check.line(false, what);
        std::process::exit(1);
    };
    s.clients.push(Client::new(url, "A", word, Vec::new(), stamp));
    s.until(20.0, |s| s.clients[0].here());
    s.clients.push(Client::new(url, "C", word, Vec::new(), stamp));
    if !s.until(20.0, |s| s.clients[1].here()) {
        give_up(&mut check, "two players are let in");
    }
    s.run(0.5, false);
    // ---- both into a house
    let (p, q) = (s.clients[0].place(), s.clients[1].place());
    s.settle_round(p[0], p[1], 6);
    open_all(&mut s.world);
    let mut ways = None;
    'houses: for h in houses_near(&s.world, p).iter().take(12) {
        for d in SPOTS {
            let to = (h.1 + d.0, h.2 + d.1);
            if let (Some(v), Some(w)) = (way(&s.world, p, to), way(&s.world, q, to)) {
                ways = Some((h.1, h.2, v, w));
                break 'houses;
            }
        }
    }
    s.world.reset_doors();
    let (hx, hy) = match ways {
        Some((x, y, v, w)) => {
            s.clients[0].way = v;
            s.clients[1].way = w;
            (x, y)
        }
        None => return give_up(&mut check, "a house that both have a way into"),
    };
    let away = |p: [f64; 3]| (chunk(p[0]) - chunk(hx)).abs().max((chunk(p[1]) - chunk(hy)).abs());
    s.last = s.now();
    for c in s.clients.iter_mut() {
        c.task = Task::Follow;
    }
    s.until(40.0, |s| s.clients.iter().all(|c| c.way.len() < 2 && c.led.shown().speed < 1.0));
    s.until(6.0, |s| s.clients.iter().all(|c| c.led.shelves.houses.iter().any(|h| c.led.shelves.known(h.lot()).is_some())));

    // ---- A opens a cupboard there, takes a thing, and drops it
    let p = s.clients[0].place();
    let mut lots: Vec<(f64, (u64, u64))> = s.clients[0].led.shelves.houses.iter().map(|h| h.lot()).map(|l| ((f64::from_bits(l.0) - p[0]).hypot(f64::from_bits(l.1) - p[1]), l)).collect();
    lots.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let mut stocks = Stocks::new();
    let mut been = Vec::new();
    let mut found = None;
    for (_, l) in lots.into_iter().take(6) {
        if let Some((seed, _)) = s.clients[0].led.shelves.known(l) {
            if let Some(f) = go(&mut s, &mut stocks, l, seed, (0, 1), &mut been) {
                found = Some((l, seed, f));
                break;
            }
        }
    }
    let (lot, seed, (id, front, _)) = match found {
        Some(f) => f,
        // (tools/check-together.sh knows these words: what lies where is by chance)
        None => return give_up(&mut check, "a cupboard with something in it that both have a way to"),
    };
    want(&mut s, 0, lot, front, 1);
    s.run(0.6, false);
    want(&mut s, 0, lot, id, 1);
    s.until(3.0, |s| first_thing(s, 0).is_some());
    if let Some(e) = first_thing(&s, 0) {
        drop_it(&mut s, 0, Cell::of(&e));
    }
    let known = |s: &Stage3, k: usize| s.clients[k].led.shelves.known(lot);
    let lie = |s: &Stage3, k: usize| s.clients[k].led.shelves.lying.len();
    s.until(3.0, |s| lie(s, 0) == 1 && lie(s, 1) == 1);
    let since = s.now();
    let both = known(&s, 0) == known(&s, 1) && known(&s, 0).map_or(false, |k| k.0 == seed && k.1.len() == 2);
    check.line(both && lie(&s, 0) == 1 && lying_of(&s.clients[0]) == lying_of(&s.clients[1]), "a cupboard stands open, what was in it lies on the ground, and two know of it");
    s.clients[0].task = Task::Stand;

    // ---- C goes a long way off: to the nearest of some places 14 chunks from the house
    let q = s.clients[1].place();
    s.settle_round(hx, hy, 15);
    let shut = open_all(&mut s.world);
    let mut places: Vec<(f64, f64, f64)> = Vec::new();
    for k in 0..48 {
        let a = (k as f64) * std::f64::consts::PI / 24.0;
        let r = 14000.0 / a.cos().abs().max(a.sin().abs());
        let (x, y) = (hx + r * a.cos(), hy + r * a.sin());
        if s.world.water_over(x, y) <= 0.0 {
            places.push(((x - q[0]).hypot(y - q[1]), x, y));
        }
    }
    places.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let out = places.iter().take(10).find_map(|t| way(&s.world, q, (t.1, t.2)));
    put_back(&mut s.world, shut);
    let out = match out {
        Some(w) => w,
        None => return give_up(&mut check, "a way for one of them to go far off"),
    };
    s.last = s.now();
    s.clients[1].way = out.clone();
    s.clients[1].task = Task::Follow;
    let left = s.until(60.0, |s| lie(s, 1) == 0);
    s.clients[1].task = Task::Stand;
    let c = away(s.clients[1].place());
    check.line(left && lie(&s, 0) == 1 && c > 8 && known(&s, 1).is_none(), &format!("one goes {} chunks off, and there it knows neither of the thing nor of the house any more; the other does", c));

    // ---- as long as A stands there, longer than all three times, nothing comes back. It asks as one who has just joined: the server says it all again
    // (doors that were opened on the way and are far from it may be shut again by then)
    let by = |lot: (u64, u64), p: [f64; 3]| (chunk(p[0]) - chunk(f64::from_bits(lot.0))).abs().max((chunk(p[1]) - chunk(f64::from_bits(lot.1))).abs()) <= NEAR;
    let p = s.clients[0].place();
    let doors: Vec<(u64, u64, usize)> = s.world.doors.list.iter().filter(|d| d.open && by((d.lot_x.to_bits(), d.lot_y.to_bits()), p)).map(|d| (d.lot_x.to_bits(), d.lot_y.to_bits(), d.n)).collect();
    let look = |s: &mut Stage3| -> Touched {
        s.clients[0].cut();
        let me = s.clients[0].session.player.clone();
        let other = Client::new(url, "A", word, me.key, stamp);
        s.clients[0].socket = other.socket;
        s.clients[0].session = other.session;
        s.until(10.0, |s| s.clients[0].here() && known(s, 0).is_some());
        s.run(1.5, false);
        let (seed, marks) = known(s, 0).unwrap_or((0, Vec::new()));
        let open = doors.iter().all(|n| s.world.doors.list.iter().any(|d| d.open && (d.lot_x.to_bits(), d.lot_y.to_bits(), d.n) == *n));
        Touched { seed: seed, marks: marks, open: open, lies: lie(s, 0) == 1 }
    };
    while s.now() < since + 16.0 {
        s.frame(false);
    }
    let t = look(&mut s);
    check.line(t.seed == seed && t.marks.len() == 2, &format!("{:.0} s later the house is as it was left, for one stands in it", s.now() - since));
    check.line(doors.len() > 0 && t.open && t.lies, &format!("{} doors are open, and the thing lies there", doors.len()));

    // ---- C comes nearer, until it hears of the thing again; and stays out of what keeps things as they are
    let there = out.len() - s.clients[1].way.len();
    s.clients[1].way = out.iter().take(there).rev().cloned().collect();
    s.clients[1].task = Task::Follow;
    let told = s.until(60.0, |s| lie(s, 1) == 1);
    let here = s.clients[1].way.len(); // so many points from the house
    let c = away(s.clients[1].place());
    check.line(told && c > 4 && lying_of(&s.clients[0]) == lying_of(&s.clients[1]), &format!("on its way back, {} chunks off, it hears of the thing again", c));
    s.clients[1].way = out.iter().skip(here).cloned().collect();
    s.until(20.0, |s| away(s.clients[1].place()) >= 7);
    let stops = out.len() - s.clients[1].way.len();
    s.clients[1].task = Task::Stand;

    // ---- A goes, and its figure 15 s later
    s.clients[0].cut();
    let told = s.clients[1].session.doors;
    // (those that C stands near stay open)
    let p = s.clients[1].place();
    let (stay, go): (Vec<_>, Vec<_>) = doors.iter().cloned().partition(|n| by((n.0, n.1), p));
    let is_open = |s: &Stage3, n: &(u64, u64, usize)| s.world.doors.list.iter().any(|d| d.open && (d.lot_x.to_bits(), d.lot_y.to_bits(), d.n) == *n);
    let all_shut = |s: &Stage3| go.iter().all(|n| !is_open(s, n));
    s.run(12.0, false);
    check.line(doors.iter().all(|n| is_open(&s, n)) && lie(&s, 1) == 1, "nothing changes while its figure stands on");
    let shut = s.until(12.0, |s| all_shut(s) && lie(s, 1) == 0);
    let c = away(s.clients[1].place());
    check.line(c > 5 && go.len() > 0 && shut && stay.iter().all(|n| is_open(&s, n)) && s.clients[1].session.doors >= told + go.len() as u32, &format!("then the doors are shut again and the thing is gone, and one who is {} chunks off hears of it ({} doors; {} that it is near stay open)", c, go.len(), stay.len()));
    s.run(1.0, false);
    let t = look(&mut s);
    check.line(t.seed != seed && t.seed != 0 && t.marks.is_empty(), "the house is full again, and other things are in it");
    check.line(!t.lies && all_shut(&s), "and for one who joins now the doors are shut, too, and nothing lies there");

    // ---- C goes back to the house, on the line that it has had all the time
    s.clients[1].way = out.iter().take(stops).rev().cloned().collect();
    s.clients[1].task = Task::Follow;
    let there = s.until(60.0, |s| known(s, 1).is_some());
    check.line(there && known(&s, 1) == Some((t.seed, Vec::new())) && lie(&s, 1) == 0, "one who knew it as it was, and has never been off the line, finds it so when it comes back");
    // (a server that stands still for 0.4 s lets go of inputs, as it should, and that puts one back: nothing to do with what is looked at here)
    let let_go: u32 = s.clients.iter().map(|c| c.let_go).sum();
    let wrong = s.clients.iter().map(|c| c.led.corrected).sum::<u32>() - let_go;
    check.line(wrong == 0, &format!("nobody was put elsewhere by any of it ({}; {} times because the server had stood still)", wrong, let_go));
    for f in s.clients.iter().flat_map(|c| c.fixes.iter()) {
        println!("     {}", f);
    }
    if check.failures == 0 {
        println!("ALL PASS");
    } else {
        std::process::exit(1);
    }
}
