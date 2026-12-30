// npcmind - the scripted driver of an NPC (docs/design/npcs.md): from its View to its Controls. Pure: it has its skill, its nature and role, its own dice and
// what it remembers, and knows nothing of the world but the View. Laying the gun is npcaim.rs; everything else one decides is here.
//
// It is in one Mood at a time. `decide` changes the mood from whom it knows of and how it stands; each mood then has one function that works the
// Controls. What separates a rookie from an elite are the numbers of its Skill, never a rule of its own. Owner: the NPC slice.

use fang::math::{cos, PI};
use fang::rng::Rng;

use crate::npc::{Nature, Role, Skill};
use crate::npcaim::Aimer;
use crate::npcio::{wrap, Contact, Controls, Hand, View, AWAY, BARE, BLADE, BODY, CONTACT, COVER, FLEES, FOE, FRIEND, GO_ON, GREET, GUN, HOUSE, KNOWN, LAST_SEEN, LEADER, NOWHERE, OPENING, PERSON, PLACES, POST, RELOADS, STAY, STRANGER, THING, WARN, WAYS, ZOMBIE, ZONE};
use crate::weapon;

#[derive(Clone, Copy, PartialEq)]
pub enum Mood {
    Day,    // about its business
    Wonder, // has heard or felt something: stands and looks
    Warn,   // a stranger comes too near
    Arm,    // a foe is about, and it has nothing to fight with: it looks for something
    Fight,  // has a foe before it
    Hide,   // behind cover, or on the way there
    Peek,   // steps out of it
    Search, // the foe is out of sight
    Flee,
}

const ZOMBIE_NEAR: f32 = 330.0; // units: a zombie this near has to be dealt with
const HORDE: usize = 4; // so many of them, and it runs
const WAITS_FOR: f32 = 6.0; // seconds it waits for a zombie that comes no nearer,
const LEAVES_IT: f32 = 45.0; // and then does not mind it
const WARN_AT: f32 = 520.0; // a wary one speaks up this near,
const WARN_AIMED: f32 = 1500.0; // or this far off when a gun is laid on it,
const TOO_NEAR: f32 = 260.0; // and shoots who comes nearer than this all the same
const WARN_FOR: f32 = 2.0; // seconds after its warning
const AT_THROAT: f32 = 240.0; // a foe nearer than this is fought with whatever there is
const OUT_OF_REACH: f32 = 0.25; // what a blade or a fist is still worth against somebody far off, of what it is at his throat
const HEART: f32 = 0.2; // so much more or less courage than its level has one of them has: no two take a blow alike
const IN_IT: f32 = 0.2; // whoever is in a fight already leaves it only at odds so much worse than those he would have run from at once
const NO_HOPE: f32 = 0.25; // and nobody stands at odds worse than this
const RUNS_ON: f32 = 5.0; // seconds one who runs does not look round,
const WEAVES: f32 = 0.5; // radians to either side of its way, with a gun behind it,
const LOOKS_BACK: f32 = 0.5; // and how long it then looks where he should be, before it thinks itself safe
const RID_OF: f32 = 8.0; // out of sight for so long he is gone, and whoever ran from him does not go to look
const CAUGHT: f32 = 220.0; // out of breath, with the one behind it this near, it turns on him,
const GETS_OFF: f32 = 300.0; // and runs again when it has its breath back or he is this far off,
const STANDS: f32 = 2.5; // but not before so many seconds;
const IN_THE_WAY: f32 = 75.0; // and on a zombie this near that it runs into, or that has caught up with it,
const CUTS_DOWN: f32 = 1.0; // for so long
const LEASH: f32 = 450.0; // whoever follows somebody begins nothing farther than this from that one's side,
const SLACK: f32 = 1.4; // and leaves what it is at when that is so many times as far;
const BESIDE: f32 = 60.0; // so near is beside him,
const BEHIND: f32 = 110.0; // and from here on it goes after him
const SOME_WAY: f32 = 200.0; // a place nearer than this is no way out for one without a weapon
const HOLDS_FIRE: f32 = 6.0; // seconds without a shot after which any chance is good enough
const GIVEN_UP: usize = 6; // places it remembers not to have reached
const GIVE_UP: f32 = 40.0; // seconds it does not try them again

// A zombie it sees, and whether anything comes of it: some stand behind a fence or in the next room and get no nearer.
struct Waits {
    id: u32,
    near: f32, // the nearest it has been
    t: f32,    // seconds since it last came nearer, or either struck
    off: f32,  // seconds it is still left alone
}

pub struct Script {
    pub skill: Skill,
    pub role: Role,
    pub nature: Nature,
    pub rng: Rng,
    pub aimer: Aimer,
    pub mood: Mood,
    pub t: f32, // seconds in it
    foe: (u8, u32), // whom it is after: Contact::what and id
    hates: Vec<u32>, // strangers that did not heed its warning
    warned: Vec<u32>,
    greeted: Vec<u32>,
    // the trigger
    quiet: f32,  // seconds since it last pulled it,
    burst: f32,  // rounds of this burst still to come,
    pause: f32,  // and seconds until the next one
    down: bool,  // it was pulled in the last step
    // the feet
    strafe: f32, // 1 left, -1 right
    strafe_t: f32,
    round: f32,  // which way it goes round a foe: 1, -1, 0 straight
    plan: (u8, u32), // the place it goes to: Place::what and id
    plan_t: f32,
    lost: Vec<(u8, u32, f32)>,
    waits: Vec<Waits>,
    // the head
    look: f32,   // while it looks about: how far it still turns
    look_t: f32,
    hide_for: f32,
    out_for: f32,
    said: f32,
    heart: f32, // how much more courage it has than others of its level: -HEART..HEART
    fled: u32,  // the person it last ran from,
    ran: f32,   // seconds it has run since it last looked round,
    back: f32,  // and how long it has been looking back now
    corner: f32, // seconds it still stands its ground, whatever the odds
}

impl Script {
    pub fn new(skill: Skill, role: Role, nature: Nature, seed: u32) -> Script {
        let mut rng = Rng::new(seed | 1);
        let side = if rng.next_f32() < 0.5 { 1.0 } else { -1.0 };
        Script {
            skill: skill,
            role: role,
            nature: nature,
            rng: rng,
            aimer: Aimer::new(seed ^ 0x51ab),
            mood: Mood::Day,
            t: 0.0,
            foe: (0, 0),
            hates: Vec::new(),
            warned: Vec::new(),
            greeted: Vec::new(),
            quiet: 0.0,
            burst: 0.0,
            pause: 0.0,
            down: false,
            strafe: side,
            strafe_t: 0.0,
            round: 0.0,
            plan: (NOWHERE, 0),
            plan_t: 0.0,
            lost: Vec::new(),
            waits: Vec::new(),
            look: 0.0,
            look_t: 1.0,
            hide_for: 0.0,
            out_for: 0.0,
            said: 0.0,
            heart: (Rng::new(seed ^ 0x6e65_7276).next_f32() * 2.0 - 1.0) * HEART,
            fled: 0,
            ran: 0.0,
            back: 0.0,
            corner: 0.0,
        }
    }

