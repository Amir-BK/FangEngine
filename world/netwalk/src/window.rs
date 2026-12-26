// window - what the inventory window does in a shared world (worldlib's invshared), against the real server, for netwalk. Four players of a
// save of before the grid inventory, who stand together with full packs, do things by dice with what they have, what lies there and what is
// in the garments that lie there, several of them shown at once, one at a time and through the window's own code. What the window's colours say must be what the server does: what is
// asked for is done as expected, wish by wish, and a wish for what is red, sent all the same, changes nothing. In the end all is still there.
//
//   netwalk window-save IN OUT          OUT is IN (tools/fixtures/save3-full.bin) with keys of these four for its first players, and of the island
//                                       as it is now: of another one the server would keep the bags, but not that they stand together
//   netwalk window URL WORD [ACTIONS]   on a server that has that save

use survival::bag::{self, Cell, Entry, Verdict, HANDS, INSIDE, LYING, ON_LINE, PLACES, SHOWN};
use survival::item;
use worldlib::invshared::{self, Around, Asking};
use worldlib::invwin::{self, Held, Spot, View};
use worldlib::led::Wish;
use worldlib::people::Outfit;
use worldlib::survive::Action;
use worldlib::world::World;

use crate::{Check, Client, Dice, Stage3, Task};
use worldlib::walker;

const WHO: usize = 4;

// The keys of the four, and what the server keeps of each: its SHA-256. (As of world/worldserver/bags.mjs, "only for the check 0" and on.)
const KEYS: [&str; WHO] = ["30b0b178928c354907d7ecf27317ba0f", "b5458acdcb84ce75e852ca6408ab576a", "e6e2c3168c76fbf229938efc2b4f9fc2", "51d8e151711b22555d5ec93ae4261e1b"];
const HASHES: [&str; WHO] = ["5cdb85829f7cded117851e68f3ce329ce57ae1d24190e18964f2a069301fa7aa", "01e5bc4be45a1b89b21afb5db338efa0fcccb835805461c2df64c8b0e31d4a9d", "f160a139c35c4e22b1adfa2a3b1a3d3423c5c2f0119e53609e2a49a4252623eb", "f0b8fbd71274c7779c39374d8ad151abb13b7bcacbc762c234505c924cc5527b"];

// The key of the k-th of the four, for others who want a full pack (ladder.rs, `come`).
pub fn key(k: usize) -> Option<Vec<u8>> {
    KEYS.get(k).map(|h| bytes_of(h))
}

fn bytes_of(hex: &str) -> Vec<u8> {
    (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap()).collect()
}

// A save of format 3 (areas/src/save.rt): 22 bytes of head with the body's checksum last, then the players, each with its key's hash.
pub fn save(stamp: u32, from: &str, to: &str) {
    let mut bytes = std::fs::read(from).unwrap();
    assert!(&bytes[..8] == b"FANGSAVE" && bytes[8] == 3, "no save of format 3");
    bytes[22..26].copy_from_slice(&stamp.to_le_bytes());
    let mut i = 22 + 12;
    i += 1 + bytes[i] as usize;
    i += 1 + bytes[i] as usize;
    let players = bytes[i] as usize | (bytes[i + 1] as usize) << 8;
    i += 2;
    for k in 0..players.min(WHO) {
        i += 2;
        assert!(bytes[i] == 32);
        bytes[i + 1..i + 33].copy_from_slice(&bytes_of(HASHES[k]));
        i += 33;
        i += 1 + bytes[i] as usize;
        i += 1 + bytes[i] as usize;
        i += 1 + 58 + 4;
    }
    let mut sum = 0xcbf29ce484222325u64;
    for b in bytes[22..].iter() {
        sum = sum.wrapping_mul(0x100000001b3).wrapping_add(*b as u64 + 1);
    }
    bytes[14..22].copy_from_slice(&sum.to_le_bytes());
    std::fs::write(to, bytes).unwrap();
}

