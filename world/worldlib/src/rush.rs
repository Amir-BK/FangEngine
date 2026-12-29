// rush - a run of Onslaught (docs/design/onslaught.md): survival's body, gun, blasts, fires and breaking world, with the cheap crowd of onslaught.rs in place of
// survival's own zombies. The numbers are survival's rush.rs; what the player's rounds and the horde's blows do to the world is survive_rush.rs.
// A frame: rush_keys (in Game::update, before all else) lets only the keys through that mean something here, or stops the world while cards lie there; rush_before
// and rush_after stand round Survival::step in Game::update_horde.

use fang::host::{Input, KEY_1, KEY_2, KEY_3, KEY_A, KEY_ALT, KEY_D, KEY_DOWN, KEY_FIRE, KEY_LEFT, KEY_R, KEY_RESTART, KEY_RIGHT, KEY_THRUST, KEY_UP};
use fang::math::TWO_PI;
use fang::rng::Rng;
use survival::blast;
use survival::mode;
use survival::rush::{self, Card, Kit, BOTTLES, GRENADES, STRIKE, THROWN};

use worldgen::edits::Edits;

use crate::character::Boom;
use crate::digest::Mix;
use crate::game::Game;
use crate::onslaught::Onslaught;
use crate::survive::{Blow, EventKind, Survival};
use crate::survive_npcs::PLAYER;
use crate::survive_rush::RushGun;
use crate::world::World;

pub const BACK: f32 = 120.0; // how much farther back the camera stands than in survival
const TILT: f32 = 0.16; // and how much higher it looks from, at the beginning
const TOWNS: usize = 4; // so many of the towns nearest to the start take turns
const PASSED: u64 = KEY_LEFT | KEY_RIGHT | KEY_UP | KEY_DOWN | KEY_A | KEY_D | KEY_THRUST | KEY_FIRE | KEY_ALT | KEY_R | KEY_RESTART;
const BEATS_MOST: usize = 8; // blows on the world that are looked into in one step
const SEES: f64 = 1200.0; // whom a round can meet
const NEAR: f64 = 230.0; // nothing is thrown nearer to the player than this,
const FAR: f64 = 720.0; // or farther
const STRIKE_NEAR: f64 = 480.0; // the same of the air strike
const STRIKE_FAR: f64 = 1300.0;
const STRIKE_COMES: f64 = 1.4; // seconds until the first bomb,
const STRIKE_GAP: f64 = 0.16; // from one to the next,
const STRIKE_STEP: f64 = 150.0; // and how far apart they fall
const WAVE_TOLD: f64 = 5.0;
const FEW: usize = 3; // for fewer than this nothing is thrown

pub struct Rush {
    pub kit: Kit,
    pub runs: u32,
    pub wave: u32,        // the last that came,
    pub wave_told: f64,   // seconds the screen says so
    pub won_told: f64,    // the same of having held out
    pub cool: [f64; THROWN], // seconds until the next of each
    pub best: (f64, u32), // the longest run since the game was started, and the most kills
    pub auto: bool,       // takes the first card by itself (a check, a film)
    bombs: Vec<(f64, [f64; 3])>, // that fall in so many seconds, and where
    bitten: f64,          // seconds until the next blow counts
    boom: u32,            // the first blast that has not been seen to
    down: Vec<(f64, f64)>, // houses whose fall the horde has felt
    held: u64,            // keys of the frame before
    now: Input,           // what the rest of the game is given in this frame
    dice: Rng,
    was: Edits,           // the world's hand-made changes, as they were before the first run
    pub kills: u32,
    said: f64,            // seconds until another of the horde is heard
}

impl Rush {
    // Cards lie there: the world stands still until one is taken.
    pub fn choosing(&self) -> bool {
        !self.kit.offer.is_empty()
    }

    // Seconds until the next wave.
    pub fn next_wave(&self, time: f64) -> f64 {
        rush::WAVE_EVERY * (self.wave + 1) as f64 - time
    }

