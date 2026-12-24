// worldgen::weather - ZombieGame's weather rules: weather.js (the seeded spells, the forced spells, the cover, the wind), public/engine/weather/
// wetness.js, hash.js and weather-events.js (the wetness, the gusts and the lightning strikes), storm-look.js, snow-look.js and wind-look.js
// (the look numbers that are pure functions of those). Pure: a function of the seed and of seconds, no state of the game. f64 in the
// JavaScript's operation order, so the numbers agree with the original to ~1e-15 (tools/golden/weather.mjs compares them).
// Not ported: the config (only the defaults), the look overrides, reduce-flashes (the flash is always the spiky one), and the JS guards
// for NaN and undefined. Math.sin is water::sin64; exp and ln are the series below (the 1.43 power of stormDim is exp(1.43 ln x)).

use crate::hash::Seed;
use crate::rng::Mulberry;
use crate::water::sin64;

const PI: f64 = 3.141592653589793;
const LN2: f64 = 0.6931471805599453;

// The six spells, by the original's names (weatherAt's `spell`).
pub const CLEAR: u8 = 0;
pub const WINDY: u8 = 1;
pub const RAIN: u8 = 2;
pub const STORM: u8 = 3;
pub const SNOW: u8 = 4;
pub const BLIZZARD: u8 = 5;
pub const WORDS: [&str; 6] = ["clear", "windy", "rain", "storm", "snow", "blizzard"];

pub fn spell_named(word: &str) -> Option<u8> {
    for i in 0..6 {
        if WORDS[i] == word {
            return Some(i as u8);
        }
    }
    None
}

// One wind pull: `strength` and `gust` of the spell (windValues), `blend` how far it takes the wind (0..1).
#[derive(Clone, Copy, PartialEq)]
pub struct Pull {
    pub strength: f64,
    pub gust: f64,
    pub blend: f64,
}

// What the weather is at one time: the weatherAt / forcedWeather result. `raining` and `snowing` are kind 'rain' and 'snow'
// (both false: 'clear', which is also a rain spell's first instant, when its intensity is 0). `pulls` is the `wind` list.
#[derive(Clone, Copy, PartialEq)]
pub struct Weather {
    pub spell: u8,
    pub raining: bool,
    pub snowing: bool,
    pub intensity: f64,
    pub storm: f64,
    pub sight: f64,
    pub hearing: f64,
    pub pulls: [Pull; 2],
    pub pull_count: usize,
}

fn clamp01(x: f64) -> f64 {
    x.min(1.0).max(0.0)
}

// smooth(x) of weather.js and storm-look.js: a smoothstep on the clamped x.
fn smooth(x: f64) -> f64 {
    let x = clamp01(x);
    x * x * (3.0 - 2.0 * x)
}

// windValues of weather.js: the strength and gust of each spell.
fn wind_values(spell: u8) -> [f64; 2] {
    if spell == WINDY {
        return [0.7, 0.6];
    }
    if spell == RAIN {
        return [0.5, 0.25];
    }
    if spell == STORM {
        return [0.9, 0.9];
    }
    if spell == SNOW {
        return [0.25, 0.1];
    }
    [1.0, 0.7]
}

fn pull(spell: u8, blend: f64) -> Pull {
    let v = wind_values(spell);
    Pull { strength: v[0], gust: v[1], blend: blend }
}

fn no_pull() -> Pull {
    Pull { strength: 0.0, gust: 0.0, blend: 0.0 }
}

// A byte string for the keys the game hashes (JSON.stringify output and `${...}` text): no heap, ASCII, at most 160 bytes.
#[derive(Clone, Copy)]
struct Text {
    b: [u8; 160],
    n: usize,
}