struct Hand {
    around: Around,
    asking: Asking,
}

// Frames for everybody, each looking about and asking, as the game does it.
fn run(s: &mut Stage3, hands: &mut [Hand], seconds: f64) {
    let end = s.now() + seconds;
    while s.now() < end {
        frame(s, hands);
    }
}

fn frame(s: &mut Stage3, hands: &mut [Hand]) {
    let was = s.now();
    s.frame(false);
    let dt = (s.now() - was) as f32;
    for (k, h) in hands.iter_mut().enumerate() {
        let c = &mut s.clients[k];
        h.around.look(&mut c.led, &s.world);
        h.asking.tick(&h.around, &mut c.led, dt);
        h.around.keep(&mut c.led, dt);
    }
}

// ---- what there is

// What `k` has been told of the garments that it looks into, by their ids. (`same_told`: all of the first are in the second as they
// were; one may have been told of since.)
fn told(s: &Stage3, k: usize) -> Vec<(u32, Vec<Entry>)> {
    let mut all: Vec<(u32, Vec<Entry>)> = s.clients[k].led.cargo.iter().map(|c| (c.id, c.list.clone())).collect();
    all.sort_by_key(|c| c.0);
    all
}

fn same_told(a: &[(u32, Vec<Entry>)], b: &[(u32, Vec<Entry>)]) -> bool {
    a.iter().all(|a| b.iter().any(|b| b.0 == a.0 && invshared::same(&a.1, &b.1, 0)))
}

// Everything that everybody has and that lies there, by item. A garment that lies there is looked into by whoever can: false if nobody could.
fn census(s: &mut Stage3, hands: &mut [Hand]) -> (Vec<u64>, bool) {
    let mut n = vec![0u64; item::COUNT];
    for c in s.clients.iter() {
        for e in c.led.bag.list.iter() {
            n[e.item as usize] += e.count as u64;
        }
    }
    let lying: Vec<(u32, u8, u16)> = s.clients[0].led.shelves.lying.iter().map(|l| (l.id, l.stack.item, l.stack.count)).collect();
    let mut all = true;
    for (id, what, count) in lying {
        if bag::grid(what).0 == 0 {
            n[what as usize] += count as u64;
            continue;
        }
        let by = (0..WHO).find(|&k| hands[k].around.near.iter().any(|t| t.id == id));
        let k = match by {
            Some(k) => k,
            None => {
                println!("     a garment ({}) lies where none of them can look into it, so it is not counted", item::WORDS[what as usize]);
                all = false;
                continue;
            }
        };
        // (this one first: no more than SHOWN are looked into at once)
        s.clients[k].led.bag_open = true;
        s.clients[k].led.look_into(0);
        s.clients[k].led.look_into(id);
        let end = s.now() + 3.0;
        while s.now() < end && s.clients[k].led.cargo_of(id).is_none() {
            frame(s, hands);
        }
        let list: Vec<Entry> = s.clients[k].led.cargo_of(id).map_or(Vec::new(), |c| c.to_vec());
        all = all && list.len() > 0;
        for e in list.iter() {
            n[e.item as usize] += e.count as u64;
        }
        s.clients[k].led.bag_open = false;
        run(s, hands, 0.2);
    }
    (n, all)
}

// ---- what to do, by dice

fn pick<T: Copy>(dice: &mut Dice, list: &[T]) -> Option<T> {
    if list.is_empty() {
        None
    } else {
        Some(list[dice.below(list.len() as u32) as usize])
    }
}

