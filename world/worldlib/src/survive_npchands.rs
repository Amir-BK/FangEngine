// survive_npchands - what an NPC does with a weapon: draws, shoots, strikes and loads by the player's own rules (survival::weapon, ballistics), and is hurt itself
// (docs/design/npcs.md). Also what shots and blows of anybody make of people: who is in their way, the harm, who saw a round go by, and where one fell
// beside its mark. An NPC's dice are its own (Npc::rng): the player's are drawn as if nobody else were there. Owner: the NPC slice.

use fang::math::{atan2, cos, sin, TWO_PI};
use survival::ballistics::{self, Hold};
use survival::foe;
use survival::needs::{End, SWING_COST};
use survival::npc;
use survival::npcio::{wrap, Arm, Controls, Fall, Hand, FRIEND, HURT, LONG_AGO, PERSON, STRANGER, ZOMBIE};
use survival::senses::{NOISE_MELEE, NOISE_SHOT};
use survival::weapon;

use crate::digest::Mix;
use crate::lying;
use crate::survive::{distance, Blow, EventKind, Survival, CHEST};
use crate::survive_fight::{Sent, BOLT_BACK};
use crate::survive_held;
use crate::survive_npceyes::side;
use crate::survive_npcs::{Npc, PLAYER, STEP};
use crate::world::World;

const DRAW: f64 = 0.5; // seconds to take another weapon in hand
const MOVES: f64 = 5.0; // units a second: faster, and it shoots as one who walks
const CRY: f64 = 1.6; // seconds its words stand over it when somebody strikes it out of nowhere:
const PEACE: f64 = 8.0; // it has not shot or struck for so long itself
const PASS_NEAR: f64 = 60.0; // a round that goes by this close is noticed
const HELPS: f64 = 300.0; // units: with a zombie this near to somebody a stranger's round that only goes by him was meant for that
const MARK_OFF: f64 = 0.15; // radians: nobody farther from the line of the gun is what a shot was meant for
const LONG_GRIP: (f64, f64, f64) = (4.0, 3.9, 6.6); // units before, beside and over its chest: the fist that holds a long gun up to aim,
const SHORT_GRIP: (f64, f64, f64) = (13.3, 1.2, 9.3); // and a short one (measured on the figures of npcshow.rs)

// Where the next round goes, when that is decided already (squad.rs): from where, and the way, which is met exactly.
#[derive(Clone, Copy)]
pub struct Lay {
    pub from: [f64; 3],
    pub yaw: f64, // over the ground, 0 east
    pub pitch: f64,
}

pub struct Hands {
    pub weapon: u8, // weapon::*
    pub loaded: [u16; weapon::COUNT],
    pub wait: f64,   // seconds until the next shot or blow
    pub reload: f64, // seconds until it is loaded; 0: it is not being loaded
    pub bloom: f64,
    pub shot: f64,  // seconds since the last shot,
    pub swung: f64, // and since the last blow
    pub fall: Fall, // where the last round went, as the NPC sees it
    pub draw: f64,      // seconds until the weapon it takes is in its hand
    pub pulled: bool,   // the trigger has shot and has not been let go of since
    pub coming: f64,    // seconds until the blow under way lands (weapon::wind_up)
    pub bite_wait: f64, // until a zombie's next bite may land on it (survive_foes.rs counts it down)
    pub car_wait: f64,  // until the player's car may hurt it again
    pub lay: Option<Lay>,
}

impl Hands {
    pub fn new() -> Hands {
        Hands { weapon: weapon::FISTS, loaded: [0; weapon::COUNT], wait: 0.0, reload: 0.0, bloom: weapon::BLOOM_BASE, shot: 10.0, swung: 10.0, fall: Fall { age: LONG_AGO, hit: false, aside: 0.0, over: 0.0 }, draw: 0.0, pulled: false, coming: 0.0, bite_wait: 0.0, car_wait: 0.0, lay: None }
    }

    pub(crate) fn mix(&self, m: &mut Mix) {
        m.int(self.weapon as i64);
        m.int(self.loaded[self.weapon as usize] as i64);
        m.long(self.wait);
        m.long(self.reload);
        m.long(self.bloom);
        m.long(self.draw);
        m.long(self.coming);
        m.long(self.bite_wait);
        m.long(self.car_wait);
        m.flag(self.pulled);
    }
}

