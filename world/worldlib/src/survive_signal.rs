// survive_signal - the radio tower's signal in the world (docs/design/landmarks.md, "The signal"): what is on the air and where it is heard,
// the car radio, the switch in the transmitter hall, the long night that full power brings, and the answer to one who saw it through, with
// its big crate. The rules that need no world are survival::signal's. Only where the tower stands (worldgen::places): else nothing is on air.

use fang::host::KEY_T;
use fang::math::{cos, sin, TWO_PI};
use fang::rng::Rng;
use survival::night;
use survival::signal::{self, METRE};
use worldgen::civic::TRANSMITTER;
use worldgen::island;
use worldgen::organic::OPiece;

use crate::cars::Cars;
use crate::fingerprint::Mix;
use crate::housewalk::{GROUND_UP, OUTER_T};
use crate::survive::{EventKind, Survival};
use crate::town::organic_spec_of;
use crate::transmitter::SWITCH;
use crate::world::World;

pub const SILENT: u8 = 0; // where it is heard from: nowhere,
pub const CAR_RADIO: u8 = 1; // the radio of the car one drives,
pub const AT_TOWER: u8 = 2; // or the place itself: under the tower and in the hall

pub const UNDER_TOWER: f64 = 1400.0; // game units from the tower's middle: so far it is heard without a radio
const TOWER_HIGH: f64 = 900.0; // and not from above this
pub const LONG_NIGHT: f64 = 200.0 * METRE; // a pulse that falls due this near the tower at full power brings all of itself
const SWITCH_REACH: f64 = 70.0;
const SWITCH_FACING: f64 = 0.7;
const LINE_STAYS: f64 = 6.0; // seconds after the last letter
const ANSWER_AGAIN: f64 = 10.0; // seconds of silence before an answer that nobody heard comes again
const CRATE_LEAST: f64 = 1000.0 * METRE; // where the answer's crate comes down, from the player,
const CRATE_MOST: f64 = 1500.0 * METRE;
const ASHORE: f64 = 900.0; // and so far from the main island's shore
const BY_ROAD: f64 = 1500.0; // a road this near a place that was thought of takes it beside itself
const VERGE: f64 = 110.0; // and so far from its edge

// Where it all is.
#[derive(Clone, Copy)]
pub struct Station {
    pub tower: (f64, f64, f64),  // the middle of its foot
    pub switch: (f64, f64, f64), // the main switch on the hall's back wall
}

// None where there is no tower, or no hall beside it (without public buildings).
pub fn station(world: &World) -> Option<Station> {
    if !world.seed.civic {
        return None;
    }
    let laid = world.cache.laid(&world.seed)?;
    let tower = laid.places.tower.as_ref()?.at;
    let lot = laid.places.lots().into_iter().find(|l| l.civic == TRANSMITTER)?;
    let s = organic_spec_of(&world.seed, &lot);
    // the plan's x and y (wharf::block), in the house's frame
    let a = s.shift - s.w * 0.5 + SWITCH[0];
    let f = s.front_b - s.d + SWITCH[1].max(OUTER_T + 4.0);
    let at = (s.lcx - s.fy * a + s.fx * f, s.lcy + s.fx * a + s.fy * f, s.base + GROUND_UP + SWITCH[2]);
    Some(Station { tower: (tower.x, tower.y, tower.z), switch: at })
}

fn flat(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    ((ax - bx) * (ax - bx) + (ay - by) * (ay - by)).sqrt()
}

// Can somebody whose feet are at (x, y, z) work the switch from there: in the hall, near it, no wall between.
pub fn switch_in_reach(world: &World, at: &Station, x: f64, y: f64, z: f64) -> bool {
    let (sx, sy, sz) = at.switch;
    let far = flat(x, y, sx, sy);
    if far > SWITCH_REACH || (sz - SWITCH[2] - z).abs() > 30.0 || !world.indoors(x, y, z + 30.0) {
        return false;
    }
    // (to a little before the wall it hangs on)
    let k = if far > 8.0 { 8.0 / far } else { 0.0 };
    let mut scratch = Vec::new();
    world.sight_blocked([x, y, z + 40.0], [sx + (x - sx) * k, sy + (y - sy) * k, sz], &mut scratch).is_none()
}

