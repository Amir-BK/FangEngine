// survive_night - the nights: the warning at dusk, the pack that comes for the player in three pulses, dawn, the score, and the
// line that says what to do. Rules: survival::night. Owner: the night slice.
//
// The night follows the clock's hour and not clock::Turn, so that it is right however the hour got where it is: passing time (the
// boundaries it went over, in order, however long the step), a start inside the night, the console's `time` and `night`.

use fang::math::{atan2, cos, sin};
use fang::rng::Rng;
use survival::foe;
use survival::item::{self, Kind};
use survival::night;
use survival::senses::Mind;
use survival::weapon;

use crate::character::Boom;
use crate::character::Character;
use crate::clock::Turn;
use crate::survive::{Aim, EventKind, Step, Survival};
use crate::world::World;

const TRIES: usize = 8; // places looked at in one step at most
const RETRY: f64 = 0.5; // seconds until the next look when none of them was good
const ANY_SIDE_AFTER: f64 = 20.0; // seconds a pulse keeps to the night's directions before it takes any
const VIEW_COS: f64 = 0.5; // what is within 60 degrees of where the camera looks may be on the screen (16:9 shows 46)
const DIRE: f64 = 20.0; // food or water below this goes before the time of day in what there is to do (the bars are red there)
const CLEARANCE: f64 = 65.0; // between two arrivals (sim/horde.js)

pub struct Night {
    pub nights: u32, // nights that have fallen
    pub lived: u32,  // and been lived through
    pub out: bool,   // it is night, as far as this has been told
    warned: bool,    // of the night to come
    last_hour: f64,  // the clock's at the last step; below 0: none yet
    last_passed: f64,
    fell_at: f64,        // the hour this night began
    pub pulses: usize,   // of this night's pack: how many have fallen due
    pub waiting: usize,  // of the last of them: how many are still to arrive
    came: usize,         // and how many have
    since: f64,          // seconds it has been trying
    pause: f64,
    placed: usize, // arrivals of this night, for taking the directions in turn
    pub rng: Rng,
}

impl Night {
    pub fn new(seed: u32) -> Night {
        Night { nights: 0, lived: 0, out: false, warned: false, last_hour: -1.0, last_passed: 0.0, fell_at: 0.0, pulses: 0, waiting: 0, came: 0, since: 0.0, pause: 0.0, placed: 0, rng: Rng::new(seed | 1) }
    }
}

// Hours from `a` forward to `b`, 0 up to 24.
fn hours_from(a: f64, b: f64) -> f64 {
    let d = b - a;
    if d < 0.0 {
        d + 24.0
    } else {
        d
    }
}

// Seconds as "m:ss".
fn minutes(seconds: f64) -> String {
    let s = seconds.ceil() as u64;
    let mut text = (s / 60).to_string();
    text.push(':');
    if s % 60 < 10 {
        text.push('0');
    }
    text.push_str(&(s % 60).to_string());
    text
}

impl Survival {
    pub fn night_step(&mut self, s: &Step, world: &mut World, _ch: &mut Character, _boom: &mut Boom, _turn: Turn) {
        self.night_clock();
        let flying = match s.flight {
            Some(f) => f.aboard && !self.player.in_reach,
            None => false,
        };
        self.night_pack(s.dt, &s.aim, world, flying);
    }

    // Warning, nightfall and dawn, from where the clock stood at the last step to where it stands now.
    fn night_clock(&mut self) {
        let now = self.clock.hour;
        // a life's first step: the night as it stands, whatever hours the clock it was given has gone by
        if self.night.last_hour < 0.0 {
            self.night_at(now, false);
            self.night.last_hour = now;
            self.night.last_passed = self.clock.passed;
            return;
        }
        let mut gone = self.clock.passed - self.night.last_passed;
        let mut hour = now - gone;
        while hour < 0.0 {
            hour += 24.0;
        }
        // where the last step left it, unless the console has moved it since
        if (hour - self.night.last_hour).abs() < 1.0e-6 {
            hour = self.night.last_hour;
        } else {
            self.night_at(hour, false);
        }
        let marks = [night::WARNING_AT, night::NIGHT_FROM, night::NIGHT_UNTIL];
        loop {
            let mut next = marks[0];
            let mut far = 25.0;
            for i in 0..marks.len() {
                let mut d = hours_from(hour, marks[i]);
                if d < 1.0e-9 {
                    d = 24.0;
                }
                if d < far {
                    far = d;
                    next = marks[i];
                }
            }
            // one that is reached only just is left to the last look, at the hour as it is
            if far >= gone - 1.0e-9 {
                break;
            }
            gone -= far;
            hour = next;
            self.night_at(hour, true);
        }
        self.night_at(now, true);
        self.night.last_hour = now;
        self.night.last_passed = self.clock.passed;
    }