// Whose shot or blow it is, and where that one stood.
#[derive(Clone, Copy)]
pub struct Shooter {
    pub by: u32, // PLAYER, or an NPC's number
    pub band: u32,
    pub from: [f64; 3], // the feet
    pub chest: f64,     // the height a blow, or a shot at one who touches it, starts from
    pub bolt: bool,     // an NPC's crossbow: the bolt is there to be taken again (the player's are drawn when they come down)
}

// Whom an NPC's shot was meant for: the one it sees nearest to the line of its gun.
#[derive(Clone, Copy)]
pub struct Aimed {
    pub what: u8, // npcio::PERSON or ZOMBIE
    pub id: u32,
    pub at: [f64; 3], // its chest when the shot was fired
}

// What a round has met.
#[derive(Clone, Copy)]
pub enum Struck {
    Zombie(usize), // in foes.list
    Person(u32),   // PLAYER, or an NPC's number
}

// The radians by which the way from `from` to `p` goes to the left of the way to `mark`, and over it.
pub(crate) fn beside(from: [f64; 3], mark: [f64; 3], p: [f64; 3]) -> (f32, f32) {
    let m = [mark[0] - from[0], mark[1] - from[1], mark[2] - from[2]];
    let q = [p[0] - from[0], p[1] - from[1], p[2] - from[2]];
    let aside = wrap(atan2(-(q[0] as f32), -(q[1] as f32)) - atan2(-(m[0] as f32), -(m[1] as f32)));
    let over = atan2(q[2] as f32, (q[0] * q[0] + q[1] * q[1]).sqrt() as f32) - atan2(m[2] as f32, (m[0] * m[0] + m[1] * m[1]).sqrt() as f32);
    (aside, over)
}

// How much one likes a weapon: the damage a second, loading and all, and how far it does it.
fn worth(w: u8) -> f64 {
    let d = weapon::def(w);
    if d.gun {
        let all = d.damage * d.pellets as f64 * d.magazine as f64;
        all / (d.magazine as f64 * d.cooldown + d.reload) * d.reach.sqrt()
    } else {
        d.damage / d.cooldown * d.reach
    }
}

fn holds(n: &Npc, w: u8) -> bool {
    w == weapon::FISTS || n.bag.list.iter().any(|e| weapon::of_item(Some(e.item)) == w)
}

// The best gun in its bag that has rounds, in the magazine or beside it.
fn best_gun(n: &Npc) -> Option<u8> {
    let mut best: Option<u8> = None;
    for e in n.bag.list.iter() {
        let w = weapon::of_item(Some(e.item));
        let d = weapon::def(w);
        if d.gun && (n.hands.loaded[w as usize] > 0 || n.bag.count(d.ammo) > 0) && best.map_or(true, |b| worth(w) > worth(b)) {
            best = Some(w);
        }
    }
    best
}

fn best_blade(n: &Npc) -> u8 {
    let mut best = weapon::FISTS;
    for e in n.bag.list.iter() {
        let w = weapon::of_item(Some(e.item));
        if w != weapon::FISTS && !weapon::def(w).gun && (best == weapon::FISTS || worth(w) > worth(best)) {
            best = w;
        }
    }
    best
}

// The bloom as it is now: it comes back from when the gun is ready again, as the player's.
fn bloom_now(n: &Npc) -> f64 {
    weapon::bloom_recovered(n.hands.bloom, (n.hands.shot - weapon::def(n.hands.weapon).cooldown).max(0.0))
}

pub(crate) fn takes(n: &mut Npc, w: u8) {
    n.hands.weapon = w;
    n.hands.draw = DRAW;
    n.hands.reload = 0.0;
    n.hands.coming = 0.0;
    n.hands.bloom = weapon::BLOOM_BASE;
    n.hands.shot = 10.0;
    n.hands.swung = 10.0;
}

impl Survival {
    // One that has just come takes its best gun in hand, loaded.
    pub(crate) fn npc_ready(&mut self, n: &mut Npc) {
        let mut best: Option<u8> = None;
        for e in n.bag.list.iter() {
            let w = weapon::of_item(Some(e.item));
            if weapon::def(w).gun && best.map_or(true, |b| worth(w) > worth(b)) {
                best = Some(w);
            }
        }
        if let Some(w) = best {
            n.hands.weapon = w;
            n.hands.loaded[w as usize] = weapon::def(w).magazine;
        }
    }

