// What the game would tell a motor, frame by frame at 60 a second: the scenarios a motor is heard in.

use worldlib::cardrive::{self, CarState};
use worldlib::drivetrain::{Drivetrain, Rules, CAR, PICKUP};
use worldgen::weather::blizzard_amount;
use worldgen::weather_sound::{wind_level, wind_pitch};

#[derive(Clone, Copy)]
pub struct Moment {
    pub rpm: f32,
    pub load: f32,
    pub pop: f32,
    pub speed: f32, // m/s: of the tyres, and of the air past the ears
    pub skid: f32,
    pub ground: (f32, f32, f32), // asphalt, sand, mud
    pub height: f32, // 0 to 1: how much wind there is
    pub shelter: f32,
    pub weather: Weather,
    pub river: (f32, f32, f32), // rapid, fall, wide
    pub radio: Radio,
    pub flap: f32, // how loose a parachute's cloth is
    pub pedal: f32, // turns of a bicycle's cranks a second
}

// What the radio tower's signal tells radio.patch.
#[derive(Clone, Copy)]
pub struct Radio {
    pub buzz: f32,
    pub key: f32,
    pub other: f32,
    pub clear: f32,
    pub noise: f32,
    pub full: f32,
}

const OFF: Radio = Radio { buzz: 0.0, key: 0.0, other: 0.0, clear: 1.0, noise: 0.0, full: 0.0 };

// What the weather tells rain.patch and gale.patch.
#[derive(Clone, Copy)]
pub struct Weather {
    pub rain: f32,
    pub storm: f32,
    pub cabin: f32,
    pub blow: f64, // the wind's strength with its gust
    pub snow: f64,
}

const FAIR: Weather = Weather { rain: 0.0, storm: 0.0, cabin: 0.0, blow: 0.0, snow: 0.0 };

const STILL: Moment = Moment { rpm: 0.0, load: 0.0, pop: 0.0, speed: 0.0, skid: 0.0, ground: (0.0, 0.0, 0.0), height: 0.0, shelter: 0.0, weather: FAIR, river: (0.0, 0.0, 0.0), radio: OFF, flap: 0.0, pedal: 0.0 };

impl Moment {
    // The value of a patch's input, by its name.
    pub fn of(&self, input: &str) -> Option<f32> {
        match input {
            "rpm" => Some(self.rpm),
            "load" => Some(self.load),
            "pop" => Some(self.pop),
            "speed" | "rush" => Some(self.speed),
            "flap" => Some(self.flap),
            "pedal" => Some(self.pedal),
            "skid" => Some(self.skid),
            "road" => Some(self.ground.0),
            "sand" => Some(self.ground.1),
            "mud" => Some(self.ground.2),
            "breeze" => Some(0.2 + 0.5 * self.height),
            "leaves" => Some(0.7 * (1.0 - self.height)),
            "shelter" | "house" => Some(self.shelter),
            "rain" => Some(self.weather.rain),
            "storm" => Some(self.weather.storm),
            "cabin" => Some(self.weather.cabin),
            "rapid" => Some(self.river.0),
            "fall" => Some(self.river.1),
            "wide" => Some(self.river.2),
            "ground" => Some(1.0),
            "wind" => Some(wind_level(self.weather.blow, self.weather.snow) as f32),
            "pitch" => Some(wind_pitch(self.weather.blow, self.weather.snow) as f32),
            "driven" => Some(blizzard_amount(self.weather.snow, self.weather.blow) as f32),
            "buzz" => Some(self.radio.buzz),
            "key" => Some(self.radio.key),
            "other" => Some(self.radio.other),
            "clear" => Some(self.radio.clear),
            "static" => Some(self.radio.noise),
            "full" => Some(self.radio.full),
            _ => None,
        }
    }
}

pub const NAMES: &str = "idle, sweep, drive (car and pickup), flight (aeroplane), road, grass, sand, mud (tyres), air (wind), shower (rain), river (river), gusts, blizzard (gale), signal (radio), jump (flutter), ride (bicycle), or a steady RPM@LOAD such as 3000@1";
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
            out.push(Moment { rpm: d.rpm, load: d.load, pop: d.pop, ..STILL });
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
            out.push(Moment { rpm: 700.0 + 1500.0 * power, load: power, pop: 0.0, ..STILL });
        }
    }
    out
}

