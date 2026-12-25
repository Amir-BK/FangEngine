// survive_bag - what is done with one's things in single player (docs/design/inventory.md): the keys 1 to 9, what the window asks for, and
// a garment that is open where it lies on the ground. The inventory and its moves are survival::bag's, what lies on the ground survive_loot's.

use survival::bag::{self, Cell, Entry, Stack, FITTED, HANDS, INSIDE, LYING};
use survival::fit::{self, Dest};
use survival::item::{self, ItemId, Kind};
use survival::loot;
use survival::needs::Consumed;
use survival::weapon;

use crate::character::Character;
use crate::invwin::{Found, Gunsmith, Near, Opened, View};
use crate::people::Outfit;
use crate::shelves::distance_to;
use crate::survive::{Action, EventKind, Survival};
use crate::survive_loot::Ground;
use crate::survive_within::OF_HOUSE;

fn usable(what: ItemId) -> bool {
    let k = item::def(what).kind;
    k == Kind::Food || k == Kind::Drink || k == Kind::Heal
}

// A cell of the opened garment, in the list that `lying_list` gives: there the garment is in the hands.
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
                Action::TakeAll => {
                    self.take_all();
                    self.take_all_lying();
                }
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
        } else if cell.place == LYING {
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

    // What is named by a cell, one's own or of the opened garment.
    pub fn thing_in(&self, cell: Cell) -> Option<Entry> {
        if cell.place == FITTED {
            return self.fitted_at(cell);
        }
        if cell.place != LYING {
            return self.bag.get(cell);
        }
        let list = self.lying_list()?;
        match bag::index_in(&list, there(cell)) {
            Some(i) => Some(list[i]),
            None => None,
        }
    }

    // What has (x, y) of a place among its cells, by the cell it is named by; place LYING: of the opened garment.
    pub fn covering(&self, place: u8, x: u8, y: u8) -> Option<Cell> {
        if place == FITTED {
            let cell = Cell::new(FITTED, x, y);
            return self.fitted_at(cell).map(|_e| cell);
        }
        if place != LYING {
            return bag::covering(&self.bag.list, place, x, y);
        }
        let list = self.lying_list()?;
        match bag::covering(&list, INSIDE, x, y) {
            Some(c) => Some(Cell::new(LYING, c.x, c.y)),
            None => None,
        }
    }

    // The garment that is open where it lies, or the crate.
    pub fn lying(&self) -> Option<&Ground> {
        if let Some(k) = self.crate_open() {
            return Some(&self.camp.stores[k].g);
        }
        match self.opened_at() {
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
        if cell.place == LYING {
            let mut list = match self.lying_list() {
                Some(l) => l,
                None => return,
            };
            let parted = match bag::index_in(&list, there(cell)) {
                Some(i) => bag::part(&mut list, i),
                None => return,
            };
            if self.bag.hand_over(&parted, &mut self.hand_from) {
                self.set_lying(&list);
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
        if from.place == FITTED {
            if to.place != FITTED && to.place != LYING {
                self.fit_off(from, Dest::Cell(to, turned));
            }
            return;
        }
        if to.place == FITTED {
            if from.place != LYING && self.is_for_the_gun(from) && fit::slot_of(e.item) == Some(to.x as usize) {
                self.fit_on(from);
            }
            return;
        }
        if to.place == HANDS && from.place != LYING && self.is_for_the_gun(from) {
            self.fit_on(from);
            return;
        }
        if from.place != LYING && to.place != LYING {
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
        let mut list = match self.lying_list() {
            Some(l) => l,
            None => return,
        };
        if from.place == LYING && to.place == LYING {
            if bag::shift_in(&mut list, there(from), there(to), turned, count) {
                self.set_lying(&list);
            }
        } else if to.place == LYING {
            if bag::move_across(&mut self.bag, None, from, Some(&mut list), there(to), turned, count, &mut self.hand_from).is_some() {
                self.set_lying(&list);
            }
        } else {
            match bag::move_across(&mut self.bag, Some(&mut list), there(from), None, to, turned, count, &mut self.hand_from) {
                Some(left) => {
                    self.set_lying(&list);
                    self.lay_left(left);
                }
                None => self.no_room(e.item),
            }
        }
    }

    // Lets fall what is in a cell, with all that is in it.
    pub(crate) fn drop_cell(&mut self, cell: Cell) {
        if cell.place == FITTED {
            self.fit_off(cell, Dest::Ground);
            return;
        }
        let parted = if cell.place == LYING {
            let mut list = match self.lying_list() {
                Some(l) => l,
                None => return,
            };
            let parted = match bag::index_in(&list, there(cell)) {
                Some(i) => bag::part(&mut list, i),
                None => return,
            };
            self.set_lying(&list);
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
        let taken = if cell.place == LYING {
            let mut list = match self.lying_list() {
                Some(l) => l,
                None => return,
            };
            let got = match bag::index_in(&list, there(cell)) {
                Some(i) => bag::take(&mut list, i, count),
                None => return,
            };
            self.set_lying(&list);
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
        let title = self.crate_open().map(|_k| "Storage crate");
        let opened = self.lying().map(|g| Opened { id: g.id, title: title, item: g.stack.item, cargo: &g.cargo });
        let found = match &self.loot.container {
            Some(c) => Some(Found { title: c.title, items: &c.items }),
            None => None,
        };
        let mut near: Vec<Near> = Vec::new();
        for i in 0..self.loot.ground.len() {
            let g = &self.loot.ground[i];
            if self.reaches(g) {
                near.push(Near { id: g.id, item: g.stack.item, count: g.stack.count, cargo: &g.cargo });
            }
        }
        for w in self.loot.within.iter() {
            near.push(Near { id: w.id, item: w.stack.item, count: w.stack.count, cargo: &[] });
        }
        let gun = if self.arms { Some(Gunsmith { fitted: self.fitted, loaded: self.fight.loaded }) } else { None };
        View { gun: gun, list: &self.bag.list, hot: self.bag.hot, home: self.hand_from, bag_open: self.bag_open, found: found, opened: opened, near: near, outfit: outfit, mark: self.selected, shared: None }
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
                let gone = self.loot.ground.remove(i);
                if self.loot.opened == Some(gone.id) {
                    self.loot.opened = None;
                }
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
        if to.place == LYING && self.loot.opened == Some(id) {
            return;
        }
        let what = self.loot.ground[i].stack.item;
        let mut list = match ground_list(&self.loot.ground[i]) {
            Some(l) => l,
            None => return,
        };
        let from = Cell::on(HANDS);
        if to.place == LYING {
            let mut lying = match self.lying_list() {
                Some(l) => l,
                None => return,
            };
            if bag::move_across(&mut self.bag, Some(&mut list), from, Some(&mut lying), there(to), turned, count, &mut self.hand_from).is_some() {
                self.set_lying(&lying);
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
        // (a container and an opened garment are never open at once)
        if to.place == LYING || to.place == FITTED {
            return;
        }
        match bag::move_across(&mut self.bag, Some(&mut list), from, None, to, turned, count, &mut self.hand_from) {
            Some(left) => {
                let rest = match bag::index_in(&list, from) {
                    Some(k) => list[k].count,
                    None => 0,
                };
                self.container_keeps(index, rest);
                self.lay_left(left);
                let (x, y, z) = (self.player.x, self.player.y, self.player.z);
                self.event(EventKind::PickedUp, x, y, z, st.item as f64);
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

    // ---- a garment with things in it, open where it lies ----------------------------------------------------------------

    // The nearest one that can be reached: its id in loot.ground.
    pub fn garment_near(&self) -> Option<u32> {
        let mut near = loot::GROUND_REACH;
        let mut found = None;
        for i in 0..self.loot.ground.len() {
            let g = &self.loot.ground[i];
            let d = distance_to(g.x, g.y, self.player.x, self.player.y);
            if g.cargo.len() > 0 && d <= near && (g.z - self.player.z).abs() < loot::GROUND_REACH {
                near = d;
                found = Some(g.id);
            }
        }
        found
    }

    // Its place in loot.ground; None if it is gone.
    pub fn opened_at(&self) -> Option<usize> {
        let id = self.loot.opened?;
        self.ground_of(id)
    }

    fn ground_of(&self, id: u32) -> Option<usize> {
        for i in 0..self.loot.ground.len() {
            if self.loot.ground[i].id == id {
                return Some(i);
            }
        }
        None
    }

    fn open_lying(&mut self, id: u32) {
        if let Some(i) = self.ground_of(id) {
            let g = &self.loot.ground[i];
            if bag::grid(g.stack.item).0 > 0 && self.reaches(g) {
                self.close_container();
                self.loot.opened = Some(id);
                self.bag_open = true;
            }
        }
    }

    // The opened garment and its things as an inventory of their own: it in the hands, they in place INSIDE.
    pub(crate) fn lying_list(&self) -> Option<Vec<Entry>> {
        ground_list(self.lying()?)
    }

    // What is in it from now on: what `part` gives behind the garment.
    pub(crate) fn set_lying(&mut self, list: &[Entry]) {
        let store = self.crate_open();
        if store.is_some() || self.opened_at().is_some() {
            let mut with: Vec<Entry> = Vec::new();
            for k in 0..list.len() {
                with.push(list[k]);
            }
            if let Some(head) = bag::index_in(&with, Cell::on(HANDS)) {
                let parted = bag::part(&mut with, head);
                let mut cargo: Vec<Entry> = Vec::new();
                for k in 1..parted.len() {
                    cargo.push(parted[k]);
                }
                if let Some(k) = store {
                    self.camp.stores[k].g.cargo = cargo;
                } else if let Some(i) = self.opened_at() {
                    self.loot.ground[i].cargo = cargo;
                }
            }
        }
    }

    fn use_lying(&mut self, cell: Cell, what: ItemId) {
        let mut list = match self.lying_list() {
            Some(l) => l,
            None => return,
        };
        let i = match bag::index_in(&list, there(cell)) {
            Some(i) => i,
            None => return,
        };
        if usable(what) {
            if self.needs.consume(item::def(what)) != Consumed::Nothing {
                let _ = bag::take(&mut list, i, 1);
                self.set_lying(&list);
                self.used(what);
            }
        } else if bag::is_clothing(what) {
            let before = self.bag.hand().map(|e| e.item);
            let parted = bag::part(&mut list, i);
            if let Some(left) = self.bag.put_on(&parted) {
                self.set_lying(&list);
                self.used(what);
                self.lay_left(left);
                self.hand_changed(before);
            }
        } else {
            self.hold_cell(cell);
        }
    }

    // All of the opened garment that there is room for.
    pub(crate) fn take_all_lying(&mut self) {
        let mut list = match self.lying_list() {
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
        self.set_lying(&list);
    }
}