// Every cell that the window shows: the places on the body, the grids of what is on them, and of the shown garments.
fn cells(view: &View) -> Vec<Cell> {
    let mut out = Vec::new();
    for p in 0..PLACES {
        out.push(Cell::on(p));
        if let Some(worn) = view.garment(p) {
            let (w, h) = bag::grid(worn);
            for y in 0..h {
                for x in 0..w {
                    out.push(Cell::new(INSIDE + p, x, y));
                }
            }
        }
    }
    for o in view.shown.iter() {
        let (w, h) = bag::grid(o.item);
        for y in 0..h {
            for x in 0..w {
                out.push(Cell::new(LYING + o.slot, x, y));
            }
        }
    }
    out
}

fn sources(view: &View) -> Vec<Cell> {
    let mut out: Vec<Cell> = view.list.iter().map(|e| Cell::of(e)).collect();
    for o in view.shown.iter() {
        out.extend(o.cargo.iter().map(|e| Cell::new(LYING + o.slot, e.x, e.y)));
    }
    out
}

// Where to: the thing's own place on the body, a stack of its kind, or anywhere.
fn target(dice: &mut Dice, view: &View, what: u8) -> Cell {
    let all = cells(view);
    let roll = dice.below(10);
    if roll < 2 {
        return Cell::on(bag::slot(what));
    }
    if roll < 3 {
        return Cell::on(HANDS);
    }
    if roll < 5 {
        let same: Vec<Cell> = view.list.iter().filter(|e| e.item == what).map(|e| Cell::of(e)).collect();
        if let Some(c) = pick(dice, &same) {
            return c;
        }
    }
    if roll < 8 {
        // a free one
        let free: Vec<Cell> = all.iter().filter(|c| view.thing(view.named(**c)).is_none()).cloned().collect();
        if let Some(c) = pick(dice, &free) {
            return c;
        }
    }
    pick(dice, &all).unwrap_or(Cell::on(HANDS))
}

// As `target`, and of the time looking about for one that the window allows.
fn some_target(dice: &mut Dice, view: &View, held: &Held, n: u16) -> Cell {
    let mut to = target(dice, view, held.item);
    if dice.below(10) < 7 {
        let mut tries = 0;
        while tries < 40 && (held.from == Spot::Cell(to) || invwin::verdict(view, held, to, n) == Verdict::No) {
            to = target(dice, view, held.item);
            tries += 1;
        }
    }
    to
}

// A thing of one's own, or of a shown garment: of those, of clothes and of stacks more often than they come up by themselves.
fn source(dice: &mut Dice, view: &View) -> Option<Cell> {
    let all = sources(view);
    let roll = dice.below(10);
    if roll < 4 {
        let lying: Vec<Cell> = all.iter().filter(|c| bag::lies(c.place).is_some()).cloned().collect();
        if let Some(c) = pick(dice, &lying) {
            return Some(c);
        }
    }
    if roll < 6 {
        let clothes: Vec<Cell> = all.iter().filter(|c| view.thing(**c).map_or(false, |e| bag::is_clothing(e.item))).cloned().collect();
        if let Some(c) = pick(dice, &clothes) {
            return Some(c);
        }
    }
    if roll < 8 {
        let stacks: Vec<Cell> = all.iter().filter(|c| view.thing(**c).map_or(false, |e| e.count > 1)).cloned().collect();
        if let Some(c) = pick(dice, &stacks) {
            return Some(c);
        }
    }
    pick(dice, &all)
}

struct Tally {
    asked: u32,
    green: u32,
    red: u32,
    moved_red: u32, // red, and yet something happened
    wrong_green: u32,
    wishes: u32,
    changes: u32,   // a garment worn changed for another
    opened: u32,    // sections that came to be shown
    most: usize,    // and the most at once
    from_open: u32,
    to_open: u32,
    between: u32,   // from one garment into another
    parts: u32,     // a part of a stack
    several: u32,   // actions of several wishes
}

impl Tally {
    fn some_of_all(&self, actions: u32) -> bool {
        self.green >= actions / 4 && self.red >= actions / 8 && self.several >= 3 && self.changes >= 3 && self.opened >= 3 && self.most >= 2 && self.from_open >= 3 && self.to_open >= 3 && self.between >= 3 && self.parts >= 3
    }
}