// Rolling: up to 18 m/s, on at it, a slide with the wheels locked, and standing.
fn roll(ground: (f32, f32, f32)) -> Vec<Moment> {
    let mut out: Vec<Moment> = Vec::new();
    for i in 0..frames(11.0) {
        let t = (i as f32) * FRAME;
        let speed = if t < 4.0 { 4.5 * t } else if t < 8.0 { 18.0 } else { (18.0 - 9.0 * (t - 8.0)).max(0.0) };
        let skid = if t > 8.0 && speed > 0.0 { 1.0 } else { 0.0 };
        out.push(Moment { speed: speed, skid: skid, ground: ground, ..STILL });
    }
    out
}

// On foot, up to height and speed, down again, and into a house.
fn air() -> Vec<Moment> {
    let mut out: Vec<Moment> = Vec::new();
    for i in 0..frames(24.0) {
        let t = (i as f32) * FRAME;
        let up = ((t - 8.0) / 5.0).max(0.0).min(1.0) - ((t - 15.0) / 3.0).max(0.0).min(1.0);
        out.push(Moment { speed: 55.0 * up, height: up, shelter: if t > 21.0 { 1.0 } else { 0.0 }, ..STILL });
    }
    out
}

// Three seconds each: a drizzle, rain, a downpour, a thunderstorm, that in a house, and in a car.
fn shower() -> Vec<Moment> {
    let mut out: Vec<Moment> = Vec::new();
    for i in 0..frames(18.0) {
        let part = i / frames(3.0);
        let rain = [0.15f32, 0.5, 1.0, 1.0, 1.0, 1.0][part];
        let w = Weather { rain: rain, storm: if part > 2 { 1.0 } else { 0.0 }, cabin: if part == 5 { 1.0 } else { 0.0 }, ..FAIR };
        out.push(Moment { shelter: if part == 4 { 1.0 } else { 0.0 }, weather: w, ..STILL });
    }
    out
}

// Three seconds each: a brook, a rapid, a wide river's rapid, and falls of 2, 4 and 6 metres.
fn river() -> Vec<Moment> {
    let mut out: Vec<Moment> = Vec::new();
    for i in 0..frames(18.0) {
        let river = [(0.0f32, 0.0f32, 0.0f32), (0.6, 0.0, 0.0), (1.0, 0.0, 1.0), (0.4, 0.33, 0.0), (0.6, 0.66, 0.4), (0.8, 1.0, 1.0)][i / frames(3.0)];
        out.push(Moment { river: river, ..STILL });
    }
    out
}

// Two seconds each: a breeze, and the wind stronger and stronger; then a gust of the full 0.35 in a wind of 0.6. `snow`: in a snow spell.
fn gusts(snow: f64) -> Vec<Moment> {
    let mut out: Vec<Moment> = Vec::new();
    for i in 0..frames(18.0) {
        let t = (i as f64) / 60.0;
        let steady = [0.3f64, 0.45, 0.6, 0.75, 0.9, 1.0, 0.6, 0.6, 0.6][i / frames(2.0)];
        let u = ((t - 14.0) / 3.0).max(0.0).min(1.0);
        out.push(Moment { weather: Weather { blow: steady + 0.35 * 4.0 * u * (1.0 - u), snow: snow, ..FAIR }, ..STILL });
    }
    out
}

// The radio: the hum, the hum at full power, Morse, then in a car ever farther from the tower down to noise alone.
fn signal() -> Vec<Moment> {
    let mut out: Vec<Moment> = Vec::new();
    for i in 0..frames(25.0) {
        let t = (i as f32) * FRAME;
        let mut r = OFF;
        let beat = t - (t / 2.5).floor() * 2.5 < 1.2;
        if t < 10.0 {
            r.buzz = if beat { 1.0 } else { 0.0 };
            r.full = if t >= 5.0 { 1.0 } else { 0.0 };
        } else {
            r.key = if (i / 6) % 4 != 3 { 1.0 } else { 0.0 };
            r.other = if t >= 13.0 && t < 15.0 { 1.0 } else { 0.0 };
            if t >= 15.0 {
                r.noise = 1.0;
                r.clear = (1.0 - (t - 15.0) / 8.0).max(0.0);
            }
        }
        out.push(Moment { radio: r, ..STILL });
    }
    out
}

