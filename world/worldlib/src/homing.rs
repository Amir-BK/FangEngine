// homing - when a vehicle that the player has left somewhere stands where the seed has it again, in the game for one (docs/design/vehicles.md, "Back
// again, and never stranded"): half an hour after it was left, once the player is far from both places. A shared world's server has its own rule
// (areas/src/resets.rt).

pub const AFTER: f64 = 1800.0; // seconds after somebody got out
pub const CLEAR: f64 = 12000.0; // game units (360 m): cars, bicycles and small boats are not drawn from farther
pub const CLEAR_LARGE: f64 = 50000.0; // and what is seen from farther: aircraft, the ferry
const LOOKS: f64 = 1.0; // seconds between two looks

// The time that runs for them, and when to look again.
#[derive(Clone, Copy)]
pub struct Clock {
    pub now: f64,
    next: f64,
}

impl Clock {
    pub fn new() -> Clock {
        Clock { now: 0.0, next: 0.0 }
    }

    // A frame has gone by. Is it time to look?
    pub fn tick(&mut self, dt: f32) -> bool {
        self.now += dt as f64;
        if self.now < self.next {
            return false;
        }
        self.next = self.now + LOOKS;
        true
    }

    // Was one that was left at that time left long enough ago?
    pub fn is_due(&self, at: f64) -> bool {
        self.now - at >= AFTER
    }
}

// Are two places so far apart that nobody at the one sees what happens at the other?
pub fn apart(a: (f64, f64), b: (f64, f64), clear: f64) -> bool {
    let (dx, dy) = (a.0 - b.0, a.1 - b.1);
    dx * dx + dy * dy > clear * clear
}