pub fn run_check(world: World, stamp: u32, url: &str, word: &str, actions: u32) {
    let mut check = Check::new();
    let mut s = Stage3::new(world, 15.0, 10.0);
    let mut hands: Vec<Hand> = Vec::new();
    for k in 0..WHO {
        s.clients.push(Client::new(url, &format!("P{}", k), word, bytes_of(KEYS[k]), stamp));
        hands.push(Hand { around: Around::new(), asking: Asking::new() });
        s.run(0.1, false);
    }
    let all = s.until(30.0, |s| s.clients.iter().all(|c| c.here() && c.led.told && c.led.placed));
    check.line(all, "four of a save of before the grid inventory are let in");
    if !all {
        std::process::exit(1);
    }
    run(&mut s, &mut hands, 5.0);
    check.line(s.clients.iter().all(|c| !c.session.new_key && c.led.bag.list.len() > 2), "and are who they were, with their things");
    let (at_first, whole) = census(&mut s, &mut hands);
    check.line(whole, &format!("{} things are counted", at_first.iter().sum::<u64>()));

    // two let a full garment fall, so that there are several to look into from the start
    for k in 0..2 {
        if let Some(e) = s.clients[k].led.bag.list.iter().find(|e| e.place < PLACES && e.place > HANDS && s.clients[k].led.bag.list.iter().any(|i| i.place == INSIDE + e.place)).cloned() {
            s.clients[k].led.wishes.push(Wish::Drop { from: Cell::of(&e) });
            run(&mut s, &mut hands, 0.8);
        }
    }

    let mut dice = Dice { s: 4321 };
    let mut t = Tally { asked: 0, green: 0, red: 0, moved_red: 0, wrong_green: 0, wishes: 0, changes: 0, opened: 0, most: 0, from_open: 0, to_open: 0, between: 0, parts: 0, several: 0 };
    let mut tries = 0;
    // (by dice there may be too few of something: then up to twice as many)
    while (t.asked < actions && tries < actions * 4) || (!t.some_of_all(actions) && t.asked < actions * 2 && tries < actions * 8) {
        tries += 1;
        let k = dice.below(WHO as u32) as usize;
        run(&mut s, &mut hands, 0.05);
        let mine = s.clients[k].led.bag.copy();
        let swims = invshared::swims(&s.clients[k].led);
        let roll = dice.below(100);
        let near_garments: Vec<u32> = hands[k].around.near.iter().filter(|x| bag::grid(x.item).0 > 0).map(|x| x.id).collect();
        // the window is opened, and now and then shut, or clicked for a section of a garment that has none (an empty one)
        if roll < 12 || !s.clients[k].led.bag_open {
            let were = hands[k].around.shown;
            if roll < 2 && s.clients[k].led.bag_open {
                s.clients[k].led.bag_open = false;
            } else {
                s.clients[k].led.bag_open = true;
                if let Some(id) = pick(&mut dice, &near_garments) {
                    s.clients[k].led.clicked = id;
                }
            }
            run(&mut s, &mut hands, 0.4);
            let shown = hands[k].around.view(&mine, swims, Outfit::default(), None, Cell::on(HANDS)).shown.iter().map(|o| o.id).collect::<Vec<u32>>();
            t.opened += shown.iter().filter(|id| !were.contains(id)).count() as u32;
            t.most = t.most.max(shown.len());
            continue;
        }
        let hand = &mut hands[k];
        let (around, asking) = (&hand.around, &mut hand.asking);
        let view = around.view(&mine, swims, Outfit::default(), asking.home(), asking.selected);
        let near: Vec<(u32, u8, u16)> = view.near.iter().map(|n| (n.id, n.item, n.count)).collect();
        let shown: Vec<(u8, u32)> = view.shown.iter().map(|o| (o.slot, o.id)).collect();
        t.most = t.most.max(shown.len());
        let of = |c: Cell| view.shown_in(c.place).map_or(0, |o| o.id);
        let known: Vec<u32> = view.near.iter().filter(|n| n.known).map(|n| n.id).collect();
        // the action, and what the window's colour says of it (None: it has none)
        let mut colour: Option<Verdict> = None;
        let mut raw: Option<Wish> = None;
        let action = if roll < 52 {
            let mut from = match source(&mut dice, &view) {
                Some(c) => c,
                None => continue,
            };
            // (with two sections or more, often from one into another)
            let mut into: Option<Cell> = None;
            if view.shown.len() > 1 && dice.below(3) == 0 {
                let a = pick(&mut dice, &view.shown).unwrap();
                let b = pick(&mut dice, &view.shown).unwrap();
                if let Some(e) = pick(&mut dice, a.cargo) {
                    if a.id != b.id {
                        from = Cell::new(LYING + a.slot, e.x, e.y);
                        let (w, h) = bag::grid(b.item);
                        into = Some(Cell::new(LYING + b.slot, dice.below(w as u32) as u8, dice.below(h as u32) as u8));
                    }
                }
            }
            let e = view.thing(from).unwrap();
            let turned = dice.below(4) == 0;
            let n = if e.count > 1 && dice.below(3) > 0 { 1 + dice.below(e.count as u32 - 1) as u16 } else { e.count };
            let mut held = Held { from: Spot::Cell(from), item: e.item, count: e.count, turned: turned, was: e.turned, grab: (0, 0) };
            let mut to = some_target(&mut dice, &view, &held, n);
            if let Some(c) = into {
                to = c;
                for _n in 0..40 {
                    if invwin::verdict(&view, &held, to, n) != Verdict::No {
                        break;
                    }
                    to = Cell::new(c.place, dice.below(8) as u8, dice.below(8) as u8);
                }
            }
            // (on the body and in the hands nothing is turned)
            let turned = turned && to.place >= INSIDE;
            held.turned = turned;
            if from == to && turned == e.turned {
                continue;
            }
            colour = Some(invwin::verdict(&view, &held, to, n));
            // (one wish is of one garment at most: from one into another there is none to send all the same)
            let (a, b) = (of(from), of(to));
            let on_line = |c: Cell| if bag::lies(c.place).is_some() { Cell::new(ON_LINE, c.x, c.y) } else { c };
            if a == 0 || b == 0 || a == b {
                raw = Some(Wish::Move { id: a.max(b), from: on_line(from), to: on_line(to), turned: turned, n: n });
            }
            Action::Move { from: from, to: to, turned: turned, count: n }
        } else if roll < 72 {
            let (id, what, count) = match pick(&mut dice, &near) {
                Some(x) => x,
                None => continue,
            };
            let turned = dice.below(4) == 0;
            let n = if count > 1 && dice.below(3) > 0 { 1 + dice.below(count as u32 - 1) as u16 } else { count };
            let mut held = Held { from: Spot::Near(id), item: what, count: count, turned: turned, was: false, grab: (0, 0) };
            let to = some_target(&mut dice, &view, &held, n);
            let turned = turned && to.place >= INSIDE;
            held.turned = turned;
            colour = Some(invwin::verdict(&view, &held, to, n));
            // (a garment that has not been looked into may have things in it: the window allows it into no grid, though the server would
            // take an empty one; nothing is sent of what there is no one wish for)
            let unseen = !known.contains(&id) && to.place >= PLACES;
            if n == count && !unseen && bag::lies(to.place).is_none() {
                raw = Some(Wish::Pick { id: id, to: Some((to, turned)) });
            }
            Action::TakeGround { id: id, to: to, turned: turned, count: n }
        } else if roll < 78 {
            match pick(&mut dice, &near) {
                Some(x) => Action::PickUp(x.0),
                None => continue,
            }
        } else if roll < 86 {
            let from = match pick(&mut dice, &sources(&view)) {
                Some(c) => c,
                None => continue,
            };
            let e = view.thing(from).unwrap();
            if dice.below(2) == 0 && bag::lies(from.place).is_none() {
                Action::Drop(from)
            } else {
                Action::DropPart(from, 1 + dice.below(e.count.max(1) as u32) as u16)
            }
        } else if roll < 96 {
            match pick(&mut dice, &sources(&view)) {
                Some(c) => if dice.below(2) == 0 { Action::Hold(c) } else { Action::Use(c) },
                None => continue,
            }
        } else {
            match pick(&mut dice, &shown) {
                Some(o) => Action::TakeLying(o.1),
                None => continue,
            }
        };
        t.asked += 1;
        // (whether a garment that has not been looked into can be picked up with the body's place and the hands taken, the server alone knows)
        let may = match action {
            Action::PickUp(id) => !known.contains(&id),
            _ => false,
        };
        let before = (s.clients[k].led.bag.list.clone(), told(&s, k));
        // the thing that a cell names, before
        let had = |c: Cell| view.thing(c).map_or(0, |e| e.count);
        let (from_had, split) = match action {
            Action::Move { from, count, .. } => (had(from), had(from) > count),
            Action::DropPart(at, n) => (had(at), had(at) > n),
            _ => (0, false),
        };
        let lay = crate::ground::lying_of(&s.clients[k]);
        let worn: Vec<(u8, u8)> = mine.list.iter().filter(|e| e.place > HANDS && e.place < PLACES).map(|e| (e.place, e.item)).collect();
        let (done, given_up) = (asking.done, asking.given_up);
        let place_of = |c: Cell| (bag::lies(c.place).is_some(), of(c));
        let (mut from_in, mut to_in) = ((false, 0), (false, 0));
        match action {
            Action::Move { from, to, .. } => {
                from_in = place_of(from);
                to_in = place_of(to);
            }
            Action::TakeGround { to, .. } => to_in = place_of(to),
            _ => {}
        }
        asking.act(&view, &mut s.clients[k].led, action);
        drop(view);
        let wishes = hands[k].asking.waiting() as u32;
        let end = s.now() + 8.0;
        while hands[k].asking.busy() && s.now() < end {
            frame(&mut s, &mut hands);
        }
        let got = hands[k].asking.done - done;
        t.wishes += got;
        if colour == Some(Verdict::No) && wishes > 0 || colour.map_or(false, |c| c != Verdict::No) && wishes == 0 {
            t.wrong_green += 1;
            println!("     the colour is not what is asked: {} wishes for {:?}", wishes, words(action));
        }
        if wishes > 0 {
            t.green += 1;
            t.several += (wishes > 1) as u32;
            if !may && (hands[k].asking.given_up > given_up || got != wishes || hands[k].asking.busy()) {
                t.wrong_green += 1;
                println!("     P{}: {} of {} wishes done of {}: had {}, has {}", k, got, wishes, words(action), listed(&before.0), listed(&s.clients[k].led.bag.list));
            }
            let now: Vec<(u8, u8)> = s.clients[k].led.bag.list.iter().filter(|e| e.place > HANDS && e.place < PLACES).map(|e| (e.place, e.item)).collect();
            t.changes += worn.iter().any(|w| now.iter().any(|n| n.0 == w.0 && n.1 != w.1)) as u32;
            t.from_open += from_in.0 as u32;
            t.to_open += to_in.0 as u32;
            t.between += (from_in.0 && to_in.0 && from_in.1 != to_in.1) as u32;
            t.parts += (from_had > 0 && split) as u32;
            if let Action::TakeGround { id, count, .. } = action {
                t.parts += near.iter().any(|n| n.0 == id && n.2 > count) as u32;
            }
        } else if let Some(wish) = raw {
            // red: the server is asked all the same
            t.red += 1;
            s.clients[k].led.wishes.push(wish);
            run(&mut s, &mut hands, 0.6);
            let now = (s.clients[k].led.bag.list.clone(), told(&s, k));
            if !invshared::same(&now.0, &before.0, 0) || !same_told(&before.1, &now.1) || crate::ground::lying_of(&s.clients[k]) != lay {
                t.moved_red += 1;
                println!("     P{}: red, yet done: {}: had {} | {}, has {} | {}", k, words(action), listed(&before.0), listed_all(&before.1), listed(&now.0), listed_all(&now.1));
            }
        }
    }
    run(&mut s, &mut hands, 1.0);
    println!("     {} actions: {} asked for ({} wishes, {} of several), {} red ones sent all the same; {} changes of clothes, {} sections shown ({} at once at most), {} moves out of one and {} into one, {} from one into another, {} parts of stacks", t.asked, t.green, t.wishes, t.several, t.red, t.changes, t.opened, t.most, t.from_open, t.to_open, t.between, t.parts);
    check.line(t.some_of_all(actions), "there is some of everything");
    check.line(t.wrong_green == 0, "what the window allows, the server does, each wish as expected");
    check.line(t.moved_red == 0, "what the window colours red, the server does not");
    for h in hands.iter_mut() {
        h.asking = Asking::new();
    }
    shutting(&mut s, &mut hands, &mut check);
    let (at_last, whole) = census(&mut s, &mut hands);
    check.line(whole && at_last == at_first, &format!("everything is there that was there: {} things", at_last.iter().sum::<u64>()));
    if at_last != at_first {
        for i in 0..item::COUNT {
            if at_last[i] != at_first[i] {
                println!("     {}: {} where {} were", item::WORDS[i], at_last[i], at_first[i]);
            }
        }
    }
    if check.failures == 0 {
        println!("ALL PASS");
    } else {
        std::process::exit(1);
    }
}

