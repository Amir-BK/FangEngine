// bag - what a player of single player wears and carries (docs/design/inventory.md): the list of gamerules_rs::pack and the keys 1 to 9, and
// the moves that take several of the rules' steps. Such a move is made on a copy of the list, which takes the list's place only when every
// step has gone through: a "no" changes nothing and nothing is lost. A thing is named by its Cell, never by its place in the list.
// A shared world has the same list, which its server changes (world/areas, carry.rt).

use crate::item::{self, ItemId, Kind};
use crate::needs::{Consumed, Needs};
use gamerules_rs::pack;
use gamerules_rs::things;

pub use gamerules_rs::pack::{add, join, part, shape, shift, spot, take, Entry};
pub use gamerules_rs::things::{grid, slot, stack, BACK, HANDS, HEAD, HOLSTER, INSIDE, LEGS, PLACES, SECOND, SHOULDER, SIDE, TOP, VEST};

// Cell::place of the grids of the garments within reach that are shown where they lie, one a slot: LYING + the slot. No places of one's own.
pub const LYING: u8 = 40;
pub const SHOWN: usize = 8;
// The line's one number for a cell of a garment that lies on the ground, whose id goes beside it (wire's ask.rt; a gun in the place SECOND
// has no grid that could be meant by it). Only where a wish to a server is made is a slot turned into both.
pub const ON_LINE: u8 = 24;
// Cell::place of the places of the gun in the hands, x the place (fit.rs): what is there is in no list.
pub const FITTED: u8 = 25;

// The slot whose garment's grid a place is.
pub fn lies(place: u8) -> Option<usize> {
    if place >= LYING && ((place - LYING) as usize) < SHOWN {
        Some((place - LYING) as usize)
    } else {
        None
    }
}
pub const KEYS: usize = 9;

// A thing by itself: on the ground, on a shelf, in a searched container.
#[derive(Clone, Copy)]
pub struct Stack {
    pub item: ItemId,
    pub count: u16,
}

// A cell: a place on the body (then x and y are 0) or the grid INSIDE + place of what is there. The thing whose upper left corner lies
// in it is named by it.
#[derive(Clone, Copy, PartialEq)]
pub struct Cell {
    pub place: u8,
    pub x: u8,
    pub y: u8,
}

impl Cell {
    pub fn new(place: u8, x: u8, y: u8) -> Cell {
        Cell { place: place, x: x, y: y }
    }

    // A place on the body.
    pub fn on(place: u8) -> Cell {
        Cell { place: place, x: 0, y: 0 }
    }

    pub fn of(e: &Entry) -> Cell {
        Cell { place: e.place, x: e.x, y: e.y }
    }
}

// Is it worn (head, top, vest, legs, back)?
pub fn is_clothing(what: ItemId) -> bool {
    let s = things::slot(what);
    s == HEAD || s == TOP || s == VEST || s == LEGS || s == BACK
}

// A thing that is in no list yet.
pub fn loose(what: ItemId, count: u16) -> Entry {
    Entry { item: what, count: count, place: HANDS, x: 0, y: 0, turned: false }
}

pub fn index_in(list: &[Entry], cell: Cell) -> Option<usize> {
    pack::at(list, cell.place, cell.x, cell.y)
}

// The thing that has (x, y) of a place among its cells, by the cell it is named by.
pub fn covering(list: &[Entry], place: u8, x: u8, y: u8) -> Option<Cell> {
    for i in 0..list.len() {
        let e = list[i];
        if e.place != place {
            continue;
        }
        if place < INSIDE {
            return Some(Cell::of(&e));
        }
        let (w, h) = shape(e.item, e.turned);
        if x >= e.x && x - e.x < w && y >= e.y && y - e.y < h {
            return Some(Cell::of(&e));
        }
    }
    None
}

// A thing that is in no list of one's own, with what is in it (place INSIDE, as `part` gives it behind the thing), as a list: it in the
// hands. So the garment that lies on the ground, and any thing there or in a cupboard. None: no such list.
pub fn held_list(what: ItemId, count: u16, cargo: &[Entry]) -> Option<Vec<Entry>> {
    let mut parted: Vec<Entry> = Vec::new();
    parted.push(loose(what, count));
    for k in 0..cargo.len() {
        parted.push(cargo[k]);
    }
    let mut list: Vec<Entry> = Vec::new();
    if !pack::join(&mut list, &parted, HANDS, 0, 0, false) {
        return None;
    }
    Some(list)
}

