// company - the other players, as a client draws them (docs/design/multiplayer.md): a moment ago, between two of the server's reports, so that a
// late report does not show. How long ago follows from how unevenly the reports come: a tenth of a second on a good line.

use fang::math::PI;

use crate::character::wrap_angle;
use crate::led::Shown;
use crate::walker::{Seen, BACK, STEPS};

const LEAST: f64 = 3.0; // steps in the past at least: one report late, and there are still two to go between
const MOST: f64 = 15.0;
const HELD: usize = 24; // reports of one player that are kept
const GONE_AFTER: f64 = 30.0; // steps without a word: out of sight

pub struct Fellow {
    pub who: u16,
    pub name: String,
    pub looks: Vec<u8>, // people.rs's Outfit::to_bytes
    past: Vec<(f64, Seen)>, // the step of the report, and where it was
    legs: f32,
}

pub struct Company {
    pub list: Vec<Fellow>,
    front: f64,  // the server's step now, as far as one can tell from here
    known: bool, // ... which one cannot before the first report
    uneven: f64, // how many steps later than the quickest ones reports have been coming
    at: f64,     // the step that is drawn
}

impl Company {
    pub fn new() -> Company {
        Company { list: Vec::new(), front: 0.0, known: false, uneven: 0.0, at: 0.0 }
    }

    pub fn came(&mut self, who: u16, name: String, looks: Vec<u8>) {
        for f in self.list.iter_mut() {
            if f.who == who {
                f.name = name;
                f.looks = looks;
                return;
            }
        }
        self.list.push(Fellow { who: who, name: name, looks: looks, past: Vec::new(), legs: 0.0 });
    }

    pub fn left(&mut self, who: u16) {
        self.list.retain(|f| f.who != who);
    }

    // A report of `step` has come.
    pub fn report(&mut self, step: u32) {
        let s = step as f64;
        if !self.known || (s - self.front).abs() > 90.0 {
            self.known = true;
            self.front = s;
            self.uneven = 0.0;
            self.at = s - LEAST;
        } else if s > self.front {
            self.front = s;
        } else {
            self.uneven = self.uneven.max(self.front - s);
            // (clocks do not run alike: slowly back, or the quickest report ever would count for good)
            self.front -= (self.front - s) * 0.01;
        }
    }

    // ... and says this of one of them.
    pub fn seen(&mut self, step: u32, who: u16, seen: Seen) {
        for f in self.list.iter_mut() {
            if f.who == who {
                if f.past.len() >= HELD {
                    f.past.remove(0);
                }
                let s = step as f64;
                match f.past.last() {
                    Some(p) if p.0 >= s => {}
                    _ => f.past.push((s, seen)),
                }
            }
        }
    }

    // The server's step that is drawn now; None before the first report.
    pub fn now(&self) -> Option<f64> {
        if self.known { Some(self.at) } else { None }
    }

    // How far in the past they are drawn, in seconds.
    pub fn ago(&self) -> f64 {
        (self.front - self.at) / (STEPS as f64)
    }

    pub fn advance(&mut self, dt: f32) {
        if !self.known {
            return;
        }
        let d = (dt as f64) * (STEPS as f64);
        self.front += d;
        self.uneven *= 1.0 - (dt as f64) * 0.05;
        // the time that is drawn never jumps: it goes a little faster or slower until it is where it should be
        let want = self.front - (LEAST + self.uneven).min(MOST);
        let next = self.at + d;
        let pull = (want - next).max(-0.15 * d).min(0.15 * d);
        self.at = if (want - next).abs() > 60.0 { want } else { next + pull };
        for f in self.list.iter_mut() {
            while f.past.len() > 2 && f.past[1].0 <= self.at {
                f.past.remove(0);
            }
            if let Some(p) = f.past.last() {
                if self.at - p.0 > GONE_AFTER {
                    f.past.clear();
                }
            }
        }
    }

    // Where player `i` of the list is drawn now; None: out of sight.
    pub fn shown(&mut self, i: usize, dt: f32) -> Option<Shown> {
        let at = self.at;
        let f = &mut self.list[i];
        let (a, b) = match f.past.len() {
            0 => return None,
            1 => (f.past[0], f.past[0]),
            _ => (f.past[0], f.past[1]),
        };
        let t = if b.0 > a.0 { ((at - a.0) / (b.0 - a.0)).max(0.0).min(1.0) } else { 1.0 };
        let (p, q) = (a.1.place(), b.1.place());
        let far = (p[0] - q[0]).abs() + (p[1] - q[1]).abs() > 300.0; // put elsewhere, not walked
        let u = if far { 1.0 } else { t };
        let mut place = [0.0; 3];
        for k in 0..3 {
            place[k] = p[k] + (q[k] - p[k]) * u;
        }
        let yaw = wrap_angle(a.1.heading() + wrap_angle(b.1.heading() - a.1.heading()) * (t as f32));
        let aside = wrap_angle(a.1.side() + wrap_angle(b.1.side() - a.1.side()) * (t as f32));
        let state = b.1.state as u16;
        // the legs are not sent: they follow the way it goes, as Character::step has them
        let want = if state & BACK != 0 { wrap_angle(aside + PI) } else { aside };
        f.legs += (want - f.legs) * (12.0 * dt).min(1.0);
        Some(Shown { at: place, yaw: yaw, speed: a.1.pace() + (b.1.pace() - a.1.pace()) * (t as f32), aside: aside, legs: f.legs, state: state })
    }
}
