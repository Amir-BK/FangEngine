// rush - the rules of Onslaught (docs/design/onslaught.md): how many come and when, what a kill is worth, the guns and what makes them better, what is
// thrown, and the three cards a level brings. Pure: the run's state in the world is worldlib's rush.rs, the crowd is its onslaught.rs. The guns' steps, the
// perks and the cards follow ZombieGame's public/onslaught/rules.js and sim/onslaught/offers.js; the pace and the air strike are ours.
// Lengths are game units (3 cm), times seconds, health is a person's 100. What a zombie takes is measured in the horde's own points (a walker has 30).

use crate::blast;
use crate::breaking;
use crate::item::{self, ItemId};
use crate::weapon;

pub const SURVIVE: f64 = 900.0; // so long, and it is won; it goes on after that

// ---- the crowd ---------------------------------------------------------------------------------------------------------------------------------------

// How many are to be alive after so many seconds, linear between the points.
const CROWD_T: [f64; 10] = [0.0, 8.0, 40.0, 90.0, 180.0, 300.0, 450.0, 600.0, 780.0, 900.0];
const CROWD_N: [f64; 10] = [6.0, 16.0, 36.0, 64.0, 120.0, 200.0, 310.0, 460.0, 700.0, 1000.0];

pub fn crowd(t: f64) -> f64 {
    for i in 1..CROWD_T.len() {
        if t < CROWD_T[i] {
            return CROWD_N[i - 1] + (CROWD_N[i] - CROWD_N[i - 1]) * (t - CROWD_T[i - 1]) / (CROWD_T[i] - CROWD_T[i - 1]);
        }
    }
    CROWD_N[CROWD_N.len() - 1] + (t - SURVIVE) * 1.5
}

// They grow tougher: what one has, times this.
pub fn tougher(t: f64) -> f64 {
    1.0 + t / 300.0
}

// Every so often many come at once from one side, brutes among them: how many of both the n-th time (from 1).
pub const WAVE_EVERY: f64 = 90.0;

pub fn wave(n: u32) -> (usize, usize) {
    let n = n as usize;
    ((18 + 10 * n).min(160), n.min(10))
}

// The kinds are the horde's: walker, runner, brute. What one's blow takes, and what its death is worth.
pub const PACE: [f64; 3] = [108.0, 172.0, 78.0]; // game units a second
pub const HARM: [f64; 3] = [7.0, 5.0, 16.0];
pub const HARM_EVERY: f64 = 0.28; // of those who strike in this time only the hardest blow counts: a crowd kills in seconds, not at once
pub const WORTH: [u32; 3] = [1, 1, 8];

// From `level` to the next.
pub fn needed(level: u32) -> u32 {
    let l = level.max(1).min(200) - 1;
    4 + 4 * l + l * l * 2 / 5
}

// ---- what they do to houses ---------------------------------------------------------------------------------------------------------------------------

// The part of its strength that one blow of a zombie of this kind takes from what stands in its way. 0: it does not try (trees and rocks it walks round).
pub fn beats(kind: usize, stuff: u8) -> f64 {
    if stuff == breaking::TREE || stuff == breaking::STONE || stuff == breaking::LAMP {
        return 0.0;
    }
    let bears = blast::strength(stuff);
    if bears <= 0.0 {
        return 0.0;
    }
    let hard = match kind {
        2 => 30.0,
        1 => 2.5,
        _ => 4.0,
    };
    hard / bears
}

pub const BEATS_EVERY: f64 = 1.0; // seconds between two blows of one,
pub const BEATS_AFTER: f32 = 0.7; // and it begins after so long without getting any farther
pub const SHOT_WEARS: f64 = 5.0; // a round takes so many times from a wall or a tree what it does in survival

// ---- the guns ----------------------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
pub struct Gun {
    pub weapon: u8,
    pub item: ItemId,
    pub name: &'static str,
    pub level: u32,    // it is offered from this level on
    pub damage: f64,   // each pellet, in the horde's points
    pub rate: f64,     // shots a second
    pub range: f64,    // it fires by itself at who is so near
    pub pierce: u32,   // so many zombies one round goes through
    pub magazine: u16,
    pub reload: f64,
    pub says: &'static str,
}

