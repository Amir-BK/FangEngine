// survive_npceyes - what an NPC sees and hears, and what it makes of it (docs/design/npcs.md): the only way from the world into its View. Eyes look in turns (LOOK
// seconds, oftener while there is a foe): whoever is near enough for its level, the light, the weather and how the other holds itself, inside its view, and
// with nothing between, is noticed after a while, and known from then on. Whoever goes out of sight is remembered where it was last seen, grows
// old and is forgotten. A band tells each other of foes. Nothing here is told of anybody it has not noticed. Owner: the NPC slice.

use fang::math::{atan2, cos, sin, TWO_PI};
use survival::ballistics;
use survival::needs;
use survival::night;
use survival::npc::{Nature, Role};
use survival::npcio::{self, wrap, Air, Band, Contact, Me, Noise, Place, Way, Zone, AWAY, BARE, COVER, FOE, FRIEND, GUN, KNOWN, LAST_SEEN, LEADER, NOISES, NOWHERE, PERSON, PLACES, POST, STRANGER, WAYS, ZOMBIE, ZONE};
use survival::senses;

use crate::survive::{Survival, CHEST};
use crate::survive_npcday;
use crate::survive_npcs::{Npc, Person, Spot, STEP};
use crate::world::World;

const PACE: f64 = 90.0; // units a second one gets on across country, somewhat less than it walks
const LOOK: f64 = 0.25; // seconds between two looks,
const LOOK_FIGHT: f64 = 0.1; // and while there is a foe
const RAYS: usize = 8; // lines of sight in one look at most
const PLACES_EVERY: f64 = 0.8; // seconds between two looks for somewhere to go,
const PLACES_FIGHT: f64 = 0.4;
const FAR_ZOMBIE: f64 = 900.0; // units: zombies farther off are nothing to it
const CLOSE: f64 = 65.0; // nearer than this it needs no eyes
const JUDGE: f64 = 0.25; // seconds in which it gets how fast somebody goes
const OWN_WORK: f64 = 110.0; // units: a noise this near to one who is at work is that work
const EAR: f64 = 0.12; // by what share of the distance a noise is put wrong
const SHOT_FROM: f64 = 150.0; // units: whoever strikes from farther off has a gun, seen or not
const TALK: f64 = 1200.0; // units over which a band tells each other of a foe
const NOISE_KEPT: f64 = 12.0; // seconds
const RUN_TO: f64 = 900.0; // units from a foe is away
const SHUNS: f64 = 900.0; // whoever ran from somebody goes nowhere past where that one was, by so many units,
const SHUNS_FOR: f64 = 120.0; // for so many seconds
const MINDS: f64 = 12.0; // seconds even a beginner keeps in mind whom it runs from,
const LOOKS_ROUND: f64 = 3.0; // and it runs until so long after it last made for the way out: it may be looking back
const ON_ITS_WAY: f64 = 300.0; // units: a leader who has so far to go is on its way somewhere, else it is at something here
const COVER_FAR: f64 = 520.0;

// A noise as it was made.
#[derive(Clone, Copy)]
pub struct Heard {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub radius: f64,
}

// Somebody it knows of.
#[derive(Clone, Copy)]
pub struct Known {
    pub what: u8, // npcio::PERSON or ZOMBIE
    pub id: u32,
    pub at: [f64; 3], // the feet, where it was last seen
    pub v: [f64; 2],  // how fast it goes, as judged
    pub seen: bool,   // at the last look
    pub since: f64,   // seconds since it was last seen
    pub sure: f64,    // 0..1
    pub stature: f64,
    pub open: f64,
    pub holds: u8,
    pub aims: bool,
}

// A noise as it was heard.
#[derive(Clone, Copy)]
struct Rumour {
    at: [f64; 3],
    loud: f64,
    age: f64,
}

pub struct Eyes {
    pub known: Vec<Known>,
    pub grudges: Vec<u32>, // people who have hurt it or its band
    pub spots: Vec<Spot>,  // as the last View offers them
    pub sent: Option<Spot>, // somewhere it has been sent, until it is there
    pub struck: f64,       // seconds since it was last hurt,
    pub struck_at: [f64; 3], // from where
    pub passed: f64,       // and since a round last went close by
    pub passed_at: [f64; 3],
    pub shuns: Option<([f64; 3], f64)>, // where the one was from whom it ran, and for how long it still keeps away from there
    runs: f64,             // seconds since it was last on its way out
    pub room: [f32; WAYS], // survive_npcways.rs: along the yaws of 0, a 16th of a turn, ...
    noises: Vec<Rumour>,
    post: Option<Spot>,
    zone_ring: [f64; 3],
    zone_at: Option<[f64; 3]>,
    zone_try: u32,
    look_t: f64,
    places_t: f64,
}

impl Eyes {
    pub fn new() -> Eyes {
        Eyes { known: Vec::new(), grudges: Vec::new(), spots: Vec::new(), sent: None, struck: 1.0e6, struck_at: [0.0; 3], passed: 1.0e6, passed_at: [0.0; 3], shuns: None, runs: 1.0e6, room: [npcio::ROOM; WAYS], noises: Vec::new(), post: None, zone_ring: [0.0; 3], zone_at: None, zone_try: 0, look_t: 0.0, places_t: 0.0 }
    }

    // Place `k` of the last View.
    pub fn offered(&self, k: usize) -> Option<Spot> {
        if k < self.spots.len().min(PLACES) { Some(self.spots[k]) } else { None }
    }

