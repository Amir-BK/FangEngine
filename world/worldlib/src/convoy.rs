// convoy - the vehicles of a shared world as a client has them (docs/design/vehicles.md, "The players' side"): what one sits in, who sits
// where, and those that roll, a moment ago and between two of the server's reports, at the same moment as the other players (company.rs).
// Data only: led.rs drives one's own, the keepers (cars.rs, bikes.rs) draw, and what is solid is fleet.rs's.

use crate::fleet::{Rolled, Stand, CAR, GONE, ROLLS};
use crate::fleetair::{self, DIVERS};
use crate::walker::{Seen, STEPS};

const HELD: usize = 24; // reports of one vehicle that are kept
const GONE_AFTER: f64 = 30.0; // steps without a word: too far off
const FAR: f64 = 1000.0; // game units between two reports: put elsewhere, not driven
const SLOWS: f64 = 450.0; // game units a second lost in a second: a car that only rolls out loses 300 (cardrive::COAST), one that brakes 700

const DOWN_AFTER: f64 = 4.0; // steps without a word of one who jumped (a report comes every other step): down

const TURN: f64 = 6.283185307179586;

// What one sits in: the record's number and the place, 0 at the wheel.
#[derive(Clone, Copy, PartialEq)]
pub struct Mine {
    pub id: u32,
    pub place: u8,
}

// A vehicle in use, as it is to be drawn now.
#[derive(Clone)]
pub struct Rolling {
    pub id: u32,
    pub kind: u8,
    pub looks: [u8; 3], // style, look and paint, as Stand has them
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub angle: f64,
    pub pitch: f64, // radians, nose up
    pub roll: f64,  // +y side down; a bicycle's lean
    pub steer: f64, // -1 to 1, as the ride has it; an aircraft's: how fast its engine turns, 0 to 1 of the most
    pub speed: f64, // game units a second along the heading
    pub slows: bool, // a car's brake lamps
    pub seats: Vec<u16>, // who sits where, 0 for nobody
}

// Somebody who has jumped and is not down yet, as he is to be drawn now.
#[derive(Clone, Copy)]
pub struct Falling {
    pub who: u16,
    pub x: f64,
    pub y: f64,
    pub z: f64, // the feet
    pub yaw: f64, // as a figure's
    pub tip: f32, // as skydive::Dive has them
    pub turn: f32,
    pub open: f32,
    pub brakes: f32,
}

struct Record {
    id: u32,
    stand: Option<Stand>, // None: only a report has named it yet, which comes before the record
    seats: Vec<u16>,
    past: Vec<(f64, Rolled)>, // the step of the report, and where it was
}

pub struct Convoy {
    pub mine: Option<Mine>,
    pub rolling: Vec<Rolling>, // the others', and one's own while somebody else drives it; made anew by `advance`
    pub falling: Vec<Falling>, // the others in the air, made anew by `advance`
    list: Vec<Record>, // by their numbers; from DIVERS on they are players', and have no stand
}

fn wrapped(a: f64) -> f64 {
    a - TURN * (a / TURN + 0.5).floor()
}

fn small(v: u16) -> f64 {
    ((v as i16) as f64) * (TURN / 65536.0)
}

fn pace(r: &Rolled) -> f64 {
    ((r.speed as f64) - 32768.0) / 8.0
}

impl Convoy {
    pub fn new() -> Convoy {
        Convoy { mine: None, rolling: Vec::new(), falling: Vec::new(), list: Vec::new() }
    }

    // One is let in, or the line is gone.
    pub fn forget(&mut self) {
        self.mine = None;
        self.rolling.clear();
        self.falling.clear();
        self.list.clear();
    }

    fn find(&self, id: u32) -> Option<usize> {
        self.list.iter().position(|r| r.id == id)
    }

    fn found(&mut self, id: u32) -> usize {
        if let Some(i) = self.find(id) {
            return i;
        }
        let i = self.list.iter().position(|r| r.id > id).unwrap_or(self.list.len());
        self.list.insert(i, Record { id: id, stand: None, seats: Vec::new(), past: Vec::new() });
        i
    }

    // How a record is from now on, and who sits where.
    pub fn stands(&mut self, id: u32, s: &Stand, seats: &[u16]) {
        let i = self.found(id);
        if s.how == GONE {
            self.list.remove(i);
            return;
        }
        let r = &mut self.list[i];
        r.stand = Some(*s);
        r.seats.clear();
        r.seats.extend_from_slice(seats);
        if s.how != ROLLS {
            r.past.clear();
        }
    }

    // Where one that rolls was after `step`.
    pub fn rolls(&mut self, step: u32, id: u32, r: &Rolled) {
        let s = step as f64;
        let i = self.found(id);
        let past = &mut self.list[i].past;
        if past.last().map_or(false, |p| p.0 >= s) {
            return;
        }
        if past.len() >= HELD {
            past.remove(0);
        }
        past.push((s, *r));
    }

