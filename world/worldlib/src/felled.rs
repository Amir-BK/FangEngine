// felled - the fences, posts, lamps, small trees and sheds of a shared world that a car has knocked down (docs/design/vehicles.md, "Through
// fences"). The game for one takes such a thing away by an edit of its world (World::break_things); here the edits are not touched, so the
// world stays the one that both ends agree on: a list says what is down, by its exact place, and the chunks' lists of what is solid are the
// seed's without it. What the seed works out from what stands there (where its bicycles are) goes by the seed's fences, down or not. On a client the
// picture alone is made again without it. Taken off the list a thing stands again, at its old place in its chunk's list.

use worldgen::edits;

use crate::breakwall::removals_of;
use crate::cardrive::can_give;
use crate::obstacle::Obstacle;
use crate::world::{World, WASHING_R};

pub const MOST: usize = 512; // so many can be down at once; the next stay standing (and a car goes through them all the same)

// A thing by its kind and its exact place, which is the same number wherever the chunk is made.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Thing {
    pub kind: u8,
    pub x: u64, // the bits of f64, game units
    pub y: u64,
}

impl Thing {
    pub fn of(o: &Obstacle) -> Thing {
        Thing { kind: o.kind, x: o.x.to_bits(), y: o.y.to_bits() }
    }

    pub fn at(&self) -> (f64, f64) {
        (f64::from_bits(self.x), f64::from_bits(self.y))
    }

    fn is(&self, o: &Obstacle) -> bool {
        self.kind == o.kind && self.x == o.x.to_bits() && self.y == o.y.to_bits() && can_give(o)
    }

    // Could a chunk have it in its list?
    fn near(&self, cx: i32, cy: i32) -> bool {
        let (x, y) = self.at();
        (x / 1000.0 - 0.5 - (cx as f64)).abs() < 1.5 && (y / 1000.0 - 0.5 - (cy as f64)).abs() < 1.5
    }
}

impl World {
    pub fn felled(&self) -> &[Thing] {
        &self.felled
    }

    // That thing as it stands in a chunk that is there.
    pub fn standing(&self, t: &Thing) -> Option<Obstacle> {
        for s in self.slots.iter() {
            if s.live && t.near(s.cx, s.cy) {
                if let Some(o) = s.obs.iter().find(|o| t.is(o)) {
                    return Some(*o);
                }
            }
        }
        None
    }

    // A thing lies from now on (`down`), or stands again. False: it is so already, or there is no room for one more.
    pub fn fell(&mut self, t: &Thing, down: bool) -> bool {
        let (x, y) = t.at();
        let had = self.felled.iter().position(|f| f == t);
        if had.is_some() == down || !x.is_finite() || !y.is_finite() || (down && self.felled.len() >= MOST) {
            return false;
        }
        match had {
            Some(k) => {
                self.felled.remove(k);
            }
            None => self.felled.push(*t),
        }
        for i in 0..self.slots.len() {
            if self.slots[i].live && t.near(self.slots[i].cx, self.slots[i].cy) {
                self.fell_in(i);
            }
        }
        true
    }

    // Everything stands again: a client that joins is told anew what is down.
    pub fn reset_felled(&mut self) {
        while let Some(t) = self.felled.last().copied() {
            self.fell(&t, false);
        }
    }

    // The list of the chunk in slot i as the seed has it, but for what lies.
    pub(crate) fn fell_in(&mut self, i: usize) {
        let (cx, cy) = (self.slots[i].cx, self.slots[i].cy);
        let down: Vec<Thing> = self.felled.iter().filter(|t| t.near(cx, cy)).copied().collect();
        if down.is_empty() && self.slots[i].felled.is_empty() {
            return;
        }
        // (vehicles come after all else, and go back there)
        let dressed = self.slots[i].fleeted;
        if dressed {
            self.fleet_strip(i);
        }
        let was = std::mem::take(&mut self.slots[i].felled);
        for (k, o) in was.iter() {
            let k = (*k as usize).min(self.slots[i].obs.len());
            self.slots[i].obs.insert(k, *o);
        }
        let mut now: Vec<(u32, Obstacle)> = Vec::new();
        let all = std::mem::take(&mut self.slots[i].obs);
        let mut stand: Vec<Obstacle> = Vec::with_capacity(all.len());
        for (k, o) in all.iter().enumerate() {
            if down.iter().any(|t| t.is(o)) {
                now.push((k as u32, *o));
            } else {
                stand.push(*o);
            }
        }
        let other = now.len() != was.len() || now.iter().zip(was.iter()).any(|(a, b)| Thing::of(&a.1) != Thing::of(&b.1));
        self.slots[i].obs = stand;
        self.slots[i].felled = now;
        if self.pictures && other {
            self.slots[i].repaint = true;
        }
        if dressed {
            self.fleet_dress(cx, cy);
        }
    }

    // What lies near a place, into `out` after what is in it: what the seed had there.
    pub(crate) fn felled_near(&self, x: f64, y: f64, r: f64, out: &mut Vec<Obstacle>) {
        if self.felled.is_empty() {
            return;
        }
        let cx = (x / 1000.0).floor() as i32;
        let cy = (y / 1000.0).floor() as i32;
        for dy in -1..2 {
            for dx in -1..2 {
                if let Some(i) = self.get(cx + dx, cy + dy) {
                    for (_, o) in self.slots[i].felled.iter() {
                        let reach = o.reach() + r;
                        if (o.x - x) * (o.x - x) + (o.y - y) * (o.y - y) <= reach * reach {
                            out.push(*o);
                        }
                    }
                }
            }
        }
    }

    // The removals that take out of a chunk's picture what lies in it and round it, as World::break_things makes them. None: there is nothing.
    pub(crate) fn felled_edits(&self, cx: i32, cy: i32) -> Option<edits::Edits> {
        if !self.felled.iter().any(|t| t.near(cx, cy)) {
            return None;
        }
        let mut e = self.cache.edits.clone();
        for dy in -1..2 {
            for dx in -1..2 {
                if let Some(i) = self.get(cx + dx, cy + dy) {
                    for (_, o) in self.slots[i].felled.iter() {
                        for kind in removals_of(o) {
                            e.removals.push(edits::Removal { kind: *kind, x: o.x, y: o.y, r: if *kind == edits::WASHING { WASHING_R } else { 1.5 }, line: 0 });
                        }
                    }
                }
            }
        }
        Some(e)
    }
}
