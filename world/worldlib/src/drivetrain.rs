// drivetrain - the engine and gearbox a car would have, made up from its speed and the pedals: revs, gear, load, pops and tyre slip.
// It only reads the car (cardrive.rs has no engine in its rules and keeps none). Whatever shows or sounds an engine reads this one, so
// that a needle and a sound agree. After ZombieGame's motor-sim.js; the pause of the clutch at a change of gear is new.

#[derive(Clone, Copy)]
pub struct Rules {
    pub idle: f32,    // rpm
    pub redline: f32, // rpm
    pub up: f32,      // rpm at which it changes up,
    pub down: f32,    // and down
    pub tops: [f32; 4], // the share of the top speed at which each gear is at the red line
    pub launch: f32,  // rpm the pedal gives a car that stands
    pub rise: f32,    // rpm a second
    pub fall: f32,
    pub pop_from: f32, // rpm from which it pops when the throttle closes,
    pub pop_full: f32, // and at which it does so with all its might
}

const TOPS: [f32; 4] = [0.3, 0.52, 0.76, 1.0];
pub const CAR: Rules = Rules { idle: 750.0, redline: 5200.0, up: 4000.0, down: 1900.0, tops: TOPS, launch: 2200.0, rise: 5500.0, fall: 3500.0, pop_from: 2800.0, pop_full: 4600.0 };
pub const PICKUP: Rules = Rules { idle: 650.0, redline: 4600.0, up: 3500.0, down: 1700.0, tops: TOPS, launch: 1900.0, rise: 4500.0, fall: 3000.0, pop_from: 2600.0, pop_full: 4200.0 };

const LAUNCH_BELOW: f32 = 0.08; // of the top speed: the clutch slips
const LOAD_RATE: f32 = 8.0; // a second
const POP_LIFT: f32 = 0.2; // the throttle is closed below this,
const POP_LOAD: f32 = 0.6; // and was open above this
const POP_FADE: f32 = 0.9; // a second
const CLUTCH: f32 = 0.12; // seconds without drive at a change of gear
const SKID_BRAKE_FROM: f32 = 0.2; // shares of the top speed
const SKID_TURN_FROM: f32 = 0.55;
const SKID_SPAN: f32 = 0.3;
const SKID_RATE: f32 = 10.0;

#[derive(Clone, Copy)]
pub struct Drivetrain {
    pub rpm: f32,
    pub gear: usize, // 0 is the first
    pub load: f32,   // 0 to 1: how far the throttle is open
    pub pop: f32,    // 0 to 1: how hard the exhaust pops
    pub skid: f32,   // 0 to 1: how much the tyres slip
    clutch: f32,     // seconds until the drive is back
}

fn unit(v: f32) -> f32 {
    v.max(0.0).min(1.0)
}

fn toward(v: f32, to: f32, up: f32, down: f32) -> f32 {
    if v < to {
        to.min(v + up)
    } else {
        to.max(v - down)
    }
}

// rpm the wheels ask for in that gear
fn geared(share: f32, gear: usize, r: &Rules) -> f32 {
    r.idle + (r.redline - r.idle) * share / r.tops[gear]
}

impl Drivetrain {
    pub fn new(r: &Rules) -> Drivetrain {
        Drivetrain { rpm: r.idle, gear: 0, load: 0.0, pop: 0.0, skid: 0.0, clutch: 0.0 }
    }

    // One frame. `speed` and `top` in the same unit (backwards is less than 0), `throttle` and `steer` -1 to 1 as in cardrive.
    pub fn step(&mut self, r: &Rules, speed: f32, top: f32, throttle: f32, steer: f32, dt: f32) {
        let dt = dt.max(0.0).min(0.25);
        let throttle = throttle.max(-1.0).min(1.0);
        let share = (speed.abs() / top.max(1.0)).min(1.0);
        let along = if speed > 1.0 {
            throttle
        } else if speed < -1.0 {
            -throttle
        } else {
            throttle.abs()
        };
        let brake = unit(-along);

        let before = self.gear;
        if speed < -1.0 {
            self.gear = 0;
        } else if geared(share, self.gear, r) > r.up && self.gear + 1 < r.tops.len() {
            self.gear += 1;
        } else if geared(share, self.gear, r) < r.down && self.gear > 0 {
            self.gear -= 1;
        }
        self.clutch = (self.clutch - dt).max(0.0);
        if self.gear > before {
            self.clutch = CLUTCH;
        }
        let power = if self.clutch > 0.0 { 0.0 } else { unit(along) };

        let mut target = geared(share, self.gear, r).max(r.idle).min(r.redline);
        if share < LAUNCH_BELOW {
            target = target.max(r.idle + power * (r.launch - r.idle));
        }
        let quick = if self.clutch > 0.0 { 2.5 } else { 1.0 }; // the clutch pulls it to the new gear's revs
        self.rpm = toward(self.rpm, target, r.rise * dt, r.fall * quick * dt).max(r.idle).min(r.redline);

        // Pops: the throttle closes on an engine that was pulling hard at high revs; any throttle ends them.
        if power >= POP_LIFT {
            self.pop = 0.0;
        } else {
            let lift = if self.load > POP_LOAD && self.clutch == 0.0 { unit((self.rpm - r.pop_from) / (r.pop_full - r.pop_from)) } else { 0.0 };
            self.pop = unit(self.pop - POP_FADE * dt).max(lift);
        }
        self.load = unit(toward(self.load, power, LOAD_RATE * dt, LOAD_RATE * dt));

        let brake_slip = brake * unit((share - SKID_BRAKE_FROM) / SKID_SPAN);
        let turn_slip = steer.abs().min(1.0) * unit((share - SKID_TURN_FROM) / SKID_SPAN);
        self.skid = unit(toward(self.skid, brake_slip.max(turn_slip), SKID_RATE * dt, SKID_RATE * dt));
    }
}
