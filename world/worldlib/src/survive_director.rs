// survive_director - keeps the game from going quiet. It counts the seconds in which nobody is after the player; when there have been
// enough of them, a band of zombies comes from out of sight, having caught the scent, and the screen says from which side. The first
// one is a single walker and comes soon; they grow with the bands before, the days and the kills. A band can be shaken off like
// anyone who has lost sight of the player: it is no pack. A driver gets larger ones, from between the houses ahead. Its dice are its
// own. Ours, not ZombieGame's.
//
// Every so often, and once in every night, the band is a horde: a dozen walkers and more by day and about half as many at night, which
// has its pack too, from farther off and all from one side. They
// are slow enough to be outrun. Who fells most of them has broken it, and gets his breath back and a supply crate.
//
// A brute leads every horde but the first, and comes with every third band, the second first (not to who sits indoors in a first night). It is slow, never runs, and does not lose the way for
// a minute and a half; nobody shoves it, few blows make it reel, and a barred door holds it for ten seconds. It drops a gun.

use fang::math::{cos, sin, atan2, TWO_PI};
use fang::rng::Rng;
use survival::foe::{self, FoeKind};
use survival::bag::Stack;
use survival::item;
use survival::senses::{self, Mind};
use survival::weapon;

use crate::survive::{EventKind, Step, Survival};
use crate::world::World;

const FIRST_WAIT: f64 = 20.0; // seconds of calm before the first band
const WAIT: f64 = 24.0; // and before the others, or up to WAIT_SPREAD more
const WAIT_SPREAD: f64 = 20.0;
const NIGHT_WAIT: f64 = 2.4; // times that at night, which has its pack
const INDOOR_CALM: f64 = 0.6; // a second indoors counts for less
const AFTER: f64 = 1000.0; // game units: one that is after the player this near ends the calm
const FROM: f64 = 850.0; // a band appears this far off,
const SPREAD: f64 = 300.0; // or up to this much farther
const ARC: f64 = 0.35; // radians to either side of its direction, and as much more for every second without a place
const MOST: usize = 7; // in one band,
const MOST_AT_NIGHT: usize = 3; // which has its pack
const CAR_WAIT: f64 = 0.5; // times the wait, for a driver
const SIREN_WAIT: f64 = 0.2; // and for one with the siren on,
const SIREN_BAND: usize = 10; // who gets so many more,
const SIREN_MOST: usize = 24; // up to this,
const SIREN_BUSY: usize = 8; // and does not wait until the last ones are gone,
const SIREN_SIDE: f64 = 1.0; // radians: half of them come from the sides
const CAR_AFTER: f64 = 400.0; // who is on wheels has got away from those farther off
const CAR_FROM: f64 = 1400.0; // a driver's band stands this far ahead,
const CAR_SPREAD: f64 = 800.0; // or up to this much farther
const CAR_BAND: usize = 6; // this large, and growing,
const CAR_MOST: usize = 14; // up to this
const TRIES: usize = 6; // places looked at in a step
const RETRY: f64 = 0.4; // seconds until the next look when none was good
const TURN_AFTER: f64 = 3.0; // seconds without a place after which it tries another side, or sets off with those that have come
const GIVE_UP: f64 = 20.0;
const OPENS: f64 = 1.5; // seconds into a first morning
const OPENERS: usize = 2; // walkers have seen the player
const OPEN_FROM: f64 = 900.0; // this far off, and the second
const OPEN_GAP: f64 = 380.0; // so much farther
const HORDE_FROM: f64 = 1250.0; // a horde appears this far off,
const HORDE_SPREAD: f64 = 350.0; // or up to this much farther
const HORDE_SIZE: usize = 10; // and two more for every night and every horde before,
const HORDE_MOST: usize = 20; // up to this
const NIGHT_HORDE: f64 = 0.6; // of that for the one every night has, which has its pack too
const HORDE_LEAST: usize = 6; // fewer than that are a band
const PROWLS: [f64; 4] = [8.0, 6.0, 4.2, 2.6]; // seconds before a band comes to a house: somebody is heard outside,
const PROWL_ON: f64 = 0.8; // each time so much farther round it (radians),
const PROWL_FAR: f64 = 700.0;
const HUNT_SPARE: f64 = 2.0; // whom the director sends knows where the player is for as long as the way takes, and so many seconds more,
const HUNT_MOST: f64 = 26.0; // but no longer than that
pub(crate) const BROKEN_HEALTH: f64 = 25.0; // for breaking one
const PACK_AFTER: f64 = 2200.0;
const BRUTE_EVERY: u32 = 3; // bands
const BRUTE_HUNT: f64 = 6.0; // seconds more than the others
const BRUTE_DROPS: [(item::ItemId, item::ItemId, u16); 3] = [(item::SHOTGUN, item::SHELLS, 12), (item::SMG, item::AMMO_9, 60), (item::GARAND, item::AMMO_308, 24)];
const HORDE_EVERY: u32 = 4; // the last of so many bands, by day
const HORDE_NIGHT_WAIT: f64 = 0.35; // times the wait, until the one of the night
pub(crate) const AFTER_SIEGE: f64 = 45.0; // seconds without anybody new after a siege that was held (as long as a lull of one)
const HORDE_DUE: f64 = 30.0; // seconds of dark after which that one waits for no calm,
const HORDE_BUSY: usize = 3; // unless more than this many are after the player already