pub struct Signal {
    full: bool,           // the switch
    pub radio: bool,      // the car radio is on: kept from car to car
    pub station: Option<Station>,
    pub source: u8,       // SILENT, CAR_RADIO or AT_TOWER
    pub quality: f64,     // how well it comes through, 0 to 1
    pub in_hall: bool,    // one hears it from the hall's loudspeaker
    pub at_switch: bool,  // E would throw it, if it is not dead (Mode::beacon)
    t: f64,               // seconds of this hum, or of this message
    sending: bool,
    answering: bool,      // the message under way is the answer
    answer: Option<String>, // what somebody has to say, until it has been heard
    text: String,         // the message under way
    line: String,         // and what of it got through
    chars: usize,         // of it have gone out
    got: usize,           // and so many of those could be read
    listened: bool,
    line_left: f64,       // seconds the line stays after its end
    serial: u32,          // messages sent
    pub heard: u32,       // and how many of the tower's own were listened to
    told: bool,           // what full power means has been said
    pub note_found: bool, // the hall's note (survive_notes.rs)
    pub stood: u32,       // pulses of this night that fell due at full power with the player there, one after the other up to the last
    pub dawn: bool,       // a night was lived through in this step
}

impl Signal {
    pub fn new() -> Signal {
        Signal { full: false, radio: false, station: None, source: SILENT, quality: 0.0, in_hall: false, at_switch: false, t: 0.0, sending: false, answering: false, answer: None, text: String::new(), line: String::new(), chars: 0, got: 0, listened: false, line_left: 0.0, serial: 0, heard: 0, told: false, note_found: false, stood: 0, dawn: false }
    }

    // Is the tower at full power? (Its lamp stays lit then.)
    pub fn full(&self) -> bool {
        self.full
    }

    // How far from the tower's middle it is heard without a radio: at full power as far as the long night reaches, so that whoever held out there
    // hears the answer.
    pub fn carries(&self) -> f64 {
        if self.full {
            LONG_NIGHT
        } else {
            UNDER_TOWER
        }
    }

    // Is the buzz of the hum sounding?
    pub fn buzzing(&self) -> bool {
        self.station.is_some() && !self.sending && self.answer.is_none() && signal::buzz(self.t)
    }

    // Is the Morse key down?
    pub fn keyed(&self) -> bool {
        self.sending && signal::sent(&self.text, self.t).down
    }

    // Has the answer been heard, if there was one? Until then the screen does not say where its crate is.
    pub fn all_said(&self) -> bool {
        self.answer.is_none()
    }

    pub fn other_sender(&self) -> bool {
        self.sending && self.answering
    }

    // What the screen shows of a message: the letters so far, a dot for each that was lost.
    pub fn line(&self) -> Option<&str> {
        if self.source == SILENT || !self.listened || !(self.sending || self.line_left > 0.0) || self.line.is_empty() {
            return None;
        }
        Some(&self.line)
    }

    // For Game::fingerprint, once anybody has had to do with it (tapes from before stay as they were).
    pub(crate) fn mix(&self, m: &mut Mix) {
        if !(self.full || self.radio || self.heard > 0 || self.stood > 0 || self.answer.is_some() || self.note_found) {
            return;
        }
        m.flag(self.full);
        m.flag(self.radio);
        m.flag(self.sending);
        m.long(self.t);
        m.int(self.serial as i64);
        m.int(self.heard as i64);
        m.int(self.stood as i64);
    }
}