impl Text {
    fn new() -> Text {
        Text { b: [0u8; 160], n: 0 }
    }
    fn byte(&mut self, c: u8) {
        if self.n < 160 {
            self.b[self.n] = c;
            self.n += 1;
        }
    }
    fn text(&mut self, s: &str) {
        let t = s.as_bytes();
        for i in 0..t.len() {
            self.byte(t[i]);
        }
    }
    // the seed's name, as is (the `${seed}` of the keys)
    fn seed(&mut self, s: &Seed) {
        for i in 0..s.len {
            self.byte(s.name[i]);
        }
    }
    // the seed's name inside a JSON string: "name"
    fn json_seed(&mut self, s: &Seed) {
        self.byte(34);
        self.seed(s);
        self.byte(34);
    }
    // decimal digits of v, with a minus sign (String(v) for the integers the keys hold)
    fn int(&mut self, v: i64) {
        let mut u: u64 = if v < 0 { (0 - (v + 1)) as u64 + 1 } else { v as u64 };
        if v < 0 {
            self.byte(45);
        }
        let mut d = [0u8; 20];
        let mut n = 0usize;
        loop {
            d[n] = (u % 10) as u8;
            n += 1;
            u = u / 10;
            if u == 0 {
                break;
            }
        }
        while n > 0 {
            n -= 1;
            self.byte(48 + d[n]);
        }
    }
    // Mulberry's seed: FNV-1a of the bytes (seededRandom of seeded-random.js)
    fn fnv(&self) -> u32 {
        let mut h: u32 = 2166136261;
        for i in 0..self.n {
            h = (h ^ (self.b[i] as u32)).wrapping_mul(16777619);
        }
        h
    }
    // hash32 of hash.js: FNV-1a with a final mix, over the bytes of the text, as a number in [0, 1)
    fn hash32(&self) -> u32 {
        hash_bytes(&self.b, self.n)
    }
}

fn mix_final(h0: u32) -> u32 {
    let mut h = h0;
    h ^= h >> 16;
    h = h.wrapping_mul(0x85ebca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2ae35);
    h ^= h >> 16;
    h
}

fn hash_bytes(b: &[u8; 160], n: usize) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for i in 0..n {
        h ^= b[i] as u32;
        h = h.wrapping_mul(0x01000193);
    }
    mix_final(h)
}

// hash32(text) of hash.js, for any ASCII text.
pub fn hash32(text: &str) -> u32 {
    let t = text.as_bytes();
    let mut h: u32 = 0x811c9dc5;
    for i in 0..t.len() {
        h ^= t[i] as u32;
        h = h.wrapping_mul(0x01000193);
    }
    mix_final(h)
}

// unitHash(key, field) of weather-events.js: hash32(`${key}|${field}`) / 2^32.
fn unit_hash(key: &Text, field: &str) -> f64 {
    let mut k = *key;
    k.byte(124);
    k.text(field);
    (k.hash32() as f64) / 4294967296.0
}

// exp(x) by range reduction (x = k ln2 + r, |r| <= ln2/2) and a Taylor series: relative error ~1e-16 for |x| < 700.
pub fn exp(x: f64) -> f64 {
    let k = (x / LN2 + 0.5).floor();
    let r = x - k * LN2;
    let mut term = 1.0;
    let mut sum = 1.0;
    for i in 1..30 {
        term = term * r / (i as f64);
        sum += term;
    }
    let mut n = k as i64;
    while n > 0 {
        sum = sum * 2.0;
        n -= 1;
    }
    while n < 0 {
        sum = sum / 2.0;
        n += 1;
    }
    sum
}

// ln(x) for x > 0: x = m 2^k with m in [0.5, 1), ln m = 2 atanh((m - 1) / (m + 1)) by its series (|u| <= 1/3).
pub fn ln(x: f64) -> f64 {
    let mut m = x;
    let mut k: f64 = 0.0;
    while m < 0.5 {
        m = m * 2.0;
        k -= 1.0;
    }
    let u = (m - 1.0) / (m + 1.0);
    let mut term = u;
    let mut sum = 0.0;
    for i in 0..30 {
        sum += term / ((2 * i + 1) as f64);
        term = term * u * u;
    }
    k * LN2 + 2.0 * sum
}