pub struct Director {
    pub on: bool,
    pub calm: f64,
    prowl: f64, // where round the house somebody goes, as an angle
    pub wait: f64,
    pub bands: u32,       // that have come
    pub coming: usize,    // of the next one, still to be placed
    came: usize,          // and placed
    at: (f64, f64),       // where the last of them stands
    angle: f64,
    since: f64,
    turned: f64,
    pause: f64,
    rng: Rng,
    dark: f64,               // seconds this night has lasted
    pub opened: bool,        // the first morning's walkers have had their turn
    called: bool,            // by the console
    pub rest: f64,           // seconds in which nobody new is sent
    brute: bool,             // one is to come with the band that is coming
    pub brutes: Vec<u32>,    // those that have come and are up
    pub fallen_brutes: u32,
    pub horde: bool,         // the band that is coming is one
    pub hordes: u32,         // that have come
    pub horde_night: u32,    // the last night that has had its own
    small: u32,              // bands since the last horde
    pub members: Vec<u32>,   // of the last horde, those still up
    size: usize,             // how many it was
    felled: usize,
}

impl Director {
    pub fn new(seed: u32) -> Director {
        Director { on: true, calm: 0.0, prowl: 0.0, wait: FIRST_WAIT, bands: 0, coming: 0, came: 0, at: (0.0, 0.0), angle: 0.0, since: 0.0, turned: 0.0, pause: 0.0, rng: Rng::new(seed | 1), dark: 0.0, opened: false, called: false, rest: 0.0, brute: false, brutes: Vec::new(), fallen_brutes: 0, horde: false, hordes: 0, horde_night: 0, small: 0, members: Vec::new(), size: 0, felled: 0 }
    }
}

// Seconds one that is so fast needs for `far` game units, and a little more.
fn way_there(far: f64, speed: f64) -> f64 {
    (far / speed.max(1.0) + HUNT_SPARE).max(senses::HUNT_MEMORY).min(HUNT_MOST)
}

impl Survival {
    // The console's band, brute and horde: the next one waits for nothing.
    pub fn director_calls(&mut self, what: &str) {
        self.director.calm = 1.0e9;
        self.director.called = true;
        if what == "brute" {
            self.director.bands = self.director.bands / BRUTE_EVERY * BRUTE_EVERY + 1;
        }
        if what == "horde" {
            self.director.small = HORDE_EVERY;
        }
    }

