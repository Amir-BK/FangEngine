// squadpanel - Squad's cards and buttons at the foot of the picture (docs/design/squad.md): where they lie, what each does and costs, and whether it can be had now. Here, so
// that a click finds what is drawn; worldvk's squaddraw.rs draws it. A button is its key, or the right mouse button, pressed.

use fang::host::{KEY_B, KEY_C, KEY_F, KEY_FIRE, KEY_G, KEY_R, KEY_RESTART, KEY_V};
use survival::squad as rules;
use survival::weapon;

use crate::invwin::Rect;
use crate::squad::{Phase, Squad};

const EDGE: f64 = 24.0; // all in pixels of a picture of 720 lines
const GAP: f64 = 6.0;
const FOOT: f64 = 12.0;
const HIGH: f64 = 46.0; // a button,
const CARD: (f64, f64) = (176.0, 78.0); // and a card
const BUTTONS: usize = 9;
pub const AIM: u64 = 0; // in the place of a key: the right mouse button

// What there is to click before they go: on the briefing, and beside an open bag.
#[derive(Clone, Copy, PartialEq)]
pub enum Before {
    Equip,
    Go,
    Card(usize), // counted from the top
    Done,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Spot {
    Card(usize), // a unit
    Button(usize),
    Gun, // what the chosen one holds: nothing to press
}

pub struct Button {
    pub key: u64,
    pub word: &'static str, // the key's name
    pub name: &'static str,
    pub price: i32, // points; 0: none
    pub can: bool,
    pub on: bool, // it is in force
    pub tip: String,
}

// How large it is drawn: as high as the picture allows, and no wider.
pub fn scale(size: (i32, i32)) -> f64 {
    (size.1 as f64 / 720.0).min(size.0 as f64 / 1240.0).max(0.4)
}

pub fn inside(r: &Rect, p: [f64; 2]) -> bool {
    p[0] >= r.x as f64 && p[1] >= r.y as f64 && p[0] < (r.x + r.w) as f64 && p[1] < (r.y + r.h) as f64
}

const BRIEFING: (f64, f64) = (620.0, 452.0);
const SIDE: f64 = 210.0; // beside the inventory window, where its list of things to make stands elsewhere

impl Squad {
    pub fn brief_place(&self) -> Rect {
        let (w, h) = self.view.size;
        let u = scale(self.view.size);
        let (wide, high) = ((BRIEFING.0 * u) as i32, (BRIEFING.1 * u) as i32);
        Rect { x: (w - wide) / 2, y: (h - high) / 2, w: wide, h: high }
    }

    // 0: Equip, 1: Go.
    pub fn brief_button(&self, n: usize) -> Rect {
        let u = scale(self.view.size);
        let p = self.brief_place();
        let (pad, gap) = ((28.0 * u) as i32, (GAP * u) as i32);
        let each = (p.w - 2 * pad - gap) / 2;
        Rect { x: p.x + pad + n as i32 * (each + gap), y: p.y + p.h - pad - (HIGH * u) as i32, w: each, h: (HIGH * u) as i32 }
    }

    // Beside an open bag: the four, one under another, and under them (n = 4) the way back.
    pub fn kit_place(&self, n: usize) -> Rect {
        let (w, _) = self.view.size;
        let u = scale(self.view.size);
        let y = 58.0 + n as f64 * (CARD.1 + GAP);
        Rect { x: w - ((EDGE + SIDE) * u) as i32, y: (y * u) as i32, w: (SIDE * u) as i32, h: (if n < 4 { CARD.1 } else { HIGH } * u) as i32 }
    }

    pub fn brief_spot(&self, p: [f64; 2]) -> Option<Before> {
        if self.kit.is_none() {
            return if inside(&self.brief_button(0), p) { Some(Before::Equip) } else if inside(&self.brief_button(1), p) { Some(Before::Go) } else { None };
        }
        for n in 0..self.cards().len() {
            if inside(&self.kit_place(n), p) {
                return Some(Before::Card(n));
            }
        }
        if inside(&self.kit_place(4), p) { Some(Before::Done) } else { None }
    }

    pub fn cards(&self) -> Vec<usize> {
        (0..self.units.len()).filter(|i| self.units[*i].ours && !self.units[*i].bound).collect()
    }