// The seeded spell of one `extend` (weather.js): a rain spell or a clear one, its start and end, and its two type draws.
#[derive(Clone, Copy)]
struct Spell {
    start: f64,
    end: f64,
    rain: bool,
    u: f64,
    v: f64,
}

// spellType(spell, cfg) of weather.js with the default shares (windy 0.2, snow 0.2, storm 0.25, blizzard 0.4 of the snow).
fn spell_type(s: &Spell) -> u8 {
    if !s.rain {
        if s.u < 0.2 {
            return WINDY;
        }
        return CLEAR;
    }
    if s.u < 0.2 {
        if s.v < 0.4 {
            return BLIZZARD;
        }
        return SNOW;
    }
    if s.u < 0.2 + 0.25 {
        return STORM;
    }
    RAIN
}

// The spells of one seed: the clear and rain spells in turn, from time 0 (the first is clear), grown as far as they are asked.
// The draws are in the order of extend(): one duration draw, then the two type draws; the same spells whatever order they are asked in.
pub struct Timeline {
    rng: Mulberry,
    type_rng: Mulberry,
    spells: Vec<Spell>,
    end: f64,
}

impl Timeline {
    pub fn new(seed: &Seed) -> Timeline {
        let mut key = Text::new();
        key.seed(seed);
        key.text(":weather:0.3:3:8");
        let rng = Mulberry::from_hash(key.fnv());
        key.text(":type");
        Timeline { rng: rng, type_rng: Mulberry::from_hash(key.fnv()), spells: Vec::new(), end: 0.0 }
    }

    // extend() of weather.js: one more spell (the defaults: 3 to 8 minutes of rain, rainShare 0.3).
    fn grow(&mut self) {
        let min = 3.0 * 60.0;
        let max = (8.0 * 60.0f64).max(min);
        let mean_rain = (min + max) / 2.0;
        let is_rain = self.spells.len() > 0 && !self.spells[self.spells.len() - 1].rain;
        let r = self.rng.next();
        let duration = min + (max - min) * r;
        let clear_duration = mean_rain * (1.0 - 0.3) / 0.3 * (0.5 + r);
        let start = self.end;
        let len = if is_rain { duration } else { clear_duration };
        let end = start + len;
        let u = self.type_rng.next();
        let v = self.type_rng.next();
        self.spells.push(Spell { start: start, end: end, rain: is_rain, u: u, v: v });
        self.end = end;
    }

    // The spell edges (starts and ends) up to `upto`, pushed on `out` in order: the golden's test times.
    pub fn edges(&mut self, upto: f64, out: &mut Vec<f64>) {
        while self.end <= upto {
            self.grow();
        }
        for i in 0..self.spells.len() {
            if self.spells[i].start <= upto {
                out.push(self.spells[i].start);
                out.push(self.spells[i].end);
            }
        }
    }

