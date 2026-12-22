// clock - the hour of the day as game state, moved on by the steps' own dt (no real clock). One clock for the rules and the light:
// survival owns one (survive.rs) and worldvk's daylight follows it. The hours of the night are survival::night's.

use survival::night;

pub const START_HOUR: f64 = 8.0;
pub const DAY_MINUTES: f64 = 30.0; // how long a whole day takes, survival's default (FANG_DAY)

// What passing time brought.
#[derive(Clone, Copy, PartialEq)]
pub enum Turn {
    Nothing,
    Night,
    Dawn,
}

// two digits
fn two(n: u32) -> String {
    let mut t = String::new();
    if n < 10 {
        t.push('0');
    }
    t.push_str(&n.to_string());
    t
}

#[derive(Clone, Copy)]
pub struct Clock {
    pub hour: f64, // 0 to 24
    pub day: u32,  // the first is 1; it goes up at midnight
    pub passed: f64, // hours that have gone by in advance(); set() does not move it
    rate: f64,     // hours a second
}

impl Clock {
    pub fn new() -> Clock {
        Clock { hour: START_HOUR, day: 1, passed: 0.0, rate: 24.0 / (60.0 * DAY_MINUTES) }
    }

    // FANG_DAY: the minutes a day takes (nothing or less is ignored).
    pub fn set_day_minutes(&mut self, minutes: f64) {
        if minutes > 0.0 {
            self.rate = 24.0 / (60.0 * minutes);
        }
    }

    // FANG_TIME, the console's `time`: "HH:MM" or "HH". False if that is not a time. The day stays.
    pub fn set(&mut self, text: &str) -> bool {
        let mut hm = [0u32; 2];
        let mut n = 0;
        for part in text.trim().split(':') {
            if n >= 2 {
                return false;
            }
            match part.parse::<u32>() {
                Ok(x) => hm[n] = x,
                Err(_) => return false,
            }
            n += 1;
        }
        if hm[0] > 23 || hm[1] > 59 {
            return false;
        }
        self.hour = hm[0] as f64 + hm[1] as f64 / 60.0;
        true
    }

    pub fn advance(&mut self, dt: f64) -> Turn {
        let was = night::is_night(self.hour);
        self.hour += self.rate * dt;
        self.passed += self.rate * dt;
        while self.hour >= 24.0 {
            self.hour -= 24.0;
            self.day += 1;
        }
        let is = night::is_night(self.hour);
        if is && !was {
            Turn::Night
        } else if was && !is {
            Turn::Dawn
        } else {
            Turn::Nothing
        }
    }

    // The seconds of play until the clock next shows `hour` (a whole day if it shows it now).
    pub fn seconds_until(&self, hour: f64) -> f64 {
        let mut left = hour - self.hour;
        if left <= 0.0 {
            left += 24.0;
        }
        left / self.rate
    }

    pub fn is_night(&self) -> bool {
        night::is_night(self.hour)
    }

    // "08:00"
    pub fn label(&self) -> String {
        let minutes = ((self.hour * 60.0) as u32) % 1440;
        let mut text = two(minutes / 60);
        text.push(':');
        text.push_str(&two(minutes % 60));
        text
    }
}