impl Survival {
    // Once a step, the dead excepted.
    pub fn signal_step(&mut self, world: &World, cars: Option<&Cars>, pressed: u64, dt: f64) {
        if self.signal.station.is_none() {
            self.signal.station = station(world);
        }
        let car = cars.and_then(|c| c.driven);
        if car.is_some() && pressed & KEY_T != 0 { // (R is the gun's, at the wheel too)
            self.signal.radio = !self.signal.radio;
        }
        let station = self.signal.station;
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let mut source = SILENT;
        let mut quality = 0.0;
        self.signal.in_hall = false;
        self.signal.at_switch = false;
        if let Some(at) = station {
            let far = flat(px, py, at.tower.0, at.tower.1);
            self.signal.in_hall = flat(px, py, at.switch.0, at.switch.1) < 700.0 && self.player.indoors;
            if car.is_some() && self.signal.radio {
                source = CAR_RADIO;
                quality = signal::reception(far / METRE);
            } else if self.signal.in_hall || far < self.signal.carries() && pz - at.tower.2 < TOWER_HIGH {
                source = AT_TOWER;
                quality = 1.0;
            }
            if self.player.on_foot && self.hide.is_none() && flat(px, py, at.switch.0, at.switch.1) <= SWITCH_REACH {
                let (dx, dy) = (at.switch.0 - px, at.switch.1 - py);
                let l = (dx * dx + dy * dy).sqrt().max(0.001);
                self.signal.at_switch = self.facing(dx, dy, l) > SWITCH_FACING && switch_in_reach(world, &at, px, py, pz);
            }
        } else if car.is_some() && self.signal.radio {
            source = CAR_RADIO; // nothing but noise
        }
        self.signal.source = source;
        self.signal.quality = quality;
        if station.is_some() {
            self.on_air(dt);
        }
        if self.signal.dawn {
            self.signal.dawn = false;
            // (the first comes as night falls: who throws the switch after it has not lost the night)
            if self.signal.stood + 1 >= night::PULSES as u32 {
                self.send_answer(world);
            }
            self.signal.stood = 0;
        }
        self.answer_crate_step(world, dt);
    }

    // The hum, then a message, then the hum again.
    fn on_air(&mut self, dt: f64) {
        let seed = self.seed;
        let s = &mut self.signal;
        s.t += dt;
        s.line_left = (s.line_left - dt).max(0.0);
        if !s.sending {
            let answer = s.answer.clone();
            let due = if answer.is_some() { ANSWER_AGAIN } else { signal::gap(seed, s.serial) };
            if s.t >= due {
                s.start(answer);
            }
            return;
        }
        let sent = signal::sent(&s.text, s.t);
        if s.source != SILENT {
            s.listened = true;
        }
        while s.chars < sent.chars {
            let c = s.text.as_bytes()[s.chars];
            if c == b' ' {
                s.line.push(' ');
                s.got += 1;
            } else if s.source != SILENT && signal::gets(seed, s.serial, s.chars, s.quality) {
                s.line.push(c as char);
                s.got += 1;
            } else {
                s.line.push('.');
            }
            s.chars += 1;
        }
        if s.t >= sent.length {
            // counted as heard when half of it could be read
            if s.listened && s.got * 2 >= s.chars {
                if s.answering {
                    s.answer = None;
                } else {
                    s.heard += 1;
                }
            }
            s.sending = false;
            s.line_left = LINE_STAYS;
            s.t = 0.0;
            s.serial = s.serial.wrapping_add(1);
        }
    }

    // E at the switch, where the mode has one that works.
    pub fn throw_switch(&mut self) {
        if self.signal.station.is_none() || !self.mode.beacon {
            return;
        }
        self.signal.full = !self.signal.full;
        let amount = if !self.signal.full {
            0.0
        } else if self.signal.told {
            1.0
        } else {
            2.0
        };
        self.signal.told = self.signal.told || self.signal.full;
        let (x, y, z) = (self.player.x, self.player.y, self.player.z);
        self.event(EventKind::FullPower, x, y, z, amount);
    }

