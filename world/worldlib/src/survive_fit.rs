// survive_fit - what is fitted to the guns in the game (docs/design/arms.md, "What is fitted"); the rules are survival::fit's. Owner: the fight
// slice.

use survival::bag::{Cell, Entry, Stack, HANDS, FITTED};
use survival::fit::{self, Dest, Done, Tuned};
use survival::item::{self, ItemId, Kind};
use survival::weapon;

use crate::survive::{EventKind, Survival};

impl Survival {
    // The gun in the hands (or any other kind) as it is now.
    pub fn tuned(&self, w: u8) -> Tuned {
        let mut t = fit::tuned(w, self.fitted.on(w), self.player.lying);
        if let Some(r) = self.rush.as_ref() {
            t.magazine = r.magazine;
            t.reload = r.reload;
            t.bloom *= 0.4;
        }
        t
    }

    // The gun in the hands that parts are put on; None: no gun there, or the switch is off.
    pub fn gun_in_hands(&self) -> Option<u8> {
        let w = self.weapon();
        if self.arms && weapon::def(w).gun { Some(w) } else { None }
    }

    // Would what is in this cell of the bag, used or dragged onto the gun, be fitted rather than anything else?
    pub(crate) fn is_for_the_gun(&self, cell: Cell) -> bool {
        self.gun_in_hands().is_some() && cell.place != HANDS && self.bag.get(cell).map_or(false, |e| item::def(e.item).kind == Kind::Part)
    }

    // What is in a place of the gun in the hands, as a thing of the window.
    pub(crate) fn fitted_at(&self, cell: Cell) -> Option<Entry> {
        let w = self.gun_in_hands()?;
        let slot = cell.x as usize;
        if slot >= fit::SLOTS || cell.y != 0 {
            return None;
        }
        let part = self.fitted.on(w)[slot]?;
        Some(Entry { item: part, count: 1, place: FITTED, x: cell.x, y: 0, turned: false })
    }

    fn part_event(&mut self, kind: EventKind, what: ItemId) {
        let (x, y, z) = (self.player.x, self.player.y, self.player.z);
        self.event(kind, x, y, z, what as f64);
    }

    // A part of the bag goes onto the gun in the hands.
    pub(crate) fn fit_on(&mut self, from: Cell) {
        let w = match self.gun_in_hands() {
            Some(w) => w,
            None => return,
        };
        let what = match self.bag.get(from) {
            Some(e) => e.item,
            None => return,
        };
        match fit::put_on(&mut self.fitted, &mut self.bag, w, from) {
            Done::Yes(_) => {
                self.changed(w);
                self.part_event(EventKind::PartOn, what);
            }
            Done::NoFit => self.part_event(EventKind::NoFit, w as ItemId),
            Done::NoRoom => self.part_event(EventKind::NoRoom, what),
            Done::Nothing => {}
        }
    }

    // A part comes off the gun in the hands.
    pub(crate) fn fit_off(&mut self, cell: Cell, to: Dest) {
        let w = match self.gun_in_hands() {
            Some(w) => w,
            None => return,
        };
        let what = match self.fitted_at(cell) {
            Some(e) => e.item,
            None => return,
        };
        match fit::take_off(&mut self.fitted, &mut self.bag, &mut self.fight.loaded, w, cell.x as usize, to) {
            Done::Yes(fall) => {
                self.changed(w);
                self.part_event(EventKind::PartOff, what);
                if let Some(part) = fall {
                    let (x, y, z) = (self.player.x, self.player.y, self.player.z);
                    self.drop_stack(Stack { item: part, count: 1 }, x, y, z);
                }
            }
            Done::NoRoom => self.part_event(EventKind::NoRoom, what),
            _ => {}
        }
    }

    // The console's `fit PART` and `fit none`, for testers: a part made from nothing goes onto the gun in the hands, by the same rules as
    // one from the bag (what was in its place comes into the bag, as everything does that `none` takes off).
    pub(crate) fn fit_command(&mut self, arg: &str) -> String {
        let usage = "fit PART|none, with a gun in the hands (suppressor, red_dot, scope, foregrip, bipod ...)";
        let w = match self.gun_in_hands() {
            Some(w) => w,
            None => return usage.to_string(),
        };
        if arg == "none" {
            for slot in 0..fit::SLOTS {
                self.fit_off(Cell { place: FITTED, x: slot as u8, y: 0 }, Dest::Room);
            }
            return if self.fitted.on(w) == [None; fit::SLOTS] { "nothing is fitted" } else { "no room in the bag for all of it" }.to_string();
        }
        let what = match item::find(arg) {
            Some(what) if fit::slot_of(what).is_some() => what,
            _ => return usage.to_string(),
        };
        let slot = fit::slot_of(what).unwrap_or(0);
        if !fit::fits(w, what) {
            return fit::no_fit_words(w).to_string();
        }
        if self.fitted.on(w)[slot] != Some(what) {
            let had = self.bag.count(what);
            if self.bag.add(what, 1) == 0 {
                return "no room in the bag".to_string();
            }
            if let Some(cell) = self.bag.find(what) {
                self.fit_on(cell);
            }
            // (it did not go on: what was made goes again)
            if self.fitted.on(w)[slot] != Some(what) && self.bag.count(what) > had {
                if let Some(cell) = self.bag.find(what) {
                    let _ = self.bag.take(cell, 1);
                }
                return "no room in the bag for what would come off".to_string();
            }
        }
        format!("fitted {}", item::def(what).name)
    }

    // A reload of the gun that was changed starts over.
    fn changed(&mut self, w: u8) {
        if self.fight.reloading == w {
            self.fight.reload_left = 0.0;
        }
    }

    // Once a step, after all that can take a gun out of the bag: the parts of a kind of which none is left come off.
    pub(crate) fn fit_let_go(&mut self) {
        if self.fitted.is_empty() {
            return;
        }
        let mut left: Vec<Stack> = Vec::new();
        fit::let_go(&mut self.fitted, &mut self.bag, &mut self.fight.loaded, &mut left);
        for k in 0..left.len() {
            let (x, y, z) = (self.player.x, self.player.y, self.player.z);
            self.drop_stack(left[k], x, y, z);
        }
    }
}
