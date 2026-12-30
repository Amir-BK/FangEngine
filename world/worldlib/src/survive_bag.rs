// survive_bag - what is done with one's things in single player (docs/design/inventory.md): the keys 1 to 9, what the window asks for, and
// the garments that are shown with their grids where they lie on the ground. The inventory and its moves are survival::bag's, what lies on
// the ground survive_loot's.

use survival::bag::{self, Cell, Entry, Stack, FITTED, HANDS, INSIDE, SHOWN};
use survival::fit::{self, Dest};
use survival::item::{self, ItemId, Kind};
use survival::loot;
use survival::needs::Consumed;
use survival::weapon;

use crate::character::Character;
use crate::invwin::{Found, Gunsmith, Near, Shown, View};
use crate::people::Outfit;
use crate::shelves::distance_to;
use crate::survive::{Action, EventKind, Survival};
use crate::survive_loot::Ground;
use crate::survive_within::OF_HOUSE;

fn usable(what: ItemId) -> bool {
    let k = item::def(what).kind;
    k == Kind::Food || k == Kind::Drink || k == Kind::Heal
}

// A cell of a shown garment, in the list that `lying_list` gives: there the garment is in the hands.
pub(crate) fn there(cell: Cell) -> Cell {
    Cell::new(INSIDE, cell.x, cell.y)
}

// A thing on the ground as a list of its own: it in the hands, what is in it in place INSIDE.
fn ground_list(g: &Ground) -> Option<Vec<Entry>> {
    bag::held_list(g.stack.item, g.stack.count, &g.cargo)
}

impl Survival {
    // Is `what` cloth or clothes, and the player bleeding? Then a strip of it will do for a bandage. Ours: the rules' table of items has
    // no use for them.
    pub fn rag(&self, what: ItemId) -> bool {
        self.needs.bleeding > 0 && (what == item::CLOTH || what == item::DIRTY_CLOTHES)
    }

    // It stops the bleeding and mends nothing.
    fn bind_with(&mut self, cell: Cell) {
        if self.bag.take(cell, 1) == 0 {
            return;
        }
        self.needs.bleeding = 0;
        self.needs.bleed_tick = 0.0;
        self.needs.bleed_left = 0.0;
        self.used(item::BANDAGE);
    }

    // The window's mouse and keys ask; done at the start of the next step.
    pub(crate) fn apply_actions(&mut self, _ch: &mut Character) {
        for n in 0..self.actions.len() {
            let a = self.actions[n];
            match a {
                Action::Select(cell) => self.selected = cell,
                Action::Use(cell) => self.use_cell(cell),
                Action::Hold(cell) => self.hold_cell(cell),
                Action::Move { from, to, turned, count } => self.move_cells(from, to, turned, count),
                Action::Drop(cell) => self.drop_cell(cell),
                Action::Bind(key, cell) => self.bind_cell(key, cell),
                Action::Open(id) => self.open_lying(id),
                Action::Take(i) => self.take_from_container(i),
                Action::TakeAll => self.take_all(),
                Action::TakeLying(id) => self.take_all_lying(id),
                Action::Close => {
                    self.bag_open = false;
                    self.close_container();
                    self.craft.active = None;
                    if !self.craft.by_key {
                        self.craft.assembling = None;
                    }
                }
                Action::PickUp(id) => self.pick_up(id),
                Action::TakeGround { id, to, turned, count } => self.take_ground_to(id, to, turned, count),
                Action::KeyGround { id, key } => self.key_ground(id, key),
                Action::TakeFound { index, to, turned, count } => self.take_found_to(index, to, turned, count),
                Action::KeyFound { index, key } => self.key_found(index, key),
                Action::DropPart(cell, count) => self.drop_part(cell, count),
                Action::CraftPlace(rid) => {
                    self.craft.pending_place = Some(rid);
                }
                Action::CraftFeedCell(bp_id, cell) => {
                    self.craft_feed_cell(bp_id, cell);
                }
                Action::CraftFeedLoose(bp_id) => {
                    self.craft_pull_all_loose(bp_id);
                }
                Action::CraftAssemble(bp_id) => {
                    self.craft_start_assemble(bp_id, false);
                }
                Action::CraftRefund(bp_id) => {
                    self.craft_refund(bp_id);
                }
                Action::CraftFocus(bp) => {
                    self.craft.active = bp;
                }
                Action::FortPlan(kind) => self.fort.ask(kind),
            }
        }
        self.actions.clear();
    }

