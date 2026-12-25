// pockets - the old bag of 10 to 20 pockets, as single player had it before the grid inventory (docs/design/inventory.md). The multiplayer
// server, its clients and the screen of a shared world still use it, unchanged in behaviour, until protocol 7. That goes for the stack
// sizes too: they are kept here, apart from gamerules_rs::things, since the server and what both roll (`rules`) go by them.

use crate::bag::Stack;
use crate::item::{self, ItemId};

pub const POCKETS: usize = 10;
pub const HOTBAR: usize = 9;
// The items there were when pockets were all there was: what survive_loot::rules mixes in.
pub const ITEMS: usize = 54;

// The most in one pocket.
pub fn stack(id: ItemId) -> u16 {
    match id {
        item::MRE => 5,
        item::BANDAGE => 30,
        item::MEDKIT => 2,
        item::BAT | item::KNIFE | item::HATCHET | item::PISTOL | item::SHOTGUN | item::RIFLE | item::MOSIN | item::GARAND | item::WINCHESTER | item::SMG => 1,
        item::DAYPACK | item::FIELD_PACK | item::HIKING_PACK | item::TACTICAL_PACK | item::CAP | item::BEANIE | item::BOONIE => 1,
        item::JACKET | item::HOODIE | item::VEST | item::CARGO_PANTS | item::TEE | item::JEANS => 1,
        item::FIRE_BOTTLE => 6,
        item::AMMO_9 => 60,
        item::SHELLS => 24,
        item::AMMO_308 => 20,
        item::BREAD | item::CHEESE | item::PEAR | item::JAM | item::BERRIES | item::MUSHROOMS => 6,
        item::NAILS => 50,
        _ => 10,
    }
}

pub struct Pockets {
    pub slots: Vec<Option<Stack>>, // POCKETS of them, always (more with a pack)
}

impl Pockets {
    pub fn new() -> Pockets {
        let mut slots: Vec<Option<Stack>> = Vec::new();
        for _i in 0..POCKETS {
            slots.push(None);
        }
        Pockets { slots: slots }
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
        let limit = stack(what);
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
        let limit = stack(what);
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
            let limit = stack(b.item);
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

    // The pocket that hotbar key `n` (0 for the key 1) names.
    pub fn hotbar(&self, n: usize) -> Option<usize> {
        if n < HOTBAR {
            Some(n)
        } else {
            None
        }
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