    // What its View says of its weapon.
    pub(crate) fn npc_arm(&self, n: &Npc) -> Arm {
        let w = n.hands.weapon;
        let d = weapon::def(w);
        let mut cone = weapon::cone(w, n.aims, n.speed() > MOVES, n.sprints, bloom_now(n));
        if d.gun && self.ballistics {
            cone += ballistics::load(w).scatter; // (a flying round has its own too: ballistics::fire)
        }
        Arm {
            weapon: w,
            gun: d.gun,
            loaded: n.hands.loaded[w as usize],
            magazine: d.magazine,
            spare: if d.gun { n.bag.count(d.ammo).min(999) as u16 } else { 0 },
            reload: n.hands.reload as f32,
            wait: n.hands.wait.max(n.hands.draw).max(0.0) as f32,
            shot: n.hands.shot as f32,
            cone: cone as f32,
            has_gun: best_gun(n).is_some(),
            has_blade: best_blade(n) != weapon::FISTS,
        }
    }

    // Once a step, after it has moved: the trigger, the magazine, and what it takes in hand.
    pub(crate) fn npc_hands(&mut self, world: &mut World, n: &mut Npc, c: &Controls) {
        // (what is left of a wait within a step is owed to the next, so that a held trigger keeps the weapon's own rate)
        n.hands.wait = if n.hands.wait > 0.0 { n.hands.wait - STEP } else { 0.0 };
        n.hands.draw = (n.hands.draw - STEP).max(0.0);
        n.hands.shot += STEP;
        n.hands.swung += STEP;
        n.hands.car_wait = (n.hands.car_wait - STEP).max(0.0);
        n.hands.fall.age += STEP as f32;
        if !c.fire {
            n.hands.pulled = false;
        }
        // what is gone from the bag is gone from the hand
        if !holds(n, n.hands.weapon) {
            takes(n, weapon::FISTS);
        }
        let want = match c.hand {
            _ if n.day.wields() => None, // (it is at work with it)
            Hand::Gun => best_gun(n),
            Hand::Blade => Some(best_blade(n)),
            _ => None,
        };
        if let Some(w) = want {
            if w != n.hands.weapon {
                takes(n, w);
            }
        }
        let w = n.hands.weapon;
        let d = weapon::def(w);
        let drawn = n.hands.draw <= 1.0e-9;
        // the reload under way: rounds leave the bag when they go in
        if n.hands.reload > 0.0 {
            if n.sprints {
                n.hands.reload = 0.0;
            } else {
                n.hands.reload -= STEP;
                if n.hands.reload <= 1.0e-9 {
                    n.hands.reload = 0.0;
                    let k = weapon::reload_amount(w, n.hands.loaded[w as usize], n.bag.count(d.ammo));
                    n.bag.spend(d.ammo, k as u32);
                    n.hands.loaded[w as usize] += k;
                }
            }
        } else if c.reload && d.gun && drawn && !n.sprints && weapon::reload_amount(w, n.hands.loaded[w as usize], n.bag.count(d.ammo)) > 0 {
            n.hands.reload = d.reload;
        }
        // the blow under way
        if n.hands.coming > 0.0 {
            n.hands.coming -= STEP;
            if n.hands.coming <= 1.0e-9 {
                n.hands.coming = 0.0;
                self.npc_strikes(world, n);
            }
        }
        if !c.fire || !drawn || n.hands.reload > 0.0 || n.hands.wait > 1.0e-9 || n.sprints || n.swims() || n.climbs() || n.day.busy() {
            return;
        }
        if d.gun {
            if n.hands.loaded[w as usize] > 0 && !(weapon::one_pull(w) && n.hands.pulled) {
                n.hands.loaded[w as usize] -= 1;
                n.hands.wait += d.cooldown;
                n.hands.pulled = true;
                self.npc_shoots(world, n);
            }
        } else if n.needs.can_swing(d.stamina) {
            n.hands.wait += d.cooldown;
            n.hands.swung = 0.0;
            n.hands.coming = weapon::wind_up(w);
            n.needs.spend(SWING_COST * d.stamina);
            let p = n.place();
            self.event(EventKind::NpcSwing, p[0], p[1], p[2], w as f64);
            if n.hands.coming <= 0.0 {
                self.npc_strikes(world, n);
            }
        }
    }