    // What has changed with a thing and can lie nowhere else is at the player's feet.
    pub(crate) fn lay_left(&mut self, left: Vec<Entry>) {
        if left.len() > 0 {
            let (x, y, z) = (self.player.x, self.player.y, self.player.z);
            self.drop_parted(&left, x, y, z);
        }
    }

    // A garment comes in with what is in it (as `bag::part` gives it): in the place of an empty one with less room, which then lies on the
    // ground, else where there is room. False: there is none.
    pub(crate) fn take_garment(&mut self, parted: &[Entry]) -> bool {
        match self.bag.change(parted) {
            Some(old) => {
                self.lay_left(old);
                true
            }
            None => self.bag.receive(parted),
        }
    }

    // Things that are found come in, as many as there is room for. Answers how many.
    pub(crate) fn take_in(&mut self, s: Stack) -> u16 {
        if bag::is_clothing(s.item) && s.count == 1 {
            return self.take_garment(&[bag::loose(s.item, 1)]) as u16;
        }
        self.bag.add(s.item, s.count)
    }

    pub(crate) fn no_room(&mut self, what: ItemId) {
        let (x, y, z) = (self.player.x, self.player.y, self.player.z);
        self.event(EventKind::NoRoom, x, y, z, what as f64);
    }

    // What is in the hands went in some other way than by a key: there is no place it came from.
    pub(crate) fn hand_changed(&mut self, before: Option<ItemId>) {
        if self.bag.hand().map(|e| e.item) != before {
            self.hand_from = None;
        }
    }

    // Eats, drinks, wears or takes in hand what is in a cell.
    fn use_cell(&mut self, cell: Cell) {
        let e = match self.thing_in(cell) {
            Some(e) => e,
            None => return,
        };
        let what = e.item;
        if cell.place == FITTED {
            self.fit_off(cell, Dest::Room);
        } else if bag::lies(cell.place).is_some() {
            self.use_lying(cell, what);
        } else if self.is_for_the_gun(cell) {
            self.fit_on(cell);
        } else if self.rag(what) {
            self.bind_with(cell);
        } else if bag::is_clothing(what) {
            let before = self.bag.hand().map(|e| e.item);
            if let Some(left) = self.bag.wear(cell) {
                self.used(what);
                self.lay_left(left);
                self.hand_changed(before);
            }
        } else if usable(what) {
            if self.bag.use_at(cell, &mut self.needs) != Consumed::Nothing {
                self.used(what);
            }
        } else {
            self.hold_cell(cell);
        }
    }

    // What is named by a cell, one's own or of a shown garment.
    pub fn thing_in(&self, cell: Cell) -> Option<Entry> {
        if cell.place == FITTED {
            return self.fitted_at(cell);
        }
        let k = match bag::lies(cell.place) {
            Some(k) => k,
            None => return self.bag.get(cell),
        };
        let list = self.lying_list(k)?;
        match bag::index_in(&list, there(cell)) {
            Some(i) => Some(list[i]),
            None => None,
        }
    }

    // What has (x, y) of a place among its cells, by the cell it is named by; place LYING + slot: of a shown garment.
    pub fn covering(&self, place: u8, x: u8, y: u8) -> Option<Cell> {
        if place == FITTED {
            let cell = Cell::new(FITTED, x, y);
            return self.fitted_at(cell).map(|_e| cell);
        }
        let k = match bag::lies(place) {
            Some(k) => k,
            None => return bag::covering(&self.bag.list, place, x, y),
        };
        let list = self.lying_list(k)?;
        match bag::covering(&list, INSIDE, x, y) {
            Some(c) => Some(Cell::new(place, c.x, c.y)),
            None => None,
        }
    }

