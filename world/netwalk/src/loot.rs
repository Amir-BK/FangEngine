// loot - two players at one cupboard, for netwalk: what lies behind a shut front is not to be had, what both reach for at once goes to one of them, and
// what is in the bags is what is gone from the house. What lies where is by chance (the server's secret), so the cupboard is looked for.

use survival::bag::{self, Cell, Entry, Stack, HANDS, INSIDE, LEGS, TOP};
use survival::item;
use worldlib::led::Wish;
use worldlib::shelves::Stocks;

use crate::{open_all, put_back, way, Check, Stage3, Task, PLAYERS};

pub type Lot = (u64, u64);

// The T-shirt and jeans that everybody starts with, where they are worn.
fn start_worn(e: &Entry) -> bool {
    (e.place == TOP && e.item == item::TEE) || (e.place == LEGS && e.item == item::JEANS)
}

// Every item that they have together, beside the clothes of the start.
pub fn have(s: &Stage3, who: &[usize]) -> Vec<u32> {
    let mut n = vec![0u32; 256];
    for &k in who {
        for e in s.clients[k].led.bag.list.iter().filter(|e| !start_worn(e)) {
            n[e.item as usize] += e.count as u32;
        }
    }
    n
}

// The first thing that one has that can be let go of by itself: not the clothes of the start, and nothing with things in it.
pub fn first_thing(s: &Stage3, k: usize) -> Option<Entry> {
    let list = &s.clients[k].led.bag.list;
    list.iter().find(|e| !start_worn(e) && !(e.place < INSIDE && list.iter().any(|f| f.place == INSIDE + e.place))).copied()
}

// An empty cell that the thing `e` of that list would go into: the hands, else one of the jeans; and whether turned.
pub fn free_cell(list: &[Entry], e: &Entry) -> Option<(Cell, bool)> {
    let i = bag::index_in(list, Cell::of(e))?;
    let jeans = (0..8u8).flat_map(|y| (0..8u8).map(move |x| Cell::new(INSIDE + LEGS, x, y)));
    for to in std::iter::once(Cell::on(HANDS)).chain(jeans) {
        for turned in [false, true] {
            if (turned && to.place < INSIDE) || bag::covering(list, to.place, to.x, to.y).is_some() {
                continue;
            }
            let mut copy = list.to_vec();
            if bag::shift(&mut copy, i, e.count, to.place, to.x, to.y, turned) {
                return Some((to, turned));
            }
        }
    }
    None
}

