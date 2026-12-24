// loot - two players at one cupboard, for netwalk: what lies behind a shut front is not to be had, what both reach for at once goes to one of them, and
// what is in the bags is what is gone from the house. What lies where is by chance (the server's secret), so the cupboard is looked for.

use worldlib::doorways::DoorLeft;
use worldlib::led::Wish;
use worldlib::shelves::Stocks;

use crate::{open_all, way, Check, Stage3, Task, PLAYERS};

pub type Lot = (u64, u64);

// Every item that they have together.
fn have(s: &Stage3, who: &[usize]) -> Vec<u32> {
    let mut n = vec![0u32; 256];
    for &k in who {
        for p in s.clients[k].led.bag.slots.iter().flatten() {
            n[p.item as usize] += p.count as u32;
        }
    }
    n
}

fn want(s: &mut Stage3, k: usize, lot: Lot, id: u64, want: u8) {
    s.clients[k].led.wishes.push(Wish::Take { lot_x: lot.0, lot_y: lot.1, id: id, want: want });
}

// The house that they are in, once all is done.
pub fn cupboard(s: &mut Stage3, check: &mut Check, inside: &[usize]) -> Option<Lot> {
    if inside.len() < 2 {
        check.line(false, "two players in one house, for the cupboard");
        return None;
    }
    let (a, b) = (inside[0], inside[1]);
    let p = s.clients[a].place();
    let far = |l: Lot| (f64::from_bits(l.0) - p[0]).hypot(f64::from_bits(l.1) - p[1]);
    let known = s.until(6.0, |s| inside.iter().all(|&k| s.clients[k].led.shelves.houses.iter().any(|h| s.clients[k].led.shelves.known(h.lot()).is_some())));
    let mut lots: Vec<Lot> = s.clients[a].led.shelves.houses.iter().map(|h| h.lot()).collect();
    lots.sort_by(|x, y| far(*x).partial_cmp(&far(*y)).unwrap());
    let same = |s: &Stage3, lot: Lot| {
        let one = s.clients[a].led.shelves.known(lot);
        one.is_some() && inside.iter().all(|&k| s.clients[k].led.shelves.known(lot) == one)
    };
    let lot = match lots.first() {
        Some(&l) => l,
        None => {
            check.line(false, "the house has nothing in it");
            return None;
        }
    };
    check.line(known && same(s, lot), &format!("{} players in one house are told the same of it", inside.len()));

    // ---- a thing behind a front that both have a way to
    let (seed, _) = s.clients[a].led.shelves.known(lot)?;
    let mut stocks = Stocks::new();
    let mut near = Vec::new();
    let doors: Vec<_> = {
        let before: Vec<_> = names(s);
        open_all(&mut s.world);
        before
    };
    let mut found = None;
    let h = s.clients[a].led.shelves.houses.iter().find(|h| h.lot() == lot)?;
    for t in h.things.iter() {
        let o = match h.openings.iter().find(|o| t.inside && o.key == t.piece) {
            Some(o) if (o.z - p[2]).abs() < 20.0 => o,
            _ => continue,
        };
        let (x, y, _) = o.handle();
        let to = (x + o.fx * 28.0, y + o.fy * 28.0);
        let reached = stocks.of(&s.world, lot.0, lot.1, seed).map_or(false, |k| k.reaches(&s.world, t.id, to.0, to.1, p[2], &mut near));
        if !reached {
            continue;
        }
        if let (Some(v), Some(w)) = (way(&s.world, s.clients[a].place(), to), way(&s.world, s.clients[b].place(), to)) {
            found = Some((t.id, t.behind()?, t.stack, v, w));
            break;
        }
    }
    for (name, left) in doors.iter() {
        s.world.leave_door(name, left);
    }
    let (id, front, stack, v, w) = match found {
        Some(f) => f,
        None => {
            check.line(false, "a cupboard with something in it that two players have a way to");
            return None;
        }
    };
    s.last = s.now();
    s.clients[a].way = v;
    s.clients[b].way = w;
    for k in [a, b] {
        s.clients[k].shuts = false;
        s.clients[k].mine = None;
        s.clients[k].behind.clear();
        s.clients[k].task = Task::Follow;
    }
    let there = s.until(20.0, |s| [a, b].iter().all(|&k| s.clients[k].way.len() < 2 && s.clients[k].led.shown().speed < 1.0));
    s.run(0.6, false);

    // ---- behind a shut front; then open; then both at once
    want(s, a, lot, id, 1);
    s.run(1.0, false);
    check.line(there && have(s, &[a, b]).iter().all(|n| *n == 0), "what is behind a shut front is not to be had");
    want(s, a, lot, front, 1);
    let open = s.until(3.0, |s| [a, b].iter().all(|&k| s.clients[k].led.shelves.known(lot).map_or(false, |h| h.1.contains(&(front, 1)))));
    check.line(open, "one opens the cupboard, and it stands open for the other");
    let outside = PLAYERS - 1;
    want(s, outside, lot, id, 1);
    s.run(1.0, false);
    check.line(have(s, &[outside]).iter().all(|n| *n == 0), "somebody who is not there gets nothing out of it");
    want(s, a, lot, id, 1);
    want(s, b, lot, id, 1);
    s.run(1.0, false);
    let got = have(s, &[a, b]);
    let whole = got.iter().sum::<u32>() == stack.count as u32 && got[stack.item as usize] == stack.count as u32;
    check.line(whole && same(s, lot), &format!("both reach for the same thing at once ({} of item {}): together they have it once", stack.count, stack.item));

    // ---- all that is in reach of either, both after each of it
    let house = s.clients[a].led.shelves.houses.iter().find(|h| h.lot() == lot)?;
    let ids: Vec<u64> = house.things.iter().filter(|t| t.behind().map_or(true, |f| f == front)).map(|t| t.id).collect();
    let mut asked = 0;
    for k in [a, b] {
        let q = s.clients[k].place();
        for &i in ids.iter() {
            let near_it = stocks.of(&s.world, lot.0, lot.1, seed).map_or(false, |h| h.reaches(&s.world, i, q[0], q[1], q[2], &mut near));
            if near_it && asked < 24 {
                want(s, k, lot, i, 1);
                asked += 1;
                if asked % 3 == 0 {
                    s.run(0.8, false);
                }
            }
        }
    }
    s.run(1.2, false);
    let got = have(s, &[a, b]);
    let mut gone = vec![0u32; 256];
    let marks = s.clients[a].led.shelves.known(lot)?.1;
    for m in marks.iter() {
        if let Some(t) = stocks.of(&s.world, lot.0, lot.1, seed).and_then(|h| h.thing(m.0)) {
            gone[t.stack.item as usize] += m.1 as u32;
        }
    }
    check.line(got == gone && same(s, lot), &format!("{} more wishes: the {} things in their bags are those that are gone from the house", asked, got.iter().sum::<u32>()));

    // ---- a stack into another pocket
    let one = if s.clients[a].led.bag.slots.iter().flatten().count() > 0 { a } else { b };
    let from = s.clients[one].led.bag.slots.iter().position(|p| p.is_some()).unwrap_or(0);
    let was = s.clients[one].led.bag.slot(from).map(|p| (p.item, p.count));
    s.clients[one].led.wishes.push(Wish::Move { from: from as u8, to: 9 });
    s.clients[one].led.wishes.push(Wish::Move { from: 200, to: 3 });
    s.run(0.8, false);
    let bag = &s.clients[one].led.bag;
    let moved = from != 9 && bag.slot(from).is_none() && bag.slot(9).map(|p| (p.item, p.count)) == was;
    check.line(was.is_some() && moved && have(s, &[a, b]) == got, "a stack goes into another pocket, and nothing else changes");
    for k in [a, b] {
        s.clients[k].task = Task::Stand;
    }
    Some(lot)
}

// Every door as it is.
fn names(s: &Stage3) -> Vec<(worldlib::doorways::DoorName, DoorLeft)> {
    let mut v = Vec::new();
    for i in 0..s.world.slots.len() {
        for k in 0..s.world.slots[i].open.len() {
            for n in 0..s.world.slots[i].open[k].doors.len() {
                let at = worldlib::doors::DoorAt { slot: i, house: k, n: n };
                v.push((s.world.door_name(at), s.world.door_left(at)));
            }
        }
    }
    v
}