    pub(crate) fn mix(&self, m: &mut Mix) {
        m.int(self.kit.level as i64);
        m.int(self.kit.xp as i64);
        m.int(self.kit.gun as i64);
        m.int(self.kills as i64);
        for k in 0..THROWN {
            m.long(self.cool[k]);
        }
    }
}

// The gun of the kit into the hands, loaded, instead of what is there.
fn arm(s: &mut Survival, kit: &Kit) {
    let gun = kit.held();
    s.bag.list.retain(|e| e.place != survival::bag::HANDS);
    let mut e = survival::bag::loose(gun.item, 1);
    e.place = survival::bag::HANDS;
    s.bag.list.push(e);
    s.hand_from = None;
    s.fight.reload_left = 0.0;
    s.fight.loaded[gun.weapon as usize] = kit.magazine();
}

fn tune(gun: &mut RushGun, kit: &Kit) {
    gun.damage = kit.damage();
    gun.cooldown = kit.cooldown();
    gun.pierce = kit.pierce();
    gun.magazine = kit.magazine();
    gun.reload = kit.reload();
    gun.fire_wide = kit.throw(BOTTLES).wide;
}

impl Game {
    // Onslaught from the beginning, in this world: call it last, as enable_survival, which it does itself.
    pub fn enable_rush(&mut self) {
        self.mode = mode::ONSLAUGHT;
        self.ballistics = Some(false);
        self.arms_on = false;
        self.sights_on = false;
        self.npcs_on = false;
        self.newcomers = false;
        self.onslaught.stop();
        self.onslaught.set_rich(true);
        self.rush = Some(Rush {
            kit: Kit::new(1),
            runs: 0,
            wave: 0,
            wave_told: 0.0,
            won_told: 0.0,
            cool: [0.0; THROWN],
            best: (0.0, 0),
            auto: false,
            bombs: Vec::new(),
            bitten: 0.0,
            boom: 0,
            down: Vec::new(),
            held: 0,
            now: Input::idle(0.0),
            dice: Rng::new(1),
            was: self.world.edits.clone(),
            kills: 0,
            said: 0.0,
        });
        self.enable_survival();
        self.start_rush();
    }

    // The next run: everything stands again, in the next of the towns.
    pub(crate) fn start_rush(&mut self) {
        let (runs, was) = match self.rush.as_ref() {
            Some(r) => (r.runs, r.was.clone()),
            None => return,
        };
        self.world.raise_ruins(true);
        self.world.set_edits(was);
        self.world.reset_doors();
        let start = self.start_place();
        self.ch.x = start.0;
        self.ch.y = start.1;
        let towns = self.towns_near();
        let to = if towns.is_empty() { start } else { let t = towns[runs as usize % towns.len().min(TOWNS)]; (t.1, t.2) };
        if !self.teleport(to.0, to.1, 0.0) {
            let _ = self.teleport(start.0, start.1, 0.0);
        }
        self.new_life();
        self.boom = Boom::new(self.ch.yaw);
        self.boom.shoulder = true;
        self.boom.tilt = TILT;
        self.boom.air = BACK;
        self.boom.air_to = BACK;
        self.snap = true;
        let seed = runs.wrapping_mul(7919).wrapping_add(0x5EED) | 1;
        self.onslaught.start_hosted(&self.world, self.ch.x, self.ch.y, seed);
        if let Some(s) = self.survival.as_mut() {
            s.foes.nobody = true;
            s.foes.list.clear();
            s.loot.started = true;
            s.loot.ground.clear();
            s.director.on = false;
            s.rush = Some(RushGun::new());
        }
        if let Some(r) = self.rush.as_mut() {
            r.runs = runs.wrapping_add(1);
            r.kit = Kit::new(seed);
            r.wave = 0;
            r.wave_told = 0.0;
            r.won_told = 0.0;
            r.cool = [1.0; THROWN];
            r.bombs.clear();
            r.bitten = 0.0;
            r.boom = 0;
            r.down.clear();
            r.dice = Rng::new(seed ^ 0x9e37);
            r.kills = 0;
            if let Some(s) = self.survival.as_mut() {
                arm(s, &r.kit);
            }
        }
    }