    // The clock shows `hour`. `lived`: time brought it there (a night ended by setting the clock is not one lived through).
    fn night_at(&mut self, hour: f64, lived: bool) {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let dark = night::is_night(hour);
        if !dark && self.night.out {
            self.night.out = false;
            self.night.waiting = 0;
            if lived {
                self.night.lived += 1;
                self.signal.dawn = true;
            }
            // what is left of the pack forgets the player
            for i in 0..self.foes.list.len() {
                if self.foes.list[i].pack {
                    self.foes.list[i].pack = false;
                    self.foes.list[i].mind = Mind::Idle;
                }
            }
            let n = self.night.lived as f64;
            self.event(EventKind::Dawn, px, py, pz, n);
        }
        if !self.night.out && !self.night.warned && hour >= night::WARNING_AT && hour < night::NIGHT_FROM {
            self.night.warned = true;
            let next = (self.night.nights + 1) as f64;
            self.event(EventKind::NightWarning, px, py, pz, next);
        }
        if dark && !self.night.out {
            self.night.out = true;
            self.night.warned = false;
            self.night.nights += 1;
            self.night.fell_at = hour;
            self.night.pulses = 0;
            self.night.waiting = 0;
            self.night.placed = 0;
            self.signal.stood = 0;
            self.event(EventKind::NightFalls, px, py, pz, self.night.nights as f64);
        }
    }

    // The pulses that fall due, and their arrival. While the plane flies they wait; round a car or a parked plane they come.
    fn night_pack(&mut self, dt: f64, aim: &Aim, world: &World, flying: bool) {
        if !self.night.out || !self.mode.hunts {
            return;
        }
        if self.night.waiting == 0 && self.night.pulses < night::PULSES {
            // the pulses come at their share of the night, or of what was left of it when it began late
            let whole = hours_from(self.night.fell_at, night::NIGHT_UNTIL);
            let gone = hours_from(self.night.fell_at, self.clock.hour);
            let share = if gone < whole { gone / whole } else { 0.0 };
            if share >= night::PULSE_AT[self.night.pulses] {
                // near the radio tower at full power all of it comes: the player has called them
                self.night.waiting = if self.signal_pulse() {
                    night::full_pulse(self.night.nights, self.night.pulses)
                } else {
                    night::pulse_size(self.night.nights, self.night.pulses)
                };
                self.night.pulses += 1;
                self.night.came = 0;
                self.night.since = 0.0;
                self.night.pause = 0.0;
            }
        }
        if self.night.waiting == 0 || flying {
            return;
        }
        self.night.since += dt;
        self.night.pause -= dt;
        if self.night.pause > 0.0 {
            return;
        }
        let mut awake = self.foes.awake();
        let mut found = 0;
        for _try in 0..TRIES {
            if self.night.waiting == 0 || awake >= foe::AWAKE_CAP {
                break;
            }
            if self.night_arrival(aim, world) {
                awake += 1;
                found += 1;
            }
        }
        if found == 0 {
            self.night.pause = RETRY;
        }
        if self.night.waiting == 0 {
            let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
            let came = self.night.came as f64;
            self.event(EventKind::Pack, px, py, pz, came);
        }
    }

    // Looks at one place for the next of the pack, and puts it there if it is good.
    fn night_arrival(&mut self, aim: &Aim, world: &World) -> bool {
        let (px, py) = (self.player.x, self.player.y);
        let kind = foe::live_kind(night::pack_kind(self.night.nights, self.night.rng.next_f32() as f64));
        let turn = self.night.rng.next_f32() as f64 * 2.0 - 1.0;
        let far = night::PACK_FROM + night::PACK_SPREAD * (self.night.rng.next_f32() as f64);
        let angle = if self.night.since < ANY_SIDE_AFTER {
            let which = self.night.placed % night::directions(self.night.nights);
            night::direction(self.seed, self.night.nights, which) + turn * night::PACK_ARC
        } else {
            turn * 3.141592653589793
        };
        let x = px + (cos(angle as f32) as f64) * far;
        let y = py + (sin(angle as f32) as f64) * far;
        if !self.arrival_ok(world, aim, x, y, foe::def(kind).radius) {
            return false;
        }
        let z = world.footing(x, y);
        let yaw = atan2((x - px) as f32, (y - py) as f32); // facing the player
        self.foes.spawn(kind, x, y, z, yaw, Mind::Hunt, true);
        self.night.waiting -= 1;
        self.night.came += 1;
        self.night.placed += 1;
        true
    }