    pub fn director_step(&mut self, s: &Step, world: &World) {
        let driving = match s.cars {
            Some(c) => c.driving(),
            None => false,
        };
        if !self.director.on || !self.mode.hunts || self.dead {
            return;
        }
        self.director.dark = if self.clock.is_night() { self.director.dark + s.dt } else { 0.0 };
        self.horde_falls(world);
        self.brute_falls();
        self.opening(s, world);
        if !(self.player.on_foot || driving || self.ride.is_some()) {
            return;
        }
        if self.director.coming > 0 {
            self.band_arrives(s, world, driving);
            return;
        }
        // a siege has no bands on top of it
        if self.course.is_some() && !self.director.called {
            self.director.calm = 0.0;
            return;
        }
        // and who has held out one has a moment
        self.director.rest = (self.director.rest - s.dt).max(0.0);
        if self.director.rest > 0.0 && !self.director.called {
            self.director.calm = 0.0;
            return;
        }
        let near = if driving { CAR_AFTER } else { AFTER };
        // the night's own pack is on its way from farther off: nothing comes on top of it
        let packs = self.clock.is_night() && !driving;
        if packs && self.night.waiting > 0 {
            return;
        }
        let nights_own = self.clock.is_night() && self.director.horde_night != self.night.nights;
        let mut hunted = 0;
        for i in 0..self.foes.list.len() {
            let z = &self.foes.list[i];
            // a brute is long on its way, and others come meanwhile; the one that follows is always about
            let after = z.after_player() && z.kind != foe::BRUTE && z.id != self.stalk.who;
            let coming = packs && z.pack && (z.x - self.player.x).abs() < PACK_AFTER && (z.y - self.player.y).abs() < PACK_AFTER;
            if after && z.alive() && (coming || (z.x - self.player.x).abs() < near && (z.y - self.player.y).abs() < near) {
                hunted += 1;
            }
        }
        let due = self.director.called || (nights_own && self.director.dark >= HORDE_DUE && hunted <= HORDE_BUSY);
        self.director.called = false;
        if hunted > (if self.siren_aboard { SIREN_BUSY } else { 0 }) && !due {
            self.director.calm = 0.0;
            return;
        }
        self.director.calm += if self.player.indoors { s.dt * INDOOR_CALM } else { s.dt };
        let sooner = if self.siren_aboard { SIREN_WAIT } else if nights_own { HORDE_NIGHT_WAIT } else if driving { CAR_WAIT } else { 1.0 };
        if !due && self.director.calm < self.director.wait * sooner {
            if self.player.indoors && self.player.on_foot {
                self.prowl(world, self.director.wait * sooner - self.director.calm, s.dt * INDOOR_CALM);
            }
            return;
        }
        self.director.horde = nights_own || self.director.small + 1 >= HORDE_EVERY;
        self.director.coming = if self.director.horde {
            let size = (HORDE_SIZE + 2 * (self.night.nights + self.director.hordes) as usize).min(HORDE_MOST);
            // the one of the night comes on top of its pack: smaller
            let size = if nights_own { ((size as f64 * NIGHT_HORDE) as usize).max(HORDE_LEAST) } else { size };
            // a house is a refuge: fewer find it, and they do not stay as long
            if self.player.indoors { (size / 2).max(HORDE_LEAST) } else { size }
        } else {
            self.band_size(driving)
        };
        self.director.brute = if self.director.horde { self.director.hordes > 0 } else { self.director.bands % BRUTE_EVERY == 1 && !(self.player.indoors && self.clock.is_night() && self.night.nights < 2) };
        if self.director.horde {
            self.director.members.clear();
        }
        self.director.came = 0;
        self.director.since = 0.0;
        self.director.turned = 0.0;
        self.director.pause = 0.0;
        self.director.angle = self.band_side(s, driving);
    }

