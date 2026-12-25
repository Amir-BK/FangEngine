// window - what the inventory window does in a shared world (worldlib's invshared), against the real server, for netwalk. Four players of a
// save of before the grid inventory, who stand together with full packs, do things by dice with what they have, what lies there and what is
// in an open garment, one at a time and through the window's own code. What the window's colours say must be what the server does: what is
// asked for is done as expected, wish by wish, and a wish for what is red, sent all the same, changes nothing. In the end all is still there.
//
//   netwalk window-save IN OUT          OUT is IN (tools/fixtures/save3-full.bin) with keys of these four for its first players, and of the island
//                                       as it is now: of another one the server would keep the bags, but not that they stand together
//   netwalk window URL WORD [ACTIONS]   on a server that has that save

use survival::bag::{self, Cell, Entry, Verdict, HANDS, INSIDE, LYING, PLACES};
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
        h.around.look(&c.led, &s.world);
        h.asking.tick(&h.around, &mut c.led, dt);
        h.around.keep(&mut c.led);
    }
}

// ---- what there is

fn cargo_list(s: &Stage3, k: usize) -> Vec<Entry> {
    s.clients[k].led.cargo.as_ref().map_or(Vec::new(), |c| c.list.clone())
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
        s.clients[k].led.bag_open = true;
        s.clients[k].led.look_into(id);
        let end = s.now() + 3.0;
        while s.now() < end && s.clients[k].led.cargo.as_ref().map_or(true, |c| c.id != id) {
            frame(s, hands);
        }
        let list = cargo_list(s, k);
        all = all && list.len() > 0;
        for e in list.iter() {
            n[e.item as usize] += e.count as u64;
        }
        s.clients[k].led.look_into(0);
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

// Every cell that the window shows: the places on the body, the grids of what is on them, and of the open garment.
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
    if let Some(o) = view.opened {
        let (w, h) = bag::grid(o.item);
        for y in 0..h {
            for x in 0..w {
                out.push(Cell::new(LYING, x, y));
            }
        }
    }
    out
}