    // weatherAt(time) of weather.js with the defaults.
    pub fn at(&mut self, time: f64) -> Weather {
        let mut t = time;
        if t < 0.0 {
            t = 0.0;
        }
        while self.end <= t + 1.0 {
            self.grow();
        }
        let mut low: i64 = 0;
        let mut high: i64 = self.spells.len() as i64 - 1;
        let mut index: i64 = -1;
        while low <= high {
            let mid = (low + high) / 2;
            let s = self.spells[mid as usize];
            if s.start <= t && t < s.end {
                index = mid;
                break;
            } else if s.start > t {
                high = mid - 1;
            } else {
                low = mid + 1;
            }
        }
        if index < 0 {
            return forced(CLEAR);
        }
        let idx = index as usize;
        while self.spells.len() <= idx + 1 {
            self.grow();
        }
        let cur = self.spells[idx];
        let kind = spell_type(&cur);
        let mut intensity = 0.0;
        let mut storm = 0.0;
        let mut pulls = [no_pull(), no_pull()];
        let mut n = 0usize;
        if !cur.rain {
            if kind == WINDY {
                let blend = smooth((t - cur.start) / 30.0).min(smooth((cur.end - t) / 30.0));
                pulls[n] = pull(WINDY, blend);
                n += 1;
            }
            let next = self.spells[idx + 1];
            if spell_type(&next) == STORM {
                let lead = (cur.end - cur.start).min(60.0);
                let peak = 0.3f64.min(smooth((next.end - next.start - 30.0) / 60.0));
                storm = peak * smooth((t - (cur.end - lead)) / lead);
                if storm > 0.0 {
                    pulls[n] = pull(STORM, storm);
                    n += 1;
                }
            }
        } else {
            let x = ((t - cur.start) / 30.0).min((cur.end - t) / 30.0).min(1.0);
            intensity = x * x * (3.0 - 2.0 * x);
            if kind == STORM {
                let up = 0.3 + 0.7 * smooth((t - cur.start - 30.0) / 45.0);
                let down = smooth((cur.end - 30.0 - t) / 60.0);
                storm = up.min(down);
                pulls[0] = pull(RAIN, intensity);
                pulls[1] = pull(STORM, storm);
                n = 2;
            } else if kind == BLIZZARD {
                let blend = smooth((t - cur.start) / 45.0).min(smooth((cur.end - t) / 30.0));
                pulls[0] = pull(BLIZZARD, blend);
                n = 1;
            } else {
                pulls[0] = pull(kind, intensity);
                n = 1;
            }
        }
        let snow = kind == SNOW || kind == BLIZZARD;
        let rain = if snow { 0.0 } else { intensity };
        Weather {
            spell: kind,
            raining: !snow && intensity > 0.0,
            snowing: snow && intensity > 0.0,
            intensity: intensity,
            storm: storm,
            sight: 1.0 - 0.35 * rain,
            hearing: 1.0 - 0.4 * rain,
            pulls: pulls,
            pull_count: n,
        }
    }
}

// forcedWeather(spell) of weather.js: the spell held, at full strength.
pub fn forced(spell: u8) -> Weather {
    let snow = spell == SNOW || spell == BLIZZARD;
    let rain = spell == RAIN || spell == STORM;
    let on = snow || rain;
    let mut pulls = [no_pull(), no_pull()];
    let mut n = 0usize;
    if spell != CLEAR {
        pulls[0] = pull(spell, 1.0);
        n = 1;
    }
    Weather {
        spell: spell,
        raining: rain,
        snowing: snow,
        intensity: if on { 1.0 } else { 0.0 },
        storm: if spell == STORM { 1.0 } else { 0.0 },
        sight: if rain { 1.0 - 0.35 } else { 1.0 },
        hearing: if rain { 1.0 - 0.4 } else { 1.0 },
        pulls: pulls,
        pull_count: n,
    }
}

// stepCover(cover, weather, dt) of weather.js.
pub fn step_cover(cover: f64, w: &Weather, dt: f64) -> f64 {
    let current = clamp01(cover);
    let step = if dt > 0.0 { dt } else { 0.0 };
    let intensity = clamp01(w.intensity);
    if w.snowing {
        return clamp01(current + intensity * step / 240.0);
    }
    let rate = if w.raining { 200.0 } else { 600.0 };
    clamp01(current - step / rate)
}

// wetness(prev, intensity, dt) of public/engine/weather/wetness.js.
pub fn wetness(prev: f64, intensity: f64, dt: f64) -> f64 {
    let w = clamp01(prev);
    let target = clamp01(intensity);
    let step = if dt > 0.0 { dt } else { 0.0 };
    if w < target {
        return target.min(w + step / 60.0);
    }
    target.max(w - step / 150.0)
}

// One wind (windAt of weather.js): `dir` in radians, `strength` 0..1, `gust` 0..1.
#[derive(Clone, Copy)]
pub struct Wind {
    pub dir: f64,
    pub strength: f64,
    pub gust: f64,
}