    // For checks and pictures: the run is `seconds` old, with about the levels it would have by then; `auto`: it takes its cards by itself.
    pub fn rush_later(&mut self, seconds: f64, auto: bool) {
        if let Some(r) = self.rush.as_mut() {
            r.auto = auto;
            r.wave = (seconds / rush::WAVE_EVERY) as u32;
            let _ = r.kit.learn((seconds * 1.6) as u32);
            self.onslaught.time = seconds as f32;
        }
    }

    // The keys of this frame, first of all: cards are taken with them, and what means nothing here goes no further.
    pub(crate) fn rush_keys(&mut self, input: &Input) -> Input {
        let dead = self.survival.as_ref().map_or(false, |s| s.dead);
        let (r, s) = match (self.rush.as_mut(), self.survival.as_mut()) {
            (Some(r), Some(s)) => (r, s),
            _ => return *input,
        };
        let pressed = input.keys & !r.held;
        r.held = input.keys;
        let mut now = *input;
        now.keys &= PASSED;
        now.wheel = 0;
        if dead {
            r.kit.offer.clear();
            r.kit.owed = 0;
        }
        if r.choosing() {
            let mut pick = None;
            for (k, key) in [KEY_1, KEY_2, KEY_3].iter().enumerate() {
                if pressed & key != 0 {
                    pick = Some(k);
                }
            }
            if r.auto {
                pick = Some(0);
            }
            if pressed & KEY_R != 0 {
                let _ = r.kit.deal_again();
            }
            if let Some(card) = pick.and_then(|n| r.kit.take(n)) {
                match card {
                    Card::Gun(_k) => arm(s, &r.kit),
                    Card::Perk(rush::TOUGH) => s.needs.health = (s.needs.health + 20.0).min(100.0),
                    Card::Patch => s.needs.health = (s.needs.health + rush::PATCH).min(100.0),
                    Card::Throw(k) => r.cool[k] = r.cool[k].min(0.5),
                    _ => {}
                }
                if r.kit.owed > 0 {
                    r.kit.deal();
                }
            }
        } else if r.kit.owed > 0 && !dead {
            r.kit.deal();
        }
        if r.choosing() {
            now = Input::idle(0.0);
        }
        r.now = now;
        now
    }

    // What update_horde is to go by.
    pub(crate) fn rush_input(&self, input: &Input) -> Input {
        self.rush.as_ref().map_or(*input, |r| r.now)
    }

    // Before survival's step: who stands where, and whom the gun goes for.
    pub(crate) fn rush_before(&mut self) {
        let (r, s) = match (self.rush.as_ref(), self.survival.as_mut()) {
            (Some(r), Some(s)) => (r, s),
            _ => return,
        };
        let gun = match s.rush.as_mut() {
            Some(g) => g,
            None => return,
        };
        tune(gun, &r.kit);
        gun.hits.clear();
        if r.now.dt <= 0.0 {
            return;
        }
        let (x, y, z) = (self.ch.x, self.ch.y, self.ch.z);
        self.onslaught.marks(x, y, SEES, &mut gun.marks);
        gun.target = if s.dead { None } else { self.onslaught.target(&self.world, x, y, z, r.kit.held().range) };
    }

