// skies - the weather as the game has it (docs/design/weather.md): which spell it is now, the wind, how wet the ground is, how much snow lies and
// where lightning strikes. The rules are worldgen's (weather.rs, exact ports); here is their state, moved on by the steps' own dt and nothing
// else, so that a run is a function of its input. Nobody who draws is known here: worldvk's weather.rs reads it. Off (Game::skies is None) unless
// a host asks for it: worldvk does, but for its plain checks. In a shared world its clock is the server's (keep_to), so everybody has the same.

use worldgen::colour::snow_of;
use worldgen::hash::Seed;
use worldgen::weather::{self, Strike, Timeline, Weather, Wind, Winds};
use worldgen::weather_sound as heard;

const EASE: f64 = 8.0; // seconds that a change by hand takes; the spells' own changes are slower than that and pass unchanged
const STORM_MIN: f64 = 0.6; // lightning from this much of a storm on (lightning-view.js)
const SEARCH: f64 = 6000.0; // and from so far round the camera, game units
const JUMP: f64 = 1.5; // a longer step than this strikes nothing
const SETTLED: f64 = 3600.0; // so much of the past decides how wet the ground is and how much snow lies when one comes into the middle of it
const ASTRAY: f64 = 20.0; // seconds off the server's clock from which it is not caught up with but set
const CATCH_UP: f64 = 1.0; // of what it is off, in a second
const HELD_COVER: f64 = 0.8; // the snow that lies when a run starts in a snow spell (a blizzard: all of it)

// The last strike that was let through (at most three spikes a second are: weather.rs SAFE_GAP_MS).
#[derive(Clone, Copy)]
pub struct Bolt {
    pub strike: Strike,
    pub from: (f64, f64), // where the camera was
    pub bright: f64,      // by its distance and its power, 0 to 1
}

// A thunder on its way or ringing. Every strike has one, also one whose flash was not let through, as in the original.
#[derive(Clone, Copy)]
pub struct Clap {
    pub strike: Strike,
    pub from: (f64, f64), // where the camera was
    pub away: f64,        // game units from there to the strike
    pub due: f64,         // when it is heard, in Skies::time
    pub level: f64,       // 0 to 1
    pub quiet: bool,      // left out: louder ones ring
}

pub struct Skies {
    pub time: f64,         // seconds of weather gone by
    pub held: Option<u8>,  // a spell set by hand (weather::CLEAR ...); None: the seed's own
    pub misty: bool,       // mist by hand (`weather mist`), whatever the hour; no spell of the rules
    pub now: Weather,      // what the rules say
    pub rain: f64,         // how hard it rains and snows and how much of a storm it is, 0 to 1, eased
    pub snow: f64,
    pub storm: f64,
    pub wind: Wind,        // eased too; without the gust of the moment
    pub blow: f64,         // its strength with that gust
    pub cover: f64,        // snow on the ground, 0 to 1
    pub wet: f64,          // wet ground, 0 to 1
    pub bolt: Option<Bolt>,
    pub claps: Vec<Clap>,  // the thunders of the last seconds, oldest first
    off: f64, // seconds that the server's clock is ahead of `time`; 0 in a world of one's own
    seed: Seed,
    line: Timeline,
    winds: Winds,
    last_spike: f64, // when the last flash had its last spike, seconds
    strikes: Vec<Strike>,
}

fn towards(v: f64, to: f64, step: f64) -> f64 {
    if v < to { (v + step).min(to) } else { (v - step).max(to) }
}

impl Skies {
    pub fn new(seed: &Seed) -> Skies {
        let now = weather::forced(weather::CLEAR);
        let winds = Winds::new(seed);
        let wind = winds.at(0.0, &now);
        Skies {
            time: 0.0,
            held: None,
            misty: false,
            now: now,
            rain: 0.0,
            snow: 0.0,
            storm: 0.0,
            wind: wind,
            blow: wind.strength,
            cover: 0.0,
            wet: 0.0,
            bolt: None,
            claps: Vec::new(),
            off: 0.0,
            seed: *seed,
            line: Timeline::new(seed),
            winds: winds,
            last_spike: -1.0e9,
            strikes: Vec::new(),
        }
    }