// Could this lie in the thing just so: every piece in the grid, and on no other? (What comes from a file is not known to.)
pub fn packed(what: ItemId, count: u16, cargo: &[Entry]) -> bool {
    match held_list(what, count, cargo) {
        Some(list) => pack::neat(&list),
        None => false,
    }
}

// The one way `n` of a thing go from a cell to a cell, for the move itself and to try it on copies. `src` and `dst` are the lists they
// come from and go to; None: one's own. (Within one other list: `shift_in`.) None: nothing was done and nothing has changed; else what
// has to lie on the ground.
pub fn move_across(own: &mut Bag, src: Option<&mut Vec<Entry>>, from: Cell, dst: Option<&mut Vec<Entry>>, to: Cell, turned: bool, n: u16, home: &mut Option<Cell>) -> Option<Vec<Entry>> {
    let before = own.hand().map(|e| e.item);
    match src {
        None => match dst {
            None => own.drag(from, to, turned, n, home),
            Some(d) => {
                if !transfer(&mut own.list, from, n, d, to, turned) {
                    return None;
                }
                if own.hand().map(|e| e.item) != before {
                    *home = None;
                }
                Some(Vec::new())
            }
        },
        Some(s) => match dst {
            None => own.fetch(s, from, to, turned, n, home),
            Some(d) => {
                if transfer(s, from, n, d, to, turned) {
                    Some(Vec::new())
                } else {
                    None
                }
            }
        },
    }
}

// The same within one other list: from a cell of the garment in its hands to another.
pub fn shift_in(list: &mut Vec<Entry>, from: Cell, to: Cell, turned: bool, n: u16) -> bool {
    match index_in(list, from) {
        Some(i) => pack::shift(list, i, n, to.place, to.x, to.y, turned),
        None => false,
    }
}

// `n` of what is in `from` of one list go to `to` of another: onto a stack of the same as many as fit, else into free cells. A garment
// with things in it goes only onto a place on the body (or into hands), with them. False: nothing was done.
pub fn transfer(src: &mut Vec<Entry>, from: Cell, n: u16, dst: &mut Vec<Entry>, to: Cell, turned: bool) -> bool {
    let i = match index_in(src, from) {
        Some(i) => i,
        None => return false,
    };
    let e = src[i];
    if n == 0 || n > e.count {
        return false;
    }
    // (a thing may lie on the ground, or in a cupboard, in more than a stack holds: it goes in stacks)
    let full = pack::filled(src, e.place);
    let n = if full { n } else { n.min(things::stack(e.item)) };
    if full {
        if n != e.count {
            return false;
        }
        let mut rest = src.clone();
        let parted = pack::part(&mut rest, i);
        if !pack::join(dst, &parted, to.place, to.x, to.y, turned) {
            return false;
        }
        *src = rest;
        return true;
    }
    if let Some(j) = index_in(dst, to) {
        let b = dst[j];
        let most = things::stack(e.item);
        if b.item == e.item && b.count < most {
            // (the stack leaves and comes back bigger: the lists change by the rules alone, which is what their proof is about)
            let k = n.min(most - b.count);
            let mut with = dst.clone();
            let _ = pack::take(&mut with, j, b.count);
            if !pack::join(&mut with, &[loose(b.item, b.count + k)], b.place, b.x, b.y, b.turned) {
                return false;
            }
            *dst = with;
            let _ = pack::take(src, i, k);
            return true;
        }
    }
    if !pack::join(dst, &[loose(e.item, n)], to.place, to.x, to.y, turned) {
        return false;
    }
    let _ = pack::take(src, i, n);
    true
}

// What a move would do: the window colours the cells under what is carried by it.
#[derive(Clone, Copy, PartialEq)]
pub enum Verdict {
    No,      // nothing would happen
    Fits,    // it would go there
    Changes, // it would join a stack that is there, or change places with what is there
}