    // One step of a 30th of a second.
    pub fn think(&mut self, v: &View) -> Controls {
        let dt = v.dt;
        self.t += dt;
        self.quiet += dt;
        self.said += dt;
        self.pause -= dt;
        self.strafe_t -= dt;
        self.plan_t -= dt;
        self.look_t -= dt;
        self.corner -= dt;
        for l in self.lost.iter_mut() {
            l.2 -= dt;
        }
        self.lost.retain(|l| l.2 > 0.0);
        let mut c = Controls::still();
        c.hand = if v.arm.has_gun { Hand::Gun } else { Hand::Blade };
        self.waits_for(v);
        let foe = self.pick(v);
        self.decide(v, foe, &mut c);
        match self.mood {
            Mood::Day => self.day(v, &mut c),
            Mood::Wonder => self.wonders(v, &mut c),
            Mood::Warn => self.warns(v, &mut c),
            Mood::Arm => self.arms(v, foe, &mut c),
            Mood::Fight => self.fights(v, foe, &mut c),
            Mood::Hide => self.hides(v, foe, &mut c),
            Mood::Peek => self.peeks(v, foe, &mut c),
            Mood::Search => self.searches(v, &mut c),
            Mood::Flee => self.flees(v, foe, &mut c),
        }
        if !c.aim {
            self.aimer.drop();
        }
        self.down = c.fire;
        c
    }

    fn roll(&mut self) -> f64 {
        self.rng.next_f32() as f64
    }

    fn between(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.rng.next_f32()
    }

    fn to(&mut self, mood: Mood) {
        if self.mood != mood {
            self.mood = mood;
            self.t = 0.0;
            self.ran = 0.0;
            self.back = 0.0;
        }
    }

    fn says(&mut self, c: &mut Controls, what: u8, again: f32) {
        if self.said > again {
            c.say = what;
            self.said = 0.0;
        }
    }

    fn is_foe(&self, o: &Contact) -> bool {
        o.what == ZOMBIE || o.side == FOE || (o.side == STRANGER && self.hates.contains(&o.id))
    }

    // Which zombies get no nearer: after a while it no longer stands there with the blade up, unless one gets through all the same.
    fn waits_for(&mut self, v: &View) {
        let struck = v.struck < 0.3 || self.down;
        self.waits.retain(|w| v.known.iter().any(|o| o.what == ZOMBIE && o.id == w.id));
        for o in v.known.iter() {
            if o.what != ZOMBIE || o.age > 0.0 || o.distance > ZOMBIE_NEAR {
                continue;
            }
            let k = match self.waits.iter().position(|w| w.id == o.id) {
                Some(k) => k,
                None => {
                    self.waits.push(Waits { id: o.id, near: o.distance, t: 0.0, off: 0.0 });
                    self.waits.len() - 1
                }
            };
            let w = &mut self.waits[k];
            w.t += v.dt;
            if struck || o.distance < w.near * 0.9 - 4.0 {
                w.near = o.distance;
                w.t = 0.0;
                w.off = 0.0;
            } else if w.off > 0.0 {
                w.off -= v.dt;
                if w.off <= 0.0 {
                    w.near = o.distance;
                    w.t = 0.0;
                }
            } else if w.t > WAITS_FOR {
                w.near = o.distance;
                w.off = LEAVES_IT;
            }
        }
    }

    fn leaves(&self, o: &Contact) -> bool {
        o.what == ZOMBIE && self.waits.iter().any(|w| w.id == o.id && w.off > 0.0)
    }

    // Whom it has to deal with now, by the number in View::known.
    fn pick(&mut self, v: &View) -> Option<usize> {
        let mut best: Option<usize> = None;
        let mut most = 0.0;
        let armed_human = (v.gunfire > 1.5 || v.zone.on) && v.known.iter().any(|o| o.what == PERSON && o.sure >= 1.0 && o.age <= 0.0 && self.is_foe(o) && o.holds == GUN && o.distance < 1200.0);
        for k in 0..KNOWN {
            let o = v.known[k];
            // (rid of him, but not before it has looked round)
            let gone = o.what == PERSON && o.id == self.fled && o.age > RID_OF && (self.mood != Mood::Flee || self.back >= LOOKS_BACK);
            if !o.is() || o.sure < 1.0 || !self.is_foe(&o) || gone {
                continue;
            }
            let mut s = if o.what == ZOMBIE {
                // (the one it has to do with already must get a little farther off, or it would be of two minds about each that stands just there)
                if o.age > 0.0 || o.distance > ZOMBIE_NEAR * if (ZOMBIE, o.id) == self.foe { 1.2 } else { 1.0 } || self.leaves(&o) {
                    continue;
                }
                let mut z_s = 4.0 * (1.0 - o.distance / 420.0);
                if armed_human && o.distance > 160.0 {
                    z_s *= 0.35;
                }
                z_s
            } else {
                2.0 / (0.3 + o.distance / 1000.0) * if o.age <= 0.0 { 1.5 } else { 1.0 / (1.0 + 0.3 * o.age) } * if o.aims { 1.4 } else { 1.0 }
            };
            if (o.what, o.id) == self.foe {
                s *= 1.4;
            }
            if s > most {
                most = s;
                best = Some(k);
            }
        }
        let next = match best {
            Some(k) => (v.known[k].what, v.known[k].id),
            None => (0, 0),
        };
        if next != self.foe {
            self.foe = next;
            self.round = 0.0;
            if next.0 == PERSON && self.roll() < self.skill.flank {
                self.round = if v.band.size > 1 { if v.band.number % 2 == 0 { 1.0 } else { -1.0 } } else { self.strafe };
            }
        }
        best
    }

    // What somebody can do to one so far off with what he holds: a gun reaches, a blade and a fist have to get there first.
    fn worth(holds: u8, far: f32) -> f32 {
        let near = (AT_THROAT / far.max(AT_THROAT)).max(OUT_OF_REACH);
        if holds == GUN { 0.8 } else if holds == BLADE { 0.45 * near } else { 0.25 * near }
    }