fn sources(view: &View) -> Vec<Cell> {
    let mut out: Vec<Cell> = view.list.iter().map(|e| Cell::of(e)).collect();
    if let Some(o) = view.opened {
        out.extend(o.cargo.iter().map(|e| Cell::new(LYING, e.x, e.y)));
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

// A thing of one's own, or of the open garment: of that one, of clothes and of stacks more often than they come up by themselves.
fn source(dice: &mut Dice, view: &View) -> Option<Cell> {
    let all = sources(view);
    let roll = dice.below(10);
    if roll < 4 {
        let lying: Vec<Cell> = all.iter().filter(|c| c.place == LYING).cloned().collect();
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
    opened: u32,
    from_open: u32,
    to_open: u32,
    parts: u32,     // a part of a stack
    several: u32,   // actions of several wishes
}

impl Tally {
    fn some_of_all(&self, actions: u32) -> bool {
        self.green >= actions / 4 && self.red >= actions / 8 && self.several >= 3 && self.changes >= 3 && self.opened >= 3 && self.from_open >= 3 && self.to_open >= 3 && self.parts >= 3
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

    let mut dice = Dice { s: 4321 };
    let mut t = Tally { asked: 0, green: 0, red: 0, moved_red: 0, wrong_green: 0, wishes: 0, changes: 0, opened: 0, from_open: 0, to_open: 0, parts: 0, several: 0 };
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
        // now and then a garment is opened, and shut
        if roll < 12 {
            match pick(&mut dice, &near_garments) {
                Some(id) => {
                    s.clients[k].led.bag_open = true;
                    s.clients[k].led.look_into(id);
                    run(&mut s, &mut hands, 0.4);
                    t.opened += (hands[k].around.open == id) as u32;
                }
                None => {}
            }
            continue;
        }
        let hand = &mut hands[k];
        let (around, asking) = (&hand.around, &mut hand.asking);
        let view = around.view(&mine, swims, Outfit::default(), asking.home(), asking.selected);
        let near: Vec<(u32, u8, u16)> = view.near.iter().map(|n| (n.id, n.item, n.count)).collect();
        let open = view.opened.map_or(0, |o| o.id);
        // the action, and what the window's colour says of it (None: it has none)
        let mut colour: Option<Verdict> = None;
        let mut raw: Option<Wish> = None;
        let action = if roll < 52 {
            let from = match source(&mut dice, &view) {
                Some(c) => c,
                None => continue,
            };
            let e = view.thing(from).unwrap();
            let turned = dice.below(4) == 0;
            let n = if e.count > 1 && dice.below(3) > 0 { 1 + dice.below(e.count as u32 - 1) as u16 } else { e.count };
            let mut held = Held { from: Spot::Cell(from), item: e.item, count: e.count, turned: turned, was: e.turned, grab: (0, 0) };
            let to = some_target(&mut dice, &view, &held, n);
            // (on the body and in the hands nothing is turned)
            let turned = turned && to.place >= INSIDE;
            held.turned = turned;
            if from == to && turned == e.turned {
                continue;
            }
            colour = Some(invwin::verdict(&view, &held, to, n));
            let about = from.place == LYING || to.place == LYING;
            raw = Some(Wish::Move { id: if about { open } else { 0 }, from: from, to: to, turned: turned, n: n });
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
            let unseen = bag::grid(what).0 > 0 && id != open && to.place >= PLACES;
            if n == count && !unseen {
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
            if dice.below(2) == 0 && from.place != LYING {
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
            Action::TakeAll
        };
        if let Action::TakeAll = action {
            if open == 0 {
                continue;
            }
        }
        t.asked += 1;
        // (whether a garment that has not been looked into can be picked up with the body's place and the hands taken, the server alone knows)
        let may = match action {
            Action::PickUp(id) => id != open && near.iter().any(|n| n.0 == id && bag::grid(n.1).0 > 0),
            _ => false,
        };
        let before = (s.clients[k].led.bag.list.clone(), cargo_list(&s, k));
        let lay = crate::ground::lying_of(&s.clients[k]);
        let worn: Vec<(u8, u8)> = mine.list.iter().filter(|e| e.place > HANDS && e.place < PLACES).map(|e| (e.place, e.item)).collect();
        let (done, given_up) = (asking.done, asking.given_up);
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
            match action {
                Action::Move { from, to, count, .. } => {
                    t.from_open += (from.place == LYING) as u32;
                    t.to_open += (to.place == LYING) as u32;
                    t.parts += before.0.iter().any(|e| Cell::of(e) == from && e.count > count) as u32;
                }
                Action::TakeGround { id, to, count, .. } => {
                    t.to_open += (to.place == LYING) as u32;
                    t.parts += near.iter().any(|n| n.0 == id && n.2 > count) as u32;
                }
                Action::DropPart(at, n) => t.parts += before.0.iter().any(|e| Cell::of(e) == at && e.count > n) as u32,
                _ => {}
            }
        } else if let Some(wish) = raw {
            // red: the server is asked all the same
            t.red += 1;
            s.clients[k].led.wishes.push(wish);
            run(&mut s, &mut hands, 0.6);
            let now = (s.clients[k].led.bag.list.clone(), cargo_list(&s, k));
            if !invshared::same(&now.0, &before.0, 0) || !invshared::same(&now.1, &before.1, 0) || crate::ground::lying_of(&s.clients[k]) != lay {
                t.moved_red += 1;
                println!("     P{}: red, yet done: {}: had {} | {}, has {} | {}", k, words(action), listed(&before.0), listed(&before.1), listed(&now.0), listed(&now.1));
            }
        }
    }
    run(&mut s, &mut hands, 1.0);
    println!("     {} actions: {} asked for ({} wishes, {} of several), {} red ones sent all the same; {} changes of clothes, {} garments opened, {} moves out of one and {} into one, {} parts of stacks", t.asked, t.green, t.wishes, t.several, t.red, t.changes, t.opened, t.from_open, t.to_open, t.parts);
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

// An open garment shuts when another takes it, and when one walks out of reach with it open.
fn shutting(s: &mut Stage3, hands: &mut [Hand], check: &mut Check) {
    let open = |s: &mut Stage3, hands: &mut [Hand], k: usize, id: u32| {
        s.clients[k].led.bag_open = true;
        s.clients[k].led.look_into(id);
        run(s, hands, 0.6);
        hands[k].around.open == id
    };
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
            let seen = open(s, hands, 0, id);
            // (with the hands free it can be had, whatever is in it)
            if let Some(e) = s.clients[1].led.bag.hand() {
                s.clients[1].led.wishes.push(Wish::Drop { from: Cell::of(&e) });
                run(s, hands, 0.8);
            }
            s.clients[1].led.wishes.push(Wish::Pick { id: id, to: None });
            run(s, hands, 1.0);
            seen && hands[0].around.open == 0 && s.clients[0].led.looking == 0 && s.clients[0].led.cargo.is_none() && s.clients[0].led.shelves.lying.iter().all(|l| l.id != id)
        }
        None => false,
    };
    check.line(taken, "a garment that one has open shuts when another takes it");
    let id = hands[0].around.near.iter().find(|t| bag::grid(t.item).0 > 0).map(|t| t.id);
    let mut left = false;
    if let Some(id) = id {
        let seen = open(s, hands, 0, id);
        let from = s.clients[0].place();
        // (a way that is not in the way of a wall: a quarter turn more until it is far enough)
        for turn in 0..4u16 {
            s.clients[0].task = Task::Keep;
            s.clients[0].press = walker::Press { ahead: 255, aside: 128, held: 0, yaw: turn * 16384, pitch: 16384 };
            let end = s.now() + 2.0;
            while s.now() < end && s.clients[0].led.looking != 0 {
                frame(s, hands);
            }
            if s.clients[0].led.looking == 0 {
                break;
            }
        }
        s.clients[0].task = Task::Stand;
        run(s, hands, 1.0);
        let to = s.clients[0].place();
        let gone = (to[0] - from[0]).hypot(to[1] - from[1]) * 0.03;
        left = seen && hands[0].around.open == 0 && s.clients[0].led.cargo.is_none() && hands[0].around.near.iter().all(|t| t.id != id) && gone > 0.5;
        println!("     it shut after {:.1} m", gone);
    }
    check.line(left, "and when one walks out of reach with it open");
}

fn listed(list: &[Entry]) -> String {
    let v: Vec<String> = list.iter().map(|e| format!("{}.{}.{}:{}x{}{}", e.place, e.x, e.y, item::WORDS[e.item as usize], e.count, if e.turned { "t" } else { "" })).collect();
    v.join(",")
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
        _ => "take all".to_string(),
    }
}