// What `pack::part` gave, which is in no list, goes anywhere but the hands of `list`: to `home`, else onto stacks and into free cells,
// else (a garment) onto its place on the body. False: there is no room, and `list` is to be thrown away.
fn settle(list: &mut Vec<Entry>, parted: &[Entry], home: Option<Cell>) -> bool {
    if parted.len() == 0 {
        return false;
    }
    let what = parted[0].item;
    if let Some(h) = home {
        if h.place != HANDS {
            if pack::join(list, parted, h.place, h.x, h.y, false) || (h.place >= INSIDE && pack::join(list, parted, h.place, h.x, h.y, true)) {
                return true;
            }
        }
    }
    if parted.len() == 1 {
        let mut with = list.clone();
        // (`add` uses the hands last, which are no room here)
        if pack::add(&mut with, what, parted[0].count) == parted[0].count && pack::at(&with, HANDS, 0, 0).is_none() {
            *list = with;
            return true;
        }
    }
    is_clothing(what) && pack::join(list, parted, things::slot(what), 0, 0, false)
}

// `parted`, which is in no list, goes into the hands: what was there goes out first. False: `list` is to be thrown away.
fn into_hands(list: &mut Vec<Entry>, parted: &[Entry], home: Option<Cell>) -> bool {
    if let Some(j) = pack::at(list, HANDS, 0, 0) {
        let old = pack::part(list, j);
        if !settle(list, &old, home) {
            return false;
        }
    }
    pack::join(list, parted, HANDS, 0, 0, false)
}

// `parted`, a garment that is in no list, goes onto its place on the body. What was worn there changes with it: into free hands, else it
// is answered, with its things, to lie on the ground (empty: nothing has to). None: nothing was done.
fn onto_body(list: &mut Vec<Entry>, parted: &[Entry]) -> Option<Vec<Entry>> {
    if parted.len() == 0 || !is_clothing(parted[0].item) {
        return None;
    }
    let slot = things::slot(parted[0].item);
    let mut with = list.clone();
    let mut old: Vec<Entry> = Vec::new();
    if let Some(j) = pack::at(&with, slot, 0, 0) {
        old = pack::part(&mut with, j);
    }
    if !pack::join(&mut with, parted, slot, 0, 0, false) {
        return None;
    }
    if old.len() > 0 && pack::join(&mut with, &old, HANDS, 0, 0, false) {
        old.clear();
    }
    *list = with;
    Some(old)
}

const MEDKITS: u8 = 5;

// Is it a backpack?
fn is_pack(e: &Entry) -> bool {
    things::slot(e.item) == BACK
}

// How many cells a garment has inside.
fn room_in(what: ItemId) -> u32 {
    let (across, down) = things::grid(what);
    across as u32 * down as u32
}

// What a key is given to by itself: a weapon, food, drink, a bandage, in a round also a medkit (0: nothing).
fn group(what: ItemId) -> u8 {
    let kind = item::def(what).kind;
    if kind == Kind::Weapon {
        1
    } else if kind == Kind::Food {
        2
    } else if kind == Kind::Drink {
        3
    } else if what == item::BANDAGE {
        4
    } else if what == item::MEDKIT {
        MEDKITS
    } else {
        0
    }
}

pub struct Bag {
    pub list: Vec<Entry>,
    pub hot: [Option<ItemId>; 9], // what the keys 1 to 9 name: a kind of thing, wherever it is
    pub round: bool, // the bag of a round of last one standing: one backpack at a time, and a key for every kind of weapon, bandage and medkit that comes in
}

impl Bag {
    // What everybody starts a life with: a T-shirt and jeans, and nothing in them.
    pub fn new() -> Bag {
        let mut bag = Bag::empty();
        let _ = pack::join(&mut bag.list, &[loose(item::TEE, 1)], TOP, 0, 0, false);
        let _ = pack::join(&mut bag.list, &[loose(item::JEANS, 1)], LEGS, 0, 0, false);
        bag
    }

    // Nothing at all, not even clothes.
    pub fn empty() -> Bag {
        Bag { list: Vec::new(), hot: [None; 9], round: false }
    }

    // As new.
    pub fn clear(&mut self) {
        let round = self.round;
        *self = Bag::new();
        self.round = round;
    }

    pub fn get(&self, cell: Cell) -> Option<Entry> {
        match index_in(&self.list, cell) {
            Some(i) => Some(self.list[i]),
            None => None,
        }
    }

    // What is in the hands.
    pub fn hand(&self) -> Option<Entry> {
        self.get(Cell::on(HANDS))
    }