    // The seed's own weather from the second `to` on, with the ground as the last hour has left it.
    pub fn at(seed: &Seed, to: f64) -> Skies {
        let mut s = Skies::new(seed);
        s.time = (to - SETTLED).max(0.0);
        while s.time < to {
            let dt = (to - s.time).min(1.0);
            s.step(dt.max(1.0e-3), 0.0, 0.0);
        }
        s.bolt = None;
        s.claps.clear();
        s
    }

    // The server's clock says `to` seconds now: a little off is caught up with in the steps that come, more is set.
    pub fn keep_to(&mut self, to: f64) {
        if (to - self.time).abs() > ASTRAY {
            let seed = self.seed;
            *self = Skies::at(&seed, to);
        }
        self.off = to - self.time;
    }

    // FANG_WEATHER: `auto`, `auto:SECONDS` (the seed's weather from that moment on) or a spell's name, which a run then starts in the middle of.
    pub fn start(seed: &Seed, text: &str) -> Option<Skies> {
        let mut s = Skies::new(seed);
        let t = text.trim();
        if t == "auto" || (t == "mist" && s.set(t)) {
            return Some(s);
        }
        if t.len() > 5 && &t[..5] == "auto:" {
            let to = match t[5..].parse::<f64>() {
                Ok(x) if x >= 0.0 && x < 1.0e7 => x,
                _ => return None,
            };
            return Some(Skies::at(seed, to));
        }
        let spell = weather::spell_named(t)?;
        s.held = Some(spell);
        s.now = weather::forced(spell);
        s.settle();
        s.wind = s.winds.at(0.0, &s.now);
        s.wet = s.rain;
        s.cover = if spell == weather::BLIZZARD { 1.0 } else if s.now.snowing { HELD_COVER } else { 0.0 };
        Some(s)
    }

    // The console: `auto` or a spell. False if it is neither.
    pub fn set(&mut self, word: &str) -> bool {
        if word == "mist" {
            self.held = Some(weather::CLEAR);
            self.misty = true;
            return true;
        }
        if word == "auto" {
            self.held = None;
            self.misty = false;
            return true;
        }
        match weather::spell_named(word) {
            Some(k) => {
                self.held = Some(k);
                self.misty = false;
                true
            }
            None => false,
        }
    }