    // How it stands against those it knows of, `far` off the one it has to deal with: over 1 it is the stronger.
    fn odds(&self, v: &View, far: f32) -> f32 {
        let has = if v.arm.has_gun && v.arm.loaded + v.arm.spare > 0 { GUN } else if v.arm.has_blade { BLADE } else { BARE };
        // (with next to no health left it still thinks itself worth nearly half: else nobody would stand after the first blow)
        let whole = 0.45 + 0.55 * v.me.health / 100.0;
        let mine = 1.2 * Script::worth(has, far) * whole * (0.7 + 0.6 * v.me.level) * (1.0 + 0.8 * (v.band.near as f32 - 1.0).max(0.0));
        let mut theirs = 0.0;
        for o in v.known.iter() {
            if !o.is() || !self.is_foe(o) || o.age > 8.0 {
                continue;
            }
            theirs += if o.what == ZOMBIE { if o.distance < ZOMBIE_NEAR { 0.18 } else { 0.0 } } else { Script::worth(o.holds, o.distance) };
        }
        if theirs > 0.0 { mine / theirs } else { 9.0 }
    }

    fn zombies(&self, v: &View) -> usize {
        let mut n = 0;
        for o in v.known.iter() {
            if o.what == ZOMBIE && o.age <= 0.0 && o.distance < ZOMBIE_NEAR && !self.leaves(o) {
                n += 1;
            }
        }
        n
    }

    fn human_foes(&self, v: &View) -> usize {
        let mut n = 0;
        for o in v.known.iter() {
            if o.what == PERSON && self.is_foe(o) && o.age < 6.0 && o.sure >= 1.0 {
                n += 1;
            }
        }
        n
    }

    fn siege_risk(&self, v: &View) -> bool {
        v.gunfire > 1.5 && v.me.indoors && v.arm.shot < 12.0 && v.arm.weapon != weapon::CROSSBOW && self.skill.caution > 0.35
    }

    fn gun_strong(&self, v: &View) -> bool {
        v.arm.has_gun && v.arm.weapon != weapon::PISTOL && v.arm.weapon != weapon::SAWN_OFF && v.arm.weapon != weapon::REVOLVER && v.arm.spare >= v.arm.magazine / 2
    }

    // The best place of a kind that is offered.
    fn place(&self, v: &View, what: u8) -> Option<usize> {
        for k in 0..PLACES {
            if v.places[k].what == what && !self.gave_up(what, v.places[k].id) {
                return Some(k);
            }
        }
        None
    }

    fn gave_up(&self, what: u8, id: u32) -> bool {
        self.lost.iter().any(|l| l.0 == what && l.1 == id)
    }

    // ---- what mood it is in -------------------------------------------------------------------------------------------------------------

    fn decide(&mut self, v: &View, foe: Option<usize>, c: &mut Controls) {
        let arena_fighter = self.role == Role::Fighter && !v.zone.on;
        let royale_fighter = self.role == Role::Fighter && v.zone.on;
        if let Some(k) = foe {
            let o = v.known[k];
            let seen = o.age <= 0.0;
            // is this one worth running from?
            let in_it = self.mood == Mood::Fight || self.mood == Mood::Hide || self.mood == Mood::Peek || self.mood == Mood::Search;
            let need = (1.1 - self.skill.courage as f32 - self.heart - if in_it { IN_IT } else { 0.0 }).max(NO_HOPE);
            let weak = v.me.health < self.skill.flee as f32 && (o.what == PERSON || self.zombies(v) > 1);
            let kite_zombies = if v.gunfire > 1.5 && self.skill.caution > 0.35 { 3 } else { HORDE };
            let run = if arena_fighter {
                false
            } else if royale_fighter {
                if o.what == ZOMBIE {
                    self.zombies(v) >= kite_zombies || (v.gunfire > 1.5 && self.skill.caution > 0.35 && self.zombies(v) >= 2 && (!v.arm.has_blade || v.me.health < 55.0 || v.me.stamina < 25.0)) || weak
                } else {
                    v.zone.radius > 1500.0 && ((v.me.health < self.skill.flee as f32 && (v.me.bandages > 0 || self.odds(v, o.distance) < 0.7)) || (self.human_foes(v) >= 2 && self.odds(v, o.distance) < need))
                }
            } else {
                weak || (o.what == PERSON && self.odds(v, o.distance) < need) || (o.what == ZOMBIE && self.zombies(v) >= kite_zombies)
            };
            if self.mood == Mood::Flee {
                // once it runs it runs, unless it is caught or the odds are others now (and not only because it has not seen him for so long)
                let knows = o.age < RID_OF || self.back >= LOOKS_BACK;
                let caught = o.what == PERSON && v.me.winded && o.distance < CAUGHT && seen;
                let blocked = o.what == ZOMBIE && o.distance < IN_THE_WAY && (v.me.winded || self.t > 0.8 && o.bearing.abs() < 1.2);
                let after = if royale_fighter && o.what == PERSON { 4.0 } else { 6.0 };
                if self.t > after && !run && knows || caught || blocked {
                    self.fled = 0;
                    self.corner = if caught { STANDS } else if blocked { CUTS_DOWN } else { 0.0 };
                    self.to(Mood::Fight);
                }
                return;
            }
            let stands = in_it && self.corner > 0.0 && o.distance < GETS_OFF || v.me.winded && o.distance < if in_it { GETS_OFF } else { 90.0 };
            let way_out = self.place(v, AWAY).is_some() || o.what == ZOMBIE || (v.zone.on && v.zone.outside && self.place(v, ZONE).is_some());
            if run && way_out && !stands {
                self.fled = if o.what == PERSON && self.nature != Nature::Hostile { o.id } else { 0 };
                self.to(Mood::Flee);
                self.says(c, FLEES, 8.0);
                return;
            }
            // with nothing to fight with it looks for something first, for as long as nobody is at its throat
            if self.unarmed(v, &o) && o.distance > if self.mood == Mood::Arm { AT_THROAT * 0.7 } else { AT_THROAT } && self.chooses(v, Some(&o)).is_some() {
                self.to(Mood::Arm);
                return;
            }
            match self.mood {
                Mood::Hide | Mood::Peek => {
                    if o.what == ZOMBIE {
                        self.to(Mood::Fight);
                    }
                }
                Mood::Fight => {
                    if !seen && self.t > 0.3 && o.age > 0.7 {
                        self.to(Mood::Search);
                    } else if o.what == PERSON && self.t > self.out_for && self.wants_cover(v) {
                        self.hide_for = self.between(0.6, 1.2) + 1.6 * self.skill.caution as f32;
                        self.to(Mood::Hide);
                    }
                }
                Mood::Search => {
                    if seen {
                        self.out_for = self.between(0.8, 2.2);
                        self.to(Mood::Fight);
                    }
                }
                _ => {
                    if v.band.size > 1 && seen {
                        self.says(c, CONTACT, 10.0);
                    }
                    self.out_for = self.between(0.5, 1.5);
                    self.to(if seen { Mood::Fight } else { Mood::Search });
                }
            }
            return;
        }
        match self.mood {
            Mood::Flee => {
                if self.t > 5.0 {
                    self.to(Mood::Day);
                }
                return;
            }
            Mood::Fight | Mood::Hide | Mood::Peek | Mood::Search | Mood::Arm => self.to(Mood::Day),
            _ => {}
        }
        // hurt, or shot at, by nobody it knows of; or a noise
        let in_gas = v.zone.on && v.zone.outside;
        let zone_urgent = v.zone.on && (v.zone.outside || (v.zone.next_outside && v.zone.next_left < 20.0));
        if (v.struck < 0.3 || v.passed < 0.3) && self.mood != Mood::Wonder && (!in_gas || self.t < 0.6) {
            self.to(Mood::Wonder);
            return;
        }
        if self.stranger(v).is_some() {
            if self.mood != Mood::Warn {
                self.to(Mood::Warn);
            }
            return;
        }
        if self.mood == Mood::Warn {
            self.to(Mood::Day);
        }
        let n = v.noises[0];
        if !zone_urgent && self.mood == Mood::Day && n.age < 0.2 && self.t > 1.5 && (n.loud > 600.0 || n.distance < 420.0) {
            self.to(Mood::Wonder);
        }
        if self.mood == Mood::Wonder && (in_gas && (v.struck >= 0.3 && v.passed >= 0.3 || self.t > 0.6) || self.t > 1.5 + 2.5 * self.skill.caution as f32) {
            self.to(Mood::Day);
        }
    }