pub fn want(s: &mut Stage3, k: usize, lot: Lot, id: u64, want: u8) {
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

    // ---- a thing behind a front that both have a way to, in this house or in the next one that has any
    let mut stocks = Stocks::new();
    let mut near = Vec::new();
    let mut been: Vec<u64> = Vec::new();
    let mut found = None;
    for l in lots.into_iter().take(6) {
        if let Some((seed, _)) = s.clients[a].led.shelves.known(l) {
            if let Some(f) = go(s, &mut stocks, l, seed, (a, b), &mut been) {
                found = Some((l, seed, f));
                break;
            }
        }
    }
    let (lot, seed, (id, front, stack)) = match found {
        Some(f) => f,
        None => {
            check.line(false, "a cupboard with something in it that two players have a way to");
            return None;
        }
    };
    let same = |s: &Stage3, lot: Lot| s.clients[a].led.shelves.known(lot).is_some() && s.clients[a].led.shelves.known(lot) == s.clients[b].led.shelves.known(lot);
    // ---- behind a shut front; then open; then both at once
    want(s, a, lot, id, 1);
    s.run(1.0, false);
    check.line(have(s, &[a, b]).iter().all(|n| *n == 0), "what is behind a shut front is not to be had");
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

    // ---- all that is in reach of either there and at some more cupboards, the first before the other and each after it
    let mut asked = 0;
    loop {
        let ids: Vec<u64> = s.clients[a].led.shelves.houses.iter().find(|h| h.lot() == lot)?.things.iter().map(|t| t.id).collect();
        for k in [a, b] {
            let q = s.clients[k].place();
            for &i in ids.iter() {
                if stocks.of(&s.world, lot.0, lot.1, seed).map_or(false, |h| h.reaches(&s.world, i, q[0], q[1], q[2], &mut near)) {
                    want(s, k, lot, i, 1);
                    asked += 1;
                    if asked % 3 == 0 {
                        s.run(0.8, false);
                    }
                }
            }
        }
        s.run(0.8, false);
        if been.len() >= 5 {
            break;
        }
        match go(s, &mut stocks, lot, seed, (a, b), &mut been) {
            Some((_, f, _)) => want(s, a, lot, f, 1),
            None => break,
        }
        s.run(0.6, false);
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
    check.line(got.iter().sum::<u32>() > 0 && got == gone && same(s, lot), &format!("{} cupboards and {} more wishes: the {} things in their bags are those that are gone from the house", been.len(), asked, got.iter().sum::<u32>()));

    // ---- a thing into another cell
    let one = if first_thing(s, a).is_some() { a } else { b };
    let was = first_thing(s, one);
    let to = was.and_then(|e| free_cell(&s.clients[one].led.bag.list, &e));
    let moved = match (was, to) {
        (Some(e), Some((to, turned))) => {
            s.clients[one].led.drag(Cell::of(&e), to, turned, e.count);
            s.clients[one].led.drag(Cell::new(200, 0, 0), Cell::on(HANDS), false, 1);
            s.run(0.8, false);
            let bag = &s.clients[one].led.bag;
            bag.get(to).map(|f| (f.item, f.count)) == Some((e.item, e.count)) && bag.get(Cell::of(&e)).map_or(true, |f| Cell::of(&f) == to)
        }
        _ => false,
    };
    check.line(moved && have(s, &[a, b]) == got, "a thing goes into another cell, and nothing else changes");
    for k in [a, b] {
        s.clients[k].task = Task::Stand;
    }
    Some(lot)
}

// Both walk to a cupboard that has something behind a front, one that they have not been to: the thing, its front, and what it is.
pub fn go(s: &mut Stage3, stocks: &mut Stocks, lot: Lot, seed: u32, who: (usize, usize), been: &mut Vec<u64>) -> Option<(u64, u64, Stack)> {
    let (a, b) = who;
    let p = s.clients[a].place();
    let mut near = Vec::new();
    // (the ways lead through doors that somebody has shut: whoever goes them opens those)
    let doors = open_all(&mut s.world);
    let mut found = None;
    let h = s.clients[a].led.shelves.houses.iter().find(|h| h.lot() == lot)?;
    let ground = h.openings.iter().fold(1.0e9f64, |z, o| z.min(o.z)); // (upstairs a way over the ground would end under it)
    for t in h.things.iter() {
        let o = match h.openings.iter().find(|o| t.inside && o.key == t.piece) {
            Some(o) if o.z < ground + 20.0 => o,
            _ => continue,
        };
        let front = t.behind()?;
        if been.contains(&front) {
            continue;
        }
        let (x, y, _) = o.handle();
        let to = (x + o.fx * 28.0, y + o.fy * 28.0);
        if !stocks.of(&s.world, lot.0, lot.1, seed).map_or(false, |k| k.reaches(&s.world, t.id, to.0, to.1, s.world.stand(to.0, to.1, o.z), &mut near)) {
            continue;
        }
        if let (Some(v), Some(w)) = (way(&s.world, p, to), way(&s.world, s.clients[b].place(), to)) {
            found = Some((t.id, front, t.stack, v, w));
            break;
        }
    }
    put_back(&mut s.world, doors);
    let (id, front, stack, v, w) = found?;
    been.push(front);
    s.last = s.now();
    s.clients[a].way = v;
    s.clients[b].way = w;
    for k in [a, b] {
        s.clients[k].task = Task::Follow;
    }
    s.until(20.0, |s| [a, b].iter().all(|&k| s.clients[k].way.len() < 2 && s.clients[k].led.shown().speed < 1.0));
    s.run(0.6, false);
    // (they stop up to 5 dm from the end of the way)
    let near_enough = [a, b].iter().all(|&k| {
        let q = s.clients[k].place();
        stocks.of(&s.world, lot.0, lot.1, seed).map_or(false, |h| [id, front].iter().all(|&i| h.reaches(&s.world, i, q[0], q[1], q[2], &mut near)))
    });
    if !near_enough {
        return go(s, stocks, lot, seed, who, been);
    }
    Some((id, front, stack))
}