    pub fn word(&self) -> &'static str {
        weather::WORDS[self.now.spell as usize]
    }

    // How cold the air is at this height (game units), as far as breath shows it: 0 mild .. 1 freezing. It is cold while it snows and as long as snow lies, and
    // always up where the summits are white (worldgen's colour.rs). Neither the hour nor rain makes it cold.
    pub fn chill(&self, height: f64) -> f64 {
        let s = snow_of(&self.seed);
        let up = ((height - (s.line - s.fade)) / s.fade).max(0.0).min(1.0);
        // (a thin rest of snow in the thaw is no frost any more)
        let lies = (self.cover * 2.0).min(1.0);
        (self.snow * 4.0).min(1.0).max(lies).max(up)
    }

    // The seed the weather belongs to is not this one any more.
    pub fn of_another(&self, seed: &Seed) -> bool {
        self.seed.sh != seed.sh
    }

    fn settle(&mut self) {
        self.rain = if self.now.raining { self.now.intensity } else { 0.0 };
        self.snow = if self.now.snowing { self.now.intensity } else { 0.0 };
        self.storm = self.now.storm;
    }

    // One step; (x, y) is the camera, game units.
    pub fn step(&mut self, dt: f64, x: f64, y: f64) {
        if dt <= 0.0 {
            return;
        }
        let was = self.time;
        // (never back: a strike would come twice)
        let dt = (dt * (1.0 + (CATCH_UP * self.off).max(-0.5).min(0.5))).max(1.0e-6);
        self.time += dt;
        self.now = match self.held {
            Some(k) => weather::forced(k),
            None => self.line.at(self.time),
        };
        let part = dt / EASE;
        self.rain = towards(self.rain, if self.now.raining { self.now.intensity } else { 0.0 }, part);
        self.snow = towards(self.snow, if self.now.snowing { self.now.intensity } else { 0.0 }, part);
        self.storm = towards(self.storm, self.now.storm, part);
        let w = self.winds.at(self.time, &self.now);
        self.wind = Wind { dir: w.dir, strength: towards(self.wind.strength, w.strength, part), gust: towards(self.wind.gust, w.gust, part) };
        self.blow = self.wind.strength + weather::gust_lift(weather::gust_at(self.time, &self.seed), self.wind.gust);
        self.cover = weather::step_cover(self.cover, &self.now, dt);
        let feed = (if self.now.raining { self.now.intensity } else { 0.0 }).max(weather::thaw_intensity(self.cover, self.now.snowing));
        self.wet = weather::wetness(self.wet, feed, dt);
        let now = self.time;
        self.claps.retain(|c| now < c.due + heard::rumble_seconds(c.away) + 1.0);
        if self.storm > STORM_MIN && dt < JUMP {
            weather::strikes_in(was, self.time, &self.seed, x, y, SEARCH, &mut self.strikes);
            for i in 0..self.strikes.len() {
                let s = self.strikes[i];
                self.thunder(s, x, y);
                if s.t < self.last_spike + weather::SAFE_GAP_MS * 0.001 {
                    continue; // too soon after the last flash
                }
                self.last_spike = s.t + weather::last_spike_ms(s.spikes) * 0.001;
                let d = ((s.x - x) * (s.x - x) + (s.y - y) * (s.y - y)).sqrt();
                self.bolt = Some(Bolt { strike: s, from: (x, y), bright: weather::strike_brightness(d) * s.power });
            }
        }
    }

    // The thunder of a strike sets out. At most three ring at once: of four the quietest is left out (chooseSlot of the original).
    fn thunder(&mut self, s: Strike, x: f64, y: f64) {
        let away = ((s.x - x) * (s.x - x) + (s.y - y) * (s.y - y)).sqrt();
        let mut c = Clap { strike: s, from: (x, y), away: away, due: s.t + heard::thunder_delay(away), level: heard::thunder_level(away, s.power), quiet: false };
        let mut ringing = 0;
        let mut least = 0;
        for i in 0..self.claps.len() {
            if self.claps[i].quiet {
                continue;
            }
            if ringing == 0 || self.claps[i].level < self.claps[least].level {
                least = i;
            }
            ringing += 1;
        }
        if ringing >= heard::MAX_THUNDERS {
            if c.level <= self.claps[least].level {
                c.quiet = true;
            } else {
                self.claps[least].quiet = true;
            }
        }
        self.claps.push(c);
    }

    // How bright the sky is from the last strike now, 0 to 1, and how long ago that was, ms. `gentle`: one slow weak glow and no spikes.
    pub fn flash(&self, gentle: bool) -> (f64, f64) {
        match &self.bolt {
            Some(b) => {
                let age = (self.time - b.strike.t) * 1000.0;
                let level = if !gentle {
                    weather::flash_envelope(age, b.strike.spikes)
                } else if age > 0.0 && age < 600.0 {
                    let u = age / 300.0 - 1.0;
                    0.4 * (1.0 - u * u) * (1.0 - u * u)
                } else {
                    0.0
                };
                (level * b.bright, age)
            }
            None => (0.0, 1.0e9),
        }
    }

    // How far zombies see and hear in this rain, as shares of what they do in dry weather (weather.js).
    pub fn senses(&self) -> (f64, f64) {
        (self.now.sight, self.now.hearing)
    }
}