    // Where one of a kind is: in the hands if one is there, else the one that came last.
    pub fn find(&self, what: ItemId) -> Option<Cell> {
        let mut found = None;
        for i in 0..self.list.len() {
            let e = self.list[i];
            if e.item == what {
                if e.place == HANDS {
                    return Some(Cell::of(&e));
                }
                found = Some(Cell::of(&e));
            }
        }
        found
    }

    pub fn count(&self, what: ItemId) -> u32 {
        pack::count(&self.list, what) as u32
    }

    // Would one more of an item go in?
    pub fn takes(&self, what: ItemId) -> bool {
        let most = things::stack(what);
        for i in 0..self.list.len() {
            if self.list[i].item == what && self.list[i].count < most {
                return true;
            }
        }
        (is_clothing(what) && pack::at(&self.list, things::slot(what), 0, 0).is_none()) || pack::spot(&self.list, what).is_some()
    }

    // Puts up to `n` of an item in; answers how many went in. A garment is put on where its place is free. The first weapon, when the
    // hands are empty, is taken into them; every weapon, and the first food, drink and bandage, are given a free key.
    pub fn add(&mut self, what: ItemId, n: u16) -> u16 {
        let mut got = 0;
        if is_clothing(what) {
            while got < n && self.receive(&[loose(what, 1)]) {
                got += 1;
            }
        } else {
            got = pack::add(&mut self.list, what, n);
        }
        if got > 0 {
            self.bind_first(what);
            self.arm(what);
        }
        got
    }

    // A new garment onto its place, instead of what is worn there with all that is in it: for who is only just being dressed.
    pub fn dress(&mut self, what: ItemId) {
        let place = things::slot(what);
        if !is_clothing(what) {
            return;
        }
        let _ = self.lift(Cell::on(place));
        let _ = pack::join(&mut self.list, &[loose(what, 1)], place, 0, 0, false);
    }

    fn arm(&mut self, what: ItemId) {
        if item::def(what).kind != Kind::Weapon || self.hand().is_some() {
            return;
        }
        let mut weapons = 0;
        for i in 0..self.list.len() {
            if item::def(self.list[i].item).kind == Kind::Weapon {
                weapons += 1;
            }
        }
        if weapons != 1 {
            return;
        }
        if let Some(cell) = self.find(what) {
            if let Some(i) = index_in(&self.list, cell) {
                let n = self.list[i].count;
                let _ = pack::shift(&mut self.list, i, n, HANDS, 0, 0, false);
            }
        }
    }

    // A thing with all that is in it (as `pack::part` gives it) comes in from outside: a garment onto its place if that is free, else
    // into free cells, else into the hands. False: there is no room, and nothing was done.
    pub fn receive(&mut self, parted: &[Entry]) -> bool {
        if parted.len() == 0 {
            return false;
        }
        if self.one_too_many(parted) {
            return false;
        }
        let what = parted[0].item;
        let mut took = false;
        if is_clothing(what) {
            took = pack::join(&mut self.list, parted, things::slot(what), 0, 0, false);
        }
        if !took {
            if let Some(s) = pack::spot(&self.list, what) {
                took = pack::join(&mut self.list, parted, s.place, s.x, s.y, s.turned);
            }
        }
        if !took {
            took = pack::join(&mut self.list, parted, HANDS, 0, 0, false);
        }
        if took {
            for i in 0..parted.len() {
                self.bind_first(parted[i].item);
            }
        }
        took
    }

    // A garment that comes in from outside, with all that is in it, changes with the one that is worn in its place, if that is empty and has
    // less room: else whoever has something in the hands could not take a jacket for the T-shirt they wear. What was worn is answered, to lie
    // on the ground. None: nothing was done.
    pub fn change(&mut self, parted: &[Entry]) -> Option<Vec<Entry>> {
        if parted.len() == 0 || !is_clothing(parted[0].item) {
            return None;
        }
        if self.one_too_many(parted) {
            let had = self.list.iter().find(|e| is_pack(e))?.item;
            return if room_in(had) < room_in(parted[0].item) { self.change_pack(parted) } else { None };
        }
        let place = things::slot(parted[0].item);
        let i = pack::at(&self.list, place, 0, 0)?;
        if pack::filled(&self.list, place) || room_in(self.list[i].item) >= room_in(parted[0].item) {
            return None;
        }
        let mut with = self.list.clone();
        let old = pack::part(&mut with, i);
        if !pack::join(&mut with, parted, place, 0, 0, false) {
            return None;
        }
        self.list = with;
        for i in 0..parted.len() {
            self.bind_first(parted[i].item);
        }
        Some(old)
    }

