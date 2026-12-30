// flock - client-side interpolation of server Tell::Fauna reports, mirroring throng.rs.

use fang::batch::{Batch, MAT_PLAIN};
use survival::fauna;

use crate::animal;
use crate::character::wrap_angle;
use crate::fauna_sim;
use crate::feet::{angle_of, lies_at, STEPS};
use crate::wildlife::Animal;

const HELD: usize = 24;
const FAR: f64 = 200.0;
const STAYS: f64 = 1.0e18;

#[derive(Clone, Copy)]
pub struct ToldBeast {
    pub id: u32,
    pub at: [u32; 3],
    pub turn: u8,
    pub kind: u8,
    pub state: u8,
    pub flags: u8,
}

#[derive(Clone, Copy)]
struct Past {
    step: f64,
    x: f64,
    y: f64,
    z: f64,
    yaw: f32,
    state: u8,
    flags: u8,
}

pub struct SyncedBeast {
    pub id: u32,
    pub kind: u8,
    pub here: bool,
    pub animal: Animal,
    pub state: u8,
    past: Vec<Past>,
    gone: f64,
}

pub struct Flock {
    pub list: Vec<SyncedBeast>,
    newest: f64,
}

impl Flock {
    pub fn new() -> Flock {
        Flock { list: Vec::new(), newest: -1.0 }
    }

    pub fn told(&mut self, step: u32, them: &[ToldBeast]) {
        let s = step as f64;
        if s <= self.newest {
            return;
        }
        self.newest = s;
        for t in them.iter() {
            let i = match self.list.binary_search_by(|o| o.id.cmp(&t.id)) {
                Ok(i) => i,
                Err(i) => {
                    let mut a = Animal::new(t.kind, 0.0, 0.0, 0.0, t.id);
                    a.id = t.id;
                    self.list.insert(i, SyncedBeast { id: t.id, kind: t.kind, here: false, animal: a, state: t.state, past: Vec::new(), gone: STAYS });
                    i
                }
            };
            let o = &mut self.list[i];
            if o.past.len() >= HELD {
                o.past.remove(0);
            }
            let p = lies_at(t.at);
            o.past.push(Past { step: s, x: p.0, y: p.1, z: p.2, yaw: angle_of((t.turn as u16) * 256), state: t.state, flags: t.flags });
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

    pub fn advance(&mut self, at: f64, dt: f32) {
        self.list.retain(|o| o.gone > at);
        for o in self.list.iter_mut() {
            while o.past.len() > 2 && o.past[1].step <= at {
                o.past.remove(0);
            }
            if o.past.is_empty() || o.past[0].step > at {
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
            o.state = b.state;
            let m = &mut o.animal;
            m.x = a.x + (b.x - a.x) * u;
            m.y = a.y + (b.y - a.y) * u;
            m.z = a.z + (b.z - a.z) * u;
            m.yaw = wrap_angle(a.yaw + wrap_angle(b.yaw - a.yaw) * (t as f32));
            m.stag = b.flags & 1 != 0;
            m.size = 0.95 + (((b.flags >> 1) & 7) as f32) / 7.0 * 0.1;
            let alt_a = ((a.flags >> 4) & 15) as f64 * 24.0;
            let alt_b = ((b.flags >> 4) & 15) as f64 * 24.0;
            m.altitude = alt_a + (alt_b - alt_a) * u;
            m.speed = if steps > 0.0 && way <= FAR && t < 1.0 { (way / steps) as f32 * (STEPS as f32) } else { 0.0 };
            m.hp = if b.state == fauna_sim::DEAD || b.state == fauna_sim::DRESSED { 0.0 } else { fauna::def(m.kind).hp };
            m.dressed = b.state == fauna_sim::DRESSED;
            m.alarm = if b.state == fauna_sim::RUN { 1.0 } else { 0.0 };
            m.graze = if b.state == fauna_sim::GRAZE { 1.0 } else { 0.0 };
            m.idle = wrap_angle(m.idle + dt * 1.5);
            if m.altitude > 1.0 {
                m.stride = wrap_angle(m.stride + dt * 10.0);
            } else if m.speed > 1.0 {
                m.stride = wrap_angle(m.stride + m.speed * dt * animal::pace(m));
            }
        }
    }

    pub fn draw(&self, ox: f64, oy: f64, out: &mut Batch) {
        out.mat = MAT_PLAIN;
        for o in self.list.iter() {
            if o.here && !(o.state == fauna_sim::DRESSED && o.kind == fauna::RABBIT) {
                animal::draw(out, &o.animal, ox, oy);
            }
        }
    }

    pub fn carcass_near(&self, px: f64, py: f64, pz: f64, fx: f64, fy: f64) -> Option<(u32, u8)> {
        let mut best: Option<(f64, u32, u8)> = None;
        for o in self.list.iter() {
            if !o.here || o.state != fauna_sim::DEAD || o.kind == fauna::CROW {
                continue;
            }
            let dx = o.animal.x - px;
            let dy = o.animal.y - py;
            if (o.animal.z - pz).abs() > 45.0 {
                continue;
            }
            let d = (dx * dx + dy * dy).sqrt();
            if d > 110.0 {
                continue;
            }
            let dot = if d > 1.0 { (dx * fx + dy * fy) / d } else { 1.0 };
            if dot < 0.25 && d > 42.0 {
                continue;
            }
            let score = d - dot * 25.0;
            if best.map_or(true, |b| score < b.0) {
                best = Some((score, o.id, o.kind));
            }
        }
        best.map(|b| (b.1, b.2))
    }
}