    // A first morning does not begin with nothing: two walkers down the road have seen the player, who has a bat lying at the feet.
    fn opening(&mut self, s: &Step, world: &World) {
        if self.director.opened || self.seconds < OPENS {
            return;
        }
        self.director.opened = true;
        let morning = self.clock.hour > survival::night::NIGHT_UNTIL && self.clock.hour < 12.0 && self.night.nights == 0;
        if !morning || !self.player.on_foot || self.weapon() != weapon::FISTS || self.kills > 0 {
            return;
        }
        let ahead = atan2(s.aim.look[1] as f32, s.aim.look[0] as f32);
        let mut came = 0;
        for k in 0..16 {
            if came == OPENERS {
                break;
            }
            let turn = (self.director.rng.next_f32() * 2.0 - 1.0) * (0.12 + 0.05 * (k as f32));
            let far = OPEN_FROM + OPEN_GAP * (came as f64);
            let x = self.player.x + (cos(ahead + turn) as f64) * far;
            let y = self.player.y + (sin(ahead + turn) as f64) * far;
            if !world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
                continue;
            }
            let z = world.footing(x, y);
            let (mut cx, mut cy) = (x, y);
            let free = !world.indoors(x, y, z + 30.0) && !world.inside_building(x, y, z + 10.0, &mut self.scratch) && !world.collide_circle(&mut cx, &mut cy, 20.0, z, &mut self.scratch);
            if !free {
                continue;
            }
            let yaw = atan2((x - self.player.x) as f32, (y - self.player.y) as f32);
            let id = self.foes.spawn(foe::WALKER, x, y, z, yaw, Mind::Hunt, false);
            for q in self.foes.list.iter_mut() {
                if q.id == id {
                    q.hunt = way_there(far, q.speed);
                }
            }
            self.director.at = (x, y);
            came += 1;
        }
        if came > 0 {
            let (x, y) = self.director.at;
            let z = world.footing(x, y);
            self.event(EventKind::Opening, x, y, z, came as f64);
        }
    }

    // A brute that has fallen leaves a gun and what it takes.
    fn brute_falls(&mut self) {
        let mut k = 0;
        while k < self.director.brutes.len() {
            let id = self.director.brutes[k];
            let mut there = false;
            let mut down: Option<(f64, f64, f64)> = None;
            for z in self.foes.list.iter() {
                if z.id == id {
                    there = z.alive();
                    if !z.alive() {
                        down = Some((z.x, z.y, z.z));
                    }
                }
            }
            if there {
                k += 1;
                continue;
            }
            self.director.brutes.remove(k);
            if let Some((x, y, z)) = down {
                let d = BRUTE_DROPS[(self.director.fallen_brutes as usize) % BRUTE_DROPS.len()];
                self.director.fallen_brutes += 1;
                self.drop_stack(Stack { item: d.0, count: 1 }, x + 14.0, y, z);
                self.not_empty(d.0);
                self.drop_stack(Stack { item: d.1, count: d.2 }, x - 14.0, y + 10.0, z);
                self.event(EventKind::BruteDown, x, y, z, d.0 as f64);
            }
        }
    }

    // Counts who of the last horde has fallen; when few are left of it, it is broken.
    fn horde_falls(&mut self, world: &World) {
        if self.director.members.is_empty() || (self.director.horde && self.director.coming > 0) {
            return;
        }
        let mut k = 0;
        while k < self.director.members.len() {
            let id = self.director.members[k];
            let mut up = false;
            let mut down = false;
            for z in self.foes.list.iter() {
                if z.id == id {
                    up = z.alive();
                    down = !up;
                }
            }
            if up {
                k += 1;
                continue;
            }
            if down {
                self.director.felled += 1;
            }
            self.director.members.remove(k);
        }
        if self.director.members.len() * 4 > self.director.size {
            return;
        }
        if self.director.felled * 3 >= self.director.size * 2 {
            self.director.members.clear();
            let (x, y, z) = (self.player.x, self.player.y, self.player.z);
            let felled = self.director.felled as f64;
            self.event(EventKind::HordeBroken, x, y, z, felled);
            self.thanks(world, BROKEN_HEALTH);
        }
    }

    // What breaking a horde, or coming through a siege, gives: breath, so much health, and a supply crate if none lies unopened.
    pub(crate) fn thanks(&mut self, world: &World, health: f64) {
        self.needs.stamina = survival::needs::MAX;
        self.needs.health = (self.needs.health + health).min(survival::needs::MAX);
        let free = match self.drops.lying {
            Some(c) => c.open,
            None => true,
        };
        if free {
            self.send_crate(world);
        }
    }

    // Before a band comes to a house, somebody is heard to go round it: four times, each a little farther on.
    fn prowl(&mut self, world: &World, left: f64, step: f64) {
        for n in 0..PROWLS.len() {
            if left > PROWLS[n] || left + step <= PROWLS[n] {
                continue;
            }
            if n == 0 {
                self.director.prowl = (self.director.rng.next_f32() * TWO_PI) as f64;
            }
            let angle = (self.director.prowl + PROWL_ON * n as f64) as f32;
            let (ux, uy) = (cos(angle) as f64, sin(angle) as f64);
            let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
            let mut far = 90.0;
            while far < PROWL_FAR && world.indoors(px + ux * far, py + uy * far, pz + 30.0) {
                far += 20.0;
            }
            let (x, y) = (px + ux * (far + 20.0), py + uy * (far + 20.0));
            if world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
                self.event(EventKind::Prowls, x, y, world.footing(x, y), n as f64);
            }
        }
    }

    // From any side; from ahead for a driver.
    fn band_side(&mut self, s: &Step, driving: bool) -> f64 {
        let any = (self.director.rng.next_f32() * TWO_PI) as f64;
        if driving { atan2(s.aim.look[1] as f32, s.aim.look[0] as f32) as f64 } else { any }
    }

    // One walker first; then more with every band, with a gun or a club in hand, and with the days.
    fn band_size(&self, driving: bool) -> usize {
        if driving {
            let band = (CAR_BAND + self.director.bands as usize + (self.kills / 5) as usize).min(CAR_MOST);
            return if self.siren_aboard { (band + SIREN_BAND).min(SIREN_MOST) } else { band };
        }
        if self.director.bands == 0 {
            return 1;
        }
        let armed = if self.weapon() != weapon::FISTS { 1 } else { 0 };
        let grown = (self.director.bands / 2) as usize + (self.kills / 10) as usize + self.night.lived as usize;
        (2 + armed + grown).min(if self.clock.is_night() { MOST_AT_NIGHT } else { MOST })
    }

    fn band_kind(&mut self) -> FoeKind {
        if self.director.horde {
            return foe::WALKER;
        }
        let roll = self.director.rng.next_f32() as f64;
        let ferals = if self.director.bands == 0 { 0.0 } else { (0.15 + 0.05 * (self.director.bands as f64)).min(0.4) };
        if roll < ferals {
            foe::FERAL
        } else {
            foe::WALKER
        }
    }

    fn band_arrives(&mut self, s: &Step, world: &World, driving: bool) {
        self.director.since += s.dt;
        self.director.turned += s.dt;
        self.director.pause -= s.dt;
        if self.director.pause > 0.0 {
            return;
        }
        if self.director.turned > TURN_AFTER && self.director.came == 0 {
            self.director.angle = self.band_side(s, driving);
            self.director.turned = 0.0;
        }
        let mut found = false;
        for k in 0..TRIES {
            let turn = (self.director.rng.next_f32() as f64 * 2.0 - 1.0) * ARC * (1.0 + self.director.turned);
            // a siren calls them out of the side streets too
            let turn = if self.siren_aboard && k % 2 == 1 { if turn > 0.0 { SIREN_SIDE + turn } else { turn - SIREN_SIDE } } else { turn };
            let roll = self.director.rng.next_f32() as f64;
            let far = if self.director.horde && !driving { HORDE_FROM + HORDE_SPREAD * roll } else if driving { CAR_FROM + CAR_SPREAD * roll } else { FROM + SPREAD * roll };
            let angle = (self.director.angle + turn) as f32;
            let x = self.player.x + (cos(angle) as f64) * far;
            let y = self.player.y + (sin(angle) as f64) * far;
            if self.foes.awake() >= foe::AWAKE_CAP || !self.arrival_ok(world, &s.aim, x, y, foe::def(foe::WALKER).radius) {
                continue;
            }
            let big = self.director.brute;
            let kind = if big { foe::BRUTE } else { self.band_kind() };
            let z = world.footing(x, y);
            let yaw = atan2((x - self.player.x) as f32, (y - self.player.y) as f32); // facing the player
            let id = self.foes.spawn(kind, x, y, z, yaw, Mind::Hunt, false);
            for q in self.foes.list.iter_mut() {
                if q.id == id {
                    q.hunt = way_there(far, q.speed) + if big { BRUTE_HUNT } else { 0.0 };
                }
            }
            if self.director.horde {
                self.director.members.push(id);
            }
            if big {
                self.director.brute = false;
                self.director.brutes.push(id);
                self.event(EventKind::Brute, x, y, z, 1.0);
            }
            self.director.at = (x, y);
            self.director.coming -= 1;
            self.director.came += 1;
            self.director.turned = 0.0;
            found = true;
            break;
        }
        if !found {
            self.director.pause = RETRY;
        }
        if self.director.since > GIVE_UP || (self.director.came > 0 && self.director.turned > TURN_AFTER) {
            self.director.coming = 0;
        }
        if self.director.coming == 0 {
            let far = if self.clock.is_night() { NIGHT_WAIT } else { 1.0 };
            self.director.wait = (WAIT + WAIT_SPREAD * (self.director.rng.next_f32() as f64)) * far;
            self.director.calm = 0.0;
            if self.director.came > 0 {
                self.director.bands += 1;
                let (x, y) = self.director.at;
                let z = world.footing(x, y);
                let n = self.director.came as f64;
                let horde = self.director.horde && self.director.came >= HORDE_LEAST;
                if horde {
                    self.director.hordes += 1;
                    self.director.small = 0;
                    self.director.size = self.director.came;
                    self.director.felled = 0;
                    if self.clock.is_night() {
                        self.director.horde_night = self.night.nights;
                    }
                } else {
                    self.director.small += 1;
                    if self.director.horde {
                        self.director.members.clear();
                    }
                }
                self.event(if horde { EventKind::Horde } else { EventKind::Band }, x, y, z, n);
            }
        }
    }
}