// The base direction and the phases of a seed (seededRandom(`${seed}:wind`), drawn in order: base, three phases, breeze).
pub struct Winds {
    base: f64,
    phases: [f64; 3],
    breeze_phase: f64,
}

impl Winds {
    pub fn new(seed: &Seed) -> Winds {
        let mut key = Text::new();
        key.seed(seed);
        key.text(":wind");
        let mut rng = Mulberry::from_hash(key.fnv());
        let base = rng.next() * PI * 2.0;
        let p0 = rng.next() * PI * 2.0;
        let p1 = rng.next() * PI * 2.0;
        let p2 = rng.next() * PI * 2.0;
        let breeze_phase = rng.next() * PI * 2.0;
        Winds { base: base, phases: [p0, p1, p2], breeze_phase: breeze_phase }
    }

    // windAt(time, weather): the wind's direction is three slow waves (periods 521, 233, 97 s); the breeze is 0.15 to 0.3 and the
    // pulls of the weather take it up (one pull replaces it, two or more take the most of them and the breeze).
    pub fn at(&self, time: f64, w: &Weather) -> Wind {
        let mut t = time;
        if t < 0.0 {
            t = 0.0;
        }
        let periods = [521.0, 233.0, 97.0];
        let amps = [1.4, 0.8, 0.35];
        let mut dir = self.base;
        for i in 0..3 {
            dir += amps[i] * sin64(t * PI * 2.0 / periods[i] + self.phases[i]);
        }
        let breeze = 0.225 + 0.075 * sin64(t * PI * 2.0 / 61.0 + self.breeze_phase) * sin64(t * PI * 2.0 / 173.0 + self.breeze_phase * 2.0);
        let mut strength: f64 = breeze;
        let mut gust: f64 = 0.1;
        for i in 0..w.pull_count {
            let p = w.pulls[i];
            let candidate = breeze + (p.strength - breeze) * p.blend;
            strength = if w.pull_count == 1 && i == 0 { candidate } else { strength.max(candidate) };
            gust = gust.max(0.1 + (p.gust - 0.1) * p.blend);
        }
        Wind { dir: dir, strength: strength, gust: gust }
    }
}

// gustAt(time, seed) of weather-events.js: a gust in each 13 s slot, a sine-squared bump 2 to 5 s long, 0.6 to 1 at its top.
pub fn gust_at(time: f64, seed: &Seed) -> f64 {
    let t = if time < 0.0 { 0.0 } else { time };
    let slot = (t / 13.0).floor();
    let mut key = Text::new();
    key.byte(91);
    key.json_seed(seed);
    key.byte(44);
    key.int(slot as i64);
    key.byte(93);
    let start = 8.0 * unit_hash(&key, "start");
    let duration = 2.0 + 3.0 * unit_hash(&key, "duration");
    let x = (t - slot * 13.0 - start) / duration;
    if x <= 0.0 || x >= 1.0 {
        return 0.0;
    }
    let peak = 0.6 + 0.4 * unit_hash(&key, "peak");
    let s = sin64(PI * x);
    peak * (s * s)
}

// strikeSpikes(id) of weather-events.js: 2 spikes for one id in three (by a hash of the id text), else 3.
pub fn strike_spikes(id: &str) -> u32 {
    let b = id.as_bytes();
    let mut h: u32 = 0;
    for i in 0..b.len() {
        h = h.wrapping_mul(31).wrapping_add(b[i] as u32);
    }
    if (h >> 3) % 3 == 0 {
        2
    } else {
        3
    }
}

// One lightning strike: its time, place (world units), power 0.5 to 1 and its number of spikes (2 or 3).
#[derive(Clone, Copy)]
pub struct Strike {
    pub t: f64,
    pub x: f64,
    pub y: f64,
    pub power: f64,
    pub spikes: u32,
}

// A strike and its id text (`cx:cy:window`), for the sort.
#[derive(Clone, Copy)]
struct Cand {
    s: Strike,
    id: Text,
}

