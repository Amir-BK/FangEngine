// invshared - the inventory window in a shared world, without its drawing: what a thing done in the window (survive::Action) asks of
// the server, what the server will make of each wish, and the wishes going out one at a time, the next only when the server has said
// that the one before was done. Nothing here changes what one has: what is shown is what the server said last.
//
// `does` is the server's work (world/worldserver island.rt: drag, change_clothes, drop_down, pick_up; world/areas carry.rt, ground.rt)
// by the same rules of the list, on copies. The window's colours and the wishes both come from it, so that they cannot disagree;
// that the server agrees with it is checked by world/netwalk (window.rs).
//
// The garments that lie within reach are shown with their grids, as in single player (survive_bag.rs): the client asks to be told what is
// in each while the window is open (as many as bag::SHOWN, the server's most too). One that it has not been told of yet is a thing like
// any other, and counts as not looked into. A cell of a section is bag::LYING + its slot here and bag::ON_LINE, beside the garment's id,
// in the wish: the one is turned into the other where the wish is made. A wish names one garment, so what goes from one into another goes
// by way of a free cell of one's own.

use survival::bag::{self, Bag, Cell, Entry, Verdict, HANDS, INSIDE, LYING, ON_LINE, PLACES, SHOWN};
use survival::item::ItemId;

use crate::invwin::{Held, Near, Shared, Shown, Spot, View, NOWHERE};
use crate::led::{Led, Wish};
use crate::obstacle::Obstacle;
use crate::people::Outfit;
use crate::survive::Action;
use crate::survive_bag::there;
use crate::walker;
use crate::world::World;

const PATIENCE: f32 = 2.0; // seconds without the server's word that a wish was done: it was not
const SAID: f32 = 4.0; // seconds a message stays
const LATER_MOST: usize = 4; // asked for while wishes are under way
const ASK_AGAIN: f32 = 0.5; // seconds before a garment that the server would not tell of is asked for again

// A thing on the ground within reach.
#[derive(Clone, Copy)]
pub struct Thing {
    pub id: u32,
    pub item: ItemId,
    pub count: u16,
}

// What is about: the things that can be reached, which of the garments among them have sections in the window, and what the server has
// told of what is in them.
pub struct Around {
    pub near: Vec<Thing>,
    pub shown: [u32; SHOWN],          // by slot: the garments that have sections, or will have when told of (0: free)
    pub told: Vec<(u32, Vec<Entry>)>, // of those within reach that the server has told of: their things, in place INSIDE
    wait: Vec<(u32, f32)>,            // those that it would not tell of, and for how long they are not asked for
    scratch: Vec<Obstacle>,
}

impl Around {
    pub fn new() -> Around {
        Around { near: Vec::new(), shown: [0; SHOWN], told: Vec::new(), wait: Vec::new(), scratch: Vec::new() }
    }

    // As things stand: what the figure can reach by the server's own test (walker::reaches_lying), and the sections: all that are told to
    // have something in them, the nearest first as they come, and what the window has been clicked for. One keeps its slot while it can be
    // reached and the window is open.
    pub fn look(&mut self, led: &mut Led, world: &World) {
        self.near.clear();
        self.told.clear();
        for i in 0..led.shelves.lying.len() {
            let l = led.shelves.lying[i];
            if led.placed && !led.in_air() && walker::reaches_lying(world, &led.feet, l.at, &mut self.scratch) {
                self.near.push(Thing { id: l.id, item: l.stack.item, count: l.stack.count });
            }
        }
        for c in led.cargo.iter() {
            if c.list.len() > 0 && self.near.iter().any(|t| t.id == c.id) {
                self.told.push((c.id, c.list.iter().filter(|e| e.place == INSIDE).cloned().collect()));
            }
        }
        let clicked = std::mem::replace(&mut led.clicked, 0);
        if !led.bag_open {
            self.shown = [0; SHOWN];
            return;
        }
        for k in 0..SHOWN {
            if !self.near.iter().any(|t| t.id == self.shown[k]) {
                self.shown[k] = 0;
            }
        }
        if !self.shown.contains(&clicked) && self.near.iter().any(|t| t.id == clicked && bag::grid(t.item).0 > 0) {
            let k = self.shown.iter().position(|&id| id == 0).unwrap_or(SHOWN - 1);
            self.shown[k] = clicked;
        }
        let full: Vec<u32> = self.garments(led).into_iter().filter(|id| self.told.iter().any(|t| t.0 == *id && t.1.len() > 0)).collect();
        for id in full {
            if !self.shown.contains(&id) {
                if let Some(k) = self.shown.iter().position(|&id| id == 0) {
                    self.shown[k] = id;
                }
            }
        }
    }