    // Has one a backpack, worn or carried?
    pub fn has_pack(&self) -> bool {
        self.list.iter().any(is_pack)
    }

    // In a round: would these things bring a second backpack in? (In survival one can be carried in the hands, or empty inside another.)
    fn one_too_many(&self, parted: &[Entry]) -> bool {
        self.round && parted.iter().any(is_pack) && self.has_pack()
    }

    // A backpack from outside goes onto the back in place of the one that one has, and what was in that goes over: into the same cells where they are
    // free, else wherever there is room. The old one is answered, with what found none, to lie on the ground. None: nothing was done.
    fn change_pack(&mut self, parted: &[Entry]) -> Option<Vec<Entry>> {
        if parted.len() == 0 || !is_pack(&parted[0]) {
            return None;
        }
        let i = self.list.iter().position(is_pack)?;
        let mut with = self.list.clone();
        let old = pack::part(&mut with, i);
        if !pack::join(&mut with, parted, BACK, 0, 0, false) {
            return None;
        }
        let mut over: Vec<Entry> = Vec::new();
        for e in old.iter().skip(1) {
            if !pack::join(&mut with, &[loose(e.item, e.count)], INSIDE + BACK, e.x, e.y, e.turned) {
                over.push(*e);
            }
        }
        let mut left: Vec<Entry> = Vec::new();
        left.push(old[0]);
        for e in over.iter() {
            if !settle(&mut with, &[loose(e.item, e.count)], None) {
                left.push(*e);
            }
        }
        self.list = with;
        self.bind_all(parted);
        Some(left)
    }

    // In a round: the keys for what came in by a drag or the like. (Elsewhere only what `add`, `receive` and `change` bring gets one.)
    fn bind_all(&mut self, parted: &[Entry]) {
        if self.round {
            for e in parted.iter() {
                self.bind_first(e.item);
            }
        }
    }

    // Takes up to `n` out of one cell (not a garment with things in it: `lift` takes that).
    pub fn take(&mut self, cell: Cell, n: u16) -> u16 {
        match index_in(&self.list, cell) {
            Some(i) => pack::take(&mut self.list, i, n),
            None => 0,
        }
    }

    // Takes up to `n` of an item out, wherever it is. Answers how many it took.
    pub fn spend(&mut self, what: ItemId, n: u32) -> u32 {
        pack::spend(&mut self.list, what, n.min(65535) as u16) as u32
    }

    // A thing leaves with all that is in it (to drop it): it first, its things behind. Empty: nothing was there.
    pub fn lift(&mut self, cell: Cell) -> Vec<Entry> {
        match index_in(&self.list, cell) {
            Some(i) => pack::part(&mut self.list, i),
            None => Vec::new(),
        }
    }

    // Eats, drinks or dresses a wound with one of what is in a cell; it is used up if it helped.
    pub fn use_at(&mut self, cell: Cell, needs: &mut Needs) -> Consumed {
        let e = match self.get(cell) {
            Some(e) => e,
            None => return Consumed::Nothing,
        };
        let done = needs.consume(item::def(e.item));
        if done != Consumed::Nothing {
            match item::leaves(e.item) {
                Some(rest) => self.turn_into(cell, rest),
                None => {
                    let _ = self.take(cell, 1);
                }
            }
        }
        done
    }

    // One thing becomes another of the same size where it is: a bottle is drunk empty, or filled. (What holds water does not stack.) The key of a
    // canteen goes on naming it, however full it is; that of a water bottle goes on naming the next one.
    pub fn turn_into(&mut self, cell: Cell, what: ItemId) {
        let i = match index_in(&self.list, cell) {
            Some(i) => i,
            None => return,
        };
        let was = self.list[i].item;
        self.list[i].item = what;
        if was != item::WATER && was != item::EMPTY_BOTTLE && self.count(was) == 0 {
            for k in 0..KEYS {
                if self.hot[k] == Some(was) {
                    self.bind(k, what);
                }
            }
        }
        self.bind_first(what); // (one that is filled is a drink, and gets a free key like one that is found)
    }