// True when a comes before b in the original's sort: by t, then by the id text (JS string order; the ids are ASCII).
fn before(a: &Cand, b: &Cand) -> bool {
    if a.s.t != b.s.t {
        return a.s.t < b.s.t;
    }
    let n = if a.id.n < b.id.n { a.id.n } else { b.id.n };
    for i in 0..n {
        if a.id.b[i] != b.id.b[i] {
            return a.id.b[i] < b.id.b[i];
        }
    }
    a.id.n < b.id.n
}

// strikesIn(t0, t1, seed, x, y, radius) of weather-events.js: the strikes whose time is in [t0, t1) and whose place is within
// `radius` of (x, y), in time order. `out` is emptied first. Cells are 4000 units, windows 20 s, and a strike comes in 19 of 100 windows per cell.
pub fn strikes_in(t0: f64, t1: f64, seed: &Seed, x: f64, y: f64, radius: f64, out: &mut Vec<Strike>) {
    out.clear();
    let a = if t0 < 0.0 { 0.0 } else { t0 };
    let b = if t1 < 0.0 { 0.0 } else { t1 };
    if b <= a || !(radius > 0.0) {
        return;
    }
    let min_x = ((x - radius) / 4000.0).floor() as i64;
    let max_x = ((x + radius) / 4000.0).floor() as i64;
    let min_y = ((y - radius) / 4000.0).floor() as i64;
    let max_y = ((y + radius) / 4000.0).floor() as i64;
    let first = (a / 20.0).floor() as i64;
    let ceil_b = -((-(b / 20.0)).floor()); // Math.ceil by floor (no ceil in the small std)
    let last = ceil_b as i64 - 1;
    if (max_x - min_x + 1) * (max_y - min_y + 1) * (last - first + 1) > 200000 {
        return;
    }
    let mut cands: Vec<Cand> = Vec::new();
    for window in first..(last + 1) {
        for cx in min_x..(max_x + 1) {
            for cy in min_y..(max_y + 1) {
                let mut key = Text::new();
                key.byte(91);
                key.json_seed(seed);
                key.byte(44);
                key.int(cx);
                key.byte(44);
                key.int(cy);
                key.byte(44);
                key.int(window);
                key.byte(93);
                if unit_hash(&key, "strike") >= 0.19 {
                    continue;
                }
                let t = (window as f64 + unit_hash(&key, "time")) * 20.0;
                if t < a || t >= b {
                    continue;
                }
                let sx = (cx as f64 + unit_hash(&key, "x")) * 4000.0;
                let sy = (cy as f64 + unit_hash(&key, "y")) * 4000.0;
                let dx = sx - x;
                let dy = sy - y;
                if (dx * dx + dy * dy).sqrt() > radius {
                    continue;
                }
                let power = 0.5 + 0.5 * unit_hash(&key, "power");
                let mut id = Text::new();
                id.int(cx);
                id.byte(58);
                id.int(cy);
                id.byte(58);
                id.int(window);
                let spikes = strike_spikes_text(&id);
                cands.push(Cand { s: Strike { t: t, x: sx, y: sy, power: power, spikes: spikes }, id: id });
            }
        }
    }
    // insertion sort: the lists are short, and the order is the original's (t, then id)
    let n = cands.len();
    for i in 1..n {
        let mut j = i;
        while j > 0 && before(&cands[j], &cands[j - 1]) {
            let tmp = cands[j];
            cands[j] = cands[j - 1];
            cands[j - 1] = tmp;
            j -= 1;
        }
    }
    for i in 0..n {
        out.push(cands[i].s);
    }
}

fn strike_spikes_text(id: &Text) -> u32 {
    let mut h: u32 = 0;
    for i in 0..id.n {
        h = h.wrapping_mul(31).wrapping_add(id.b[i] as u32);
    }
    if (h >> 3) % 3 == 0 {
        2
    } else {
        3
    }
}