    // A round leaves its gun: from the chest, along where it looks, as far off as the cone and, with flying rounds, the sway have it.
    fn npc_shoots(&mut self, world: &mut World, n: &mut Npc) {
        let w = n.hands.weapon;
        let d = weapon::def(w);
        let moving = n.speed() > MOVES;
        let bloom = bloom_now(n);
        // the first shot of a burst leaves with the bloom as it was
        let cone = weapon::cone(w, n.aims, moving, n.sprints, bloom);
        n.hands.bloom = weapon::bloom_after_shot(bloom);
        n.hands.shot = 0.0;
        let lay = n.hands.lay.take();
        let from = lay.map_or(n.chest(), |l| l.from);
        let p = n.place();
        let (fx, fy) = (-(sin(n.look) as f64), -(cos(n.look) as f64));
        let mut yaw = atan2(fy as f32, fx as f32) as f64;
        let mut pitch = n.pitch as f64;
        if self.ballistics {
            let heavy = w != weapon::PISTOL && w != weapon::SMG && w != weapon::REVOLVER && w != weapon::SAWN_OFF;
            let hold = Hold { crouch: n.crouch, moving: moving, stamina: n.needs.stamina, breath: 0.0, heavy: heavy, prone: 0.0, factor: self.mode.sway };
            let sway = ballistics::sway(n.age + (n.id % 89) as f64 * 1.31, hold);
            yaw += sway.0;
            pitch += sway.1;
        }
        let off = (n.rng.next_f32() as f64).sqrt() * cone;
        let round = n.rng.next_f32() * TWO_PI;
        yaw += off * cos(round) as f64;
        pitch += off * sin(round) as f64;
        if let Some(l) = lay {
            yaw = l.yaw;
            pitch = l.pitch;
        }
        self.foes.shot(p[0], p[1], p[2], NOISE_SHOT * d.noise, self.mode.gunfire);
        self.event(EventKind::NpcShot, p[0], p[1], p[2], w as f64);
        let level = cos(pitch as f32) as f64;
        self.fight.sent.push(Sent { weapon: w, by: p, from: from, dir: [cos(yaw as f32) as f64 * level, sin(yaw as f32) as f64 * level, sin(pitch as f32) as f64], sure: false });
        // the muzzle of the gun it is drawn with, for the streak
        let (ahead, aside, up) = if survive_held::gun_hold(w).map_or(true, |g| g.0) { LONG_GRIP } else { SHORT_GRIP };
        let out = ahead + survive_held::muzzle(w).0 as f64;
        let level = cos(pitch as f32) as f64;
        let muzzle = [from[0] + fx * out * level - fy * aside, from[1] + fy * out * level + fx * aside, from[2] + up + out * sin(pitch as f32) as f64];
        let mark = self.npc_mark(n);
        let far = mark.map_or(1.0e9, |m| distance(from, self.mark_now(&m)));
        let mut by = Shooter { by: n.id, band: n.band, from: p, chest: from[2], bolt: false };
        if self.ballistics {
            let zero = ballistics::zeros(w)[ballistics::usual(w)];
            let load = ballistics::load(w);
            for _k in 0..load.pellets {
                let rolls = (n.rng.next_f32() as f64, n.rng.next_f32() as f64);
                by.bolt = w == weapon::CROSSBOW && n.rng.next_f32() < BOLT_BACK;
                let round = ballistics::fire(w, from, yaw, pitch, zero, rolls, load.pattern);
                self.fly(round, by, muzzle, far, mark);
            }
            // the muzzle climbs, and the share that nobody brings back stays
            let up = ballistics::climb(w);
            let side = (n.rng.next_f32() as f64 * 2.0 - 1.0) * 0.35;
            n.pitch += (up * ballistics::KEPT) as f32;
            n.look = wrap(n.look + (up * side * ballistics::KEPT) as f32);
            return;
        }
        let tip = pitch.max(-1.5).min(1.5) as f32;
        let mut hit = false;
        for k in 0..d.pellets {
            let a = (yaw + weapon::pellet_offset(w, k)) as f32;
            let b = weapon::Bullet { px: p[0], py: p[1], x: from[0], y: from[1], z: from[2], ux: cos(a) as f64, uy: sin(a) as f64, slope: (sin(tip) / cos(tip)) as f64 };
            by.bolt = w == weapon::CROSSBOW && n.rng.next_f32() < BOLT_BACK;
            let met = self.pellet(world, b, w, muzzle, &by);
            if let (Some(m), Some(s)) = (mark, met) {
                hit = hit || self.is_mark(&m, s);
            }
        }
        // at once, so it sees at once where it went
        if let Some(m) = mark {
            let flat = cos(tip) as f64;
            let to = [from[0] + cos(yaw as f32) as f64 * flat, from[1] + sin(yaw as f32) as f64 * flat, from[2] + sin(tip) as f64];
            let (aside, over) = beside(from, self.mark_now(&m), to);
            n.hands.fall = Fall { age: 0.0, hit: hit, aside: aside, over: over };
        }
    }

