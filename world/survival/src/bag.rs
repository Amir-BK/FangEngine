// bag - the pockets (10) and the hotbar (keys 1 to 9). Ported from ZombieGame's survival.js (addToInventory, moveItem,
// consumeItem) and public/backpacks.js. Owner: the needs-and-bag slice.
// A hotbar key names a pocket (`hotbar`, `press`); in this stub key n is pocket n - 1. The hand is the pocket the player holds:
// what is in it decides the weapon (weapon::of_item).

use crate::item::{self, ItemId, Kind};
use crate::needs::{Consumed, Needs};

pub const POCKETS: usize = 10;
pub const HOTBAR: usize = 9;

#[derive(Clone, Copy)]
pub struct Stack {
    pub item: ItemId,
    pub count: u16,
}

pub struct Bag {
    pub slots: Vec<Option<Stack>>, // POCKETS of them, always
}

impl Bag {
    pub fn new() -> Bag {
        let mut slots: Vec<Option<Stack>> = Vec::new();
        for _i in 0..POCKETS {
            slots.push(None);
        }
        Bag { slots: slots }
    }

    // What is in pocket `i` (None also for an `i` past the last one).
    pub fn slot(&self, i: usize) -> Option<Stack> {
        if i < self.slots.len() {
            self.slots[i]
        } else {
            None
        }
    }

    // Puts `count` of an item in: first onto its stacks, then into empty pockets. Answers how many went in.
    pub fn add(&mut self, what: ItemId, count: u16) -> u16 {
        let limit = item::def(what).stack;
        let mut left = count;
        for i in 0..self.slots.len() {
            if let Some(s) = self.slots[i] {
                if s.item == what && s.count < limit && left > 0 {
                    let n = left.min(limit - s.count);
                    self.slots[i] = Some(Stack { item: what, count: s.count + n });
                    left -= n;
                }
            }
        }
        for i in 0..self.slots.len() {
            if left > 0 && self.slots[i].is_none() {
                let n = left.min(limit);
                self.slots[i] = Some(Stack { item: what, count: n });
                left -= n;
            }
        }
        count - left
    }

    // Would one more of an item go in?
    pub fn takes(&self, what: ItemId) -> bool {
        let limit = item::def(what).stack;
        self.slots.iter().any(|s| match s {
            Some(s) => s.item == what && s.count < limit,
            None => limit > 0,
        })
    }

    // How many of an item the bag holds.
    pub fn count(&self, what: ItemId) -> u32 {
        let mut n = 0u32;
        for i in 0..self.slots.len() {
            if let Some(s) = self.slots[i] {
                if s.item == what {
                    n += s.count as u32;
                }
            }
        }
        n
    }

    // Takes up to `n` of an item out, from the later pockets first. Answers how many it took.
    pub fn spend(&mut self, what: ItemId, n: u32) -> u32 {
        let mut left = n;
        let mut i = self.slots.len();
        while i > 0 && left > 0 {
            i -= 1;
            if let Some(s) = self.slots[i] {
                if s.item == what {
                    let k = left.min(s.count as u32);
                    left -= k;
                    let rest = s.count - (k as u16);
                    self.slots[i] = if rest == 0 { None } else { Some(Stack { item: what, count: rest }) };
                }
            }
        }
        n - left
    }

    // Takes the whole stack out of a pocket (to drop it).
    pub fn take(&mut self, i: usize) -> Option<Stack> {
        if i >= self.slots.len() {
            return None;
        }
        let s = self.slots[i];
        self.slots[i] = None;
        s
    }

    // Moves a stack onto another pocket: stacks of one item merge up to the stack size, anything else changes places.
    pub fn move_slot(&mut self, from: usize, to: usize) -> bool {
        if from == to || from >= self.slots.len() || to >= self.slots.len() {
            return false;
        }
        let a = match self.slots[from] {
            Some(a) => a,
            None => return false,
        };
        if let Some(b) = self.slots[to] {
            let limit = item::def(b.item).stack;
            if a.item == b.item && b.count < limit {
                let n = a.count.min(limit - b.count);
                self.slots[to] = Some(Stack { item: b.item, count: b.count + n });
                self.slots[from] = if a.count == n { None } else { Some(Stack { item: a.item, count: a.count - n }) };
                return true;
            }
        }
        self.slots[from] = self.slots[to];
        self.slots[to] = Some(a);
        true
    }

    // Eats, drinks or dresses with one of what is in pocket `i`; it is used up if it helped.
    pub fn use_slot(&mut self, i: usize, needs: &mut Needs) -> Consumed {
        let s = match self.slot(i) {
            Some(s) => s,
            None => return Consumed::Nothing,
        };
        let done = needs.consume(item::def(s.item));
        if done != Consumed::Nothing {
            self.slots[i] = if s.count <= 1 { None } else { Some(Stack { item: s.item, count: s.count - 1 }) };
        }
        done
    }

    // The pocket that hotbar key `n` (0 for the key 1) names.
    pub fn hotbar(&self, n: usize) -> Option<usize> {
        if n < HOTBAR {
            Some(n)
        } else {
            None
        }
    }

    // Hotbar key `n` was pressed. Food, drink and bandages are used at once; anything else (also an empty pocket: fists) is taken
    // in hand. `hand` is the pocket held. Answers what was consumed.
    pub fn press(&mut self, n: usize, hand: &mut usize, needs: &mut Needs) -> Consumed {
        let i = match self.hotbar(n) {
            Some(i) => i,
            None => return Consumed::Nothing,
        };
        let usable = match self.slot(i) {
            Some(s) => {
                let k = item::def(s.item).kind;
                k == Kind::Food || k == Kind::Drink || k == Kind::Heal
            }
            None => false,
        };
        if usable {
            return self.use_slot(i, needs);
        }
        *hand = i;
        Consumed::Nothing
    }

    pub fn clear(&mut self) {
        for i in 0..self.slots.len() {
            self.slots[i] = None;
        }
    }

    // Resizes the bag between POCKETS (10) and 20 slots, returning any stacks pushed out when shrinking.
    pub fn resize(&mut self, cap: usize) -> Vec<Stack> {
        let want = cap.max(POCKETS).min(20);
        let mut overflow: Vec<Stack> = Vec::new();
        while self.slots.len() < want {
            self.slots.push(None);
        }
        while self.slots.len() > want {
            if let Some(s) = self.slots.pop() {
                if let Some(st) = s {
                    overflow.push(st);
                }
            }
        }
        overflow
    }
}