    // Hurt by `by` (0: nobody in particular) from there: whoever does that is a foe, and one looks where it came from.
    pub fn was_struck(&mut self, by: u32, from: [f64; 3], here: [f64; 3]) {
        self.struck = 0.0;
        self.struck_at = from;
        self.look_t = 0.0;
        if by != 0 {
            self.bears(by);
            self.told(by, from, 0.4, if flat(here, from) > SHOT_FROM { GUN } else { BARE });
        }
    }

    // A round of `by` went close by.
    pub fn was_passed(&mut self, by: u32, from: [f64; 3], friend: bool) {
        self.passed = 0.0;
        self.passed_at = from;
        self.look_t = 0.0;
        if by != 0 && !friend {
            self.bears(by);
            self.told(by, from, 1.0, GUN);
        }
    }

    fn bears(&mut self, who: u32) {
        if !self.grudges.contains(&who) {
            self.grudges.push(who);
        }
    }

    // It learns that person `who` is, or was `since` seconds ago, at a place, without seeing it, and what that one has in hand (BARE: that is not known).
    pub fn told(&mut self, who: u32, at: [f64; 3], since: f64, holds: u8) {
        for k in self.known.iter_mut() {
            if k.what == PERSON && k.id == who {
                if !k.seen && holds != BARE {
                    k.holds = holds;
                }
                if !k.seen && k.since > since {
                    k.at = at;
                    k.since = since;
                    k.v = [0.0, 0.0];
                    k.sure = 1.0;
                }
                return;
            }
        }
        self.known.push(Known { what: PERSON, id: who, at: at, v: [0.0, 0.0], seen: false, since: since, sure: 1.0, stature: 1.0, open: 0.0, holds: holds, aims: false });
    }
}

// How far one has to turn from `look` to face (dx, dy).
fn bearing(look: f32, dx: f64, dy: f64) -> f32 {
    if dx * dx + dy * dy < 1.0e-6 {
        return 0.0;
    }
    wrap(atan2(-(dx as f32), -(dy as f32)) - look)
}

fn flat(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1])).sqrt()
}

// Does the straight way from `here` to `at` go past `from`, nearer than one likes who ran from there? (Away from it one may always go.)
fn past(here: [f64; 3], at: [f64; 3], from: [f64; 3]) -> bool {
    let (dx, dy) = (at[0] - here[0], at[1] - here[1]);
    let long = dx * dx + dy * dy;
    let u = if long > 1.0 { (((from[0] - here[0]) * dx + (from[1] - here[1]) * dy) / long).max(0.0).min(1.0) } else { 0.0 };
    flat([here[0] + dx * u, here[1] + dy * u, 0.0], from) < SHUNS.min(flat(here, from) * 0.9)
}

// What `other` is to `n`, as far as it knows.
pub fn side(n: &Npc, who: u32, band: u32) -> u8 {
    if n.band != 0 && n.band == band {
        FRIEND
    } else if n.nature == Nature::Hostile || n.role == Role::Fighter || n.eyes.grudges.contains(&who) {
        FOE
    } else {
        STRANGER
    }
}

// The numbers' places from the largest to the smallest; those alike as they came.
pub fn in_order(of: Vec<f64>) -> Vec<usize> {
    let mut turn: Vec<usize> = Vec::new();
    for k in 0..of.len() {
        let mut at = turn.len();
        while at > 0 && of[turn[at - 1]] < of[k] {
            at -= 1;
        }
        turn.insert(at, k);
    }
    turn
}

impl Survival {
    // 1 by day .. 0 in the night, with the dusk between.
    pub(crate) fn daylight(&self) -> f64 {
        (night::sight_scale(self.clock.hour) - night::NIGHT_SIGHT) / (1.0 - night::NIGHT_SIGHT)
    }

    // Is there nothing between an eye and a point: no wall, trunk or rock, and no rise of the ground?
    pub(crate) fn npc_line(&mut self, world: &World, eye: [f64; 3], to: [f64; 3]) -> bool {
        if world.sight_blocked(eye, to, &mut self.npcs.near).is_some() {
            return false;
        }
        let d = flat(eye, to);
        let parts = (d / 160.0) as i32;
        for k in 1..parts {
            let t = k as f64 / parts as f64;
            let (x, y) = (eye[0] + (to[0] - eye[0]) * t, eye[1] + (to[1] - eye[1]) * t);
            if world.in_earth(x, y, eye[2] + (to[2] - eye[2]) * t) {
                return false;
            }
        }
        true
    }

    // Once a step: what it hears, looks at, remembers, is told, and could go to.
    pub(crate) fn npc_senses(&mut self, world: &World, n: &mut Npc) {
        n.eyes.struck += STEP;
        n.eyes.passed += STEP;
        n.eyes.shuns = n.eyes.shuns.map(|s| (s.0, s.1 - STEP)).filter(|s| s.1 > 0.0);
        for r in n.eyes.noises.iter_mut() {
            r.age += STEP;
        }
        n.eyes.noises.retain(|r| r.age < NOISE_KEPT);
        self.npc_follows(n);
        self.npc_hears(world, n);
        n.eyes.look_t -= STEP;
        if n.eyes.look_t <= 0.0 {
            let foe = n.eyes.known.iter().any(|k| k.since < 6.0 && (k.what == ZOMBIE || side(n, k.id, 0) == FOE)) || n.eyes.struck < 4.0 || n.eyes.passed < 4.0;
            let every = if foe { LOOK_FIGHT } else { LOOK };
            n.eyes.look_t = every;
            self.npc_looks(world, n, every, foe);
            self.npc_talks(n);
            n.eyes.room = self.npc_room(world, n);
        }
        n.eyes.places_t -= STEP;
        if n.eyes.places_t <= 0.0 {
            let foe = self.npc_worst(n).is_some();
            n.eyes.places_t = if foe { PLACES_FIGHT } else { PLACES_EVERY };
            self.npc_places(world, n);
        }
    }