    // Is it no match for this one with what it has: bare hands, or, where it fights for its life, a blade against a gun that is far off?
    fn unarmed(&self, v: &View, o: &Contact) -> bool {
        o.what == PERSON && !v.arm.has_gun && (!v.arm.has_blade || (self.role == Role::Fighter && o.holds == GUN && o.distance > 500.0))
    }

    // Under fire, hurt or with an empty gun, and something to stand behind.
    fn wants_cover(&mut self, v: &View) -> bool {
        if v.zone.on && v.zone.outside {
            return false;
        }
        let pressed = v.struck < 1.5 || v.passed < 1.0;
        let empty = v.arm.gun && (v.arm.loaded == 0 || v.arm.reload > 0.0);
        let hurt = (v.me.health < self.skill.heal as f32 || v.me.bleeding > 0) && v.me.bandages > 0;
        if !(pressed || empty || hurt) {
            return false;
        }
        match self.place(v, COVER) {
            Some(k) => v.places[k].distance < 480.0 && self.roll() < self.skill.caution * 0.08 * if hurt || empty { 2.0 } else { 1.0 },
            None => false,
        }
    }

    // A stranger that a wary one has to speak to: too near, or with a gun laid on it.
    fn stranger(&self, v: &View) -> Option<usize> {
        if self.nature != Nature::Wary {
            return None;
        }
        for k in 0..KNOWN {
            let o = v.known[k];
            if o.what == PERSON && o.side == STRANGER && o.age <= 0.0 && o.sure >= 1.0 && (o.distance < WARN_AT || (o.aims && o.distance < WARN_AIMED)) {
                return Some(k);
            }
        }
        None
    }

    // ---- what it does in each -----------------------------------------------------------------------------------------------------------

    // Turns the head towards a bearing, as fast as it is worth: 1 at once .. 0 leisurely.
    fn face(&self, v: &View, bearing: f32, haste: f32, c: &mut Controls) {
        let most = (1.6 + haste * (self.skill.swing as f32 - 1.6).max(0.0)) * v.dt;
        let want = bearing * (0.12 + 0.2 * haste);
        c.turn = want.max(-most).min(most);
        c.tilt = (-v.me.pitch * 0.1).max(-most).min(most);
    }

    // Looks about where it stands.
    fn looks_about(&mut self, v: &View, c: &mut Controls) {
        if self.look_t <= 0.0 {
            self.look = self.between(-1.4, 1.4);
            self.look_t = self.between(1.2, 3.5);
        }
        let step = self.look.max(-1.6 * v.dt).min(1.6 * v.dt);
        self.look -= step;
        c.turn = step;
        c.tilt = -v.me.pitch * 0.1;
    }

    // The way nearest to `bearing` that it can walk; None: hemmed in there.
    fn open_way(&self, v: &View, bearing: f32, room: f32) -> Option<f32> {
        let part = 2.0 * PI / WAYS as f32;
        for off in [0, 1, -1, 2, -2, 3, -3, 4, -4] {
            let b = wrap(bearing + off as f32 * part);
            let k = ((b / part + WAYS as f32 + 0.5).floor() as usize) % WAYS;
            if v.room[k] >= room {
                return Some(b);
            }
        }
        None
    }

    fn walks(&self, v: &View, bearing: f32, c: &mut Controls) {
        if let Some(b) = self.open_way(v, bearing, 40.0) {
            c.walk(b, 1.0);
        }
    }

    // Sets out for place `k` and follows the way there. True: it has got there.
    fn goes(&mut self, v: &View, k: usize, c: &mut Controls) -> bool {
        let p = v.places[k];
        self.plan = (p.what, p.id);
        c.goal = k as u8;
        if v.way.what != p.what || v.way.id != p.id {
            if p.what == ZONE && v.zone.outside {
                self.walks(v, v.zone.bearing, c);
            }
            return false; // (the way is known from the next step on)
        }
        if v.way.there {
            return true;
        }
        if p.what == LEADER && v.way.on && v.way.left < BESIDE {
            self.plan = (NOWHERE, 0);
            return true;
        }
        if !v.way.on {
            if p.what == ZONE {
                self.walks(v, v.zone.bearing, c);
                return false;
            }
            if self.lost.len() >= GIVEN_UP {
                self.lost.remove(0);
            }
            self.lost.push((p.what, p.id, GIVE_UP));
            self.plan = (NOWHERE, 0);
            return false;
        }
        c.walk(v.way.bearing, 1.0);
        false
    }

    fn edge_in(v: &View) -> bool {
        v.zone.on && !v.zone.outside && (v.zone.distance > (v.zone.radius - 250.0).max(v.zone.radius * 0.85) || (v.zone.next_outside && v.zone.next_left <= 0.0))
    }

