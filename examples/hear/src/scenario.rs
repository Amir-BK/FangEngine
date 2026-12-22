// What the game would tell a motor, frame by frame at 60 a second: the scenarios a motor is heard in.

use worldlib::cardrive::{self, CarState};
use worldlib::drivetrain::{Drivetrain, Rules, CAR, PICKUP};

#[derive(Clone, Copy)]
pub struct Moment {
    pub rpm: f32,
    pub load: f32,
    pub pop: f32,
}

pub const NAMES: &str = "idle, sweep, drive (car and pickup), flight (aeroplane), or a steady RPM@LOAD such as 3000@1";
const FRAME: f32 = 1.0 / 60.0;

fn frames(seconds: f32) -> usize {
    (seconds * 60.0 + 0.5) as usize
}

fn rules(preset: &str) -> Rules {
    let mut r = if preset == "pickup" { PICKUP } else { CAR };
    if preset == "aeroplane" {
        r.idle = 700.0;
        r.redline = 2200.0;
    }
    r
}

// The real car of the game under these pedals: (seconds, throttle).
fn drive(r: &Rules, pedals: &[(f32, f32)]) -> Vec<Moment> {
    let mut car = CarState::at(0.0, 0.0, 0.0);
    let mut d = Drivetrain::new(r);
    let mut out: Vec<Moment> = Vec::new();
    for p in pedals {
        for _ in 0..frames(p.0) {
            car = cardrive::step_free(&car, p.1 as f64, 0.0, 1.0 / 60.0);
            d.step(r, car.speed as f32, cardrive::MAX_SPEED as f32, p.1, 0.0, FRAME);
            out.push(Moment { rpm: d.rpm, load: d.load, pop: d.pop });
        }
    }
    out
}

fn toward(v: f32, to: f32, by: f32) -> f32 {
    if v < to {
        to.min(v + by)
    } else {
        to.max(v - by)
    }
}

// The aeroplane's engine as flightlib has it: rpm = 700 + 1500 * power, and power follows the lever in 0.7 s. (seconds, lever).
fn flight(levers: &[(f32, f32)]) -> Vec<Moment> {
    let mut lever = 0.0f32;
    let mut power = 0.05f32;
    let mut out: Vec<Moment> = Vec::new();
    for l in levers {
        for _ in 0..frames(l.0) {
            lever = toward(lever, l.1, 0.9 * FRAME);
            power = toward(power, 0.05 + 0.95 * lever, FRAME / 0.7);
            out.push(Moment { rpm: 700.0 + 1500.0 * power, load: power, pop: 0.0 });
        }
    }
    out
}

pub fn play(name: &str, preset: &str) -> Option<Vec<Moment>> {
    let r = rules(preset);
    let mut out: Vec<Moment> = Vec::new();
    match name {
        "idle" => {
            for _ in 0..frames(6.0) {
                out.push(Moment { rpm: r.idle, load: 0.0, pop: 0.0 });
            }
        }
        "sweep" => {
            // up at full throttle, then the throttle closes and it runs down
            let n = frames(6.0);
            for i in 0..n {
                let t = (i as f32) / (n as f32);
                out.push(Moment { rpm: r.idle + (r.redline - r.idle) * t, load: 1.0, pop: 0.0 });
            }
            let n = frames(3.0);
            for i in 0..n {
                let t = (i as f32) / (n as f32);
                out.push(Moment { rpm: r.redline + (r.idle - r.redline) * t, load: 0.0, pop: (1.0 - 1.5 * t).max(0.0) });
            }
        }
        // a gentle start through the gears, off the pedal; then the pedal flat as a player holds it, and the brake
        "drive" => return Some(drive(&r, &[(1.5, 0.0), (6.0, 0.3), (2.5, 0.0), (3.0, 1.0), (1.0, 0.0), (0.4, -1.0), (1.8, 0.0)])),
        "flight" => return Some(flight(&[(3.0, 0.0), (6.0, 1.0), (4.0, 0.5), (4.0, 0.0)])),
        _ => {
            let at = name.find('@')?;
            match (name[..at].parse::<f32>(), name[at + 1..].parse::<f32>()) {
                (Ok(rpm), Ok(load)) => {
                    for _ in 0..frames(6.0) {
                        out.push(Moment { rpm: rpm, load: load, pop: 0.0 });
                    }
                }
                _ => return None,
            }
        }
    }
    Some(out)
}