    // Something that water goes into, and what it is then: a canteen before a bottle, one that is begun before an empty one.
    pub fn to_fill(&self) -> Option<(Cell, ItemId)> {
        for what in [item::HALF_CANTEEN, item::EMPTY_CANTEEN, item::EMPTY_BOTTLE] {
            if let (Some(cell), Some(full)) = (self.find(what), item::filled(what)) {
                return Some((cell, full));
            }
        }
        None
    }

    // The thing in a cell is taken in hand. What was there goes back to `home`, where it came from, else into any room; without room
    // nothing happens. `home` becomes the cell the new one came from.
    pub fn hold(&mut self, cell: Cell, home: &mut Option<Cell>) -> bool {
        let i = match index_in(&self.list, cell) {
            Some(i) => i,
            None => return false,
        };
        if cell.place == HANDS {
            return true;
        }
        let mut with = self.list.clone();
        let parted = pack::part(&mut with, i);
        if !into_hands(&mut with, &parted, *home) {
            return false;
        }
        self.list = with;
        *home = Some(cell);
        true
    }

    // What is in the hands goes back to `home`, else into any room. False: there is none, or the hands are empty.
    pub fn put_away(&mut self, home: &mut Option<Cell>) -> bool {
        let i = match pack::at(&self.list, HANDS, 0, 0) {
            Some(i) => i,
            None => return false,
        };
        let mut with = self.list.clone();
        let old = pack::part(&mut with, i);
        if !settle(&mut with, &old, *home) {
            return false;
        }
        self.list = with;
        *home = None;
        true
    }

    // Puts on the garment in a cell. What was worn there changes with it: into free hands, else it is answered, to lie on the ground.
    // None: nothing was done (no garment, or it is worn already).
    pub fn wear(&mut self, cell: Cell) -> Option<Vec<Entry>> {
        let i = match index_in(&self.list, cell) {
            Some(i) => i,
            None => return None,
        };
        let e = self.list[i];
        if !is_clothing(e.item) || e.place == things::slot(e.item) {
            return None;
        }
        let mut with = self.list.clone();
        let parted = pack::part(&mut with, i);
        match onto_body(&mut with, &parted) {
            Some(left) => {
                self.list = with;
                Some(left)
            }
            None => None,
        }
    }

    // The same for a garment that is not in the list (it lies on the ground, or in one that does).
    pub fn put_on(&mut self, parted: &[Entry]) -> Option<Vec<Entry>> {
        if self.one_too_many(parted) {
            return self.change_pack(parted);
        }
        let left = onto_body(&mut self.list, parted)?;
        self.bind_all(parted);
        Some(left)
    }

    // And a thing that is not in the list is taken in hand.
    pub fn hand_over(&mut self, parted: &[Entry], home: &mut Option<Cell>) -> bool {
        if self.one_too_many(parted) {
            return false;
        }
        let mut with = self.list.clone();
        if !into_hands(&mut with, parted, *home) {
            return false;
        }
        self.list = with;
        *home = None;
        self.bind_all(parted);
        true
    }

    // A drag from one cell to another: a move, a merge or (with `n` less than all) a split. Onto a taken place on the body, or onto full
    // hands, it changes with what is there. None: nothing was done; else what has to lie on the ground.
    pub fn drag(&mut self, from: Cell, to: Cell, turned: bool, n: u16, home: &mut Option<Cell>) -> Option<Vec<Entry>> {
        let i = match index_in(&self.list, from) {
            Some(i) => i,
            None => return None,
        };
        let e = self.list[i];
        let turned = turned && to.place >= INSIDE;
        if from == to && turned == e.turned {
            return None;
        }
        if to.place == HANDS && from.place != HANDS {
            if let Some(h) = self.hand() {
                if h.item != e.item || h.count >= things::stack(e.item) {
                    return if n == e.count && self.hold(from, home) { Some(Vec::new()) } else { None };
                }
            }
        }
        if pack::shift(&mut self.list, i, n, to.place, to.x, to.y, turned) {
            if to.place == HANDS && from.place != HANDS {
                *home = Some(from);
            } else if from.place == HANDS && self.hand().is_none() {
                *home = None;
            }
            return Some(Vec::new());
        }
        if to.place < PLACES && to.place != HANDS && to.place == things::slot(e.item) && n == e.count {
            return self.wear(from);
        }
        None
    }