    // One sits there now, or on foot (`id` 0).
    pub fn seated(&mut self, id: u32, place: u8) {
        self.mine = if id == 0 { None } else { Some(Mine { id: id, place: place }) };
        // (at the wheel it is one's own ride, and not the server's word of a moment ago)
        if place == 0 {
            if let Some(i) = self.find(id) {
                self.list[i].past.clear();
            }
        }
    }

    // Where somebody sits: the record and the place.
    pub fn seat_of(&self, who: u16) -> Option<(u32, u8)> {
        if who == 0 {
            return None;
        }
        for r in self.list.iter() {
            if let Some(k) = r.seats.iter().position(|w| *w == who) {
                return Some((r.id, k as u8));
            }
        }
        None
    }

    pub fn stand(&self, id: u32) -> Option<&Stand> {
        self.find(id).and_then(|i| self.list[i].stand.as_ref())
    }

    pub fn seats(&self, id: u32) -> &[u16] {
        match self.find(id) {
            Some(i) => &self.list[i].seats,
            None => &[],
        }
    }

    // Once a frame. `at`: the server's step that is drawn (Company::now).
    pub fn advance(&mut self, at: Option<f64>) {
        self.rolling.clear();
        self.falling.clear();
        let at = match at {
            Some(at) => at,
            None => return,
        };
        let drives = match self.mine {
            Some(m) if m.place == 0 => m.id,
            _ => 0,
        };
        self.list.retain(|r| r.id < DIVERS || r.past.len() > 0);
        for r in self.list.iter_mut() {
            while r.past.len() > 2 && r.past[1].0 <= at {
                r.past.remove(0);
            }
            if r.past.last().map_or(false, |p| at - p.0 > GONE_AFTER) {
                r.past.clear();
            }
            let stand = match r.stand {
                Some(s) if s.how == ROLLS && r.id != drives && r.past.len() > 0 => Some(s),
                // (one who jumped is in the reports until he is down, and on foot from the next one on)
                None if r.id >= DIVERS && r.past.last().map_or(false, |p| at - p.0 <= DOWN_AFTER) => None,
                _ => continue,
            };
            let (s, a) = r.past[0];
            let (e, b) = r.past[1.min(r.past.len() - 1)];
            let t = if e > s { ((at - s) / (e - s)).max(0.0).min(1.0) } else { 1.0 };
            let place = |r: &Rolled| Seen { x: r.x, y: r.y, z: r.z, yaw: 0, speed: 0, aside: 0, state: 0 }.place();
            let (p, q) = (place(&a), place(&b));
            let u = if (p[0] - q[0]).abs() + (p[1] - q[1]).abs() > FAR { 1.0 } else { t };
            let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
            let turn = |a: f64, b: f64| wrapped(a + wrapped(b - a) * t);
            let heading = |r: &Rolled| (r.yaw as f64) * (TURN / 65536.0);
            let stand = match stand {
                Some(s) => s,
                None => {
                    let (c, d) = (fleetair::dive_told(&a), fleetair::dive_told(&b));
                    let part = |k: usize| c[k] + (d[k] - c[k]) * (t as f32);
                    let (x, y, z) = (mix(p[0], q[0], u), mix(p[1], q[1], u), mix(p[2], q[2], u));
                    self.falling.push(Falling { who: (r.id - DIVERS) as u16, x: x, y: y, z: z, yaw: turn(heading(&a), heading(&b)), tip: part(0), turn: part(1), open: part(2), brakes: part(3) });
                    continue;
                }
            };
            let flies = fleetair::is_aircraft(stand.home.kind);
            let wheel = |r: &Rolled| if flies { (r.wheel as f64) / 255.0 } else { ((r.wheel as f64) - 128.0) / 127.0 };
            let lost = if e > s { (pace(&a).abs() - pace(&b).abs()) * (STEPS as f64) / (e - s) } else { 0.0 };
            self.rolling.push(Rolling {
                id: r.id,
                kind: stand.home.kind,
                looks: [stand.style, stand.look, stand.paint],
                x: mix(p[0], q[0], u),
                y: mix(p[1], q[1], u),
                z: mix(p[2], q[2], u),
                angle: turn(heading(&a), heading(&b)),
                pitch: turn(small(a.pitch), small(b.pitch)),
                roll: turn(small(a.roll), small(b.roll)),
                steer: mix(wheel(&a), wheel(&b), t).max(-1.0),
                speed: mix(pace(&a), pace(&b), t),
                slows: stand.home.kind == CAR && lost > SLOWS,
                seats: r.seats.clone(),
            });
        }
    }
}