    // Those in sight are followed with the eyes between two looks; the others grow old.
    fn npc_follows(&mut self, n: &mut Npc) {
        // (whoever runs from somebody does not forget him before he has looked round)
        n.eyes.runs = if n.going.goal.map_or(false, |g| g.what == AWAY) { 0.0 } else { n.eyes.runs + STEP };
        let memory = if n.eyes.runs < LOOKS_ROUND { n.skill.memory.max(MINDS) } else { n.skill.memory };
        for k in n.eyes.known.iter_mut() {
            let mut there: Option<([f64; 3], f64, u8)> = None;
            if k.what == PERSON {
                if let Some(p) = self.npcs.person(k.id) {
                    there = Some((p.at, p.stature, p.holds));
                }
            } else {
                for z in self.foes.list.iter() {
                    if z.id == k.id && z.alive() {
                        there = Some(([z.x, z.y, z.z], survival::foe::def(z.kind).scale, BARE));
                    }
                }
            }
            match there {
                Some((at, stature, holds)) if k.seen => {
                    let share = STEP / JUDGE;
                    // (somebody put elsewhere has not run there)
                    let v = [(at[0] - k.at[0]) / STEP, (at[1] - k.at[1]) / STEP];
                    if v[0] * v[0] + v[1] * v[1] < 1.0e6 {
                        k.v = [k.v[0] + (v[0] - k.v[0]) * share, k.v[1] + (v[1] - k.v[1]) * share];
                    }
                    k.at = at;
                    k.stature = stature;
                    k.holds = holds;
                    k.since = 0.0;
                }
                None if k.seen => k.since = 1.0e9, // it has seen it fall, or go
                _ => k.since += STEP,
            }
        }
        n.eyes.known.retain(|k| k.since < if k.what == ZOMBIE { 4.0 } else { memory } && (k.sure > 0.0 || k.seen));
    }

    fn npc_hears(&mut self, world: &World, n: &mut Npc) {
        if self.npcs.heard.len() == 0 {
            return;
        }
        let p = n.eye();
        let mut rays = 0;
        for h in 0..self.npcs.heard.len() {
            let s = self.npcs.heard[h];
            let at = [s.x, s.y, s.z];
            let d = flat(p, at);
            let reach = s.radius * n.skill.hearing;
            // (its own steps and shots, or somebody's at its side; and its own hammer, an arm's length away)
            if d > reach || d < 24.0 || (d < OWN_WORK && n.age - n.day.worked < 0.3) {
                continue;
            }
            if d > reach * senses::WALL_HEARING {
                rays += 1;
                if rays > 3 || world.sight_blocked(p, [s.x, s.y, s.z + CHEST], &mut self.npcs.near).is_some() {
                    continue;
                }
            }
            // whom it sees make it, or a friend: nothing new
            if n.eyes.known.iter().any(|k| k.seen && flat(k.at, at) < 60.0) || self.npcs.people.iter().any(|o| n.band != 0 && o.band == n.band && flat(o.at, at) < 60.0) {
                continue;
            }
            let (a, b) = (n.rng.next_f32() as f64 - 0.5, n.rng.next_f32() as f64 - 0.5);
            let judged = [s.x + a * 2.0 * EAR * d, s.y + b * 2.0 * EAR * d, s.z];
            let mut known = false;
            for r in n.eyes.noises.iter_mut() {
                if flat(r.at, judged) < 120.0 {
                    r.at = judged;
                    r.loud = r.loud.max(s.radius);
                    r.age = 0.0;
                    known = true;
                    break;
                }
            }
            if !known {
                if n.eyes.noises.len() >= NOISES * 2 {
                    n.eyes.noises.remove(0);
                }
                n.eyes.noises.push(Rumour { at: judged, loud: s.radius, age: 0.0 });
            }
        }
    }