    fn day(&mut self, v: &View, c: &mut Controls) {
        let in_gas = v.zone.on && v.zone.outside;
        // what cannot wait: wounds, then hunger, then the magazine
        if v.me.bandages > 0 && (!in_gas && (v.me.bleeding > 0 || v.me.health < self.skill.heal as f32) || in_gas && (v.me.health < 35.0 || v.me.bleeding >= 2)) {
            c.hand = Hand::Bandage;
            c.sneak = true;
            c.goal = STAY;
            self.looks_about(v, c);
            return;
        }
        if v.me.meals > 0 && (v.me.food < 45.0 || v.me.water < 45.0) {
            c.hand = Hand::Meal;
            c.goal = STAY;
            self.looks_about(v, c);
            return;
        }
        if v.arm.gun && v.arm.loaded < v.arm.magazine && v.arm.spare > 0 && v.arm.reload <= 0.0 {
            c.reload = true;
        }
        if self.nature == Nature::Friendly {
            for o in v.known.iter() {
                if o.what == PERSON && o.side == STRANGER && o.age <= 0.0 && o.sure >= 1.0 && o.distance < 420.0 && !self.greeted.contains(&o.id) {
                    self.greeted.push(o.id);
                    self.said = 1.0e6;
                    self.says(c, GREET, 0.0);
                }
            }
        }
        let k = match self.chooses(v, None) {
            Some(k) => k,
            None => {
                if in_gas {
                    self.walks(v, v.zone.bearing, c);
                    self.face(v, v.zone.bearing, 0.8, c);
                    c.sprint = v.me.stamina > 20.0;
                } else {
                    self.looks_about(v, c);
                }
                return;
            }
        };
        let p = v.places[k];
        if self.goes(v, k, c) {
            if p.what == THING || p.what == BODY || p.what == HOUSE || p.what == OPENING {
                c.act = true;
            }
            self.looks_about(v, c);
            return;
        }
        if c.ahead != 0.0 || c.aside != 0.0 {
            let aim = if v.way.on && v.way.what == p.what && v.way.id == p.id { v.way.bearing } else { v.zone.bearing };
            self.face(v, aim, 0.4, c);
            // quietly past zombies that have not noticed it; and nobody dawdles outside of the circle, or far behind the leader
            let evade = p.what == AWAY && self.siege_risk(v);
            let hurry = evade || p.what == ZONE && (v.zone.outside || v.zone.shrinks > 0.0 || p.side != 0) || p.what == LEADER && p.distance > 450.0;
            c.sprint = hurry && v.me.stamina > 20.0;
            if !hurry && self.skill.caution > 0.3 {
                let z_far = if v.gunfire > 1.5 { 550.0 } else { 420.0 };
                for o in v.known.iter() {
                    if o.what == ZOMBIE && o.age <= 0.0 && o.distance < z_far && o.towards < 25.0 {
                        c.sneak = true;
                    }
                }
                if v.zone.on && !v.zone.outside && v.zone.radius < 3500.0 && v.zone.radius > 600.0 && self.skill.caution > 0.45 && p.what == POST && v.noises[0].age < 6.0 {
                    c.sneak = true;
                }
            }
        }
    }

    // Where to: what does most good for the way there. It keeps to its choice unless there is something clearly better. `from`: with this foe about and nothing
    // to fight with, what may hold a weapon comes first, then anywhere else some way off, away from the foe at the least; and nothing that lies beyond the foe.
    // (To stand at a post, or in the middle of the circle, helps nobody: with nowhere to go it fights or runs.)
    fn chooses(&self, v: &View, from: Option<&Contact>) -> Option<usize> {
        let mut best: Option<usize> = None;
        let mut most = -1.0e9;
        let lead = if from.is_none() { self.place(v, LEADER).map(|k| v.places[k]) } else { None };
        let evade = from.is_none() && self.siege_risk(v);
        let in_gas = v.zone.on && v.zone.outside;
        for k in 0..PLACES {
            let p = v.places[k];
            if p.what == NOWHERE || p.what == COVER || (p.what == AWAY && from.is_none() && !evade) || self.gave_up(p.what, p.id) {
                continue;
            }
            if from.is_none() && in_gas && p.what != ZONE && !(!v.arm.has_gun && p.what == THING && p.distance < 300.0) {
                continue;
            }
            let mut less = 0.0;
            if let Some(o) = from {
                let finds = p.what == THING || p.what == BODY || p.what == HOUSE;
                let beyond = p.distance > o.distance * 0.8 && wrap(p.bearing - o.bearing).abs() < 0.7;
                let outside = v.zone.on && v.zone.outside;
                // (outside of the circle nothing but its middle, and inside anything but that)
                if p.what == LAST_SEEN || beyond || outside != (p.what == ZONE) || (!finds && !outside && p.distance < SOME_WAY) {
                    continue;
                }
                less = if finds { 0.0 } else if p.what == AWAY { 4.0 } else { 2.0 };
            }
            // (a noise: whoever looks for a fight goes to see, the others would rather not)
            if p.what == LAST_SEEN {
                if !(self.nature == Nature::Hostile || self.role == Role::Fighter) {
                    continue;
                }
                if v.zone.on {
                    if !v.arm.has_gun || v.me.health < self.skill.heal as f32 || v.me.bleeding > 0 || (v.zone.next_outside && v.zone.next_left < 35.0) || evade {
                        continue;
                    }
                    if !self.gun_strong(v) && v.zone.radius > 10000.0 && self.skill.caution > 0.35 {
                        less += 0.35;
                    } else if v.zone.radius < 3500.0 && self.skill.caution > 0.55 {
                        less += 0.25;
                    }
                }
            }
            // one near its leader minds its own business, but only near there: else it would turn back half way, again and again
            if p.what == LEADER && p.distance < BEHIND && self.plan.0 != LEADER {
                continue;
            }
            if let Some(l) = lead {
                let apart = p.distance * p.distance + l.distance * l.distance - 2.0 * p.distance * l.distance * cos(p.bearing - l.bearing);
                let far = if (p.what, p.id) == self.plan { LEASH * SLACK } else { LEASH };
                // (where they go is up to the leader)
                if p.what != LEADER && p.what != ZONE && (apart > far * far || p.what == POST) {
                    continue;
                }
            }
            let mut s = p.worth - p.distance / 5000.0 - less;
            if (p.what, p.id) == self.plan {
                s += 0.12;
            }
            if s > most {
                most = s;
                best = Some(k);
            }
        }
        best
    }

    // To where there may be something to fight with, at a run.
    fn arms(&mut self, v: &View, foe: Option<usize>, c: &mut Controls) {
        let o = match foe {
            Some(k) => v.known[k],
            None => return,
        };
        let k = match self.chooses(v, Some(&o)) {
            Some(k) => k,
            None => return,
        };
        if self.goes(v, k, c) {
            c.act = true;
            self.looks_about(v, c);
        } else if c.ahead != 0.0 || c.aside != 0.0 {
            self.face(v, v.way.bearing, 0.8, c);
            c.sprint = v.me.stamina > 20.0;
        }
    }