    // The garment that is shown in slot k, or the crate that is open there.
    pub fn lying(&self, k: usize) -> Option<&Ground> {
        if let Some(c) = self.crate_at(k) {
            return Some(&self.camp.stores[c].g);
        }
        match self.shown_at(k) {
            Some(i) => Some(&self.loot.ground[i]),
            None => None,
        }
    }

    // Takes in hand; what was there goes back to where it came from, else into any room, else nothing happens and the player is told.
    fn hold_cell(&mut self, cell: Cell) {
        // (the hands are where the gun is)
        if cell.place == FITTED {
            return;
        }
        let what = match self.thing_in(cell) {
            Some(e) => e.item,
            None => return,
        };
        if let Some(k) = bag::lies(cell.place) {
            let mut list = match self.lying_list(k) {
                Some(l) => l,
                None => return,
            };
            let parted = match bag::index_in(&list, there(cell)) {
                Some(i) => bag::part(&mut list, i),
                None => return,
            };
            if self.bag.hand_over(&parted, &mut self.hand_from) {
                self.set_lying(k, &list);
            } else {
                self.no_room(what);
            }
        } else if !self.bag.hold(cell, &mut self.hand_from) {
            self.no_room(what);
        }
    }

    fn put_hand_away(&mut self) {
        if let Some(e) = self.bag.hand() {
            if !self.bag.put_away(&mut self.hand_from) {
                self.no_room(e.item);
            }
        }
    }

    // Key n (0 for the key 1) was pressed: food, drink and healing are used at once, clothes put on, anything else is taken in hand, and
    // the key of what is in hand puts it away. In a car, a boat or an aircraft only what can be used there: a gun is taken in hand.
    pub(crate) fn press_key(&mut self, n: usize, aboard: bool) {
        let what = match self.bag.hot[n] {
            Some(w) => w,
            None => return,
        };
        let cell = match self.bag.find(what) {
            Some(c) => c,
            None => return,
        };
        if self.rag(what) {
            self.bind_with(cell);
        } else if usable(what) {
            if self.bag.use_at(cell, &mut self.needs) != Consumed::Nothing {
                self.used(what);
            }
        } else if !aboard && self.is_for_the_gun(cell) {
            self.fit_on(cell);
        } else if aboard {
            if weapon::def(item::def(what).weapon).gun {
                self.hold_cell(cell);
            }
        } else if bag::is_clothing(what) {
            self.use_cell(cell);
        } else if cell.place == HANDS {
            self.put_hand_away();
        } else {
            self.hold_cell(cell);
        }
    }

    // The hotbar key (1 to 9) of the first thing of this kind that one has.
    pub fn key_of(&self, kind: Kind) -> Option<usize> {
        for n in 0..self.bag.hot.len() {
            if let Some(what) = self.bag.hot[n] {
                if item::def(what).kind == kind && self.bag.count(what) > 0 {
                    return Some(n + 1);
                }
            }
        }
        None
    }