    // One look round: who can be seen, and how sure it is of them after it.
    fn npc_looks(&mut self, world: &World, n: &mut Npc, dt: f64, alert: bool) {
        let eye = n.eye();
        let day = self.daylight();
        let weather = self.senses.0;
        // everybody who may be in sight, the known ones first and then the nearest
        let mut may: Vec<(f64, u8, u32, [f64; 3], f64, f64)> = Vec::new(); // order, what, id, the feet, stature, by how much it is near enough
        for p in self.npcs.people.iter() {
            if p.who == n.id {
                continue;
            }
            let d = flat(eye, p.at);
            let mut range = n.skill.sight * weather;
            let dark = n.skill.night + (1.0 - n.skill.night) * day;
            range *= if p.lit { dark.max(0.9) } else { dark };
            if p.stature < 0.6 {
                range *= 0.35; // (as senses::SIGHT_LYING)
            } else if p.stature < 0.9 {
                range *= 0.55;
            }
            if p.v[0] * p.v[0] + p.v[1] * p.v[1] < 100.0 && !p.lit {
                range *= 0.8;
            }
            let known = n.eyes.known.iter().any(|k| k.what == PERSON && k.id == p.who && k.sure >= 1.0);
            let range = if known { range * 1.25 } else { range };
            if d < range {
                may.push((if known { d - 1.0e5 } else { d }, PERSON, p.who, p.at, p.stature, range / d.max(1.0)));
            }
        }
        let far = FAR_ZOMBIE * weather * (0.5 + 0.5 * day);
        for z in self.foes.list.iter() {
            if !z.alive() || (z.x - eye[0]).abs() > far || (z.y - eye[1]).abs() > far {
                continue;
            }
            let at = [z.x, z.y, z.z];
            let d = flat(eye, at);
            if d < far {
                may.push((d + 200.0, ZOMBIE, z.id, at, survival::foe::def(z.kind).scale, far / d.max(1.0)));
            }
        }
        may.retain(|m| {
            let d = flat(eye, m.3);
            d < CLOSE || (bearing(n.look, m.3[0] - eye[0], m.3[1] - eye[1]).abs() as f64) < n.skill.view
        });
        let turn = in_order(may.iter().map(|m| -m.0).collect());
        let mut seen: Vec<(u8, u32)> = Vec::new();
        let mut rays = 0;
        for k in turn {
            let m = &may[k];
            if rays >= RAYS {
                break;
            }
            let (what, id, at, stature, near) = (m.1, m.2, m.3, m.4, m.5);
            rays += 1;
            let mut open = 0.0;
            if self.npc_line(world, eye, [at[0], at[1], at[2] + CHEST * stature]) {
                open = 1.0;
            } else {
                rays += 1;
                if self.npc_line(world, eye, [at[0], at[1], at[2] + 56.0 * stature]) {
                    open = 0.3;
                }
            }
            if open <= 0.0 {
                continue;
            }
            // at half of how far it sees it takes `notice` seconds; nearer less, farther more. One that is on its guard is quicker
            let gain = dt / n.skill.notice.max(0.01) * (near - 1.0).max(0.15).min(6.0) * if alert { 2.0 } else { 1.0 } * if open < 1.0 { 0.6 } else { 1.0 };
            seen.push((what, id));
            let mut found = false;
            for k in n.eyes.known.iter_mut() {
                if k.what == what && k.id == id {
                    found = true;
                    if !k.seen {
                        k.v = [0.0, 0.0]; // (how it goes has to be judged anew)
                    }
                    k.at = at;
                    k.seen = true;
                    k.since = 0.0;
                    k.open = open;
                    k.stature = stature;
                    k.sure = (k.sure + gain).min(1.0);
                }
            }
            if !found {
                n.eyes.known.push(Known { what: what, id: id, at: at, v: [0.0, 0.0], seen: true, since: 0.0, sure: gain.min(1.0), stature: stature, open: open, holds: BARE, aims: false });
            }
        }
        for k in n.eyes.known.iter_mut() {
            if !seen.contains(&(k.what, k.id)) {
                k.seen = false;
                k.aims = false;
                if k.sure < 1.0 {
                    k.sure = (k.sure - dt * 0.5).max(0.0);
                }
            } else if k.what == PERSON {
                if let Some(p) = self.npcs.person(k.id) {
                    let on = bearing(p.look, eye[0] - p.at[0], eye[1] - p.at[1]).abs() as f64;
                    k.aims = p.aims && on * flat(eye, p.at).max(60.0) < 60.0 + 0.05 * flat(eye, p.at);
                }
            }
        }
    }

    // A band shares its foes: whoever sees one tells those near by.
    fn npc_talks(&mut self, n: &mut Npc) {
        if n.band == 0 {
            return;
        }
        let here = n.place();
        for i in 0..self.npcs.list.len() {
            let o = &mut self.npcs.list[i];
            if o.id == 0 || o.dead || o.band != n.band || flat(here, o.feet.place()) > TALK {
                continue;
            }
            for k in n.eyes.known.iter() {
                if k.what == PERSON && k.seen && k.sure >= 1.0 && side(n, k.id, 0) == FOE && !self.npcs.people.iter().any(|p| p.who == k.id && p.band == n.band) {
                    if !o.eyes.grudges.contains(&k.id) {
                        o.eyes.grudges.push(k.id);
                    }
                    o.eyes.told(k.id, k.at, 0.3, k.holds);
                }
            }
        }
    }

    // The band of somebody, 0 if it is unknown or alone.
    fn npc_band_of(&self, who: u32) -> u32 {
        self.npcs.person(who).map(|p| p.band).unwrap_or(0)
    }

    // How much there is to fear from somebody it knows of.
    fn npc_danger(&self, n: &Npc, k: &Known) -> f64 {
        let d = flat(n.place(), k.at);
        if k.what == ZOMBIE {
            return if k.sure < 0.5 { 0.0 } else { 5.0 * (1.0 - d / 500.0).max(0.02) };
        }
        let base = match side(n, k.id, self.npc_band_of(k.id)) {
            FOE => 4.0,
            STRANGER => 1.0,
            // (a friend in the line of the gun has to be thought of)
            _ => if k.seen && d < 1200.0 && (bearing(n.look, k.at[0] - n.place()[0], k.at[1] - n.place()[1]).abs() as f64) < 0.25 { 2.5 } else { 0.05 },
        };
        base * if k.seen { 1.6 } else { 1.0 / (1.0 + k.since * 0.2) } * if k.aims { 1.5 } else { 1.0 } * k.sure.max(0.2) / (0.4 + d / 1500.0)
    }

    // The person it has most to fear from: a foe it is sure of.
    pub(crate) fn npc_worst(&self, n: &Npc) -> Option<Known> {
        let mut best: Option<Known> = None;
        let mut most = 0.0;
        for k in n.eyes.known.iter() {
            if k.what != PERSON || k.sure < 1.0 || side(n, k.id, self.npc_band_of(k.id)) != FOE {
                continue;
            }
            let d = self.npc_danger(n, k);
            if d > most {
                most = d;
                best = Some(*k);
            }
        }
        best
    }

    // Who leads its band now: the lowest number that is alive.
    fn npc_leader(&self, n: &Npc) -> Option<Person> {
        let mut best: Option<(u8, u32)> = None;
        for o in self.npcs.list.iter() {
            if o.id != 0 && !o.dead && o.band == n.band && n.band != 0 && o.number < n.number && best.map_or(true, |b| o.number < b.0) {
                best = Some((o.number, o.id));
            }
        }
        best.and_then(|b| self.npcs.person(b.1))
    }