    fn wonders(&mut self, v: &View, c: &mut Controls) {
        c.goal = STAY;
        let late = self.skill.reaction as f32;
        if self.t < late {
            return;
        }
        let from = if v.struck < 6.0 { v.struck_from } else if v.passed < 6.0 { v.passed_from } else { v.noises[0].bearing };
        self.face(v, from, if v.struck < 6.0 || v.passed < 6.0 { 1.0 } else { 0.5 }, c);
        c.sneak = self.skill.caution > 0.35;
        // shot at from who knows where: off the line, not still in the open
        if v.struck < 3.0 || v.passed < 2.0 {
            if self.strafe_t <= 0.0 {
                self.strafe = -self.strafe;
                self.strafe_t = self.between(0.6, 1.4);
            }
            c.sneak = false;
            self.walks(v, wrap(from + self.strafe * PI * 0.5), c);
        }
    }

    // Too near: words first, the gun up, a few steps back, and then it means it.
    fn warns(&mut self, v: &View, c: &mut Controls) {
        let k = match self.stranger(v) {
            Some(k) => k,
            None => return,
        };
        let o = v.known[k];
        c.goal = STAY;
        self.face(v, o.bearing, 0.8, c);
        if !self.warned.contains(&o.id) {
            if o.bearing.abs() < 0.5 {
                self.warned.push(o.id);
                self.said = 1.0e6;
                self.says(c, WARN, 0.0);
                self.t = 0.0;
            }
            return;
        }
        if v.arm.gun {
            let lay = self.aimer.step(v, &o, &self.skill);
            c.aim = true;
            c.turn = lay.turn;
            c.tilt = lay.tilt;
        }
        self.says(c, WARN, 5.0);
        if o.distance < TOO_NEAR * 1.5 {
            self.walks(v, wrap(o.bearing + PI), c);
        }
        if self.t > WARN_FOR && (o.distance < TOO_NEAR || (o.aims && self.t > WARN_FOR + 1.5)) {
            self.hates.push(o.id);
        }
    }

    // Is a friend in the way of a shot along where it looks?
    fn friend_before(&self, v: &View, far: f32) -> bool {
        for o in v.known.iter() {
            if o.what == PERSON && o.side == FRIEND && o.age <= 0.5 && o.distance < far && o.bearing.abs() < 0.04 + 30.0 / o.distance.max(40.0) {
                return true;
            }
        }
        false
    }

    // The trigger: when the chance is good enough, in bursts from a gun that shoots by itself, one pull at a time from the others.
    fn trigger(&mut self, v: &View, chance: f32, o: &Contact, c: &mut Controls) {
        let w = v.arm.weapon;
        if v.arm.loaded == 0 || v.arm.reload > 0.0 {
            self.burst = 0.0;
            return;
        }
        let automatic = w == weapon::SMG || w == weapon::AK || w == weapon::CARBINE;
        if self.burst > 0.0 {
            c.fire = true;
            self.quiet = 0.0;
            if v.arm.wait <= v.dt {
                self.burst -= 1.0;
            }
            if self.burst <= 0.0 {
                self.pause = self.skill.pause as f32 * self.between(0.6, 1.4);
            }
            return;
        }
        // nobody waits for ever for a perfect shot, least of all with a gun laid on him
        let hurry = (1.0 - self.quiet / HOLDS_FIRE).max(0.35) * if o.aims { 0.8 } else { 1.0 };
        if self.pause > 0.0 || v.arm.wait > 0.0 || chance < self.skill.patience as f32 * hurry || self.friend_before(v, o.distance) {
            return;
        }
        if automatic {
            // short bursts at long range
            let far = (o.distance / 1200.0).min(1.0);
            self.burst = (self.skill.burst as f32 * self.between(0.7, 1.3) * (1.0 - 0.6 * far)).max(1.0).round();
            c.fire = true;
        } else if !self.down {
            c.fire = true;
            self.pause = self.skill.pause as f32 * self.between(0.2, 0.7);
        }
        if c.fire {
            self.quiet = 0.0;
        }
    }

    // How far off its gun is best. Rounds that are there at once end after so many metres: it goes well inside of that.
    fn best_range(v: &View) -> f32 {
        let w = v.arm.weapon;
        let ends = if v.air.flying { 1.0e6 } else { 0.68 * weapon::flight(w) as f32 };
        let best: f32 = match w {
            weapon::SHOTGUN => 230.0,
            weapon::SAWN_OFF => 140.0,
            weapon::PISTOL => 480.0,
            weapon::REVOLVER => 520.0,
            weapon::SMG => 420.0,
            weapon::CROSSBOW => 500.0,
            weapon::AK => 850.0,
            weapon::CARBINE => 1000.0,
            weapon::WINCHESTER => 1100.0,
            weapon::GARAND => 1300.0,
            _ => 1700.0,
        };
        best.min(ends)
    }

    fn fights(&mut self, v: &View, foe: Option<usize>, c: &mut Controls) {
        let k = match foe {
            Some(k) => k,
            None => return,
        };
        let o = v.known[k];
        c.goal = STAY;
        if o.what == ZOMBIE {
            self.fights_zombie(v, &o, c);
            return;
        }
        let gun = v.arm.has_gun && (v.arm.loaded + v.arm.spare > 0 || !v.arm.gun);
        if !gun {
            c.hand = Hand::Blade;
            if v.zone.on && v.zone.outside && o.distance > AT_THROAT {
                if let Some(z) = self.place(v, ZONE) {
                    self.goes(v, z, c);
                    self.face(v, v.way.bearing, 0.8, c);
                    c.sprint = v.me.stamina > 20.0;
                    return;
                }
            }
            self.closes_in(v, &o, c);
            return;
        }
        c.hand = Hand::Gun;
        if v.arm.gun && v.arm.loaded == 0 && v.arm.spare > 0 && v.arm.reload <= 0.0 {
            c.reload = true;
            if v.band.size > 1 {
                self.says(c, RELOADS, 12.0);
            }
        }
        let lay = self.aimer.step(v, &o, &self.skill);
        c.aim = true;
        c.turn = lay.turn;
        c.tilt = lay.tilt;
        self.trigger(v, lay.chance, &o, c);
        // ---- the feet
        if v.zone.on && v.zone.outside {
            let mut inward = v.zone.bearing;
            if let Some(z) = self.place(v, ZONE) {
                self.goes(v, z, c);
                if v.way.on && v.way.what == ZONE {
                    inward = v.way.bearing;
                }
            }
            if c.ahead == 0.0 && c.aside == 0.0 {
                self.walks(v, inward, c);
            }
            if o.distance > 450.0 || v.me.health < 60.0 {
                c.aim = false;
                c.fire = false;
                self.face(v, inward, 0.8, c);
                c.sprint = v.me.stamina > 20.0;
            }
            return;
        }
        let best = (Script::best_range(v) * (1.3 - 0.6 * self.skill.press as f32)).min(if v.air.flying { 1.0e6 } else { 0.7 * weapon::flight(v.arm.weapon) as f32 });
        let loading = v.arm.reload > 0.0 || v.arm.loaded == 0;
        let edge_in = Script::edge_in(v);
        let move_to = |want: f32| {
            let w = wrap(want);
            if edge_in && wrap(w - v.zone.bearing).abs() > 1.6 { v.zone.bearing } else { w }
        };
        if o.distance > best * 1.35 && !loading {
            // nearer, those who know how from the side
            let turn = if self.round != 0.0 { self.round * 0.8 } else { 0.25 * self.strafe };
            self.walks(v, move_to(o.bearing + turn), c);
        } else if o.distance < best * 0.4 || (loading && o.distance < 700.0) {
            self.walks(v, move_to(o.bearing + PI - 0.5 * self.strafe), c);
        } else if o.distance < 760.0 {
            // near enough that standing still is worse than the shaking of a step
            if self.strafe_t <= 0.0 {
                self.strafe = -self.strafe;
                self.strafe_t = self.between(0.5, 1.7);
            }
            self.walks(v, move_to(o.bearing + self.strafe * PI * 0.5), c);
        } else {
            c.sneak = self.skill.caution > 0.4;
        }
        if self.friend_before(v, o.distance) {
            self.walks(v, wrap(o.bearing + self.strafe * PI * 0.5), c);
        }
    }