    // After it: what its rounds, blasts and fires did to the horde; then the horde's own step, and what that does to the player and the houses.
    pub(crate) fn rush_after(&mut self) {
        let (r, s) = match (self.rush.as_mut(), self.survival.as_mut()) {
            (Some(r), Some(s)) => (r, s),
            _ => return,
        };
        let dt = r.now.dt as f64;
        if dt <= 0.0 {
            return;
        }
        let horde = &mut self.onslaught;
        let world = &mut self.world;
        let me = [self.ch.x, self.ch.y, self.ch.z];
        if let Some(g) = s.rush.as_ref() {
            for h in g.hits.iter() {
                horde.hurt(h.index, h.harm, h.push);
            }
        }
        r.blasts(horde, s);
        r.fires(horde, s, dt);
        horde.reap();
        horde.step_hosted(world, dt as f32, me[0], me[1], me[2]);
        // the houses: as many blows as there is time for, and those that are left over come again
        world.begin_edits();
        for k in 0..horde.beats.len().min(BEATS_MOST) {
            // (from another place in the list every time)
            let n = (k + r.kills as usize) % horde.beats.len();
            let b = horde.beats[n];
            let hit = s.rush_beat(world, &b);
            horde.beaten(b.id, hit);
        }
        world.flush_edits();
        r.houses(horde, world);
        // the player
        r.bitten -= dt;
        if !s.dead {
            if horde.bite > 0.0 && r.bitten <= 0.0 {
                r.bitten = rush::HARM_EVERY;
                s.hurt_player_by(Blow::Zombies, horde.bite * r.kit.takes() * 100.0 / r.kit.health(), horde.bite_from, false);
            }
            // (not from nothing: survival's next step sees that it is over)
            if s.needs.health > 0.0 {
                s.needs.health = (s.needs.health + r.kit.mends() * dt * 100.0 / r.kit.health()).min(100.0);
            }
            r.throws(horde, s, world, me, dt);
            r.waves(horde, world, me, dt);
        }
        r.speaks(horde, s, me, dt);
        // what it was worth
        let fell = std::mem::replace(&mut horde.fell, Vec::new());
        for f in fell.iter() {
            r.kills += 1;
            if r.kit.learn(rush::WORTH[f.3 as usize]) && !s.dead && s.needs.health > 0.0 {
                s.needs.health = (s.needs.health + rush::LEVEL_MENDS).min(100.0);
            }
        }
        s.kills = r.kills as _;
        if s.dead {
            r.best = (r.best.0.max(horde.time as f64), r.best.1.max(r.kills));
        }
    }
}

impl Rush {
    // What has gone up since the last step.
    fn blasts(&mut self, horde: &mut Onslaught, s: &mut Survival) {
        let mut marks = Vec::new();
        for b in s.blasts.booms.iter() {
            if b.id < self.boom {
                continue;
            }
            self.boom = b.id + 1;
            let (wide, harm) = match b.kind {
                blast::GRENADE | blast::PIPE_BOMB => {
                    let t = self.kit.throw(GRENADES);
                    (t.wide, t.harm)
                }
                blast::CHARGE => {
                    let t = self.kit.throw(STRIKE);
                    (t.wide, t.harm)
                }
                // (a car, a petrol pump, a gas bottle)
                k => (blast::def(k).hurts, 300.0),
            };
            horde.marks(b.at[0], b.at[1], wide, &mut marks);
            for m in marks.iter() {
                let (x, y) = (m.x - b.at[0], m.y - b.at[1]);
                let d = (x * x + y * y).sqrt();
                if (m.z - b.ground).abs() > 160.0 {
                    continue;
                }
                let share = rush::falls_off(d, wide);
                let push = 620.0 * share / d.max(1.0);
                horde.hurt(m.index, harm * share, (x * push, y * push));
            }
        }
    }

    // Burning petrol, and houses, trees and cars that burn.
    fn fires(&mut self, horde: &mut Onslaught, s: &mut Survival, dt: f64) {
        let mut marks = Vec::new();
        let harm = self.kit.throw(BOTTLES).harm;
        for f in s.fires.burning.iter() {
            let wide = f.wide * f.strength();
            horde.marks(f.x, f.y, wide, &mut marks);
            for m in marks.iter() {
                if (m.z - f.z).abs() < 70.0 {
                    horde.hurt(m.index, harm * dt, (0.0, 0.0));
                }
            }
        }
        if s.blaze.any() {
            horde.marks(s.player.x, s.player.y, SEES, &mut marks);
            for m in marks.iter() {
                if s.blaze.sears(m.x, m.y, m.z).is_some() {
                    horde.hurt(m.index, 0.5 * harm * dt, (0.0, 0.0));
                }
            }
        }
    }