// The storm's dimming of the lights (storm-look.js with the default look: rainDim 0.28, stormDim 0.5). rain: the shown rain 0..1.
pub fn storm_dim(rain: f64, storm: f64) -> f64 {
    let r = 0.28 * clamp01(rain);
    let b = 1.0 - clamp01(storm);
    let p = if b > 0.0 { exp(1.43 * ln(b)) } else { 0.0 };
    r.max(0.5 * (1.0 - p))
}

// Brightness of a strike by its distance (storm-look.js): 1 within 1500 units, a faint 0.15 from 6000 on.
pub fn strike_brightness(distance: f64) -> f64 {
    let d = distance.max(0.0);
    1.0 - (1.0 - 0.15) * smooth((d - 1500.0) / (6000.0 - 1500.0))
}

// The times (ms after the flash starts) of the spikes of a flash of 2 or 3 spikes: 0, 110 or 0, 95, 190.
pub fn spike_ms(spikes: u32, i: usize) -> f64 {
    if spikes == 2 {
        if i == 0 {
            return 0.0;
        }
        return 110.0;
    }
    if i == 0 {
        return 0.0;
    }
    if i == 1 {
        return 95.0;
    }
    190.0
}

// When the last spike of a flash peaks (ms): 110 or 190.
pub fn last_spike_ms(spikes: u32) -> f64 {
    if spikes == 2 {
        110.0
    } else {
        190.0
    }
}

// The flash's light over its age (ms), 0..1 (storm-look.js flashEnvelope, not reduced): a dim tail to 600 ms and a spike per peak.
pub fn flash_envelope(age_ms: f64, spikes: u32) -> f64 {
    if !(age_ms > 0.0) || age_ms >= 600.0 {
        return 0.0;
    }
    let f = 1.0 - age_ms / 600.0;
    let mut level = 0.32 * (f * f);
    let heights = [1.0, 0.8, 0.95];
    let n = if spikes == 2 { 2 } else { 3 };
    for i in 0..n {
        let a = age_ms - spike_ms(spikes, i);
        if a > 0.0 {
            let rise = if a < 10.0 { a / 10.0 } else { exp(-(a - 10.0) / 38.0) };
            level = level.max(heights[i] * rise);
        }
    }
    level
}

// Flashes never come closer than this (ms): a flash starts only when its first spike is a second after the last spike before it.
pub const SAFE_GAP_MS: f64 = 1000.0;

// snow-look.js: how much of a snow spell is a blizzard (0 below 0.4 of intensity x wind, 1 from 0.9).
pub fn blizzard_amount(intensity: f64, wind: f64) -> f64 {
    let x = (clamp01(intensity) * clamp01(wind) - 0.4) / (0.9 - 0.4);
    let t = clamp01(x);
    t * t * (3.0 - 2.0 * t)
}

// snow-look.js: how far a flake travels sideways per unit of fall, by wind strength (2.4 s squared, the strength to 1.25).
pub fn snow_slant(strength: f64) -> f64 {
    let s = strength.min(1.25).max(0.0);
    2.4 * s * s
}

// snow-look.js: thaw feeds the wetness as rain of 0.5 while cover is above 0.05 and it is not snowing.
pub fn thaw_intensity(cover: f64, snowing: bool) -> f64 {
    if !snowing && clamp01(cover) > 0.05 {
        return 0.5;
    }
    0.0
}

// wind-look.js: how much a gust lifts the wind (0.35 at a full gust on a full-gust wind).
pub fn gust_lift(gust_now: f64, gustiness: f64) -> f64 {
    0.35 * clamp01(gust_now) * clamp01(gustiness)
}

// wind-look.js: how far trees and grass lean per unit of wind: 1 up to strength 0.45, up to 2.6 at 1.
pub fn sway_gain(strength: f64) -> f64 {
    let t = clamp01((clamp01(strength) - 0.45) / (1.0 - 0.45));
    1.0 + 1.6 * t * t * (3.0 - 2.0 * t)
}