pub const GUNS: [Gun; 6] = [
    Gun { weapon: weapon::PISTOL, item: item::PISTOL, name: "Pistol", level: 1, damage: 16.0, rate: 3.2, range: 520.0, pierce: 1, magazine: 12, reload: 1.1, says: "" },
    Gun { weapon: weapon::SMG, item: item::SMG, name: "Submachine gun", level: 3, damage: 10.0, rate: 10.0, range: 480.0, pierce: 1, magazine: 32, reload: 1.5, says: "Fast, light rounds" },
    Gun { weapon: weapon::SHOTGUN, item: item::SHOTGUN, name: "Shotgun", level: 6, damage: 15.0, rate: 1.5, range: 330.0, pierce: 2, magazine: 8, reload: 2.0, says: "A whole fan of pellets, near by" },
    Gun { weapon: weapon::AK, item: item::AK, name: "AK-47", level: 10, damage: 24.0, rate: 7.0, range: 640.0, pierce: 2, magazine: 30, reload: 1.7, says: "Hard rounds that go through two" },
    Gun { weapon: weapon::GARAND, item: item::GARAND, name: "M1 Garand", level: 14, damage: 85.0, rate: 2.4, range: 900.0, pierce: 5, magazine: 8, reload: 1.5, says: "One round through a whole row" },
    Gun { weapon: weapon::CARBINE, item: item::CARBINE, name: "Service rifle", level: 19, damage: 26.0, rate: 11.0, range: 700.0, pierce: 2, magazine: 60, reload: 1.9, says: "Fast and hard, sixty rounds" },
];

// What makes the gun better, step by step. A new gun keeps the steps.
pub const DAMAGE: usize = 0;
pub const RATE: usize = 1;
pub const PIERCE: usize = 2;
pub const HANDS: usize = 3;
pub const LINES: usize = 4;
const LINE_MOST: [u8; LINES] = [6, 5, 4, 4];

// What one is.
pub const FEET: usize = 0;
pub const TOUGH: usize = 1;
pub const MENDS: usize = 2;
pub const ARMOUR: usize = 3;
pub const LEARNS: usize = 4;
pub const PERKS: usize = 5;
const PERK_MOST: [u8; PERKS] = [4, 5, 4, 5, 3];

// What is thrown by itself whenever it is ready.
pub const GRENADES: usize = 0;
pub const BOTTLES: usize = 1;
pub const STRIKE: usize = 2;
pub const THROWN: usize = 3;
const THROWN_MOST: u8 = 5;
const STRIKE_FROM: u32 = 8; // the level the air strike is offered from

// ---- the cards ---------------------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
pub enum Card {
    Gun(usize),   // of GUNS
    Line(usize),  // DAMAGE ...
    Perk(usize),  // FEET ...
    Throw(usize), // GRENADES ...
    Patch,        // when there is nothing else left: health
}

pub const CARDS: usize = 3;
pub const REROLLS: u32 = 2;
pub const PATCH: f64 = 50.0; // the health it gives,
pub const LEVEL_MENDS: f64 = 12.0; // and what every level gives

// What the run has come to, beside the crowd.
#[derive(Clone)]
pub struct Kit {
    pub level: u32,
    pub xp: u32,
    pub owed: u32, // levels whose card has not been taken yet
    pub gun: usize,
    pub lines: [u8; LINES],
    pub perks: [u8; PERKS],
    pub thrown: [u8; THROWN],
    pub offer: Vec<Card>, // open while it is not empty
    pub rerolls: u32,
    part: f64, // of a point that has been learnt
    dice: u32,
}

impl Kit {
    pub fn new(seed: u32) -> Kit {
        Kit { level: 1, xp: 0, owed: 0, gun: 0, lines: [0; LINES], perks: [0; PERKS], thrown: [0; THROWN], offer: Vec::new(), rerolls: REROLLS, part: 0.0, dice: seed | 1 }
    }

    // xorshift: the cards are the run's own, whatever else is drawn by lot in it.
    fn roll(&mut self, n: u32) -> u32 {
        let mut x = self.dice;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.dice = x;
        (x >> 8) % n.max(1)
    }

    // Kills worth `n` points. True: that is a level, or several.
    pub fn learn(&mut self, n: u32) -> bool {
        self.part += n as f64 * (1.0 + 0.15 * self.perks[LEARNS] as f64);
        let whole = self.part.floor();
        self.part -= whole;
        self.xp += whole as u32;
        let was = self.level;
        while self.xp >= needed(self.level) {
            self.xp -= needed(self.level);
            self.level += 1;
            self.owed += 1;
        }
        self.level > was
    }