    // A pulse of the night falls due: does all of it come?
    pub fn signal_pulse(&mut self) -> bool {
        let at = match self.signal.station {
            Some(a) => a,
            None => return false,
        };
        if !self.signal.full || flat(self.player.x, self.player.y, at.tower.0, at.tower.1) > LONG_NIGHT {
            self.signal.stood = 0;
            return false;
        }
        self.signal.stood += 1;
        true
    }

    // The answer's crate has been found: there is nothing more to say.
    pub fn signal_crate_opened(&mut self) {
        self.signal.answer = None;
    }

    // Somebody has heard the tower all night: what he says, and the crate where he says it is.
    fn send_answer(&mut self, world: &World) {
        let (px, py) = (self.player.x, self.player.y);
        let (x, y) = answer_spot(world, self.seed, self.night.nights, px, py);
        self.drop_answer(world, x, y, self.night.nights);
        let text = signal::answer(x - px, y - py);
        self.signal.answer = Some(text.clone());
        // the hum stops at once
        self.signal.start(Some(text));
    }
}

impl Signal {
    fn start(&mut self, answer: Option<String>) {
        self.answering = answer.is_some();
        self.text = match answer {
            Some(a) => a,
            None => signal::MESSAGES[signal::which(self.heard)].to_string(),
        };
        self.line.clear();
        self.chars = 0;
        self.got = 0;
        self.listened = false;
        self.sending = true;
        self.t = 0.0;
    }
}

fn ashore(world: &World, x: f64, y: f64) -> bool {
    island::main_dist(world.seed.sh, world.seed.island, x, y) > ASHORE
}

// 1 to 1.5 km from (px, py): beside a road if one is near where it was thought of, else in the open.
fn answer_spot(world: &World, seed: u32, night: u32, px: f64, py: f64) -> (f64, f64) {
    let mut rng = Rng::new((seed ^ night.wrapping_mul(0x9e37_79b9) ^ 0xa45) | 1);
    let mut open = None;
    let mut pieces: Vec<OPiece> = Vec::new();
    let within = |x: f64, y: f64| -> bool {
        let d = flat(x, y, px, py);
        d >= CRATE_LEAST && d <= CRATE_MOST && ashore(world, x, y)
    };
    for _k in 0..64 {
        let angle = rng.next_f32() * TWO_PI;
        let far = CRATE_LEAST + 2000.0 + (CRATE_MOST - CRATE_LEAST - 4000.0) * (rng.next_f32() as f64);
        let x = px + (cos(angle) as f64) * far;
        let y = py + (sin(angle) as f64) * far;
        if !within(x, y) {
            continue;
        }
        if open.is_none() {
            open = Some((x, y));
        }
        pieces.clear();
        if let Some(r) = world.cache.laid(&world.seed) {
            r.pieces_near(x, y, x, y, BY_ROAD, &mut pieces);
        }
        let mut best = BY_ROAD;
        let mut beside = None;
        for p in pieces.iter() {
            let (dx, dy) = (p.x2 - p.x1, p.y2 - p.y1);
            let l = (dx * dx + dy * dy).sqrt();
            if l < 1.0 {
                continue;
            }
            let t = (((x - p.x1) * dx + (y - p.y1) * dy) / (l * l)).max(0.0).min(1.0);
            let (qx, qy) = (p.x1 + dx * t, p.y1 + dy * t);
            let d = flat(x, y, qx, qy);
            if d < best {
                // on the side that was thought of
                let side = if (x - qx) * -dy + (y - qy) * dx >= 0.0 { 1.0 } else { -1.0 };
                let out = side * (p.hw + VERGE) / l;
                best = d;
                beside = Some((qx - dy * out, qy + dx * out));
            }
        }
        if let Some((bx, by)) = beside {
            if within(bx, by) {
                return (bx, by);
            }
        }
    }
    // an island too small for it: as far inland as it goes
    open.unwrap_or((px * 0.5, py * 0.5))
}