// A shown garment's section goes when another takes it, and when one walks out of reach of it.
fn shutting(s: &mut Stage3, hands: &mut [Hand], check: &mut Check) {
    let shows = |s: &Stage3, hands: &[Hand], k: usize, id: u32| hands[k].around.shown.contains(&id) && s.clients[k].led.cargo_of(id).is_some();
    let open = |s: &mut Stage3, hands: &mut [Hand], id: u32| {
        s.clients[0].led.bag_open = false;
        run(s, hands, 0.2);
        s.clients[0].led.bag_open = true;
        s.clients[0].led.clicked = id;
        run(s, hands, 0.8);
    };
    let gone = |s: &Stage3, hands: &[Hand], id: u32| !hands[0].around.shown.contains(&id) && !s.clients[0].led.looking.contains(&id) && s.clients[0].led.cargo_of(id).is_none() && hands[0].around.near.iter().all(|t| t.id != id);
    for k in 0..WHO {
        s.clients[k].led.bag_open = false;
    }
    // one lets its pack fall, with what is in it, or whatever garment it has
    let worn = |s: &Stage3, k: usize| s.clients[k].led.bag.list.iter().find(|e| e.place < PLACES && e.place > HANDS && bag::grid(e.item).0 > 0).map(|e| Cell::of(e));
    let lying: Vec<u32> = s.clients[0].led.shelves.lying.iter().map(|l| l.id).collect();
    for k in 0..2 {
        if let Some(cell) = worn(s, k) {
            s.clients[k].led.wishes.push(Wish::Drop { from: cell });
            run(s, hands, 0.8);
        }
    }
    let fallen: Vec<u32> = s.clients[0].led.shelves.lying.iter().filter(|l| !lying.contains(&l.id) && bag::grid(l.stack.item).0 > 0).map(|l| l.id).collect();
    let both = fallen.iter().cloned().find(|id| (0..2).all(|k| hands[k].around.near.iter().any(|t| t.id == *id)));
    let taken = match both {
        Some(id) => {
            open(s, hands, id);
            let seen = shows(s, hands, 0, id);
            // (with the hands free it can be had, whatever is in it)
            if let Some(e) = s.clients[1].led.bag.hand() {
                s.clients[1].led.wishes.push(Wish::Drop { from: Cell::of(&e) });
                run(s, hands, 0.8);
            }
            s.clients[1].led.wishes.push(Wish::Pick { id: id, to: None });
            run(s, hands, 1.0);
            seen && gone(s, hands, id) && s.clients[0].led.shelves.lying.iter().all(|l| l.id != id)
        }
        None => false,
    };
    check.line(taken, "a garment that one has shown is gone from the window when another takes it");
    let near: Vec<u32> = hands[0].around.near.iter().filter(|t| bag::grid(t.item).0 > 0).map(|t| t.id).collect();
    let mut left = false;
    if let Some(&id) = near.first() {
        // (with every garment within reach asked for at once, and no more than the server lets one)
        open(s, hands, id);
        let seen = shows(s, hands, 0, id);
        let asked = s.clients[0].led.looking.len() == near.len().min(SHOWN) && s.clients[0].led.cargo.len() == near.len().min(SHOWN);
        println!("     {} garments within reach, {} told of", near.len(), s.clients[0].led.cargo.len());
        let from = s.clients[0].place();
        // (a way that is not in the way of a wall: a quarter turn more until it is far enough)
        for turn in 0..4u16 {
            s.clients[0].task = Task::Keep;
            s.clients[0].press = walker::Press { ahead: 255, aside: 128, held: 0, yaw: turn * 16384, pitch: 16384 };
            let end = s.now() + 2.0;
            while s.now() < end && s.clients[0].led.looking.contains(&id) {
                frame(s, hands);
            }
            if !s.clients[0].led.looking.contains(&id) {
                break;
            }
        }
        s.clients[0].task = Task::Stand;
        run(s, hands, 1.0);
        let to = s.clients[0].place();
        let went = (to[0] - from[0]).hypot(to[1] - from[1]) * 0.03;
        left = seen && asked && gone(s, hands, id) && went > 0.5;
        println!("     it shut after {:.1} m", went);
        s.clients[0].led.bag_open = false;
        run(s, hands, 0.5);
        left = left && s.clients[0].led.looking.is_empty() && s.clients[0].led.cargo.is_empty();
    }
    check.line(left, "and when one walks out of reach of it; all are asked for while the window is open, and none when it is shut");
}

