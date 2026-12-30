// needs - health, food, water, stamina and bleeding of the player. Ported from ZombieGame's survival.js (tickSurvival, tickRegen,
// consumeItem), public/stamina.js and public/status-effects.js (bleeding) and sim/players.js (the order of one step). Owner: the
// needs-and-bag slice. The arithmetic is the original's, operation by operation, so that tools/golden/survival-needs.mjs can compare
// the two bit for bit. Times are seconds on the player's own clock (`clock`, the original's moveClock), advanced by each step.
//
// One step, in the order of sim/players.js: food and water run down, starving hurts (a damage that kills ends the step), bleeding
// hurts (the same), health regenerates when fed, rested and left alone, then stamina is spent (sprinting) or comes back.
// Differences on purpose are in docs/design/survival.md ("As built: needs and bag").

use crate::item::{ItemDef, Kind};

pub const MAX: f64 = 100.0; // of health, food, water and stamina
pub const FOOD_SECONDS: f64 = 12.0; // food runs down one point in this many seconds, water in WATER_SECONDS
pub const WATER_SECONDS: f64 = 9.0;
pub const STARVE_DAMAGE: f64 = 3.0; // a whole second of starving costs this much health (survival.js deprivation)
pub const SPRINT_DRAIN: f64 = 18.0; // stamina a second
pub const STAMINA_REGEN: f64 = 20.0; // stamina a second, once it may come back
pub const KILL_STAMINA: f64 = 15.0; // ours: what a kill gives back at once
pub const REGEN_DELAY: f64 = 1.0; // seconds after spending before it comes back
pub const WINDED_UNTIL: f64 = 12.0; // once empty, no sprinting below this
pub const SWING_COST: f64 = 12.0; // times the weapon's own factor
pub const THIRST_BELOW: f64 = 20.0; // with less water than this, spending costs THIRST_MULT more
pub const THIRST_MULT: f64 = 1.5;
pub const HEAL_EVERY: f64 = 4.0; // one point of health comes back, when fed, rested and left alone ...
pub const HEAL_QUIET: f64 = 10.0; // ... for this long since the last damage
pub const REGEN_MIN: f64 = 50.0; // ... with food and with water at least this
pub const BLEED_INTERVAL: f64 = 2.0; // seconds a point of damage, per stack
pub const BLEED_CLOT: f64 = 40.0; // seconds until a stack stops by itself
pub const BLEED_STACKS: u8 = 3;
pub const SWIM_DRAIN: f64 = 9.0; // stamina a second of swimming fast: half a sprint's
pub const DROWN_AFTER: f64 = 6.0; // seconds in the water with no stamina before it is taken in,
pub const DROWN_DAMAGE: f64 = 3.0; // and what each second after that costs

// hurt_at before any damage (the original's lastHurtAt undefined): quiet for ever
const NEVER: f64 = -1.0e300;

// What the player died of (the death screen says it). `Alive`: of nothing yet.
#[derive(Clone, Copy, PartialEq)]
pub enum End {
    Alive,
    Thirst,
    Hunger,
    Bleeding,
    Drowned,
    Killed,
}

#[derive(Clone, Copy)]
pub struct Needs {
    pub health: f64,
    pub food: f64,
    pub water: f64,
    pub stamina: f64,
    pub winded: bool,
    pub bleeding: u8, // stacks, 0..BLEED_STACKS
    // timers. regen_wait and quiet are shown for the reader; the rules compare the clock fields below.
    pub regen_wait: f64,  // seconds until stamina may come back (regen_at - clock, refreshed each step)
    pub quiet: f64,       // seconds since the last damage (clock - hurt_at, refreshed each step)
    pub heal_tick: f64,   // health regeneration carried between steps (regenTick)
    pub starve_tick: f64, // deprivation carried between steps: seconds of starving not yet paid as damage
    pub bleed_tick: f64,  // bleeding carried between steps (the status's tick)
    pub bleed_left: f64,  // seconds until the newest stack clots
    // the clock. Added to by the rules: the player's own time, the original's moveClock.
    pub clock: f64,
    pub regen_at: f64, // the clock at which stamina may come back (staminaRegenAt)
    pub hurt_at: f64,  // the clock at the last damage (lastHurtAt)
    pub drown_tick: f64, // seconds spent swimming with no stamina, less those paid for as damage
    pub end: End,
    pub pace: f64, // how fast food and water run down, 1 as in the original (mode.rs: appetite)
}

