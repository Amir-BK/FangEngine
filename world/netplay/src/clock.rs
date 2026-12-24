// The time of a line that a frame loop drives. A game hands its frames on evened out, so that the picture does not shake, and the sum of that runs
// away from the clock by some percent when the frames are uneven. The server keeps to the clock: a player who goes faster fills his queue there.

use std::time::Instant;

const MOST_OWED: f32 = 0.25; // seconds; more than this is a stop, not a drift, and is not made up for
const PULL: f32 = 0.2; // of what is owed, each frame
const MOST_PULL: f32 = 0.5; // of the frame

pub struct Clock {
    last: Option<Instant>,
    owed: f32, // seconds that have gone by and were not counted (less than 0: counted too soon)
}

impl Clock {
    pub fn new() -> Clock {
        Clock { last: None, owed: 0.0 }
    }

    // Once a frame, of which the game says that it took `dt` seconds: how many it is to count for.
    pub fn frame(&mut self, dt: f32) -> f32 {
        let now = Instant::now();
        let real = match self.last {
            Some(t) => now.duration_since(t).as_secs_f32(),
            None => dt,
        };
        self.last = Some(now);
        self.count(real, dt)
    }

    fn count(&mut self, real: f32, dt: f32) -> f32 {
        self.owed += real - dt;
        if self.owed.abs() > MOST_OWED {
            self.owed = 0.0;
        }
        let more = (self.owed * PULL).max(-MOST_PULL * dt).min(MOST_PULL * dt);
        self.owed -= more;
        dt + more
    }
}
