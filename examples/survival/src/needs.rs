// needs - health, food, water, stamina and bleeding of the player. Ported from ZombieGame's survival.js (tickSurvival, tickRegen,
// consumeItem), public/stamina.js and public/status-effects.js. Owner: the needs-and-bag slice.

use crate::item::{ItemDef, Kind};

pub const MAX: f64 = 100.0; // of health, food, water and stamina
pub const FOOD_SECONDS: f64 = 12.0; // one point of food, of water
pub const WATER_SECONDS: f64 = 9.0;
pub const STARVE_DAMAGE: f64 = 3.0; // a second, with food or water at nothing
pub const SPRINT_DRAIN: f64 = 18.0; // stamina a second
pub const STAMINA_REGEN: f64 = 20.0;
pub const REGEN_DELAY: f64 = 1.0; // seconds after spending before it comes back
pub const WINDED_UNTIL: f64 = 12.0; // once empty, no sprinting below this
pub const SWING_COST: f64 = 12.0; // times the weapon's own factor
pub const HEAL_EVERY: f64 = 4.0; // one point of health comes back, when fed, rested and left alone ...
pub const HEAL_QUIET: f64 = 10.0; // ... for this long
pub const BLEED_INTERVAL: f64 = 2.0; // seconds a point of damage, per stack
pub const BLEED_CLOT: f64 = 40.0; // seconds until a stack stops by itself
pub const BLEED_STACKS: u8 = 3;

#[derive(Clone, Copy)]
pub struct Needs {
    pub health: f64,
    pub food: f64,
    pub water: f64,
    pub stamina: f64,
    pub winded: bool,
    pub bleeding: u8, // stacks, 0..BLEED_STACKS
    // timers
    pub regen_wait: f64,  // before stamina comes back
    pub quiet: f64,       // since the last damage
    pub heal_tick: f64,
    pub starve_tick: f64,
    pub bleed_tick: f64,
    pub bleed_left: f64,
}

// What the player did during a step.
#[derive(Clone, Copy)]
pub struct Exertion {
    pub sprinting: bool, // running flat out this step (costs stamina)
    pub moving: bool,
}

// What using an item came to. `Nothing`: it would not have helped, and it is kept.
#[derive(Clone, Copy, PartialEq)]
pub enum Consumed {
    Nothing,
    Ate,
    Drank,
    Healed,
}

impl Needs {
    pub fn new() -> Needs {
        Needs { health: MAX, food: MAX, water: MAX, stamina: MAX, winded: false, bleeding: 0, regen_wait: 0.0, quiet: HEAL_QUIET, heal_tick: 0.0, starve_tick: 0.0, bleed_tick: 0.0, bleed_left: 0.0 }
    }

    // One step of `dt` seconds: food and water run down, starving and bleeding hurt, stamina is spent or comes back, a fed and
    // rested player heals. Answers the damage done in this step (already taken off the health), 0 if none.
    pub fn tick(&mut self, dt: f64, e: Exertion) -> f64 {
        if self.dead() {
            return 0.0;
        }
        self.food = (self.food - dt / FOOD_SECONDS).max(0.0);
        self.water = (self.water - dt / WATER_SECONDS).max(0.0);
        let mut damage = 0.0;
        if self.food <= 0.0 || self.water <= 0.0 {
            self.starve_tick += dt;
            while self.starve_tick >= 1.0 {
                self.starve_tick -= 1.0;
                damage += STARVE_DAMAGE;
            }
        } else {
            self.starve_tick = 0.0;
        }
        if self.bleeding > 0 {
            self.bleed_tick += dt * (self.bleeding as f64);
            while self.bleed_tick >= BLEED_INTERVAL {
                self.bleed_tick -= BLEED_INTERVAL;
                damage += 1.0;
            }
            self.bleed_left -= dt;
            if self.bleed_left <= 0.0 {
                self.bleeding -= 1;
                self.bleed_left = BLEED_CLOT;
            }
        }
        if e.sprinting && e.moving {
            self.spend(SPRINT_DRAIN * dt);
        } else {
            self.regen_wait = (self.regen_wait - dt).max(0.0);
            if self.regen_wait <= 0.0 {
                self.stamina = (self.stamina + STAMINA_REGEN * dt).min(MAX);
            }
        }
        if self.winded && self.stamina >= WINDED_UNTIL {
            self.winded = false;
        }
        if damage > 0.0 {
            self.health = (self.health - damage).max(0.0);
            self.quiet = 0.0;
        }
        self.quiet += dt;
        if self.health < MAX && self.food >= 50.0 && self.water >= 50.0 && self.stamina >= MAX && self.bleeding == 0 && self.quiet >= HEAL_QUIET {
            self.heal_tick += dt;
            if self.heal_tick >= HEAL_EVERY {
                self.heal_tick -= HEAL_EVERY;
                self.health = (self.health + 1.0).min(MAX);
            }
        } else {
            self.heal_tick = 0.0;
        }
        damage
    }

    pub fn dead(&self) -> bool {
        self.health <= 0.0
    }

    // A blow: `damage` off the health, and the quiet time starts again.
    pub fn hurt(&mut self, damage: f64) {
        self.health = (self.health - damage).max(0.0);
        self.quiet = 0.0;
    }

    // One more stack of bleeding.
    pub fn bleed(&mut self) {
        if self.bleeding < BLEED_STACKS {
            self.bleeding += 1;
        }
        self.bleed_left = BLEED_CLOT;
    }

    pub fn can_sprint(&self) -> bool {
        !self.winded && self.stamina > 0.0
    }

    // Is there stamina for a blow whose weapon factor is `factor`?
    pub fn can_swing(&self, factor: f64) -> bool {
        self.stamina >= SWING_COST * factor
    }

    // Takes stamina; running out leaves the player winded.
    pub fn spend(&mut self, amount: f64) {
        let cost = if self.water < 20.0 { amount * 1.5 } else { amount };
        self.stamina = (self.stamina - cost).max(0.0);
        self.regen_wait = REGEN_DELAY;
        if self.stamina <= 0.0 {
            self.winded = true;
        }
    }

    // Eats, drinks or dresses with one of an item. Nothing happens (and the caller keeps the item) if it would not help.
    pub fn consume(&mut self, what: ItemDef) -> Consumed {
        if self.dead() {
            return Consumed::Nothing;
        }
        if what.kind == Kind::Food || what.kind == Kind::Drink {
            if (what.food > 0.0 && self.food < MAX) || (what.water > 0.0 && self.water < MAX) {
                self.food = (self.food + what.food).max(0.0).min(MAX);
                self.water = (self.water + what.water).max(0.0).min(MAX);
                return if what.kind == Kind::Drink { Consumed::Drank } else { Consumed::Ate };
            }
        } else if what.kind == Kind::Heal {
            if self.health < MAX || (what.stops_bleeding && self.bleeding > 0) {
                self.health = (self.health + what.heal).min(MAX);
                if what.stops_bleeding {
                    self.bleeding = 0;
                }
                return Consumed::Healed;
            }
        }
        Consumed::Nothing
    }
}