    // A stable dry outdoor destination inside `ring` ([cx, cy, radius]). Reused until the ring changes or the bot gets stuck on it.
    fn npc_zone_spot(&mut self, world: &World, n: &mut Npc, ring: [f64; 3]) -> [f64; 3] {
        let same_ring = (n.eyes.zone_ring[0] - ring[0]).abs() < 1.0 && (n.eyes.zone_ring[1] - ring[1]).abs() < 1.0 && (n.eyes.zone_ring[2] - ring[2]).abs() < 1.0;
        let stuck = n.going.lost && n.going.goal.map_or(false, |g| g.what == ZONE);
        if same_ring && !stuck {
            if let Some(at) = n.eyes.zone_at {
                return at;
            }
        }
        if stuck {
            n.eyes.zone_try = n.eyes.zone_try.wrapping_add(1);
        }
        let here = n.place();
        let d_here = flat(here, [ring[0], ring[1], 0.0]);
        let spread = (((n.id.wrapping_add(n.eyes.zone_try)) % 11) as f32 - 5.0) * 0.08;
        let base = if d_here > 1.0 { atan2((here[1] - ring[1]) as f32, (here[0] - ring[0]) as f32) + spread } else { spread };
        let turns = [0.0f32, 0.5, -0.5, 1.0, -1.0, 2.0, -2.0, 3.1416];
        let mut chosen: Option<[f64; 3]> = None;
        if ring[2] > 200.0 {
            let fracs = [0.55f64, 0.35, 0.15, 0.0];
            'find_big: for (fi, &frac) in fracs.iter().enumerate() {
                let r_in = if fi == 0 { d_here.min(ring[2] * frac) } else { ring[2] * frac };
                for &turn in turns.iter() {
                    let a = base + turn;
                    let tx = ring[0] + cos(a) as f64 * r_in;
                    let ty = ring[1] + sin(a) as f64 * r_in;
                    if !world.has((tx / 1000.0).floor() as i32, (ty / 1000.0).floor() as i32) || world.water_over(tx, ty) > 0.0 {
                        continue;
                    }
                    let tz = world.footing(tx, ty);
                    if !world.inside_building(tx, ty, tz + 10.0, &mut self.npcs.near) {
                        chosen = Some([tx, ty, tz]);
                        break 'find_big;
                    }
                }
            }
        } else {
            'find_small: for &r_in in [0.0f64, 40.0, 80.0, 140.0].iter() {
                for &turn in turns.iter() {
                    let a = base + turn;
                    let tx = ring[0] + cos(a) as f64 * r_in;
                    let ty = ring[1] + sin(a) as f64 * r_in;
                    if !world.has((tx / 1000.0).floor() as i32, (ty / 1000.0).floor() as i32) || world.water_over(tx, ty) > 0.0 {
                        continue;
                    }
                    let tz = world.footing(tx, ty);
                    if !world.inside_building(tx, ty, tz + 10.0, &mut self.npcs.near) {
                        chosen = Some([tx, ty, tz]);
                        break 'find_small;
                    }
                }
            }
        }
        let at = chosen.unwrap_or([ring[0], ring[1], world.footing(ring[0], ring[1])]);
        n.eyes.zone_ring = ring;
        n.eyes.zone_at = Some(at);
        at
    }

    // Where it could go now.
    fn npc_places(&mut self, world: &World, n: &mut Npc) {
        let here = n.place();
        let mut spots: Vec<Spot> = Vec::new();
        let out_now = self.npcs.zone.map_or(false, |z| flat(here, [z.x, z.y, 0.0]) > z.radius);
        let active_ring = self.npcs.zone.map(|z| match z.next {
            Some(q) if z.shrinks > 0.0 || q.left < 35.0 || flat(here, [q.x, q.y, 0.0]) <= q.radius => [q.x, q.y, q.radius],
            _ => [z.x, z.y, z.radius],
        });
        let in_ring = |ring: [f64; 3], p: [f64; 3], frac: f64| flat(p, [ring[0], ring[1], 0.0]) <= (ring[2] * frac).max(ring[2] - 120.0).max(60.0);
        let worst = self.npc_worst(n);
        if let Some(k) = worst {
            // (a bandit falls back, and comes again)
            if n.nature != Nature::Hostile && n.going.goal.map_or(false, |g| g.what == AWAY) {
                n.eyes.shuns = Some((k.at, SHUNS_FOR));
            }
            let mut covers: Vec<Spot> = Vec::new();
            self.npc_cover(world, here, [k.at[0], k.at[1], k.at[2] + 54.0], COVER_FAR, &mut covers);
            for c in covers.iter().take(3) {
                let mut c = *c;
                c.what = COVER;
                spots.push(c);
            }
            if !k.seen && !out_now && active_ring.map_or(true, |r| in_ring(r, k.at, 0.95)) {
                spots.push(Spot { what: LAST_SEEN, id: k.id, at: k.at, worth: 0.8, side: 0 });
            }
            let d = flat(here, k.at).max(1.0);
            let mut away = [here[0] + (here[0] - k.at[0]) / d * RUN_TO, here[1] + (here[1] - k.at[1]) / d * RUN_TO, here[2]];
            if let Some(z) = self.npcs.zone {
                let off_z = |p: [f64; 3]| flat(p, [z.x, z.y, 0.0]);
                if off_z(away) > z.radius * 0.95 {
                    let base = atan2((here[1] - k.at[1]) as f32, (here[0] - k.at[0]) as f32);
                    let mut best_d = off_z(away);
                    for turn in [0.7854f32, -0.7854, 1.5708, -1.5708] {
                        let a = base + turn;
                        let cand = [here[0] + cos(a) as f64 * RUN_TO, here[1] + sin(a) as f64 * RUN_TO, here[2]];
                        let cd = off_z(cand);
                        if cd < best_d && world.has((cand[0] / 1000.0).floor() as i32, (cand[1] / 1000.0).floor() as i32) {
                            best_d = cd;
                            away = cand;
                        }
                    }
                }
            }
            if world.has((away[0] / 1000.0).floor() as i32, (away[1] / 1000.0).floor() as i32) {
                spots.push(Spot { what: AWAY, id: 1, at: away, worth: 0.5, side: 0 });
            }
        } else {
            // the last loud noise is worth a look
            let mut best: Option<Rumour> = None;
            for r in n.eyes.noises.iter() {
                if best.map_or(true, |b| r.loud / (1.0 + r.age) > b.loud / (1.0 + b.age)) {
                    best = Some(*r);
                }
            }
            if let Some(r) = best {
                if !out_now && active_ring.map_or(true, |ring| in_ring(ring, r.at, 0.95)) {
                    spots.push(Spot { what: LAST_SEEN, id: 0, at: r.at, worth: 0.4, side: 0 });
                }
            }
            // in Zombie Royale, someone who just fired a loud shot indoors gets an outdoor exit spot before zombies surround the house
            if self.mode.gunfire > 1.5 && n.going.indoors && n.hands.shot < 15.0 && n.hands.weapon != survival::weapon::CROSSBOW {
                let base = match self.npcs.zone {
                    Some(z) => atan2((z.y - here[1]) as f32, (z.x - here[0]) as f32),
                    None => n.look + fang::math::PI,
                };
                for turn in [0.0f32, 0.7854, -0.7854, 1.5708, -1.5708, 2.3562, -2.3562, fang::math::PI] {
                    let a = base + turn;
                    let tx = here[0] + cos(a) as f64 * 500.0;
                    let ty = here[1] + sin(a) as f64 * 500.0;
                    if !world.has((tx / 1000.0).floor() as i32, (ty / 1000.0).floor() as i32) || world.water_over(tx, ty) > 0.0 {
                        continue;
                    }
                    let tz = world.footing(tx, ty);
                    if !world.inside_building(tx, ty, tz + 10.0, &mut self.npcs.near) {
                        spots.push(Spot { what: AWAY, id: 2, at: [tx, ty, tz], worth: 0.9, side: 0 });
                        break;
                    }
                }
            }
        }
        // (builders with a house work each for themselves, in and about it)
        if let Some(l) = self.npc_leader(n).filter(|_| !n.day.settled()) {
            let (mut course, mut on, mut within) = (l.look, true, false);
            if let Some(k) = self.npcs.at(l.who) {
                // (while that one is at something here there is time for what lies beside them)
                let o = &self.npcs.list[k];
                on = o.hands.shot < 5.0 || o.eyes.struck < 5.0 || !o.going.lost && !o.going.there && o.going.goal.map_or(false, |g| flat(l.at, g.at) > ON_ITS_WAY);
                course = o.course;
                within = o.within;
            }
            // spread out behind and beside the one who goes ahead, where there is room for it; in a house, and in a narrow place, at its heels
            let row = ((n.number as f64 - 1.0) / 2.0).floor() + 1.0;
            let wing = if n.number % 2 == 1 { 1.0 } else { -1.0 };
            let (s, c) = (sin(course) as f64, cos(course) as f64);
            let (back, out) = (55.0 * row, 75.0 * row * wing);
            let mut at = [l.at[0] + s * back - c * out, l.at[1] + c * back + s * out, l.at[2]];
            if within || world.sight_blocked([l.at[0], l.at[1], l.at[2] + CHEST], [at[0], at[1], at[2] + CHEST], &mut self.npcs.near).is_some() {
                at = l.at;
            }
            spots.push(Spot { what: LEADER, id: l.who, at: at, worth: if on { 0.7 } else { 0.25 }, side: 0 });
        }
        if let Some((z, q)) = self.npcs.zone.and_then(|z| z.next.map(|q| (z, q))) {
            // a round: into the circle that comes, as soon as the way there takes as long as there is time; nothing else is worth as much but
            // a weapon close by, and outside of the present one not that either
            let d = flat(here, [q.x, q.y, 0.0]);
            let closing = z.shrinks > 0.0 || q.left <= 0.0;
            let way = (d - q.radius * 0.6).max(0.0);
            let margin = 20.0 + 35.0 * n.skill.caution;
            if out_now || (d > q.radius * 0.8 && (closing || q.left < (way / PACE).max(margin))) {
                let at = self.npc_zone_spot(world, n, [q.x, q.y, q.radius]);
                let worth = if out_now { 1.6 } else if closing { 1.15 } else { 0.85 } + way / 5000.0;
                spots.push(Spot { what: ZONE, id: 1, at: at, worth: worth, side: 1 });
            }
        } else if let Some(z) = self.npcs.zone {
            let d = flat(here, [z.x, z.y, 0.0]);
            let at = self.npc_zone_spot(world, n, [z.x, z.y, z.radius]);
            spots.push(Spot { what: ZONE, id: 1, at: at, worth: if d > z.radius { 1.6 } else if d > z.radius * 0.85 { 1.1 } else { 0.1 }, side: 0 });
        }
        if let Some(s) = n.eyes.sent {
            if flat(here, s.at) < 120.0 || n.going.lost && n.going.goal == Some(s) {
                n.eyes.sent = None;
            } else if worst.is_none() {
                spots.push(s);
            }
        }
        // (and with a foe about for whoever has no gun: it may look for one first)
        if worst.is_none() || !n.view.arm.has_gun {
            self.npc_errands(world, n, &mut spots);
            if let (Some(z), Some(ring)) = (self.npcs.zone, active_ring) {
                let unarmed = !n.view.arm.has_gun;
                spots.retain(|s| match s.what {
                    npcio::HOUSE | npcio::BODY => !out_now && in_ring(ring, s.at, 0.95),
                    npcio::THING => {
                        if out_now {
                            unarmed && flat(s.at, [ring[0], ring[1], 0.0]) < flat(here, [ring[0], ring[1], 0.0])
                        } else if flat(s.at, [z.x, z.y, 0.0]) > z.radius * 0.95 {
                            false
                        } else if (ring[0] - z.x).abs() > 1.0 || (ring[1] - z.y).abs() > 1.0 || (ring[2] - z.radius).abs() > 1.0 {
                            in_ring(ring, s.at, 0.95) || (unarmed && flat(here, s.at) < 450.0)
                        } else {
                            true
                        }
                    }
                    _ => true,
                });
            }
            // (whoever has a house stays about it)
            if !n.day.settled() {
                if let Some((from, _)) = n.eyes.shuns {
                    spots.retain(|s| !(s.what == npcio::THING || s.what == npcio::BODY || s.what == npcio::HOUSE) || !past(here, s.at, from));
                }
                self.npc_post(world, n, &mut spots, out_now, active_ring);
            }
        }
        // (a stable order: the better first, and those alike as they came)
        let turn = in_order(spots.iter().map(|s| s.worth).collect());
        n.eyes.spots = turn.iter().map(|k| spots[*k]).collect();
    }

    // Somewhere to go when there is nothing else: a place some way off, until it has been there.
    fn npc_post(&mut self, world: &World, n: &mut Npc, spots: &mut Vec<Spot>, out_now: bool, active_ring: Option<[f64; 3]>) {
        if out_now {
            return;
        }
        let here = n.place();
        let shuns = n.eyes.shuns;
        let max_r = |ring: [f64; 3]| (ring[2] * 0.82).max(ring[2] - 250.0).max(0.0);
        let done = match n.eyes.post {
            Some(p) => shuns.map_or(false, |s| past(here, p.at, s.0)) || flat(here, p.at) < 60.0 || n.going.lost && n.going.goal == Some(p) || active_ring.map_or(false, |r| flat(p.at, [r[0], r[1], 0.0]) > max_r(r)),
            None => true,
        };
        if done {
            n.eyes.post = None;
            for _ in 0..6 {
                let turn = n.rng.next_f32() * TWO_PI;
                let far = 500.0 + 900.0 * n.rng.next_f32() as f64;
                let mut at = [here[0] + cos(turn) as f64 * far, here[1] + sin(turn) as f64 * far, 0.0];
                if let Some(ring) = active_ring {
                    let cap = max_r(ring);
                    if self.npcs.zone.map_or(false, |z| z.next.is_some()) {
                        let span = far.min(cap.max(80.0));
                        let step = if ring[2] > 3000.0 { (span * 2.0).min(cap) } else { span };
                        at = [here[0] + cos(turn) as f64 * step, here[1] + sin(turn) as f64 * step, 0.0];
                        if flat(at, [ring[0], ring[1], 0.0]) > cap {
                            continue;
                        }
                    } else {
                        let r = cap * n.rng.next_f32() as f64;
                        at = [ring[0] + cos(turn) as f64 * r, ring[1] + sin(turn) as f64 * r, 0.0];
                    }
                }
                if !world.has((at[0] / 1000.0).floor() as i32, (at[1] / 1000.0).floor() as i32) || world.water_over(at[0], at[1]) > 0.0 || shuns.map_or(false, |s| past(here, at, s.0)) {
                    continue;
                }
                at[2] = world.footing(at[0], at[1]);
                if world.inside_building(at[0], at[1], at[2] + 10.0, &mut self.npcs.near) || (at[0] - self.player.x).abs().max((at[1] - self.player.y).abs()) > self.npcs.reach * 0.9 {
                    continue;
                }
                n.eyes.post = Some(Spot { what: POST, id: n.rng.next_u32() >> 1, at: at, worth: 0.15, side: 0 });
                break;
            }
        }
        if let Some(p) = n.eyes.post {
            spots.push(p);
        }
    }

    // ---- the View ------------------------------------------------------------------------------------------------------------------------

    // All it knows, as seen from where it stands now.
    pub(crate) fn npc_view(&mut self, _world: &World, n: &mut Npc) {
        let chest = n.chest();
        let here = n.place();
        let look = n.look;
        let (bandages, meals) = (survive_npcday::dressings(&n.bag), survive_npcday::meals(n));
        n.view.time = n.age;
        n.view.dt = STEP as f32;
        n.view.me = Me {
            role: n.role,
            nature: n.nature,
            level: n.level.index() as f32 / 3.0,
            health: n.needs.health as f32,
            stamina: n.needs.stamina as f32,
            food: n.needs.food as f32,
            water: n.needs.water as f32,
            bleeding: n.needs.bleeding.min(needs::BLEED_STACKS),
            winded: n.needs.winded,
            speed: f32::from_bits(n.feet.speed),
            sneaking: n.crouch > 0.5,
            pitch: n.pitch,
            indoors: n.going.indoors,
            swimming: n.feet.state & crate::feet::SWIMS != 0,
            bandages: bandages.min(200) as u8,
            meals: meals.min(200) as u8,
        };
        n.view.arm = self.npc_arm(n);
        let (sn, cs) = (sin(look) as f64, cos(look) as f64);
        let w = n.hands.weapon;
        n.view.air = Air {
            flying: self.ballistics,
            zero: if n.view.arm.gun { ballistics::zeros(w)[ballistics::usual(w)] as f32 } else { 50.0 },
            across: (-self.wind[0] * cs + self.wind[1] * sn) as f32,
            along: (-self.wind[0] * sn - self.wind[1] * cs) as f32,
        };
        n.view.fall = n.hands.fall;
        n.view.light = self.daylight() as f32;
        n.view.gunfire = self.mode.gunfire as f32;
        n.view.struck = n.eyes.struck as f32;
        n.view.struck_from = bearing(look, n.eyes.struck_at[0] - here[0], n.eyes.struck_at[1] - here[1]);
        n.view.passed = n.eyes.passed as f32;
        n.view.passed_from = bearing(look, n.eyes.passed_at[0] - here[0], n.eyes.passed_at[1] - here[1]);
        // the most dangerous first
        let mut order: Vec<(f64, usize)> = Vec::new();
        for k in 0..n.eyes.known.len() {
            let one = n.eyes.known[k];
            if one.sure >= 0.5 {
                order.push((self.npc_danger(n, &one), k));
            }
        }
        let turn = in_order(order.iter().map(|o| o.0).collect());
        for slot in 0..KNOWN {
            n.view.known[slot] = Contact::none();
            if slot >= order.len() {
                continue;
            }
            let k = n.eyes.known[order[turn[slot]].1];
            let (dx, dy) = (k.at[0] - chest[0], k.at[1] - chest[1]);
            let d = (dx * dx + dy * dy).sqrt().max(1.0);
            let up = k.at[2] + CHEST * k.stature - chest[2];
            n.view.known[slot] = Contact {
                what: k.what,
                side: if k.what == ZOMBIE { FOE } else { side(n, k.id, self.npc_band_of(k.id)) },
                id: k.id,
                bearing: bearing(look, dx, dy),
                rise: atan2(up as f32, d as f32),
                distance: d as f32,
                // to the left of the line from here to it: the line turned a quarter to the left
                across: ((k.v[0] * dy - k.v[1] * dx) / d) as f32,
                towards: (-(k.v[0] * dx + k.v[1] * dy) / d) as f32,
                age: if k.seen { 0.0 } else { k.since.max(STEP) as f32 },
                sure: k.sure as f32,
                stature: k.stature as f32,
                open: if k.seen { k.open as f32 } else { 0.0 },
                holds: k.holds,
                aims: k.aims,
            };
        }
        let heard = n.eyes.noises.len();
        for slot in 0..NOISES {
            n.view.noises[slot] = Noise::none();
            if slot < heard {
                let r = n.eyes.noises[heard - 1 - slot];
                n.view.noises[slot] = Noise { loud: r.loud as f32, bearing: bearing(look, r.at[0] - here[0], r.at[1] - here[1]), distance: flat(here, r.at) as f32, age: r.age as f32 };
            }
        }
        for slot in 0..PLACES {
            n.view.places[slot] = match n.eyes.offered(slot) {
                Some(s) => Place { what: s.what, id: s.id, bearing: bearing(look, s.at[0] - here[0], s.at[1] - here[1]), distance: flat(here, s.at) as f32, worth: s.worth as f32, side: s.side },
                None => Place::none(),
            };
        }
        let g = &n.going;
        n.view.way = match g.goal {
            Some(s) => Way { on: !g.lost, there: g.there, what: s.what, id: s.id, bearing: bearing(look, g.next[0] - here[0], g.next[1] - here[1]), distance: flat(here, [g.next[0], g.next[1], 0.0]) as f32, left: g.left as f32 },
            None => Way { on: false, there: false, what: NOWHERE, id: 0, bearing: 0.0, distance: 0.0, left: 0.0 },
        };
        let part = TWO_PI / WAYS as f32;
        let first = (look / part + WAYS as f32 + 0.5).floor() as usize;
        for k in 0..WAYS {
            n.view.room[k] = n.eyes.room[(first + k) % WAYS];
        }
        n.view.band = self.npc_band(n, here, look);
        n.view.zone = match self.npcs.zone {
            Some(z) => {
                let d = flat(here, [z.x, z.y, 0.0]);
                let (next_outside, next_left) = match z.next {
                    Some(q) => (flat(here, [q.x, q.y, 0.0]) > q.radius, q.left as f32),
                    None => (false, npcio::LONG_AGO),
                };
                Zone { on: true, outside: d > z.radius, bearing: bearing(look, z.x - here[0], z.y - here[1]), distance: d as f32, radius: z.radius as f32, shrinks: z.shrinks as f32, next_outside: next_outside, next_left: next_left }
            }
            None => Zone { on: false, outside: false, bearing: 0.0, distance: 0.0, radius: 0.0, shrinks: 0.0, next_outside: false, next_left: npcio::LONG_AGO },
        };
    }

    fn npc_band(&self, n: &Npc, here: [f64; 3], look: f32) -> Band {
        let mut b = Band { size: 1, fallen: 0, number: n.number, near: 0, engaged: false, bearing: 0.0, distance: 0.0 };
        if n.band == 0 {
            return b;
        }
        for o in self.npcs.list.iter() {
            if o.id == 0 || o.band != n.band {
                continue;
            }
            if o.dead {
                b.fallen += 1;
                continue;
            }
            b.size += 1;
            if flat(here, o.feet.place()) < 1000.0 {
                b.near += 1;
            }
            b.engaged = b.engaged || o.hands.shot < 5.0 || o.eyes.struck < 5.0;
        }
        if let Some(l) = self.npc_leader(n) {
            b.bearing = bearing(look, l.at[0] - here[0], l.at[1] - here[1]);
            b.distance = flat(here, l.at) as f32;
        } else {
            b.number = 0; // it leads now
        }
        b
    }
}
