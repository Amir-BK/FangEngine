// survive_within - what lies in a house within reach, for the inventory window: beside the things on the ground it lists those that a hand can get at from
// where the player stands, whichever way one faces: on the floor, on a table, in a wardrobe whose doors stand open. What is behind a shut front is not
// among them. (Single player: the window of a shared world lists the ground alone, for there the server says what is taken.)

use survival::bag::{self, Cell, Stack, HANDS};
use survival::loot;

use crate::shelves::{distance_to, Key, Thing};
use crate::survive::{EventKind, Survival};
use crate::world::World;

pub const OF_HOUSE: u32 = 1 << 31; // the bit that the ids of these have and those of the things on the ground have not
const SLACK: f64 = 20.0; // the player may have gone on so far since the list was made

// One of them. Its id is its own for as long as it stays within reach.
pub struct Within {
    pub id: u32,
    pub hx: i64, // the house, and which thing of it
    pub hy: i64,
    pub n: u64,
    pub stack: Stack,
}

impl Survival {
    // Once a step: the list, while a window is open. Those that were there stay where they are in it.
    pub(crate) fn look_within(&mut self, world: &World) {
        if !self.ui_open() {
            self.loot.within.clear();
            return;
        }
        let who = self.seeker(None);
        let mut found: Vec<Key> = Vec::new();
        self.loot.shelves.takeable(world, &who, &mut found, &mut self.scratch);
        self.loot.within.retain(|w| found.iter().any(|t| t.hx == w.hx && t.hy == w.hy && t.n == w.n));
        for t in found.iter() {
            let stack = match self.loot.shelves.thing(t.hx, t.hy, t.n) {
                Some(q) => q.stack,
                None => continue,
            };
            match self.loot.within.iter().position(|w| t.hx == w.hx && t.hy == w.hy && t.n == w.n) {
                Some(i) => self.loot.within[i].stack = stack,
                None => {
                    self.loot.named = (self.loot.named + 1) % OF_HOUSE;
                    self.loot.within.push(Within { id: OF_HOUSE | self.loot.named, hx: t.hx, hy: t.hy, n: t.n, stack: stack });
                }
            }
        }
    }

    // The thing with this id as it lies now, if it can still be taken: its house, which one it is, and itself.
    fn within(&self, id: u32) -> Option<(i64, i64, u64, Thing)> {
        let w = self.loot.within.iter().find(|w| w.id == id)?;
        let t = self.loot.shelves.thing(w.hx, w.hy, w.n)?;
        if distance_to(t.x, t.y, self.player.x, self.player.y) > loot::REACH + SLACK {
            return None;
        }
        Some((w.hx, w.hy, w.n, t))
    }

    pub(crate) fn pick_within(&mut self, id: u32) {
        if let Some((hx, hy, n, _)) = self.within(id) {
            self.take_thing(hx, hy, n);
        }
    }

    // `count` of it go to a cell of one's own or of the garment that is open on the ground.
    pub(crate) fn take_within_to(&mut self, id: u32, to: Cell, turned: bool, count: u16) {
        let (hx, hy, n, t) = match self.within(id) {
            Some(q) => q,
            None => return,
        };
        let what = t.stack.item;
        let from = Cell::on(HANDS);
        let mut list = match bag::held_list(what, t.stack.count, &[]) {
            Some(l) => l,
            None => return,
        };
        let left = if let Some(k) = bag::lies(to.place) {
            let mut lying = match self.lying_list(k) {
                Some(l) => l,
                None => return,
            };
            let went = bag::move_across(&mut self.bag, Some(&mut list), from, Some(&mut lying), Cell::new(bag::INSIDE, to.x, to.y), turned, count, &mut self.hand_from);
            if went.is_some() {
                self.set_lying(k, &lying);
            }
            went
        } else {
            bag::move_across(&mut self.bag, Some(&mut list), from, None, to, turned, count, &mut self.hand_from)
        };
        let left = match left {
            Some(l) => l,
            None => {
                self.no_room(what);
                return;
            }
        };
        let rest = bag::index_in(&list, from).map_or(0, |k| list[k].count);
        self.not_empty(what);
        if let Some((x, y)) = self.loot.shelves.took(hx, hy, n, t.stack.count - rest) {
            self.event(EventKind::PickedUp, x, y, t.z, what as f64);
        }
        self.lay_left(left);
    }

    pub(crate) fn key_within(&mut self, id: u32, key: usize) {
        if let Some((hx, hy, n, t)) = self.within(id) {
            let had = self.bag.count(t.stack.item);
            self.take_thing(hx, hy, n);
            if self.bag.count(t.stack.item) > had {
                self.bag.bind(key, t.stack.item);
            }
        }
    }
}