    // The things with room inside that can be reached, the nearest first.
    fn garments(&self, led: &Led) -> Vec<u32> {
        let [x, y, _] = led.feet.place();
        let mut found: Vec<(f64, u32)> = Vec::new();
        for t in self.near.iter() {
            if bag::grid(t.item).0 == 0 {
                continue;
            }
            for l in led.shelves.lying.iter() {
                if l.id == t.id {
                    found.push(((l.x - x) * (l.x - x) + (l.y - y) * (l.y - y), t.id));
                }
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.into_iter().map(|f| f.1).collect()
    }

    // With the window open every garment within reach is asked for; with it shut none is looked into. (Once a frame.)
    pub fn keep(&mut self, led: &mut Led, dt: f32) {
        for w in self.wait.iter_mut() {
            w.1 -= dt;
        }
        self.wait.retain(|w| w.1 > 0.0);
        for id in led.refused.drain(..) {
            self.wait.push((id, ASK_AGAIN));
        }
        if !led.bag_open {
            led.look_into(0);
            return;
        }
        let waits = |wait: &[(u32, f32)], id: u32| wait.iter().any(|w| w.0 == id);
        for id in self.garments(led) {
            if !waits(&self.wait, id) {
                led.look_into(id);
            }
        }
        // (one that has been clicked for, with all places taken, takes that of one that has no section)
        for k in 0..SHOWN {
            let id = self.shown[k];
            if id == 0 || led.looking.contains(&id) || waits(&self.wait, id) {
                continue;
            }
            if let Some(other) = led.looking.iter().rev().cloned().find(|i| !self.shown.contains(i)) {
                led.look_instead(id, other);
            }
        }
    }

    fn told_of(&self, id: u32) -> Option<&[Entry]> {
        self.told.iter().find(|t| t.0 == id).map(|t| &t.1[..])
    }

    // What the window shows, of one's own bag.
    pub fn view<'a>(&'a self, bag: &'a Bag, swims: bool, outfit: Outfit, home: Option<Cell>, mark: Cell) -> View<'a> {
        let mut near: Vec<Near> = Vec::new();
        for t in self.near.iter() {
            let told = self.told_of(t.id);
            near.push(Near { id: t.id, item: t.item, count: t.count, cargo: told.unwrap_or(&[]), known: bag::grid(t.item).0 == 0 || told.is_some() });
        }
        let mut shown: Vec<Shown> = Vec::new();
        for k in 0..SHOWN {
            if let (Some(t), Some(cargo)) = (self.near.iter().find(|t| t.id == self.shown[k]), self.told_of(self.shown[k])) {
                shown.push(Shown { slot: k as u8, id: t.id, title: None, item: t.item, cargo: cargo });
            }
        }
        // (`bag_open` false: X is then the window's own, as beside a container)
        View { list: &bag.list, hot: bag.hot, round: false, home: home, bag_open: false, found: None, shown: shown, near: near, outfit: outfit, mark: mark, whose: "You", gun: None, shared: Some(Shared { swims: swims }) }
    }
}

// Is the own figure in water too deep to let anything fall?
pub fn swims(led: &Led) -> bool {
    led.feet.state & walker::SWIMS != 0
}

// ---- what the server will make of a wish

fn on_body(place: u8) -> bool {
    place >= bag::HEAD && place <= bag::BACK
}

fn copy_of(list: &[Entry]) -> Vec<Entry> {
    let mut v: Vec<Entry> = Vec::new();
    v.extend_from_slice(list);
    v
}

// Two lists with the same in them, in whatever order. `but`: what is in that place of the grids is let be.
pub fn same(a: &[Entry], b: &[Entry], but: u8) -> bool {
    let counted = |e: &&Entry| but == 0 || e.place != but;
    if a.iter().filter(counted).count() != b.iter().filter(counted).count() {
        return false;
    }
    a.iter().filter(counted).all(|e| b.iter().any(|o| o.place == e.place && o.x == e.x && o.y == e.y && o.item == e.item && o.count == e.count && o.turned == e.turned))
}

// A wish, and what is so when the server has done it.
pub struct Step {
    pub wish: Wish,
    bag: Vec<Entry>,
    lying: Option<(u32, Vec<Entry>)>, // the garment that the wish is about, and its list
    thing: Option<(u32, u16)>, // a thing picked up: done when it is another than it was (its id and count)
    unseen: u8,                // the grid of a garment picked up whose things were not known (0: none)
    any: bool,                 // and where it goes is the server's to find,
    maybe: bool,               // if it will do it at all: that hangs on what is in a garment that has not been looked into
    bind: Option<(usize, ItemId)>,
}

// What the server has, as far as it is known here, after the wishes so far.
struct State {
    bag: Bag,
    near: Vec<(Thing, Vec<Entry>, bool)>, // each with its things, in place INSIDE, and whether they are known
    shown: [u32; SHOWN],                  // the window's sections, by slot
    swims: bool,
}

impl State {
    fn new(view: &View) -> State {
        let mut list: Vec<Entry> = Vec::new();
        list.extend_from_slice(view.list);
        let mut near: Vec<(Thing, Vec<Entry>, bool)> = Vec::new();
        for n in view.near.iter() {
            near.push((Thing { id: n.id, item: n.item, count: n.count }, copy_of(n.cargo), n.known));
        }
        let mut shown = [0; SHOWN];
        for o in view.shown.iter() {
            shown[o.slot as usize] = o.id;
        }
        State { bag: Bag { list: list, hot: view.hot, round: false }, near: near, shown: shown, swims: view.shared.map_or(false, |s| s.swims) }
    }

    fn near_at(&self, id: u32) -> Option<usize> {
        for i in 0..self.near.len() {
            if self.near[i].0.id == id {
                return Some(i);
            }
        }
        None
    }

    // A garment that lies there and is looked into, in the hands, its things in place INSIDE (as led.cargo has it).
    fn list_of(&self, id: u32) -> Option<Vec<Entry>> {
        let i = self.near_at(id)?;
        if !self.near[i].2 || bag::grid(self.near[i].0.item).0 == 0 {
            return None;
        }
        bag::held_list(self.near[i].0.item, 1, &self.near[i].1)
    }

    // What is in it from now on.
    fn keeps(&mut self, id: u32, list: &[Entry]) {
        if let Some(i) = self.near_at(id) {
            self.near[i].1 = list.iter().filter(|e| e.place == INSIDE).cloned().collect();
        }
    }

    fn step(&self, wish: Wish) -> Step {
        Step { wish: wish, bag: copy_of(&self.bag.list), lying: None, thing: None, unseen: 0, any: false, maybe: false, bind: None }
    }

    // A garment changes with the one worn on a taken place (ground.rt `dress`): from a cell of one's own, of the garment `id`, or
    // (None) the thing `id` itself. False: nothing was done.
    fn change(&mut self, id: u32, from: Option<Cell>, place: u8) -> bool {
        if bag::index_in(&self.bag.list, Cell::on(place)).is_none() {
            return false;
        }
        let mut mine = self.bag.copy();
        let mut rest: Vec<Entry> = Vec::new();
        let mut at = 0;
        let parted = match from {
            Some(c) => {
                if c.place != ON_LINE {
                    if c.place == place {
                        return false;
                    }
                    mine.lift(c)
                } else {
                    rest = match self.list_of(id) {
                        Some(l) => l,
                        None => return false,
                    };
                    match bag::index_in(&rest, there(c)) {
                        Some(i) => bag::part(&mut rest, i),
                        None => return false,
                    }
                }
            }
            None => {
                at = match self.near_at(id) {
                    Some(i) => i,
                    None => return false,
                };
                match bag::held_list(self.near[at].0.item, self.near[at].0.count, &self.near[at].1) {
                    Some(l) => l,
                    None => return false,
                }
            }
        };
        if parted.len() == 0 || bag::slot(parted[0].item) != place {
            return false;
        }
        let off = match mine.put_on(&parted) {
            Some(off) => off,
            None => return false,
        };
        if off.len() > 0 && self.swims {
            return false;
        }
        self.bag.list = mine.list;
        match from {
            Some(c) => {
                if c.place == ON_LINE {
                    self.keeps(id, &rest);
                }
            }
            None => {
                let _ = self.near.remove(at);
            }
        }
        true
    }

    // A drag (ground.rt `drag`, carry.rt `rearrange` and `across`).
    fn drag(&mut self, id: u32, from: Cell, to: Cell, turned: bool, n: u16) -> bool {
        if from.place != ON_LINE && to.place != ON_LINE {
            return bag::shift_in(&mut self.bag.list, from, to, turned, n);
        }
        let mut other = match self.list_of(id) {
            Some(l) => l,
            None => return false,
        };
        let mut mine = copy_of(&self.bag.list);
        let done = if from.place == ON_LINE && to.place == ON_LINE {
            bag::shift_in(&mut other, there(from), there(to), turned, n)
        } else if to.place == ON_LINE {
            bag::transfer(&mut mine, from, n, &mut other, there(to), turned)
        } else {
            match bag::index_in(&other, there(from)) {
                // (transfer takes no more than a stack; the server says no to more)
                Some(i) => n <= bag::stack(other[i].item) && bag::transfer(&mut other, there(from), n, &mut mine, to, turned),
                None => false,
            }
        };
        if !done {
            return false;
        }
        self.bag.list = mine;
        self.keeps(id, &other);
        true
    }

    // What the server does with a wish; None: nothing.
    fn does(&mut self, wish: Wish) -> Option<Step> {
        match wish {
            Wish::Move { id, from, to, turned, n } => {
                let about = from.place == ON_LINE || to.place == ON_LINE;
                if about && self.list_of(id).is_none() {
                    return None;
                }
                let done = (n == 1 && on_body(to.place) && self.change(id, Some(from), to.place)) || self.drag(id, from, to, turned, n);
                if !done {
                    return None;
                }
                let mut step = self.step(wish);
                if about {
                    step.lying = self.list_of(id).map(|l| (id, l));
                }
                Some(step)
            }
            Wish::Drop { from } => {
                if from.place == ON_LINE || from.place == bag::FITTED || bag::lies(from.place).is_some() || self.swims || self.bag.lift(from).len() == 0 {
                    return None;
                }
                Some(self.step(wish))
            }
            Wish::Pick { id, to } => self.pick(wish, id, to),
            _ => None,
        }
    }

    fn pick(&mut self, wish: Wish, id: u32, to: Option<(Cell, bool)>) -> Option<Step> {
        let at = self.near_at(id)?;
        let thing = self.near[at].0;
        let (w, h) = bag::grid(thing.item);
        let known = w == 0 || h == 0 || self.near[at].2;
        let parted = bag::held_list(thing.item, thing.count, &self.near[at].1)?;
        let mut unseen = 0;
        let mut any = false;
        let mut maybe = false;
        match to {
            Some((cell, turned)) => {
                let changed = on_body(cell.place) && self.change(id, None, cell.place);
                if !changed {
                    // (one that may have things in it goes on the body or into the hands, into no grid)
                    if thing.count > bag::stack(thing.item) || (!known && cell.place >= PLACES) || !bag::join(&mut self.bag.list, &parted, cell.place, cell.x, cell.y, turned) {
                        return None;
                    }
                    let _ = self.near.remove(at);
                }
                if !known {
                    unseen = INSIDE + cell.place;
                }
            }
            None => {
                if parted.len() > 1 || bag::is_clothing(thing.item) {
                    // (with things in it a garment goes only onto the body or into the hands)
                    maybe = !known && self.bag.get(Cell::on(bag::slot(thing.item))).is_some() && self.bag.hand().is_some();
                    let mut mine = self.bag.copy();
                    if !mine.receive(&parted) {
                        return None;
                    }
                    self.bag.list = mine.list;
                    any = !known;
                    let _ = self.near.remove(at);
                } else {
                    let got = bag::add(&mut self.bag.list, thing.item, thing.count);
                    if got == 0 {
                        return None;
                    }
                    any = !known;
                    if got < thing.count {
                        self.near[at].0.count -= got;
                    } else {
                        let _ = self.near.remove(at);
                    }
                }
            }
        }
        let mut step = self.step(wish);
        step.thing = Some((id, thing.count));
        step.unseen = unseen;
        step.any = any;
        step.maybe = maybe;
        Some(step)
    }
}

// ---- what is asked of the server for a thing done in the window

pub struct Plan {
    pub steps: Vec<Step>,
    pub no: bool,             // the server would not do it: nothing is asked
    pub full: Option<ItemId>, // "No room for that"
}

struct Planner {
    state: State,
    home: Option<Cell>, // where what is in the hands came from
    steps: Vec<Step>,
    full: Option<ItemId>,
}

// Why nothing is to be asked: no word of it, or no room for a thing.
type No = Option<ItemId>;

impl Planner {
    fn wish(&mut self, wish: Wish) -> bool {
        match self.state.does(wish) {
            Some(step) => {
                self.steps.push(step);
                true
            }
            None => false,
        }
    }

    // The garment whose section a place is; 0: it is a place of one's own (or a section of none).
    fn id_of(&self, place: u8) -> u32 {
        bag::lies(place).map_or(0, |k| self.state.shown[k])
    }

    // One wish: between cells of one's own and of one garment at most.
    fn moved(&mut self, from: Cell, to: Cell, turned: bool, n: u16) -> bool {
        let (a, b) = (self.id_of(from.place), self.id_of(to.place));
        if a != 0 && b != 0 && a != b {
            return false;
        }
        let on_line = |c: Cell| if bag::lies(c.place).is_some() { Cell::new(ON_LINE, c.x, c.y) } else { c };
        self.wish(Wish::Move { id: if a != 0 { a } else { b }, from: on_line(from), to: on_line(to), turned: turned, n: n })
    }

    // What is named by a cell, one's own or of a shown garment.
    fn thing(&self, cell: Cell) -> Option<Entry> {
        if bag::lies(cell.place).is_none() {
            return self.state.bag.get(cell);
        }
        let list = self.state.list_of(self.id_of(cell.place))?;
        match bag::index_in(&list, there(cell)) {
            Some(i) => Some(list[i]),
            None => None,
        }
    }

    // `after` is what single player would have: a thing of kind `item` that is in `from` here is to go to where that has more of it, a
    // wish a place (stacks first, so that the last one takes what is left).
    fn spread(&mut self, after: &[Entry], item: ItemId, from: Cell) {
        let body_only = from.place == HANDS && bag_filled(&self.state.bag.list, HANDS);
        let mut merges: Vec<(Entry, u16)> = Vec::new();
        let mut fresh: Vec<(Entry, u16)> = Vec::new();
        for e in after.iter() {
            if e.item != item || (from.place == HANDS && e.place == HANDS) || (body_only && e.place >= PLACES) {
                continue;
            }
            let before = match self.state.bag.get(Cell::of(e)) {
                Some(b) if b.item == item => b.count,
                _ => 0,
            };
            if e.count > before {
                if before > 0 {
                    merges.push((*e, e.count - before));
                } else {
                    fresh.push((*e, e.count));
                }
            }
        }
        for k in 0..merges.len() + fresh.len() {
            let (e, n) = if k < merges.len() { merges[k] } else { fresh[k - merges.len()] };
            let _ = self.moved(from, Cell::of(&e), e.turned, n);
        }
    }

    // What is in the hands goes where single player would put it. False: it has nowhere to go.
    fn stow(&mut self) -> bool {
        let hand = match self.state.bag.hand() {
            Some(e) => e,
            None => return true,
        };
        let mut with = self.state.bag.copy();
        let mut home = self.home;
        if !with.put_away(&mut home) {
            return false;
        }
        self.spread(&with.list, hand.item, Cell::on(HANDS));
        self.state.bag.hand().is_none()
    }

    // Takes a thing in hand: what is there goes out first.
    fn hold(&mut self, cell: Cell) -> Result<(), No> {
        let e = match self.thing(cell) {
            Some(e) => e,
            None => return Err(None),
        };
        if cell.place == HANDS {
            return Ok(());
        }
        let mut from = cell;
        if let Some(old) = self.state.bag.hand() {
            if !self.stow() {
                return Err(Some(e.item));
            }
            // (what was in the pockets of what was held has gone with it onto the body)
            if from.place == INSIDE + HANDS {
                from.place = INSIDE + bag::slot(old.item);
            }
        }
        let n = match self.thing(from) {
            Some(now) => now.count,
            None => return Err(Some(e.item)),
        };
        if self.moved(from, Cell::on(HANDS), false, n) {
            Ok(())
        } else {
            Err(Some(e.item))
        }
    }

    // Wears a garment, or takes a thing in hand. (Nothing is eaten, drunk or bound up in a shared world yet.)
    fn use_cell(&mut self, cell: Cell) -> Result<(), No> {
        let e = match self.thing(cell) {
            Some(e) => e,
            None => return Err(None),
        };
        if !bag::is_clothing(e.item) {
            return self.hold(cell);
        }
        let slot = bag::slot(e.item);
        if cell.place == slot || self.moved(cell, Cell::on(slot), false, e.count) {
            Ok(())
        } else {
            Err(None)
        }
    }

    fn drag(&mut self, from: Cell, to: Cell, turned: bool, count: u16) -> Result<(), No> {
        let e = match self.thing(from) {
            Some(e) => e,
            None => return Err(None),
        };
        let turned = turned && to.place >= INSIDE;
        if from == to && turned == e.turned {
            return Ok(());
        }
        let into_hands = to.place == HANDS && from.place != HANDS;
        if into_hands {
            if let Some(h) = self.state.bag.hand() {
                if h.item != e.item || h.count >= bag::stack(e.item) {
                    return if count == e.count { self.hold(from) } else { Err(Some(e.item)) };
                }
            }
        }
        let (a, b) = (self.id_of(from.place), self.id_of(to.place));
        if a != 0 && b != 0 && a != b {
            return self.across(from, to, turned, count, e);
        }
        if self.moved(from, to, turned, count) {
            Ok(())
        } else if (a != 0 && b == 0) || into_hands {
            Err(Some(e.item))
        } else {
            Err(None)
        }
    }

    // From one garment into another: by way of a free cell of one's own, and what has no room there goes back.
    fn across(&mut self, from: Cell, to: Cell, turned: bool, count: u16, e: Entry) -> Result<(), No> {
        let s = match bag::spot(&self.state.bag.list, e.item) {
            Some(s) => s,
            None => return Err(Some(e.item)),
        };
        let temp = Cell::of(&s);
        if !self.moved(from, temp, s.turned, count) {
            return Err(Some(e.item));
        }
        if !self.moved(temp, to, turned, count) {
            return Err(None);
        }
        if let Some(left) = self.state.bag.get(temp).filter(|l| l.item == e.item) {
            if !self.moved(temp, from, e.turned, left.count) {
                return Err(Some(e.item));
            }
        }
        Ok(())
    }

    // `n` of what is in a cell fall: all of one's own, or else by way of a free cell.
    fn drop_part(&mut self, cell: Cell, count: u16) -> Result<(), No> {
        let e = match self.thing(cell) {
            Some(e) if count > 0 => e,
            _ => return Err(None),
        };
        if count >= e.count && bag::lies(cell.place).is_none() {
            return if self.wish(Wish::Drop { from: cell }) { Ok(()) } else { Err(None) };
        }
        let s = match bag::spot(&self.state.bag.list, e.item) {
            Some(s) => s,
            None => return Err(Some(e.item)),
        };
        let temp = Cell::of(&s);
        if self.moved(cell, temp, s.turned, count.min(e.count)) && self.wish(Wish::Drop { from: temp }) {
            Ok(())
        } else {
            Err(None)
        }
    }

    // All of a shown garment that there is room for, each where single player would put it.
    fn take_all(&mut self, id: u32) -> Result<(), No> {
        let k = self.state.shown.iter().position(|&s| s == id && id != 0);
        let (k, list) = match (k, self.state.list_of(id)) {
            (Some(k), Some(l)) => (k as u8, l),
            _ => return Err(None),
        };
        let mut i = list.len();
        while i > 1 {
            i -= 1;
            let e = list[i];
            let mut with = self.state.bag.copy();
            let got = with.add(e.item, e.count);
            if got < e.count {
                self.full = Some(e.item);
            }
            if got > 0 {
                self.spread(&with.list, e.item, Cell::new(LYING + k, e.x, e.y));
            }
        }
        if self.steps.len() == 0 {
            return Err(self.full);
        }
        Ok(())
    }

    // `count` of a thing on the ground go to a cell. Only the whole of it can be asked for at once, and only into a free cell (or onto
    // a taken place of the body): else it comes into a free cell of one's own first, and goes on from there.
    fn take_ground(&mut self, id: u32, to: Cell, turned: bool, count: u16) -> Result<(), No> {
        let thing = match self.state.near_at(id) {
            Some(i) => self.state.near[i].0,
            None => return Err(None),
        };
        // (nothing goes into itself)
        if self.id_of(to.place) == id {
            return Err(None);
        }
        let full = Some(thing.item);
        let n = count.min(thing.count);
        if n == 0 {
            return Err(None);
        }
        let whole = n == thing.count;
        let turned = turned && to.place >= INSIDE;
        if to.place == HANDS {
            if let Some(h) = self.state.bag.hand() {
                if h.item != thing.item || h.count >= bag::stack(thing.item) {
                    if (!whole && n != bag::stack(thing.item)) || !self.stow() {
                        return Err(full);
                    }
                }
            }
        }
        if whole && bag::lies(to.place).is_none() && self.wish(Wish::Pick { id: id, to: Some((to, turned)) }) {
            return Ok(());
        }
        // a free cell to take it to, clear of where it is to go
        let mut probe = copy_of(&self.state.bag.list);
        if bag::lies(to.place).is_none() {
            let _ = bag::join(&mut probe, &[bag::loose(thing.item, 1)], to.place, to.x, to.y, turned);
        }
        let s = match bag::spot(&probe, thing.item) {
            Some(s) => s,
            None => return Err(full),
        };
        let temp = Cell::of(&s);
        if !self.wish(Wish::Pick { id: id, to: Some((temp, s.turned)) }) || !self.moved(temp, to, turned, n) {
            return Err(full);
        }
        // (and what was not asked for goes back to the ground)
        if self.state.bag.get(temp).map_or(false, |e| e.item == thing.item) && temp != to && !self.wish(Wish::Drop { from: temp }) {
            return Err(full);
        }
        Ok(())
    }

    fn pick_up(&mut self, id: u32) -> Result<(), No> {
        let thing = match self.state.near_at(id) {
            Some(i) => self.state.near[i].0,
            None => return Err(None),
        };
        if self.wish(Wish::Pick { id: id, to: None }) {
            Ok(())
        } else {
            Err(Some(thing.item))
        }
    }

    fn done(mut self, result: Result<(), No>) -> Plan {
        match result {
            Ok(()) => Plan { steps: self.steps, no: false, full: self.full },
            Err(full) => {
                self.steps.clear();
                Plan { steps: self.steps, no: true, full: full }
            }
        }
    }
}

fn bag_filled(list: &[Entry], place: u8) -> bool {
    place < PLACES && list.iter().any(|e| e.place == INSIDE + place)
}

fn planner(view: &View) -> Planner {
    Planner { state: State::new(view), home: view.home, steps: Vec::new(), full: None }
}

// What is to be asked of the server for an action of the window. (Actions that ask nothing of it give an empty plan.)
pub fn plan(view: &View, a: Action) -> Plan {
    let mut p = planner(view);
    let result = match a {
        Action::Use(cell) => p.use_cell(cell),
        Action::Hold(cell) => p.hold(cell),
        Action::Move { from, to, turned, count } => p.drag(from, to, turned, count),
        Action::Drop(cell) => {
            let all = if cell == NOWHERE { None } else { p.thing(cell) };
            match all {
                Some(e) => p.drop_part(cell, e.count),
                None => Err(None),
            }
        }
        Action::DropPart(cell, count) => p.drop_part(cell, count),
        Action::TakeLying(id) => p.take_all(id),
        Action::PickUp(id) => p.pick_up(id),
        Action::KeyGround { id, key } => {
            let what = p.state.near_at(id).map(|i| p.state.near[i].0.item);
            let result = p.pick_up(id);
            if let (Some(what), Some(last)) = (what, p.steps.last_mut()) {
                last.bind = Some((key, what));
            }
            result
        }
        Action::TakeGround { id, to, turned, count } => p.take_ground(id, to, turned, count),
        _ => Ok(()),
    };
    p.done(result)
}

// What is in the hands is put away (the key of what is held).
pub fn put_away(view: &View) -> Plan {
    let mut p = planner(view);
    let result = match p.state.bag.hand() {
        Some(e) => {
            if p.stow() {
                Ok(())
            } else {
                Err(Some(e.item))
            }
        }
        None => Err(None),
    };
    p.done(result)
}

// ---- the window's colours (invwin's verdict, key_verdict and drop_verdict in a shared world)

pub fn verdict(view: &View, held: &Held, to: Cell, n: u16) -> Verdict {
    let a = match held.from {
        Spot::Cell(from) => Action::Move { from: from, to: to, turned: held.turned, count: n },
        Spot::Near(id) => Action::TakeGround { id: id, to: to, turned: held.turned, count: n },
        _ => return Verdict::No,
    };
    let taken = if bag::lies(to.place).is_some() {
        view.shown_in(to.place).map_or(false, |o| bag::held_list(o.item, 1, o.cargo).map_or(false, |l| bag::index_in(&l, there(to)).is_some()))
    } else {
        bag::index_in(view.list, to).is_some()
    };
    if plan(view, a).no {
        Verdict::No
    } else if taken && held.from != Spot::Cell(to) {
        Verdict::Changes
    } else {
        Verdict::Fits
    }
}

pub fn key_verdict(view: &View, held: &Held) -> Verdict {
    match held.from {
        Spot::Near(id) => {
            let plan = plan(view, Action::PickUp(id));
            if plan.no || plan.steps.iter().any(|s| s.maybe) {
                Verdict::No
            } else {
                Verdict::Fits
            }
        }
        _ => Verdict::Fits,
    }
}

pub fn drop_verdict(view: &View, held: &Held, n: u16) -> Verdict {
    match held.from {
        Spot::Cell(from) => {
            if plan(view, Action::DropPart(from, n)).no {
                Verdict::No
            } else {
                Verdict::Fits
            }
        }
        _ => Verdict::Fits,
    }
}

// ---- the wishes, one at a time

// What has been asked for.
#[derive(Clone, Copy)]
enum Asked {
    Act(Action),
    Key(usize), // the key n + 1
}

pub struct Asking {
    steps: Vec<Step>, // the first one is under way, or the next to go
    sent: bool,
    before: Vec<Entry>,                // what one had when it went,
    before_lying: Option<Vec<Entry>>,  // and what was in the garment that it is about
    waited: f32,
    later: Vec<(Asked, About)>, // asked for meanwhile, with what it is about
    home: Option<Cell>,
    seen: Vec<Entry>, // the bag as it was last looked at, for the keys
    pub selected: Cell,
    pub said: f32,       // seconds left of "No room for that"
    pub done: u32,       // wishes that the server has done,
    pub given_up: u32,   // and rows of them that were dropped (for the checks)
}

// What an asking is about: the thing, and the garments whose sections its cells are in (0: none).
type About = (Option<ItemId>, u32, u32);

impl Asking {
    pub fn new() -> Asking {
        Asking { steps: Vec::new(), sent: false, before: Vec::new(), before_lying: None, waited: 0.0, later: Vec::new(), home: None, seen: Vec::new(), selected: Cell::on(HANDS), said: 0.0, done: 0, given_up: 0 }
    }

    pub fn home(&self) -> Option<Cell> {
        self.home
    }

    // How many wishes and askings are still to be done.
    pub fn waiting(&self) -> usize {
        self.steps.len() + self.later.len()
    }

    // Is anything under way, or waiting to be?
    pub fn busy(&self) -> bool {
        self.steps.len() > 0 || self.later.len() > 0
    }

    fn drop_all(&mut self) {
        self.steps.clear();
        self.later.clear();
        self.sent = false;
        self.waited = 0.0;
    }

    // What an asking is about: it is let be if something else is there by the time its turn comes.
    fn about(view: &View, a: Asked) -> About {
        let of = |place: u8| view.shown_in(place).map_or(0, |o| o.id);
        let near = |id: u32| view.near_of(id).map(|t| t.item);
        let (cell, to) = match a {
            Asked::Act(Action::Use(c)) | Asked::Act(Action::Hold(c)) | Asked::Act(Action::Drop(c)) | Asked::Act(Action::DropPart(c, _)) => (c, 0),
            Asked::Act(Action::Move { from, to, .. }) => (from, of(to.place)),
            Asked::Act(Action::TakeGround { id, to, .. }) => return (near(id), of(to.place), 0),
            Asked::Act(Action::PickUp(id)) | Asked::Act(Action::KeyGround { id, .. }) | Asked::Act(Action::TakeLying(id)) => return (near(id), 0, 0),
            Asked::Act(_) => return (None, 0, 0),
            Asked::Key(n) => return (view.hot[n], 0, 0),
        };
        (view.thing(cell).map(|e| e.item), of(cell.place), to)
    }

    // What the window asks for (invwin.rs): what is one's own is done here, the rest goes to the server.
    pub fn act(&mut self, view: &View, led: &mut Led, a: Action) {
        match a {
            Action::Select(cell) => self.selected = cell,
            Action::Bind(key, cell) => {
                if let Some(e) = view.thing(cell) {
                    led.bag.bind(key, e.item);
                }
            }
            Action::Open(id) => led.clicked = id,
            Action::Close => led.bag_open = false,
            _ => self.ask(view, Asked::Act(a)),
        }
    }

    // The key n + 1: what it names is taken in hand, or put away if it is there; a garment is put on.
    pub fn key(&mut self, view: &View, n: usize) {
        if n < bag::KEYS {
            self.ask(view, Asked::Key(n));
        }
    }

    fn ask(&mut self, view: &View, a: Asked) {
        if self.busy() {
            if self.later.len() < LATER_MOST {
                self.later.push((a, Asking::about(view, a)));
            }
            return;
        }
        let plan = match a {
            Asked::Act(a) => plan(view, a),
            Asked::Key(n) => {
                let what = match view.hot[n] {
                    Some(w) => w,
                    None => return,
                };
                // (in the hands if one is there, else the one that came last)
                let mut cell = None;
                for e in view.list.iter() {
                    if e.item == what {
                        cell = Some(Cell::of(e));
                        if e.place == HANDS {
                            break;
                        }
                    }
                }
                match cell {
                    Some(c) if bag::is_clothing(what) => plan(view, Action::Use(c)),
                    Some(c) if c.place == HANDS => put_away(view),
                    Some(c) => plan(view, Action::Hold(c)),
                    None => return,
                }
            }
        };
        if plan.full.is_some() {
            self.said = SAID;
        }
        self.steps = plan.steps;
    }

    // A wish has been done: where what is in the hands came from.
    fn settled(&mut self, led: &mut Led, step: &Step) {
        let hand = |list: &[Entry]| bag::index_in(list, Cell::on(HANDS)).map(|i| list[i].item);
        match step.wish {
            Wish::Move { from, to, .. } if to.place == HANDS && from.place != HANDS => {
                self.home = if from.place == ON_LINE { None } else { Some(from) };
            }
            _ => {
                if hand(&self.before) != hand(&led.bag.list) {
                    self.home = None;
                }
            }
        }
        if let Some((key, what)) = step.bind {
            led.bag.bind(key, what);
        }
    }

    // The first weapon, food, drink and bandage bind themselves to free keys, as the bag grows.
    fn bind_new(&mut self, led: &mut Led) {
        if same(&self.seen, &led.bag.list, 0) {
            return;
        }
        let count = |list: &[Entry], what: ItemId| list.iter().filter(|e| e.item == what).map(|e| e.count as u32).sum::<u32>();
        for i in 0..led.bag.list.len() {
            let what = led.bag.list[i].item;
            if count(&led.bag.list, what) > count(&self.seen, what) {
                led.bag.bind_first(what);
            }
        }
        self.seen = copy_of(&led.bag.list);
    }

    // Once a frame, after the server has been heard: is the wish under way done, and which goes next (into led.wishes).
    pub fn tick(&mut self, around: &Around, led: &mut Led, dt: f32) {
        self.said = (self.said - dt).max(0.0);
        // (no line, or a new one that has yet to say what one has: nothing that was asked holds any more)
        if !led.placed || !led.told {
            self.drop_all();
            self.home = None;
            return;
        }
        self.bind_new(led);
        if self.sent && self.steps.len() > 0 {
            let step = &self.steps[0];
            let got = if step.any {
                !same(&led.bag.list, &self.before, 0)
            } else {
                same(&led.bag.list, &step.bag, step.unseen)
            };
            let lying = match &step.lying {
                Some((id, l)) => led.cargo_of(*id).map_or(false, |c| same(c, l, 0)),
                None => true,
            };
            let gone = match step.thing {
                Some((id, count)) => !led.shelves.lying.iter().any(|l| l.id == id && l.stack.count == count),
                None => true,
            };
            if got && lying && gone {
                let step = self.steps.remove(0);
                self.settled(led, &step);
                self.sent = false;
                self.waited = 0.0;
                self.done += 1;
            } else {
                // neither as it was nor as it was to be: somebody else has been at it
                let other_bag = !got && !step.any && !same(&led.bag.list, &self.before, step.unseen);
                let other_lying = !lying
                    && match (&self.before_lying, step.lying.as_ref().and_then(|l| led.cargo_of(l.0))) {
                        (Some(b), Some(c)) => !same(b, c, 0),
                        _ => true,
                    };
                self.waited += dt;
                // (the server's answer to what it will not do is none)
                if self.waited > PATIENCE && step.maybe {
                    self.said = SAID;
                }
                if other_bag || other_lying || self.waited > PATIENCE {
                    self.given_up += 1;
                    self.drop_all();
                }
            }
        }
        while self.steps.len() == 0 && self.later.len() > 0 {
            let (a, about) = self.later.remove(0);
            let meanwhile = std::mem::take(&mut self.later);
            let view = around.view(&led.bag, swims(led), Outfit::default(), self.home, self.selected);
            if Asking::about(&view, a) == about {
                self.ask(&view, a);
            }
            self.later = meanwhile;
        }
        if !self.sent && self.steps.len() > 0 {
            led.wishes.push(self.steps[0].wish);
            self.before = copy_of(&led.bag.list);
            self.before_lying = self.steps[0].lying.as_ref().and_then(|l| led.cargo_of(l.0)).map(|c| copy_of(c));
            self.sent = true;
            self.waited = 0.0;
        }
    }
}