    // `n` of what is in `from` of a list that is not one's own (a garment that lies there, a thing on the ground or in a
    // container) goes to a cell of one's own: onto a stack or into free cells; onto full hands, or onto the place a garment is worn, it
    // changes with what is there. None: nothing was done and neither list has changed; else what has to lie on the ground.
    pub fn fetch(&mut self, src: &mut Vec<Entry>, from: Cell, to: Cell, turned: bool, n: u16, home: &mut Option<Cell>) -> Option<Vec<Entry>> {
        let i = match index_in(src, from) {
            Some(i) => i,
            None => return None,
        };
        let e = src[i];
        if n == 0 || n > e.count {
            return None;
        }
        let turned = turned && to.place >= INSIDE;
        let before = self.hand().map(|h| h.item);
        // (a second backpack only changes with the first; a thing with things in it is looked at with them)
        let second = self.round && {
            let mut look = src.clone();
            self.one_too_many(&pack::part(&mut look, i))
        };
        if second && to.place != BACK {
            return None;
        }
        if !second && transfer(src, from, n, &mut self.list, to, turned) {
            self.bind_all(&[loose(e.item, n)]);
            if self.hand().map(|h| h.item) != before {
                *home = None;
            }
            return Some(Vec::new());
        }
        let worn = to.place < PLACES && is_clothing(e.item) && to.place == things::slot(e.item);
        if to.place != HANDS && !worn {
            return None;
        }
        // all of it, or all that a stack holds
        let whole = n == e.count;
        if !whole && (pack::filled(src, e.place) || n != things::stack(e.item)) {
            return None;
        }
        let mut rest = src.clone();
        let parted = if whole {
            pack::part(&mut rest, i)
        } else {
            let _ = pack::take(&mut rest, i, n);
            let mut one: Vec<Entry> = Vec::new();
            one.push(loose(e.item, n));
            one
        };
        let left = if to.place == HANDS {
            if !self.hand_over(&parted, home) {
                return None;
            }
            Vec::new()
        } else {
            match self.put_on(&parted) {
                Some(left) => {
                    if self.hand().map(|h| h.item) != before {
                        *home = None;
                    }
                    left
                }
                None => return None,
            }
        };
        *src = rest;
        Some(left)
    }

    // The same things and keys, to try a move on.
    pub fn copy(&self) -> Bag {
        Bag { list: self.list.clone(), hot: self.hot, round: self.round }
    }

    // A key names a kind of thing from now on, and no other key does.
    pub fn bind(&mut self, key: usize, what: ItemId) {
        if key >= KEYS {
            return;
        }
        for k in 0..KEYS {
            if self.hot[k] == Some(what) {
                self.hot[k] = None;
            }
        }
        self.hot[key] = Some(what);
    }

    // Every weapon, and the first food, drink and bandage, bind themselves to free keys; the key of one that is used up goes to the next. In a round
    // so do every kind of bandage, and the medkit. A weapon leaves enough keys for the first of each other kind that has none yet, and a key that
    // names something one has is never taken from it.
    pub fn bind_first(&mut self, what: ItemId) {
        let g = group(what);
        if g == 0 || (g == MEDKITS && !self.round) {
            return;
        }
        let every = g == 1 || (self.round && g >= 4); // (each kind has a key of its own, not the first of them alone)
        let groups = if self.round { MEDKITS + 1 } else { MEDKITS };
        let kept = if g == 1 { (2..groups).filter(|n| !self.hot.iter().flatten().any(|h| group(*h) == *n)).count() } else { 0 };
        let spare = self.hot.iter().filter(|h| h.is_none()).count() > kept;
        let mut stale = None;
        let mut free = None;
        for k in 0..KEYS {
            match self.hot[k] {
                Some(h) => {
                    if h == what {
                        return;
                    }
                    if group(h) == g {
                        if self.count(h) == 0 {
                            stale = stale.or(Some(k));
                        } else if !every {
                            return;
                        }
                    }
                }
                None => {
                    if free.is_none() {
                        free = Some(k);
                    }
                }
            }
        }
        if let Some(k) = stale {
            self.hot[k] = Some(what);
        } else if let (Some(k), true) = (free, spare) {
            self.hot[k] = Some(what);
        }
    }
}