    // What may be offered, with how often it is.
    fn pool(&self) -> Vec<(Card, u32)> {
        let mut out: Vec<(Card, u32)> = Vec::new();
        for k in 0..GUNS.len() {
            // (none that is weaker than the one in the hands: GUNS goes from the first to the last)
            if k > self.gun && self.level >= GUNS[k].level {
                out.push((Card::Gun(k), 4));
            }
        }
        for k in 0..LINES {
            if self.lines[k] < LINE_MOST[k] {
                out.push((Card::Line(k), if k == HANDS { 2 } else { 4 }));
            }
        }
        for k in 0..PERKS {
            if self.perks[k] < PERK_MOST[k] {
                out.push((Card::Perk(k), 2));
            }
        }
        for k in 0..THROWN {
            if self.thrown[k] < THROWN_MOST && (k != STRIKE || self.level >= STRIKE_FROM) {
                out.push((Card::Throw(k), if self.thrown[k] == 0 { 5 } else { 3 }));
            }
        }
        out
    }

    // Lays three different cards out. The first time one of them is something to throw.
    pub fn deal(&mut self) {
        self.offer.clear();
        let mut pool = self.pool();
        if self.thrown == [0; THROWN] {
            let k = self.roll(2) as usize;
            self.offer.push(Card::Throw(k));
            pool.retain(|c| c.0 != Card::Throw(k));
        }
        // a better gun, where there is one, at every second level at least
        if self.level % 2 == 0 {
            if let Some(at) = pool.iter().position(|c| matches!(c.0, Card::Gun(_))) {
                self.offer.push(pool.remove(at).0);
            }
        }
        while self.offer.len() < CARDS && !pool.is_empty() {
            let all: u32 = pool.iter().map(|c| c.1).sum();
            let mut n = self.roll(all);
            let mut at = 0;
            while n >= pool[at].1 {
                n -= pool[at].1;
                at += 1;
            }
            self.offer.push(pool.remove(at).0);
        }
        if self.offer.len() < CARDS {
            self.offer.push(Card::Patch);
        }
    }

    // Three others, while there are rerolls.
    pub fn deal_again(&mut self) -> bool {
        if self.rerolls == 0 || self.offer.is_empty() {
            return false;
        }
        self.rerolls -= 1;
        self.deal();
        true
    }

    // Takes card `n` of those that lie there. What it was.
    pub fn take(&mut self, n: usize) -> Option<Card> {
        let card = self.offer.get(n).copied()?;
        match card {
            Card::Gun(k) => self.gun = k,
            Card::Line(k) => self.lines[k] += 1,
            Card::Perk(k) => self.perks[k] += 1,
            Card::Throw(k) => self.thrown[k] += 1,
            Card::Patch => {}
        }
        self.offer.clear();
        self.owed = self.owed.saturating_sub(1);
        Some(card)
    }

    // ---- what it all makes ---------------------------------------------------------------------------------------------------------------------------