    pub fn button_place(&self, n: usize) -> Rect {
        let (w, h) = self.view.size;
        let u = scale(self.view.size);
        let each = (w as f64 - (2.0 * EDGE + GAP * (BUTTONS - 1) as f64) * u) / BUTTONS as f64;
        Rect { x: (EDGE * u + n as f64 * (each + GAP * u)) as i32, y: h - ((FOOT + HIGH) * u) as i32, w: each as i32, h: (HIGH * u) as i32 }
    }

    // `n` counts the cards from the left.
    pub fn card_place(&self, n: usize) -> Rect {
        let u = scale(self.view.size);
        let y = self.view.size.1 - ((FOOT + HIGH + GAP + CARD.1) * u) as i32;
        Rect { x: ((EDGE + n as f64 * (CARD.0 + GAP)) * u) as i32, y: y, w: (CARD.0 * u) as i32, h: (CARD.1 * u) as i32 }
    }

    pub fn gun_place(&self) -> Rect {
        let u = scale(self.view.size);
        let (c, last) = (self.card_place(5), self.button_place(BUTTONS - 1));
        Rect { x: c.x, y: c.y, w: (last.x + last.w - c.x).max((200.0 * u) as i32), h: c.h }
    }

    pub fn spot(&self, p: [f64; 2]) -> Option<Spot> {
        if self.auto {
            return None;
        }
        for (n, i) in self.cards().iter().enumerate() {
            if inside(&self.card_place(n), p) {
                return Some(Spot::Card(*i));
            }
        }
        for n in 0..self.buttons().len() {
            if inside(&self.button_place(n), p) {
                return Some(Spot::Button(n));
            }
        }
        if self.units[self.chosen].f.gun.is_some() && inside(&self.gun_place(), p) {
            return Some(Spot::Gun);
        }
        None
    }

    pub fn buttons(&self) -> Vec<Button> {
        let k = &self.units[self.chosen];
        let turns = self.in_turns();
        let free = self.orders(self.chosen) && k.act.is_none();
        let gun = weapon::def(k.weapon).gun;
        let pays = |n: i32| free && (!turns || k.ap >= n);
        let hurt = |i: usize| self.units[i].ours && self.units[i].alive && !self.units[i].bound && (self.units[i].bleeds || self.units[i].hp < self.units[i].f.health);
        let button = |key: u64, word: &'static str, name: &'static str, price: i32, can: bool, on: bool, tip: String| Button { key: key, word: word, name: name, price: if turns { price } else { 0 }, can: can, on: on, tip: tip };
        let mut out = vec![
            button(AIM, "Right click", "Aim", rules::AIM, free && gun, k.aims > 0, format!("Each step of {} costs {} points more a shot, and hits better", rules::AIMS, rules::AIM)),
            button(KEY_F, "F", "Burst", rules::BURST, free && rules::bursts(k.weapon), k.burst && rules::bursts(k.weapon), String::from("Three rounds instead of one, each less sure than the last")),
            button(KEY_C, "C", if k.low { "Stand up" } else { "Crouch" }, rules::LOW, pays(rules::LOW), k.low, String::from("Harder to see and to hit, and slower on foot")),
            button(KEY_R, "R", "Reload", rules::RELOAD, gun && k.spare > 0 && k.loaded < weapon::def(k.weapon).magazine && pays(rules::RELOAD), false, format!("{} rounds left besides those in the weapon", k.spare)),
            button(KEY_G, "G", "Grenade", rules::THROW, k.grenades > 0 && pays(rules::THROW), self.throwing, if k.grenades == 0 { String::from("None left") } else { format!("{} left, thrown up to {:.0} m", k.grenades, rules::THROWS) }),
            button(KEY_B, "B", "Bandage", rules::BANDAGE, k.bandages > 0 && (0..self.units.len()).any(hurt) && pays(rules::BANDAGE), false, if k.bandages == 0 { String::from("None left") } else { format!("{} left. For somebody else: B with the pointer on them", k.bandages) }),
            button(KEY_V, "V", "Roofs", 0, true, self.roofs, String::from("Look into every house")),
            button(KEY_FIRE, "Space", "Next", 0, true, false, String::from("The next of the four")),
        ];
        if turns {
            out.push(button(KEY_RESTART, "Enter", "End turn", 0, matches!(self.phase, Phase::Ours | Phase::Stopped) && !self.units.iter().any(|u| u.ours && u.act.is_some()), false, String::from("What points are left serve to act first when somebody comes into sight")));
        }
        out
    }
}