    fn move_cells(&mut self, from: Cell, to: Cell, turned: bool, count: u16) {
        let e = match self.thing_in(from) {
            Some(e) => e,
            None => return,
        };
        // what is on a gun comes off into a cell of one's own, and nowhere else; onto a place of the gun, or onto the gun, goes a part
        // of the bag
        let (of, into) = (bag::lies(from.place), bag::lies(to.place));
        if from.place == FITTED {
            if to.place != FITTED && into.is_none() {
                self.fit_off(from, Dest::Cell(to, turned));
            }
            return;
        }
        if to.place == FITTED {
            if of.is_none() && self.is_for_the_gun(from) && fit::slot_of(e.item) == Some(to.x as usize) {
                self.fit_on(from);
            }
            return;
        }
        if to.place == HANDS && of.is_none() && self.is_for_the_gun(from) {
            self.fit_on(from);
            return;
        }
        if of.is_none() && into.is_none() {
            match bag::move_across(&mut self.bag, None, from, None, to, turned, count, &mut self.hand_from) {
                Some(left) => self.lay_left(left),
                None => {
                    if to.place == HANDS && from.place != HANDS {
                        self.no_room(e.item);
                    }
                }
            }
            return;
        }
        let k = match of {
            Some(k) => k,
            None => {
                // one's own thing into a garment
                let k = into.unwrap_or(0);
                if let Some(mut list) = self.lying_list(k) {
                    if bag::move_across(&mut self.bag, None, from, Some(&mut list), there(to), turned, count, &mut self.hand_from).is_some() {
                        self.set_lying(k, &list);
                    }
                }
                return;
            }
        };
        let mut list = match self.lying_list(k) {
            Some(l) => l,
            None => return,
        };
        match into {
            Some(j) if j == k => {
                if bag::shift_in(&mut list, there(from), there(to), turned, count) {
                    self.set_lying(k, &list);
                }
            }
            // from one garment into another
            Some(j) => {
                if let Some(mut other) = self.lying_list(j) {
                    if bag::move_across(&mut self.bag, Some(&mut list), there(from), Some(&mut other), there(to), turned, count, &mut self.hand_from).is_some() {
                        self.set_lying(k, &list);
                        self.set_lying(j, &other);
                    }
                }
            }
            None => match bag::move_across(&mut self.bag, Some(&mut list), there(from), None, to, turned, count, &mut self.hand_from) {
                Some(left) => {
                    self.set_lying(k, &list);
                    self.lay_left(left);
                }
                None => self.no_room(e.item),
            },
        }
    }

    // Lets fall what is in a cell, with all that is in it.
    pub(crate) fn drop_cell(&mut self, cell: Cell) {
        if cell.place == FITTED {
            self.fit_off(cell, Dest::Ground);
            return;
        }
        let parted = if let Some(k) = bag::lies(cell.place) {
            let mut list = match self.lying_list(k) {
                Some(l) => l,
                None => return,
            };
            let parted = match bag::index_in(&list, there(cell)) {
                Some(i) => bag::part(&mut list, i),
                None => return,
            };
            self.set_lying(k, &list);
            parted
        } else {
            let before = self.bag.hand().map(|e| e.item);
            let parted = self.bag.lift(cell);
            self.hand_changed(before);
            parted
        };
        self.lay_left(parted);
    }

    fn drop_part(&mut self, cell: Cell, count: u16) {
        let e = match self.thing_in(cell) {
            Some(e) => e,
            None => return,
        };
        if count == 0 {
            return;
        }
        if count >= e.count {
            self.drop_cell(cell);
            return;
        }
        let taken = if let Some(k) = bag::lies(cell.place) {
            let mut list = match self.lying_list(k) {
                Some(l) => l,
                None => return,
            };
            let got = match bag::index_in(&list, there(cell)) {
                Some(i) => bag::take(&mut list, i, count),
                None => return,
            };
            self.set_lying(k, &list);
            got
        } else {
            self.bag.take(cell, count)
        };
        if taken > 0 {
            let (x, y, z) = (self.player.x, self.player.y, self.player.z);
            self.drop_stack(Stack { item: e.item, count: taken }, x, y, z);
        }
    }

    // ---- what lies within reach, and what is in the open container ------------------------------------------------------

