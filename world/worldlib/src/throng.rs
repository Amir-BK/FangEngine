// throng - the zombies of a shared world, as a client has them (docs/design/multiplayer.md, "Slice 4"): the server says at every report where all of
// them are that are near, and here they are where they were a moment ago, between two reports, like the other players (company.rs, whose time it is).
// One that a report does not name is gone when that moment comes.

use crate::character::wrap_angle;
use crate::walker::{angle_of, lies_at, STEPS};

const HELD: usize = 24; // reports of one that are kept
const FAR: f64 = 200.0; // from one report to the next: put elsewhere, not walked
const STAYS: f64 = 1.0e18;

// What it does, as the server says it.
pub const STANDS: u8 = 0;
pub const STROLLS: u8 = 1;
pub const LOOKS: u8 = 2;
pub const SEES: u8 = 3; // it is after somebody whom it sees,
pub const HUNTS: u8 = 4; // or whom it has lost sight of
// (the stand-in for fights, standin.rs)
pub const WINDS: u8 = 5; // it draws back for a lunge,
pub const LUNGES: u8 = 6; // lunges,
pub const RESTS: u8 = 7; // gets its breath back;
pub const DOWN: u8 = 8; // or it has just been killed, and falls

// One of them in one report.
#[derive(Clone, Copy)]
pub struct Told {
    pub id: u32,
    pub at: [u32; 3], // 256ths of a game unit from -2^31, as walker::Seen has them
    pub turn: u8,     // 256ths of a turn
    pub kind: u8,
    pub state: u8,
}

#[derive(Clone, Copy)]
struct Past {
    step: f64,
    x: f64,
    y: f64,
    z: f64,
    yaw: f32,
    state: u8,
}

pub struct One {
    pub id: u32,
    pub kind: u8, // survival's foe.rs
    pub here: bool, // to be drawn; the rest says nothing before it is
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub speed: f32, // game units a second, as it is drawn
    pub state: u8,
    past: Vec<Past>,
    gone: f64, // the step of the first report without it
}

pub struct Throng {
    pub list: Vec<One>, // by id
    newest: f64,
}

impl Throng {
    pub fn new() -> Throng {
        Throng { list: Vec::new(), newest: -1.0 }
    }

    // The report of `step` names these.
    pub fn told(&mut self, step: u32, them: &[Told]) {
        let s = step as f64;
        if s <= self.newest {
            return;
        }
        self.newest = s;
        for t in them.iter() {
            let i = match self.list.binary_search_by(|o| o.id.cmp(&t.id)) {
                Ok(i) => i,
                Err(i) => {
                    self.list.insert(i, One { id: t.id, kind: t.kind, here: false, x: 0.0, y: 0.0, z: 0.0, yaw: 0.0, speed: 0.0, state: t.state, past: Vec::new(), gone: STAYS });
                    i
                }
            };
            let o = &mut self.list[i];
            if o.past.len() >= HELD {
                o.past.remove(0);
            }
            let p = lies_at(t.at);
            o.past.push(Past { step: s, x: p.0, y: p.1, z: p.2, yaw: angle_of((t.turn as u16) * 256), state: t.state });
            o.gone = STAYS;
        }
        for o in self.list.iter_mut() {
            let named = match o.past.last() {
                Some(p) => p.step >= s,
                None => false,
            };
            if !named && o.gone >= STAYS {
                o.gone = s;
            }
        }
    }

    // `at` is the step that is drawn now (Company::at).
    pub fn advance(&mut self, at: f64) {
        self.list.retain(|o| o.gone > at);
        for o in self.list.iter_mut() {
            while o.past.len() > 2 && o.past[1].step <= at {
                o.past.remove(0);
            }
            if o.past.len() == 0 || o.past[0].step > at {
                o.here = false;
                continue;
            }
            let a = o.past[0];
            let b = if o.past.len() > 1 { o.past[1] } else { a };
            let steps = b.step - a.step;
            let way = ((b.x - a.x) * (b.x - a.x) + (b.y - a.y) * (b.y - a.y)).sqrt();
            let t = if steps > 0.0 { ((at - a.step) / steps).max(0.0).min(1.0) } else { 1.0 };
            let u = if way > FAR { 1.0 } else { t };
            o.here = true;
            o.x = a.x + (b.x - a.x) * u;
            o.y = a.y + (b.y - a.y) * u;
            o.z = a.z + (b.z - a.z) * u;
            o.yaw = wrap_angle(a.yaw + wrap_angle(b.yaw - a.yaw) * (t as f32));
            o.speed = if steps > 0.0 && way <= FAR && t < 1.0 { (way / steps) as f32 * (STEPS as f32) } else { 0.0 };
            o.state = b.state;
        }
    }
}