    // The one it sees nearest to the line of its gun.
    fn npc_mark(&self, n: &Npc) -> Option<Aimed> {
        let from = n.chest();
        let mut best: Option<Aimed> = None;
        let mut near = MARK_OFF;
        for k in n.eyes.known.iter() {
            if !k.seen {
                continue;
            }
            let at = [k.at[0], k.at[1], k.at[2] + CHEST * k.stature];
            let (dx, dy, dz) = (at[0] - from[0], at[1] - from[1], at[2] - from[2]);
            let aside = wrap(atan2(-(dx as f32), -(dy as f32)) - n.look) as f64;
            let over = (atan2(dz as f32, (dx * dx + dy * dy).sqrt() as f32) - n.pitch) as f64;
            let off = (aside * aside + over * over).sqrt();
            if off < near {
                near = off;
                best = Some(Aimed { what: k.what, id: k.id, at: at });
            }
        }
        best
    }

    // Where the chest of a mark is now; where it was, if it is gone.
    pub(crate) fn mark_now(&self, m: &Aimed) -> [f64; 3] {
        if m.what == PERSON {
            if m.id == PLAYER {
                let stature = npc::stature(if self.player.sneaking { 1.0 } else { 0.0 }, self.player.low);
                return [self.player.x + self.player.aside[0], self.player.y + self.player.aside[1], self.player.z + CHEST * stature];
            }
            if let Some(i) = self.npcs.at(m.id) {
                return self.npcs.list[i].chest();
            }
        } else {
            for z in self.foes.list.iter() {
                if z.id == m.id && z.alive() {
                    return [z.x, z.y, z.z + CHEST * foe::def(z.kind).scale];
                }
            }
        }
        m.at
    }

    pub(crate) fn is_mark(&self, m: &Aimed, s: Struck) -> bool {
        match s {
            Struck::Zombie(i) => m.what == ZOMBIE && self.foes.list[i].id == m.id,
            Struck::Person(who) => m.what == PERSON && who == m.id,
        }
    }

    // NPC `who` sees where its round went.
    pub(crate) fn npc_saw_fall(&mut self, who: u32, hit: bool, aside: f32, over: f32) {
        if let Some(i) = self.npcs.at(who) {
            let f = &mut self.npcs.list[i].hands.fall;
            // (of the pellets of one shot, one that hit counts before those that missed)
            if !hit && f.hit && f.age < 3.0 * STEP as f32 {
                return;
            }
            *f = Fall { age: 0.0, hit: hit, aside: aside, over: over };
        }
    }

    // The people a shot or a blow of `by` can meet, onto `targets` with who they are in `who`: never its own.
    pub(crate) fn npc_targets(&self, by: u32, targets: &mut Vec<weapon::Target>, who: &mut Vec<u32>) {
        if by != PLAYER && !self.dead && !self.unseen() {
            let p = self.player;
            let stature = npc::stature(if p.sneaking { 1.0 } else { 0.0 }, p.low);
            targets.push(weapon::Target { x: p.x + p.aside[0], y: p.y + p.aside[1], z: p.z, radius: npc::GIRTH, scale: stature });
            who.push(PLAYER);
        }
        for n in self.npcs.list.iter() {
            if n.id == 0 || n.dead || n.id == by {
                continue;
            }
            let p = n.place();
            targets.push(weapon::Target { x: p[0], y: p[1], z: p[2], radius: npc::GIRTH, scale: npc::stature(n.crouch, 0.0) });
            who.push(n.id);
        }
    }

    // Where the feet of person `who` are.
    pub(crate) fn person_place(&self, who: u32) -> [f64; 3] {
        if who != PLAYER {
            if let Some(i) = self.npcs.at(who) {
                return self.npcs.list[i].place();
            }
        }
        [self.player.x, self.player.y, self.player.z]
    }