    // What the inventory window shows (invwin.rs). `outfit`: the figure's.
    pub fn window_view(&self, outfit: Outfit) -> View<'_> {
        let mut shown: Vec<Shown> = Vec::new();
        for k in 0..SHOWN {
            let is_crate = self.crate_at(k).is_some();
            if let Some(g) = self.lying(k).filter(|g| if is_crate { self.crate_near(g) } else { self.reaches(g) }) {
                shown.push(Shown { slot: k as u8, id: g.id, title: if is_crate { Some("Storage crate") } else { None }, item: g.stack.item, cargo: &g.cargo });
            }
        }
        let found = match &self.loot.container {
            Some(c) => Some(Found { title: c.title, items: &c.items }),
            None => None,
        };
        let mut near: Vec<Near> = Vec::new();
        for i in 0..self.loot.ground.len() {
            let g = &self.loot.ground[i];
            if self.reaches(g) {
                near.push(Near { id: g.id, item: g.stack.item, count: g.stack.count, cargo: &g.cargo, known: true });
            }
        }
        for w in self.loot.within.iter() {
            near.push(Near { id: w.id, item: w.stack.item, count: w.stack.count, cargo: &[], known: true });
        }
        let gun = if self.arms { Some(Gunsmith { fitted: self.fitted, loaded: self.fight.loaded }) } else { None };
        View { gun: gun, list: &self.bag.list, hot: self.bag.hot, round: self.bag.round, home: self.hand_from, bag_open: self.bag_open, found: found, shown: shown, near: near, outfit: outfit, mark: self.selected, whose: "You", shared: None }
    }

    // Can a thing on the ground be reached from where the player stands?
    pub fn reaches(&self, g: &Ground) -> bool {
        distance_to(g.x, g.y, self.player.x, self.player.y) <= loot::GROUND_REACH && (g.z - self.player.z).abs() < loot::GROUND_REACH
    }

    // The thing with this id on the ground, if it can be reached: its place in loot.ground.
    fn in_reach(&self, id: u32) -> Option<usize> {
        let i = self.ground_of(id)?;
        if self.reaches(&self.loot.ground[i]) {
            Some(i)
        } else {
            None
        }
    }

    fn pick_up(&mut self, id: u32) {
        if id & OF_HOUSE != 0 {
            self.pick_within(id);
            return;
        }
        if let Some(i) = self.in_reach(id) {
            self.take_ground(i);
        }
    }

    // What is left of a thing on the ground after some of it went elsewhere: `list` as `ground_list` gave it.
    fn ground_keeps(&mut self, i: usize, list: &mut Vec<Entry>) {
        match bag::index_in(list, Cell::on(HANDS)) {
            Some(head) => {
                let parted = bag::part(list, head);
                let mut cargo: Vec<Entry> = Vec::new();
                for k in 1..parted.len() {
                    cargo.push(parted[k]);
                }
                self.loot.ground[i].stack.count = parted[0].count;
                self.loot.ground[i].cargo = cargo;
            }
            None => {
                let _ = self.loot.ground.remove(i);
            }
        }
    }

    fn take_ground_to(&mut self, id: u32, to: Cell, turned: bool, count: u16) {
        // (onto a gun goes only what is in the bag)
        if to.place == FITTED {
            return;
        }
        if id & OF_HOUSE != 0 {
            self.take_within_to(id, to, turned, count);
            return;
        }
        let i = match self.in_reach(id) {
            Some(i) => i,
            None => return,
        };
        // (nothing goes into itself)
        let into = bag::lies(to.place);
        if into.map_or(false, |k| self.loot.shown[k] == id) {
            return;
        }
        let what = self.loot.ground[i].stack.item;
        let mut list = match ground_list(&self.loot.ground[i]) {
            Some(l) => l,
            None => return,
        };
        let from = Cell::on(HANDS);
        if let Some(k) = into {
            let mut lying = match self.lying_list(k) {
                Some(l) => l,
                None => return,
            };
            if bag::move_across(&mut self.bag, Some(&mut list), from, Some(&mut lying), there(to), turned, count, &mut self.hand_from).is_some() {
                // (the garment first: `ground_keeps` may take an entry out before it)
                self.set_lying(k, &lying);
                self.ground_keeps(i, &mut list);
            } else {
                self.no_room(what);
            }
            return;
        }
        match bag::move_across(&mut self.bag, Some(&mut list), from, None, to, turned, count, &mut self.hand_from) {
            Some(left) => {
                let (x, y, z) = (self.loot.ground[i].x, self.loot.ground[i].y, self.loot.ground[i].z);
                self.ground_keeps(i, &mut list);
                self.lay_left(left);
                self.event(EventKind::PickedUp, x, y, z, what as f64);
            }
            None => self.no_room(what),
        }
    }

    fn key_ground(&mut self, id: u32, key: usize) {
        if id & OF_HOUSE != 0 {
            self.key_within(id, key);
            return;
        }
        let i = match self.in_reach(id) {
            Some(i) => i,
            None => return,
        };
        let what = self.loot.ground[i].stack.item;
        let (entries, count) = (self.loot.ground.len(), self.loot.ground[i].stack.count);
        self.take_ground(i);
        // (all of it went in, or some)
        if self.loot.ground.len() < entries || self.loot.ground[i].stack.count < count {
            self.bag.bind(key, what);
        }
    }

    // Thing `index` of the open container goes to a cell.
    fn take_found_to(&mut self, index: usize, to: Cell, turned: bool, count: u16) {
        let st = match &self.loot.container {
            Some(c) if index < c.items.len() => c.items[index],
            _ => return,
        };
        let mut list: Vec<Entry> = Vec::new();
        list.push(bag::loose(st.item, st.count));
        let from = Cell::on(HANDS);
        if to.place == FITTED {
            return;
        }
        let into = bag::lies(to.place);
        let mut lying = match into {
            Some(k) => self.lying_list(k),
            None => None,
        };
        if into.is_some() && lying.is_none() {
            return;
        }
        let dst = if into.is_some() { there(to) } else { to };
        match bag::move_across(&mut self.bag, Some(&mut list), from, lying.as_mut(), dst, turned, count, &mut self.hand_from) {
            Some(left) => {
                let rest = match bag::index_in(&list, from) {
                    Some(k) => list[k].count,
                    None => 0,
                };
                self.container_keeps(index, rest);
                self.lay_left(left);
                // (into a garment on the ground it has not been picked up)
                if let (Some(k), Some(l)) = (into, &lying) {
                    self.set_lying(k, l);
                } else {
                    let (x, y, z) = (self.player.x, self.player.y, self.player.z);
                    self.event(EventKind::PickedUp, x, y, z, st.item as f64);
                }
            }
            None => self.no_room(st.item),
        }
    }

    fn key_found(&mut self, index: usize, key: usize) {
        let st = match &self.loot.container {
            Some(c) if index < c.items.len() => c.items[index],
            _ => return,
        };
        let had = self.bag.count(st.item);
        self.take_from_container(index);
        if self.bag.count(st.item) > had {
            self.bag.bind(key, st.item);
        }
    }

    // A thing dragged onto a key.
    fn bind_cell(&mut self, key: usize, cell: Cell) {
        if cell.place == FITTED {
            return;
        }
        if let Some(e) = self.thing_in(cell) {
            self.bag.bind(key, e.item);
        }
    }

    // ---- the garments that are shown with their grids where they lie ------------------------------------------------------

    // Which they are (loot.shown, a slot each), brought up to date once a step: all that can be reached and have something in them, the
    // nearest first as they come, and those that a click has made sections of. One keeps its slot for as long as it is shown, so that a
    // cell goes on meaning the same thing. A crate that E has opened has the first slot (survive_camp.rs). With neither the bag nor a container open there are none; they shut and hide nothing.
    pub(crate) fn show_lying(&mut self) {
        if !self.ui_open() {
            self.loot.shown = [0; SHOWN];
            return;
        }
        for k in 0..SHOWN {
            let there = match self.crate_at(k) {
                Some(c) => self.crate_near(&self.camp.stores[c].g),
                None => self.in_reach(self.loot.shown[k]).is_some(),
            };
            if !there {
                self.loot.shown[k] = 0;
            }
        }
        for k in 0..SHOWN {
            if self.loot.shown[k] != 0 {
                continue;
            }
            let mut best = 1.0e18;
            let mut found = 0;
            for i in 0..self.loot.ground.len() {
                let g = &self.loot.ground[i];
                if g.cargo.len() == 0 || bag::grid(g.stack.item).0 == 0 || !self.reaches(g) || self.loot.shown.contains(&g.id) {
                    continue;
                }
                let d = distance_to(g.x, g.y, self.player.x, self.player.y);
                if d < best {
                    best = d;
                    found = g.id;
                }
            }
            self.loot.shown[k] = found;
        }
    }

    // Its place in loot.ground, of the garment in slot k; None: there is none.
    pub fn shown_at(&self, k: usize) -> Option<usize> {
        match self.loot.shown.get(k) {
            Some(&id) if id != 0 => self.ground_of(id),
            _ => None,
        }
    }

    // The slot of the garment with this id.
    fn slot_of_shown(&self, id: u32) -> Option<usize> {
        self.loot.shown.iter().position(|&s| s == id && id != 0)
    }

    fn ground_of(&self, id: u32) -> Option<usize> {
        for i in 0..self.loot.ground.len() {
            if self.loot.ground[i].id == id {
                return Some(i);
            }
        }
        None
    }

    // A click makes a section of a garment: in a free slot, with all taken in the last one. (One in a house is taken first.)
    fn open_lying(&mut self, id: u32) {
        if id & OF_HOUSE != 0 || self.slot_of_shown(id).is_some() {
            return;
        }
        if let Some(i) = self.in_reach(id) {
            if bag::grid(self.loot.ground[i].stack.item).0 > 0 {
                let k = self.loot.shown.iter().position(|&s| s == 0).unwrap_or(SHOWN - 1);
                self.loot.shown[k] = id;
            }
        }
    }

    // The shown garment of slot k, or the crate, and its things as an inventory of their own: it in the hands, they in place INSIDE.
    pub(crate) fn lying_list(&self, k: usize) -> Option<Vec<Entry>> {
        ground_list(self.lying(k)?)
    }

    // What is in it from now on: what `part` gives behind the garment.
    pub(crate) fn set_lying(&mut self, k: usize, list: &[Entry]) {
        let store = self.crate_at(k);
        if store.is_some() || self.shown_at(k).is_some() {
            let mut with: Vec<Entry> = Vec::new();
            for n in 0..list.len() {
                with.push(list[n]);
            }
            if let Some(head) = bag::index_in(&with, Cell::on(HANDS)) {
                let parted = bag::part(&mut with, head);
                let mut cargo: Vec<Entry> = Vec::new();
                for n in 1..parted.len() {
                    cargo.push(parted[n]);
                }
                if let Some(c) = store {
                    self.camp.stores[c].g.cargo = cargo;
                } else if let Some(i) = self.shown_at(k) {
                    self.loot.ground[i].cargo = cargo;
                }
            }
        }
    }

    fn use_lying(&mut self, cell: Cell, what: ItemId) {
        let k = match bag::lies(cell.place) {
            Some(k) => k,
            None => return,
        };
        let mut list = match self.lying_list(k) {
            Some(l) => l,
            None => return,
        };
        let i = match bag::index_in(&list, there(cell)) {
            Some(i) => i,
            None => return,
        };
        if usable(what) {
            if self.needs.consume(item::def(what)) != Consumed::Nothing {
                match item::leaves(what) {
                    Some(rest) => list[i].item = rest,
                    None => {
                        let _ = bag::take(&mut list, i, 1);
                    }
                }
                self.set_lying(k, &list);
                self.used(what);
            }
        } else if bag::is_clothing(what) {
            let before = self.bag.hand().map(|e| e.item);
            let parted = bag::part(&mut list, i);
            if let Some(left) = self.bag.put_on(&parted) {
                self.set_lying(k, &list);
                self.used(what);
                self.lay_left(left);
                self.hand_changed(before);
            }
        } else {
            self.hold_cell(cell);
        }
    }

    // All of a shown garment that there is room for.
    pub(crate) fn take_all_lying(&mut self, id: u32) {
        let k = match self.slot_of_shown(id) {
            Some(k) => k,
            None => return,
        };
        let mut list = match self.lying_list(k) {
            Some(l) => l,
            None => return,
        };
        let mut i = list.len();
        while i > 1 {
            i -= 1;
            let e = list[i];
            let got = self.bag.add(e.item, e.count);
            if got == 0 {
                self.no_room(e.item);
                continue;
            }
            let _ = bag::take(&mut list, i, got);
            let (x, y, z) = (self.player.x, self.player.y, self.player.z);
            self.event(EventKind::PickedUp, x, y, z, e.item as f64);
        }
        self.set_lying(k, &list);
    }
}