    // A house that gives way buries who is in it.
    fn houses(&mut self, horde: &mut Onslaught, world: &World) {
        let mut marks = Vec::new();
        for f in world.ruins.list.iter() {
            let lot = (f.spec.lcx, f.spec.lcy);
            if self.down.contains(&lot) {
                continue;
            }
            self.down.push(lot);
            horde.marks(f.x, f.y, 900.0, &mut marks);
            for m in marks.iter() {
                if f.over(m.x, m.y, 12.0) {
                    horde.hurt(m.index, 1.0e6, (0.0, 0.0));
                }
            }
        }
    }

    // What is thrown by itself.
    fn throws(&mut self, horde: &mut Onslaught, s: &mut Survival, world: &mut World, me: [f64; 3], dt: f64) {
        for k in 0..THROWN {
            if self.kit.thrown[k] == 0 {
                continue;
            }
            self.cool[k] -= dt;
            if self.cool[k] > 0.0 {
                continue;
            }
            self.cool[k] = 0.0;
            let t = self.kit.throw(k);
            let (from, to) = if k == STRIKE { (STRIKE_NEAR, STRIKE_FAR) } else { (NEAR, FAR) };
            let (at, many) = match horde.thickest(me[0], me[1], from, to, t.wide * 0.5) {
                Some(a) => a,
                None => continue,
            };
            if many < FEW {
                continue;
            }
            self.cool[k] = t.every;
            if k == GRENADES {
                s.rush_grenade(at, t.blast);
            } else if k == BOTTLES {
                s.rush_bottle(at);
            } else {
                // across the way to them, so that none falls on the player
                let d = ((at[0] - me[0]).powi(2) + (at[1] - me[1]).powi(2)).sqrt().max(1.0);
                let way = (-(at[1] - me[1]) / d, (at[0] - me[0]) / d);
                for n in 0..t.count {
                    let off = (n as f64 - (t.count - 1) as f64 * 0.5) * STRIKE_STEP;
                    let (x, y) = (at[0] + way.0 * off, at[1] + way.1 * off);
                    self.bombs.push((STRIKE_COMES + STRIKE_GAP * n as f64, [x, y, at[2]]));
                }
            }
        }
        let mut k = 0;
        while k < self.bombs.len() {
            self.bombs[k].0 -= dt;
            if self.bombs[k].0 > 0.0 {
                k += 1;
                continue;
            }
            let p = self.bombs.remove(k).1;
            let z = world.stand(p[0], p[1], p[2] + 400.0) + 6.0; // (onto the roof, if there is a house)
            s.blast(world, self.kit.throw(STRIKE).blast, [p[0], p[1], z], PLAYER);
        }
    }

    // Many at once, from one side.
    fn waves(&mut self, horde: &mut Onslaught, world: &World, me: [f64; 3], dt: f64) {
        self.wave_told = (self.wave_told - dt).max(0.0);
        self.won_told = (self.won_told - dt).max(0.0);
        let time = horde.time as f64;
        if time >= rush::SURVIVE && time - dt < rush::SURVIVE {
            self.won_told = 12.0;
        }
        if self.next_wave(time) <= 0.0 {
            self.wave += 1;
            self.wave_told = WAVE_TOLD;
            let (many, brutes) = rush::wave(self.wave);
            let side = self.dice.next_f32() * TWO_PI;
            horde.send_wave(world, me[0], me[1], side, many, brutes);
        }
    }

    // One of those near by is heard now and then, the more often the more there are.
    fn speaks(&mut self, horde: &Onslaught, s: &mut Survival, me: [f64; 3], dt: f64) {
        self.said -= dt;
        if self.said > 0.0 {
            return;
        }
        let mut marks = Vec::new();
        horde.marks(me[0], me[1], 700.0, &mut marks);
        self.said = 0.25 + 3.0 / (1.0 + marks.len() as f64 * 0.25);
        if marks.is_empty() {
            return;
        }
        let m = marks[self.dice.next_u32() as usize % marks.len()];
        let kind = if m.scale > 1.2 { survival::foe::BRUTE } else if m.scale < 0.95 { survival::foe::FERAL } else { survival::foe::WALKER };
        s.event(EventKind::Moans, m.x, m.y, m.z, kind as f64);
    }
}