    // May one of the pack appear at (x, y)? On loaded ground, not in water, a building, a trunk or another one, and not where the
    // camera could see it.
    pub fn arrival_ok(&mut self, world: &World, aim: &Aim, x: f64, y: f64, radius: f64) -> bool {
        if !world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
            return false;
        }
        let z = world.footing(x, y);
        if z < world.water(x, y) || world.indoors(x, y, z + 30.0) || world.inside_building(x, y, z + 10.0, &mut self.scratch) {
            return false;
        }
        let (mut cx, mut cy) = (x, y);
        if world.collide_circle(&mut cx, &mut cy, radius + 3.0, z, &mut self.scratch) {
            return false;
        }
        for i in 0..self.foes.list.len() {
            let o = self.foes.list[i];
            let need = CLEARANCE.max(radius + foe::def(o.kind).radius + 6.0);
            if o.alive() && (o.x - x) * (o.x - x) + (o.y - y) * (o.y - y) < need * need {
                return false;
            }
        }
        !self.in_view(world, aim, x, y, z)
    }

    // Could the camera see somebody who stands at (x, y, z)?
    pub(crate) fn in_view(&mut self, world: &World, aim: &Aim, x: f64, y: f64, z: f64) -> bool {
        let dx = x - aim.eye[0];
        let dy = y - aim.eye[1];
        let flat = (dx * dx + dy * dy).sqrt();
        let looking = (aim.look[0] * aim.look[0] + aim.look[1] * aim.look[1]).sqrt();
        // looking straight up or down there is no ahead: everything may be in view
        let ahead = looking < 0.05 || dx * aim.look[0] + dy * aim.look[1] > VIEW_COS * flat * looking;
        if !ahead {
            return false;
        }
        // in front of the camera: unless behind a wall, head and legs both
        world.sight_blocked(aim.eye, [x, y, z + 60.0], &mut self.scratch).is_none() || world.sight_blocked(aim.eye, [x, y, z + 15.0], &mut self.scratch).is_none()
    }

    // What to do now, or what is coming: a short line for the screen.
    pub fn objective(&self) -> String {
        if self.dead {
            return "You died. Enter starts again".to_string();
        }
        let mut food = false;
        let mut drink = false;
        let mut armed = false;
        let mut bandage = false;
        let mut rag = false;
        let mut key = 0; // the first key of something that stops bleeding
        for i in 0..self.bag.list.len() {
            let what = item::def(self.bag.list[i].item);
            food = food || what.kind == Kind::Food;
            drink = drink || what.kind == Kind::Drink;
            armed = armed || what.weapon != weapon::FISTS;
            bandage = bandage || what.stops_bleeding;
            rag = rag || self.rag(self.bag.list[i].item);
        }
        for n in 0..self.bag.hot.len() {
            if let Some(what) = self.bag.hot[n] {
                if key == 0 && item::def(what).stops_bleeding && self.bag.count(what) > 0 {
                    key = n + 1;
                }
            }
        }
        if self.needs.bleeding > 0 && bandage {
            if key > 0 {
                let mut line = "Bleeding: press ".to_string();
                line.push_str(&key.to_string());
                line.push_str(" for the bandage");
                return line;
            }
            return "Bleeding: use a bandage".to_string();
        }
        if rag {
            return "Bleeding: bind it with the clothes in your bag".to_string();
        }
        if self.needs.bleeding > 0 {
            return "Bleeding: find a bandage, or clothes to bind it".to_string();
        }
        // about to cost health: said by night and at dusk too
        if self.needs.water < DIRE {
            return if drink { "Thirsty: drink something" } else { "Find something to drink" }.to_string();
        }
        if self.needs.food < DIRE {
            return if food { "Hungry: eat something" } else { "Find something to eat" }.to_string();
        }
        if self.foes.nobody {
            return "Test map: E takes, F drives, the boats: F1, tp boat or tp boat ferry".to_string();
        }
        if self.clock.is_night() {
            let mut line = if self.mode.hunts { "Hold out until dawn, " } else { "Dark until dawn, " }.to_string();
            line.push_str(&minutes(self.clock.seconds_until(night::NIGHT_UNTIL)));
            return line;
        }
        let dusk = self.clock.hour >= night::WARNING_AT;
        let thirsty = self.needs.water < 40.0;
        let hungry = self.needs.food < 40.0;
        let task = if dusk && !self.mode.hunts {
            "find shelter"
        } else if dusk {
            if armed {
                "get indoors or be ready"
            } else {
                "find a weapon"
            }
        } else if thirsty {
            if drink {
                return "Thirsty: drink something".to_string();
            }
            return "Find something to drink".to_string();
        } else if hungry {
            if food {
                return "Hungry: eat something".to_string();
            }
            return "Find something to eat".to_string();
        } else if !armed && !food {
            return "Find food and a weapon".to_string();
        } else if !armed {
            return "Find a weapon".to_string();
        } else if !food {
            return "Find food".to_string();
        } else {
            "stock up"
        };
        let mut line = "Dark in ".to_string();
        line.push_str(&minutes(self.clock.seconds_until(night::NIGHT_FROM)));
        line.push_str(", ");
        line.push_str(task);
        line
    }
}