    // A round or a blow of `by` lands on person `who`, `damage` as it is made for zombies, at the place `at`.
    pub(crate) fn person_hit(&mut self, who: u32, damage: f64, head: bool, at: [f64; 3], by: &Shooter) {
        let harm = npc::harm(damage, head, self.mode.flesh);
        if who == PLAYER {
            self.royale_struck(by.by);
            self.hurt_player_by(Blow::Person, harm, by.from, harm >= npc::BLEEDS_FROM);
            return;
        }
        // (the player is shown that it met somebody, as with a zombie)
        if by.by == PLAYER {
            self.event(EventKind::Hit, at[0], at[1], at[2], harm);
        }
        self.npc_hurt(who, harm, by.by, by.from);
    }

    // A round of `by` went from a to b: whoever it went close by, without meeting it (`hit`), has noticed.
    pub(crate) fn npc_passed(&mut self, a: [f64; 3], b: [f64; 3], by: &Shooter, hit: Option<Struck>) {
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let long = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
        for n in self.npcs.list.iter_mut() {
            if n.id == 0 || n.dead || n.id == by.by {
                continue;
            }
            if let Some(Struck::Person(who)) = hit {
                if who == n.id {
                    continue;
                }
            }
            let p = n.chest();
            let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1] + (p[2] - a[2]) * d[2]) / if long > 0.0 { long } else { 1.0 }).max(0.0).min(1.0);
            let e = [p[0] - a[0] - d[0] * t, p[1] - a[1] - d[1] * t, p[2] - a[2] - d[2] * t];
            if e[0] * e[0] + e[1] * e[1] + e[2] * e[2] <= PASS_NEAR * PASS_NEAR {
                // (a stranger's; one who is a foe already shoots at him, zombie or not)
                let is = side(n, by.by, by.band);
                let helps = is == STRANGER && self.foes.list.iter().any(|z| z.alive() && (z.x - p[0]).abs() < HELPS && (z.y - p[1]).abs() < HELPS);
                n.eyes.was_passed(by.by, by.from, helps || is == FRIEND);
            }
        }
    }

    // The nearest person a blow of weapon `w` along `yaw` would meet, and the square of how far it is: `by` strikes, from `from`, its chest at `chest`.
    pub(crate) fn person_struck(&mut self, world: &World, by: u32, from: [f64; 3], chest: f64, yaw: f32, w: u8) -> Option<(u32, f64)> {
        let mut targets: Vec<weapon::Target> = Vec::new();
        let mut who: Vec<u32> = Vec::new();
        self.npc_targets(by, &mut targets, &mut who);
        let (fx, fy) = (-(sin(yaw) as f64), -(cos(yaw) as f64));
        let mut best: Option<(u32, f64)> = None;
        let mut near = 1.0e9;
        for k in 0..targets.len() {
            let t = targets[k];
            let (dx, dy) = (t.x - from[0], t.y - from[1]);
            let d = dx * dx + dy * dy;
            if (t.z - from[2]).abs() < 40.0 && d < near && weapon::blow_reaches(w, dx, dy, fx, fy) && world.sight_blocked([from[0], from[1], chest], [t.x, t.y, t.z + CHEST * t.scale], &mut self.scratch).is_none() {
                near = d;
                best = Some((who[k], d));
            }
        }
        best
    }

    // Its blow lands: on the nearest zombie or person in the weapon's arc, with no wall between.
    fn npc_strikes(&mut self, world: &mut World, n: &mut Npc) {
        let w = n.hands.weapon;
        let d = weapon::def(w);
        let p = n.place();
        let chest = n.chest()[2];
        self.foes.noise(p[0], p[1], p[2], NOISE_MELEE);
        let (fx, fy) = (-(sin(n.look) as f64), -(cos(n.look) as f64));
        let by = Shooter { by: n.id, band: n.band, from: p, chest: chest, bolt: false };
        let person = self.person_struck(world, n.id, p, chest, n.look, w);
        let mut best: Option<usize> = None;
        let mut near = person.map_or(1.0e9, |o| o.1);
        for i in 0..self.foes.list.len() {
            let z = self.foes.list[i];
            let (dx, dy) = (z.x - p[0], z.y - p[1]);
            let far = dx * dx + dy * dy;
            if z.alive() && (z.z - p[2]).abs() < 40.0 && far < near && weapon::blow_reaches(w, dx, dy, fx, fy) && world.sight_blocked([p[0], p[1], chest], [z.x, z.y, z.z + CHEST], &mut self.scratch).is_none() {
                near = far;
                best = Some(i);
            }
        }
        if let Some(i) = best {
            let z = self.foes.list[i];
            let kind = foe::def(z.kind);
            let at = [z.x - fx * kind.radius * 0.6, z.y - fy * kind.radius * 0.6, z.z + 38.0 * kind.scale];
            self.hurt_zombie_by(world, i, d.damage, false, p[0], p[1], d.stagger, d.push, n.id);
            self.fight.mark(at, true);
        } else if let Some((who, _far)) = person {
            let o = self.person_place(who);
            let at = [o[0] - fx * npc::GIRTH * 0.6, o[1] - fy * npc::GIRTH * 0.6, o[2] + 38.0];
            self.fight.mark(at, true);
            self.person_hit(who, d.damage, false, at, &by);
        }
    }

    // The player's car against whoever is on foot in its way (survive_foes.rs, foes_run_over): the car at (x, y, z), going the way (fx, fy).
    pub fn npc_run_over(&mut self, x: f64, y: f64, z: f64, fx: f64, fy: f64, speed: f64) {
        for i in 0..self.npcs.list.len() {
            let n = &self.npcs.list[i];
            let p = n.place();
            let (dx, dy) = (p[0] - x, p[1] - y);
            let along = dx * fx + dy * fy;
            let side = -dx * fy + dy * fx;
            if n.id == 0 || n.dead || n.hands.car_wait > 0.0 || (p[2] - z).abs() > 60.0 || along.abs() > crate::cardrive::HALF_LENGTH + npc::GIRTH || side.abs() > crate::cardrive::HALF_WIDTH + npc::GIRTH {
                continue;
            }
            let id = n.id;
            self.npcs.list[i].hands.car_wait = foe::CAR_HIT_COOLDOWN;
            self.foes.car_drag *= foe::CAR_SLOWING;
            let by = Shooter { by: PLAYER, band: 0, from: [x, y, z], chest: z + CHEST, bolt: false };
            self.person_hit(id, foe::car_damage(speed), false, [p[0], p[1], p[2] + 30.0], &by);
        }
    }

    // The player as one who shoots or strikes.
    pub(crate) fn player_shooter(&self) -> Shooter {
        let p = self.player;
        Shooter { by: PLAYER, band: 0, from: [p.x, p.y, p.z], chest: p.lowered(p.z + CHEST, lying::CHEST_UP), bolt: false }
    }

    // NPC number `id` loses `harm` health (npc::harm) to `by` (PLAYER, another's number, 0: nobody), who was at `from`.
    pub fn npc_hurt(&mut self, id: u32, harm: f64, by: u32, from: [f64; 3]) {
        self.npc_wounded(id, harm, harm >= npc::BLEEDS_FROM, by, from);
    }

    // The same, and `bleed` says whether the wound bleeds: a zombie's bite has its own chance of that.
    pub(crate) fn npc_wounded(&mut self, id: u32, harm: f64, bleed: bool, by: u32, from: [f64; 3]) {
        let i = match self.npcs.at(id) {
            Some(i) => i,
            None => return,
        };
        // whom the one who did it belongs to: a hit by its own band makes no grudge (one who takes its step is not in the list)
        let band = match self.npcs.person(by) {
            Some(p) => p.band,
            None => self.npcs.at(by).map_or(0, |k| self.npcs.list[k].band),
        };
        let mut n = std::mem::replace(&mut self.npcs.list[i], Npc::nobody());
        if !n.dead {
            if by != 0 {
                n.hurt_by = (by, n.age);
            }
            n.needs.hurt(harm);
            if n.needs.dead() {
                n.needs.end = End::Killed;
            }
            if bleed {
                n.needs.bleed();
            }
            let friend = band != 0 && band == n.band;
            let out_of_nowhere = by != 0 && !friend && side(&n, by, band) == STRANGER && n.hands.shot.min(n.hands.swung) > PEACE;
            let p = n.place();
            n.eyes.was_struck(if friend { 0 } else { by }, from, p);
            self.event(EventKind::NpcHurt, p[0], p[1], p[2], harm);
            if out_of_nowhere && !n.needs.dead() {
                n.said = HURT;
                n.said_t = CRY;
                self.event(EventKind::NpcSays, p[0], p[1], p[2], HURT as f64);
            }
            if n.needs.dead() {
                self.npc_dies(&mut n, by);
            }
        }
        self.npcs.list[i] = n;
    }
}