fn listed(list: &[Entry]) -> String {
    let v: Vec<String> = list.iter().map(|e| format!("{}.{}.{}:{}x{}{}", e.place, e.x, e.y, item::WORDS[e.item as usize], e.count, if e.turned { "t" } else { "" })).collect();
    v.join(",")
}

fn listed_all(all: &[(u32, Vec<Entry>)]) -> String {
    all.iter().map(|c| format!("{}: {}", c.0, listed(&c.1))).collect::<Vec<String>>().join("; ")
}

fn words(a: Action) -> String {
    let c = |c: Cell| format!("{}.{}.{}", c.place, c.x, c.y);
    match a {
        Action::Move { from, to, turned, count } => format!("move {} of {} to {}{}", count, c(from), c(to), if turned { " turned" } else { "" }),
        Action::TakeGround { id, to, turned, count } => format!("take {} of thing {} to {}{}", count, id, c(to), if turned { " turned" } else { "" }),
        Action::PickUp(id) => format!("pick up {}", id),
        Action::Drop(at) => format!("drop {}", c(at)),
        Action::DropPart(at, n) => format!("drop {} of {}", n, c(at)),
        Action::Hold(at) => format!("hold {}", c(at)),
        Action::Use(at) => format!("use {}", c(at)),
        Action::TakeLying(id) => format!("take all of {}", id),
        _ => "?".to_string(),
    }
}