    // With a blade, or bare hands, at somebody: not straight at a gun.
    fn closes_in(&mut self, v: &View, o: &Contact, c: &mut Controls) {
        self.face(v, o.bearing, 1.0, c);
        if self.strafe_t <= 0.0 {
            self.strafe = -self.strafe;
            self.strafe_t = self.between(0.3, 0.8);
        }
        let reach = weapon::def(v.arm.weapon).reach as f32;
        if o.distance > reach * 0.8 {
            let weave = if o.holds == GUN && o.distance > 200.0 { 0.55 * self.strafe } else { 0.0 };
            self.walks(v, wrap(o.bearing + weave), c);
            c.sprint = o.distance > 150.0 && v.me.stamina > 20.0;
        }
        c.fire = !v.arm.gun && o.distance < reach && o.bearing.abs() < 0.5 && v.arm.wait <= 0.0;
    }

    // A zombie or two are for the blade, which nobody hears; more are for the gun.
    fn fights_zombie(&mut self, v: &View, o: &Contact, c: &mut Controls) {
        let many = self.zombies(v);
        let gun = if v.gunfire > 1.5 && self.skill.caution > 0.35 && v.arm.weapon != weapon::CROSSBOW {
            v.arm.has_gun && (many >= 5 || !v.arm.has_blade && (many >= 2 || v.me.health < 65.0) || v.me.health < 35.0 || v.me.winded)
        } else {
            v.arm.has_gun && (many >= 3 || !v.arm.has_blade || v.me.stamina < 20.0 || v.me.health < 45.0)
        };
        let behind_raw = wrap(o.bearing + PI);
        let behind = if Script::edge_in(v) && wrap(behind_raw - v.zone.bearing).abs() > 1.6 { v.zone.bearing } else { behind_raw };
        if v.zone.on && v.zone.outside && o.distance > 180.0 {
            c.hand = if v.arm.has_gun { Hand::Gun } else { Hand::Blade };
            c.aim = false;
            c.fire = false;
            self.face(v, v.zone.bearing, 0.8, c);
            self.walks(v, v.zone.bearing, c);
            c.sprint = v.me.stamina > 20.0;
            return;
        }
        if gun {
            c.hand = Hand::Gun;
            if v.arm.gun {
                let lay = self.aimer.step(v, o, &self.skill);
                c.aim = true;
                c.turn = lay.turn;
                c.tilt = lay.tilt;
                self.trigger(v, lay.chance, o, c);
                if v.arm.loaded == 0 && v.arm.spare > 0 && v.arm.reload <= 0.0 {
                    c.reload = true;
                }
            }
            if v.zone.on && v.zone.outside {
                self.walks(v, v.zone.bearing, c);
            } else if o.distance < 240.0 {
                self.walks(v, behind, c);
            }
            return;
        }
        c.hand = Hand::Blade;
        self.face(v, o.bearing, 1.0, c);
        let reach = weapon::def(v.arm.weapon).reach as f32 * 0.85;
        let ready = !v.arm.gun && v.arm.wait <= 0.1 && v.me.stamina > 18.0;
        if ready && o.distance < reach && o.bearing.abs() < 0.6 {
            c.fire = true;
        } else if v.zone.on && v.zone.outside {
            self.walks(v, v.zone.bearing, c);
        } else if ready && o.distance > reach && o.distance < 190.0 {
            self.walks(v, o.bearing, c);
        } else if o.distance < 110.0 {
            // out of its reach until the arm is ready again
            self.walks(v, behind, c);
        }
    }

    fn hides(&mut self, v: &View, foe: Option<usize>, c: &mut Controls) {
        if v.zone.on && v.zone.outside {
            self.to(Mood::Fight);
            return;
        }
        let k = match self.place(v, COVER) {
            Some(k) => k,
            None => {
                self.to(Mood::Search);
                return;
            }
        };
        let o = foe.map(|k| v.known[k]);
        let there = self.goes(v, k, c);
        if let Some(o) = o {
            if there || o.age > 0.0 {
                self.face(v, o.bearing, 0.7, c);
            } else if v.arm.gun && v.arm.loaded > 0 && v.arm.reload <= 0.0 {
                // on the way there it shoots back
                let lay = self.aimer.step(v, &o, &self.skill);
                c.aim = true;
                c.turn = lay.turn;
                c.tilt = lay.tilt;
                self.trigger(v, lay.chance, &o, c);
            } else {
                self.face(v, v.way.bearing, 1.0, c);
                c.sprint = v.me.stamina > 15.0;
            }
            // it has come round, or this hides nothing
            if there && o.age <= 0.0 && self.t > 1.0 && o.distance < 1200.0 {
                self.out_for = self.between(1.5, 3.0);
                self.to(Mood::Fight);
                return;
            }
        }
        if !there {
            if self.t > 7.0 {
                self.out_for = 3.0;
                self.to(Mood::Fight);
            }
            return;
        }
        c.sneak = true;
        if v.arm.gun && v.arm.loaded < v.arm.magazine && v.arm.spare > 0 {
            c.reload = v.arm.reload <= 0.0;
            self.hide_for = self.hide_for.max(self.t + 0.4);
            if v.arm.loaded as f32 > v.arm.magazine as f32 * 0.6 && v.arm.reload <= 0.0 {
                c.reload = false; // (enough for now)
                self.hide_for = self.hide_for.min(self.t + 0.5);
            }
        } else if v.me.bandages > 0 && (v.me.bleeding > 0 || v.me.health < self.skill.heal as f32) {
            c.hand = Hand::Bandage;
            self.hide_for = self.t + 0.4;
        }
        if self.t > self.hide_for {
            self.strafe = if v.places[k].side != 0 { v.places[k].side as f32 } else { self.strafe };
            self.to(Mood::Peek);
        }
    }