    pub fn held(&self) -> &'static Gun {
        &GUNS[self.gun]
    }

    pub fn damage(&self) -> f64 {
        self.held().damage * (1.0 + 0.2 * self.lines[DAMAGE] as f64)
    }

    pub fn cooldown(&self) -> f64 {
        1.0 / (self.held().rate * (1.0 + 0.14 * self.lines[RATE] as f64))
    }

    pub fn pierce(&self) -> u32 {
        self.held().pierce + self.lines[PIERCE] as u32
    }

    pub fn magazine(&self) -> u16 {
        (self.held().magazine as f64 * (1.0 + 0.25 * self.lines[HANDS] as f64)).round() as u16
    }

    pub fn reload(&self) -> f64 {
        self.held().reload * (1.0 - 0.14 * self.lines[HANDS] as f64)
    }

    pub fn pace(&self) -> f64 {
        1.0 + 0.07 * self.perks[FEET] as f64
    }

    pub fn health(&self) -> f64 {
        100.0 + 20.0 * self.perks[TOUGH] as f64
    }

    // Health a second.
    pub fn mends(&self) -> f64 {
        0.6 * self.perks[MENDS] as f64
    }

    // Of what a blow would take.
    pub fn takes(&self) -> f64 {
        1.0 - 0.09 * self.perks[ARMOUR] as f64
    }

    // Seconds from one throw of this to the next, how far round it it hurts, and what it takes from who stands in the middle (of the fire: a second).
    pub fn throw(&self, k: usize) -> Throw {
        throw_at(k, self.thrown[k])
    }

    // ---- what the cards say --------------------------------------------------------------------------------------------------------------------------

    // Its name, which step of how many it is (0 of 0: there are none), and what it does.
    pub fn told(&self, card: Card) -> (String, u8, u8, String) {
        let gun = self.held();
        match card {
            Card::Gun(k) => (GUNS[k].name.to_string(), 0, 0, GUNS[k].says.to_string()),
            Card::Line(k) => {
                let mut next = self.clone();
                next.lines[k] += 1;
                let (name, says) = match k {
                    DAMAGE => ("Harder rounds", format!("{}: damage {:.0} to {:.0}", gun.name, self.damage(), next.damage())),
                    RATE => ("Faster fire", format!("{}: {:.1} to {:.1} shots a second", gun.name, 1.0 / self.cooldown(), 1.0 / next.cooldown())),
                    PIERCE => ("Piercing rounds", format!("Each round goes through {} instead of {}", next.pierce(), self.pierce())),
                    _ => ("Quick hands", format!("{} rounds instead of {}, reloaded in {:.1} s", next.magazine(), self.magazine(), next.reload())),
                };
                (name.to_string(), next.lines[k], LINE_MOST[k], says)
            }
            Card::Perk(k) => {
                let (name, says) = match k {
                    FEET => ("Swift feet", "Run 7% faster"),
                    TOUGH => ("Tough", "20 more health, and 20 back now"),
                    MENDS => ("Regeneration", "0.6 health more every second"),
                    ARMOUR => ("Armour", "Everything hurts 9% less"),
                    _ => ("Quick learner", "15% more from every kill"),
                };
                (name.to_string(), self.perks[k] + 1, PERK_MOST[k], says.to_string())
            }
            Card::Throw(k) => {
                let (was, next) = (self.throw(k), throw_at(k, self.thrown[k] + 1));
                let first = self.thrown[k] == 0;
                let says = match k {
                    GRENADES if first => format!("Thrown where they stand thickest, every {:.0} s", next.every),
                    GRENADES => format!("Damage {:.0} to {:.0}, every {:.0} s", was.harm, next.harm, next.every),
                    BOTTLES if first => format!("Burning petrol among them, every {:.0} s", next.every),
                    BOTTLES => format!("Burns {:.0} instead of {:.0} a second, every {:.0} s", next.harm, was.harm, next.every),
                    _ if first => format!("A row of bombs across the crowd, every {:.0} s", next.every),
                    _ => format!("{} bombs instead of {}, every {:.0} s", next.count, was.count, next.every),
                };
                (THROW_NAME[k].to_string(), self.thrown[k] + 1, THROWN_MOST, says)
            }
            Card::Patch => ("Bandages".to_string(), 0, 0, format!("{:.0} health back", PATCH)),
        }
    }
}

pub const THROW_NAME: [&str; THROWN] = ["Grenades", "Fire bottles", "Air strike"];

#[derive(Clone, Copy)]
pub struct Throw {
    pub every: f64,
    pub wide: f64,
    pub harm: f64,
    pub count: u32,
    pub blast: u8, // what goes up (survival::blast), by which walls and trees are broken
}

fn throw_at(k: usize, level: u8) -> Throw {
    let l = level.max(1).min(THROWN_MOST) as f64 - 1.0;
    match k {
        GRENADES => Throw { every: 10.0 - l, wide: 200.0 + 22.0 * l, harm: 110.0 + 50.0 * l, count: 1, blast: if level >= 3 { blast::PIPE_BOMB } else { blast::GRENADE } },
        BOTTLES => Throw { every: 13.0 - l, wide: 150.0 + 15.0 * l, harm: 26.0 + 12.0 * l, count: 1, blast: blast::GRENADE },
        _ => Throw { every: 45.0 - 4.0 * l, wide: 300.0, harm: 260.0 + 60.0 * l, count: 4 + l as u32, blast: blast::CHARGE },
    }
}

// What is left of a blast's harm so far from its middle.
pub fn falls_off(d: f64, wide: f64) -> f64 {
    if d >= wide { 0.0 } else { 1.0 - 0.6 * d / wide }
}