// A jump: faster and faster for six seconds, the canopy fills, and the glide.
fn jump() -> Vec<Moment> {
    let mut out: Vec<Moment> = Vec::new();
    for i in 0..frames(14.0) {
        let t = (i as f32) * FRAME;
        let fill = ((t - 6.0) / 2.4).max(0.0).min(1.0);
        let speed = if t < 6.0 { 9.0 * t } else { 54.0 - (54.0 - 11.5) * fill };
        let flap = if t < 6.0 { 0.0 } else if fill < 1.0 { 1.0 } else { 0.18 };
        out.push(Moment { speed: speed, flap: flap, height: 1.0, ..STILL });
    }
    out
}

// On a bicycle: up to cruising speed, on at it, the feet rest and it rolls on and slows, pedalled hard, and standing.
fn ride() -> Vec<Moment> {
    let mut out: Vec<Moment> = Vec::new();
    for i in 0..frames(18.0) {
        let t = (i as f32) * FRAME;
        let (speed, pedals) = if t < 4.0 {
            (1.625 * t, true)
        } else if t < 8.0 {
            (6.5, true)
        } else if t < 12.0 {
            (6.5 - 0.75 * (t - 8.0), false)
        } else if t < 16.0 {
            (3.5 + 1.5 * (t - 12.0), true)
        } else {
            ((9.5 - 9.5 * (t - 16.0)).max(0.0), false)
        };
        out.push(Moment { speed: speed, pedal: if pedals { speed / 5.55 } else { 0.0 }, ground: (1.0, 0.0, 0.0), ..STILL });
    }
    out
}

pub fn play(name: &str, preset: &str) -> Option<Vec<Moment>> {
    let r = rules(preset);
    let mut out: Vec<Moment> = Vec::new();
    match name {
        "idle" => {
            for _ in 0..frames(6.0) {
                out.push(Moment { rpm: r.idle, load: 0.0, pop: 0.0, ..STILL });
            }
        }
        "sweep" => {
            // up at full throttle, then the throttle closes and it runs down
            let n = frames(6.0);
            for i in 0..n {
                let t = (i as f32) / (n as f32);
                out.push(Moment { rpm: r.idle + (r.redline - r.idle) * t, load: 1.0, pop: 0.0, ..STILL });
            }
            let n = frames(3.0);
            for i in 0..n {
                let t = (i as f32) / (n as f32);
                out.push(Moment { rpm: r.redline + (r.idle - r.redline) * t, load: 0.0, pop: (1.0 - 1.5 * t).max(0.0), ..STILL });
            }
        }
        // a gentle start through the gears, off the pedal; then the pedal flat as a player holds it, and the brake
        "drive" => return Some(drive(&r, &[(1.5, 0.0), (6.0, 0.3), (2.5, 0.0), (3.0, 1.0), (1.0, 0.0), (0.4, -1.0), (1.8, 0.0)])),
        "flight" => return Some(flight(&[(3.0, 0.0), (6.0, 1.0), (4.0, 0.5), (4.0, 0.0)])),
        "road" => return Some(roll((1.0, 0.0, 0.0))),
        "grass" => return Some(roll((0.0, 0.0, 0.0))),
        "sand" => return Some(roll((0.0, 1.0, 0.0))),
        "mud" => return Some(roll((0.0, 0.0, 1.0))),
        "air" => return Some(air()),
        "jump" => return Some(jump()),
        "ride" => return Some(ride()),
        "shower" => return Some(shower()),
        "river" => return Some(river()),
        "gusts" => return Some(gusts(0.0)),
        "blizzard" => return Some(gusts(1.0)),
        "signal" => return Some(signal()),
        _ => {
            let at = name.find('@')?;
            match (name[..at].parse::<f32>(), name[at + 1..].parse::<f32>()) {
                (Ok(rpm), Ok(load)) => {
                    for _ in 0..frames(6.0) {
                        out.push(Moment { rpm: rpm, load: load, pop: 0.0, ..STILL });
                    }
                }
                _ => return None,
            }
        }
    }
    Some(out)
}