    // Out to the side until it sees the other, or has been out long enough.
    fn peeks(&mut self, v: &View, foe: Option<usize>, c: &mut Controls) {
        if v.zone.on && v.zone.outside {
            self.to(Mood::Fight);
            return;
        }
        let o = match foe {
            Some(k) => v.known[k],
            None => return,
        };
        c.goal = STAY;
        self.face(v, o.bearing, 1.0, c);
        c.aim = v.arm.gun;
        if o.age <= 0.0 {
            self.out_for = self.between(1.0, 2.6);
            self.to(Mood::Fight);
            return;
        }
        if self.t > 1.1 {
            self.to(Mood::Search);
            return;
        }
        self.walks(v, wrap(o.bearing + self.strafe * PI * 0.5), c);
    }

    // The foe is out of sight: a moment with the gun on where it was, then after it, the bold straight on and the clever from the side.
    fn searches(&mut self, v: &View, c: &mut Controls) {
        if v.zone.on && v.zone.outside {
            let mut inward = v.zone.bearing;
            if let Some(z) = self.place(v, ZONE) {
                self.goes(v, z, c);
                if v.way.on && v.way.what == ZONE {
                    inward = v.way.bearing;
                }
            }
            if c.ahead == 0.0 && c.aside == 0.0 {
                self.walks(v, inward, c);
            }
            self.face(v, inward, 0.8, c);
            c.sprint = v.me.stamina > 20.0;
            return;
        }
        let mut o = Contact::none();
        for k in 0..KNOWN {
            if (v.known[k].what, v.known[k].id) == self.foe {
                o = v.known[k];
            }
        }
        let evade = self.siege_risk(v);
        if evade && o.age > 2.0 {
            self.to(Mood::Day);
            return;
        }
        if v.arm.gun && v.arm.loaded * 2 < v.arm.magazine && v.arm.spare > 0 && v.arm.reload <= 0.0 {
            c.reload = true;
        }
        if v.me.bandages > 0 && (v.me.bleeding > 0 || v.me.health < self.skill.heal as f32) && o.age > 2.0 && !evade {
            c.hand = Hand::Bandage;
            c.goal = STAY;
            c.sneak = true;
            self.face(v, o.bearing, 0.6, c);
            return;
        }
        let waits = if evade { 0.0 } else { 0.6 + 4.0 * self.skill.caution as f32 * (1.0 - 0.7 * self.skill.press as f32) };
        let k = self.place(v, LAST_SEEN);
        if self.t < waits || k.is_none() {
            c.goal = STAY;
            c.aim = v.arm.gun;
            c.sneak = self.skill.caution > 0.4;
            self.face(v, o.bearing, 0.9, c);
            return;
        }
        let k = k.unwrap_or(0);
        if self.goes(v, k, c) {
            // nobody here: it looks round
            c.sneak = true;
            self.looks_about(v, c);
            return;
        }
        if self.round != 0.0 && v.places[k].distance > 500.0 && self.t < waits + 7.0 {
            self.walks(v, wrap(v.places[k].bearing + self.round * 0.9), c);
        }
        // with the gun up near where it was last
        let near = v.places[k].distance < 700.0;
        self.face(v, if near { v.places[k].bearing } else { v.way.bearing }, 0.7, c);
        c.aim = near && v.arm.gun;
        c.sprint = !near && v.me.stamina > 40.0 && self.skill.press > 0.4;
    }

    fn flees(&mut self, v: &View, foe: Option<usize>, c: &mut Controls) {
        let from = foe.map(|k| v.known[k].bearing).unwrap_or(v.struck_from);
        // (one who never meant to fight asks somebody to leave him alone, more than once)
        if self.fled != 0 && self.t > 1.6 && v.struck < 8.0 {
            self.says(c, FLEES, 5.0);
        }
        // It has no eyes in its back: it runs for a while, then turns round, going on backwards, and only when nobody is there does it see to itself.
        let pressed = v.struck < 2.0 || v.passed < 2.0 || foe.map_or(false, |k| v.known[k].age < 2.5);
        self.ran += v.dt;
        if pressed {
            // (still there, or there again: on for another while)
            if self.ran > RUNS_ON {
                self.ran = 0.0;
            }
            self.back = 0.0;
        } else if self.ran > RUNS_ON {
            if self.back < LOOKS_BACK {
                c.goal = STAY;
                self.face(v, from, 1.0, c);
                self.walks(v, wrap(from + PI), c);
                if from.abs() < 0.5 {
                    self.back += v.dt;
                }
                return;
            }
            if v.me.bandages > 0 && (v.me.bleeding > 0 || v.me.health < self.skill.heal as f32) {
                c.hand = Hand::Bandage;
                c.goal = STAY;
                c.sneak = true;
                return;
            }
        }
        let in_gas = v.zone.on && v.zone.outside;
        let mut goes = if in_gas { v.zone.bearing } else { from + PI };
        let to_zone = if in_gas { self.place(v, ZONE) } else { None };
        match to_zone.or_else(|| if in_gas { None } else { self.place(v, AWAY) }) {
            Some(k) => {
                let want = v.places[k].what;
                self.goes(v, k, c);
                if v.way.on && v.way.what == want && !v.way.there {
                    goes = v.way.bearing;
                }
            }
            None => c.goal = GO_ON,
        }
        // (not in a straight line before a gun)
        if v.passed < 3.0 || foe.map_or(false, |k| v.known[k].holds == GUN && v.known[k].distance < 1500.0) {
            if self.strafe_t <= 0.0 {
                self.strafe = -self.strafe;
                self.strafe_t = self.between(0.35, 0.8);
            }
            goes += WEAVES * self.strafe;
            c.ahead = 0.0;
            c.aside = 0.0;
        }
        let goes = wrap(goes);
        if c.ahead == 0.0 && c.aside == 0.0 {
            self.walks(v, goes, c);
        }
        self.face(v, goes, 1.0, c);
        c.sprint = goes.abs() < 1.0;
        if v.arm.gun && v.arm.loaded == 0 && v.arm.spare > 0 && v.me.winded {
            c.reload = true;
        }
    }
}

// What a mood is called, for who watches.
pub fn mood_name(m: Mood) -> &'static str {
    match m {
        Mood::Day => "day",
        Mood::Wonder => "wonders",
        Mood::Warn => "warns",
        Mood::Arm => "wants a weapon",
        Mood::Fight => "fights",
        Mood::Hide => "hides",
        Mood::Peek => "peeks",
        Mood::Search => "searches",
        Mood::Flee => "flees",
    }
}