// What the player did during a step.
#[derive(Clone, Copy)]
pub struct Exertion {
    pub sprinting: bool, // wants to run flat out this step (costs stamina if it can)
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
        Needs {
            health: MAX,
            food: MAX,
            water: MAX,
            stamina: MAX,
            winded: false,
            bleeding: 0,
            regen_wait: 0.0,
            quiet: HEAL_QUIET,
            heal_tick: 0.0,
            starve_tick: 0.0,
            bleed_tick: 0.0,
            bleed_left: 0.0,
            clock: 0.0,
            regen_at: 0.0,
            hurt_at: NEVER,
            drown_tick: 0.0,
            end: End::Alive,
            pace: 1.0,
        }
    }

    // One step of `dt` seconds (tickSurvival, tickStatuses, tickRegen, then spendStamina or regenStamina). Answers the damage
    // done in this step (starving and bleeding, already taken off the health). A step in which the player dies stops there.
    // A dead player is not ticked at all.
    pub fn tick(&mut self, dt: f64, e: Exertion) -> f64 {
        if self.dead() || !(dt > 0.0) {
            return 0.0;
        }
        // food and water run down. The starving time counts from the moment the first of them ran out inside this step.
        let (food_seconds, water_seconds) = (FOOD_SECONDS / self.pace, WATER_SECONDS / self.pace);
        let until_empty = (self.food * food_seconds).min(self.water * water_seconds);
        self.food = (self.food - dt / food_seconds).min(MAX).max(0.0);
        self.water = (self.water - dt / water_seconds).min(MAX).max(0.0);
        let mut damage = 0.0;
        if self.food <= 0.0 || self.water <= 0.0 {
            let lost = dt - dt.min(until_empty);
            self.starve_tick += lost.max(0.0);
            let full = self.starve_tick.floor();
            damage = full * STARVE_DAMAGE;
            self.starve_tick -= full;
        } else {
            self.starve_tick = 0.0;
        }
        if damage > 0.0 {
            self.hurt(damage);
            if self.dead() {
                self.end = if self.water <= 0.0 { End::Thirst } else { End::Hunger };
                return damage;
            }
        }
        // bleeding: each stack adds to the tick, a point of damage every BLEED_INTERVAL of it; the newest stack clots at its time.
        let mut bleed = 0.0;
        if self.bleeding > 0 {
            self.bleed_tick += dt * (self.bleeding as f64);
            let hits = (self.bleed_tick / BLEED_INTERVAL).floor();
            self.bleed_tick -= hits * BLEED_INTERVAL;
            bleed = hits;
            self.bleed_left -= dt;
            if self.bleed_left <= 0.0 {
                self.bleeding -= 1;
                if self.bleeding == 0 {
                    self.bleed_tick = 0.0;
                } else {
                    self.bleed_left = BLEED_CLOT;
                }
            }
        }
        if bleed > 0.0 {
            self.hurt(bleed);
            damage += bleed;
            if self.dead() {
                self.end = End::Bleeding;
                return damage;
            }
        }
        // regeneration: the conditions are read before this step's stamina changes (tickRegen runs before the step moves the player)
        let ready = self.health < MAX
            && self.food >= REGEN_MIN
            && self.water >= REGEN_MIN
            && self.stamina >= MAX
            && self.bleeding == 0
            && (self.clock - self.hurt_at) >= HEAL_QUIET;
        if ready {
            self.heal_tick += dt;
            let ticks = (self.heal_tick / HEAL_EVERY).floor();
            let gain = ticks.min(MAX - self.health);
            self.heal_tick -= ticks * HEAL_EVERY;
            self.health += gain;
        } else {
            self.heal_tick = 0.0;
        }
        // stamina: a sprint costs, anything else lets it come back
        if e.sprinting && e.moving && self.can_sprint() {
            self.spend(SPRINT_DRAIN * dt);
        } else {
            self.recover(dt);
        }
        self.clock += dt;
        self.regen_wait = (self.regen_at - self.clock).max(0.0);
        self.quiet = self.clock - self.hurt_at;
        damage
    }

    // regenStamina: once the wait is over, stamina comes back; winded clears at WINDED_UNTIL whatever the wait.
    fn recover(&mut self, dt: f64) {
        if !(dt > 0.0) {
            return;
        }
        if self.clock >= self.regen_at {
            self.stamina = (self.stamina + STAMINA_REGEN * dt).min(MAX);
        }
        if self.winded && self.stamina >= WINDED_UNTIL {
            self.winded = false;
        }
    }

    pub fn dead(&self) -> bool {
        self.health <= 0.0
    }

    // A blow or a fall: `damage` off the health, and the quiet time starts again.
    pub fn hurt(&mut self, damage: f64) {
        self.health = (self.health - damage).max(0.0);
        self.hurt_at = self.clock;
        self.quiet = 0.0;
    }

    // A step in water too deep to stand in, to be taken before tick() (which is then told of no sprint): swimming fast costs stamina,
    // none comes back, and without any one takes water after a while. Answers the damage done (already taken off the health).
    pub fn swim(&mut self, dt: f64, fast: bool) -> f64 {
        if self.dead() || !(dt > 0.0) {
            return 0.0;
        }
        if fast && self.can_sprint() {
            self.spend(SWIM_DRAIN * dt);
        }
        self.regen_at = self.regen_at.max(self.clock + REGEN_DELAY);
        if self.stamina > 0.0 {
            self.drown_tick = 0.0;
            return 0.0;
        }
        self.drown_tick += dt;
        if self.drown_tick < DROWN_AFTER + 1.0 {
            return 0.0;
        }
        self.drown_tick -= 1.0;
        self.hurt(DROWN_DAMAGE);
        if self.dead() {
            self.end = End::Drowned;
        }
        DROWN_DAMAGE
    }

    // One more stack of bleeding (up to BLEED_STACKS); the newest one clots after BLEED_CLOT.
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

    // Takes stamina (spendStamina): with little water it costs more; running out leaves the player winded; the wait for
    // recovery starts now.
    pub fn spend(&mut self, amount: f64) {
        if !(amount > 0.0) {
            return;
        }
        let cost = if self.water < THIRST_BELOW { amount * THIRST_MULT } else { amount };
        let spent = self.stamina.min(cost);
        self.stamina -= spent;
        self.regen_at = self.clock + REGEN_DELAY;
        self.regen_wait = REGEN_DELAY;
        if self.stamina <= 0.0 {
            self.stamina = 0.0;
            self.winded = true;
        }
    }

    // Eats, drinks or dresses with one of an item (consumeItem). Nothing happens, and the caller keeps the item, if it would not help.
    pub fn consume(&mut self, what: ItemDef) -> Consumed {
        if self.dead() {
            return Consumed::Nothing;
        }
        if what.kind == Kind::Food || what.kind == Kind::Drink {
            if (what.food > 0.0 && self.food < MAX) || (what.water > 0.0 && self.water < MAX) || (what.heal > 0.0 && self.health < MAX) {
                self.food = (self.food + what.food).max(0.0).min(MAX);
                self.water = (self.water + what.water).max(0.0).min(MAX);
                if what.heal > 0.0 {
                    self.health = (self.health + what.heal).min(MAX);
                }
                return if what.kind == Kind::Drink { Consumed::Drank } else { Consumed::Ate };
            }
        } else if what.kind == Kind::Heal {
            if self.health < MAX || (what.stops_bleeding && self.bleeding > 0) {
                self.health = (self.health + what.heal).min(MAX);
                if what.stops_bleeding {
                    self.bleeding = 0;
                    self.bleed_tick = 0.0;
                    self.bleed_left = 0.0;
                }
                return Consumed::Healed;
            }
        }
        Consumed::Nothing
    }
}
