// weathercheck - the weather rules of ZombieGame (worldgen::weather) on their own. With no argument it checks them against their own
// promises: the timeline is continuous, asked in any order it gives the same answers, forced() holds each spell, the flash limiter
// never lets more than 3 spikes into a second, and the look numbers keep their bounds. Each check is a PASS or FAIL line; the last line
// is ALL PASS (exit code 0) or the count of failures (exit code 1).
// The windsocks that hang in this wind (worldlib::windsock) are checked with it: socks.rs. And when it is so cold that one sees people breathe: cold.rs.
// `weathercheck golden` prints the "G" lines that tools/golden/weather.mjs compares with the ORIGINAL JavaScript (it calls the same
// functions with the same inputs). Rust prints the shortest decimal of each number, which reads back to the same f64.

use worldgen::hash::Seed;
use worldgen::weather::{blizzard_amount, exp, flash_envelope, forced, gust_at, gust_lift, hash32, last_spike_ms, ln};
use worldgen::weather::{spell_named, spike_ms, storm_dim, strike_brightness, strike_spikes, strikes_in, snow_slant, sway_gain};
use worldgen::weather::{step_cover, thaw_intensity, wetness, Strike, Timeline, Weather, Winds, BLIZZARD, CLEAR, RAIN, SAFE_GAP_MS, SNOW, STORM, WINDY, WORDS};
use worldgen::weather_sound::{crack_share, enclosure_cutoff, enclosure_gain, rumble_seconds, thunder_delay, thunder_level, wind_level, wind_pitch};

mod cold;
mod socks;

const NAMES: [&str; 3] = ["dead-signal", "ashfall", "mirelands"];

struct Tally {
    n: u32,
    fails: u32,
}

impl Tally {
    fn check(&mut self, name: &str, ok: bool, detail: &str) {
        self.n += 1;
        if ok {
            println!("PASS {} {}", name, detail);
        } else {
            self.fails += 1;
            println!("FAIL {} {}", name, detail);
        }
    }
}

// xorshift32, seeded from a number (the same generator as survivalcheck's Rng): the golden's test times and values.
struct Rng {
    x: u32,
}

impl Rng {
    fn new(seed: u32) -> Rng {
        let mut x = 0x9E37_79B9u32.wrapping_mul(seed.wrapping_add(1));
        if x == 0 {
            x = 1;
        }
        let mut r = Rng { x: x };
        for _ in 0..8 {
            r.next();
        }
        r
    }
    fn next(&mut self) -> u32 {
        let mut x = self.x;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.x = x;
        x
    }
    fn unit(&mut self) -> f64 {
        (self.next() as f64) / 4294967296.0
    }
}

// One line of the golden: the weather's fields, then its pulls.
fn put_weather(tag: &str, label: &str, w: &Weather) {
    let kind = if w.raining {
        "rain"
    } else if w.snowing {
        "snow"
    } else {
        "clear"
    };
    print!("G {}", tag);
    if label.len() > 0 {
        print!(" {}", label);
    }
    print!(" {} {} {} {} {} {}", WORDS[w.spell as usize], kind, w.intensity, w.storm, w.sight, w.hearing);
    print!(" {}", w.pull_count);
    for i in 0..w.pull_count {
        let p = w.pulls[i];
        print!(" {} {} {}", p.strength, p.gust, p.blend);
    }
    println!();
}

// The seed's name is the first field of the line; the times are printed with their shortest decimal.
fn golden() {
    for i in 0..6 {
        put_weather("forced", "", &forced(i as u8));
    }
    for k in 0..NAMES.len() {
        let name = NAMES[k];
        let seed = Seed::new(name);
        let mut tl = Timeline::new(&seed);
        let winds = Winds::new(&seed);
        let mut rng = Rng::new(1000 + k as u32);
        // weatherAt and windAt: 20,000 uniform times over 0..200,000 s, then each spell edge with a nudge either side
        let mut times: Vec<f64> = Vec::new();
        for _ in 0..20000 {
            times.push(rng.unit() * 200000.0);
        }
        let mut edges: Vec<f64> = Vec::new();
        tl.edges(200001.0, &mut edges);
        for i in 0..edges.len() {
            let e = edges[i];
            times.push(e);
            times.push(e - 1e-9);
            times.push(e + 1e-9);
        }
        for i in 0..times.len() {
            let t = times[i];
            let w = tl.at(t);
            put_weather("weather", &format!("{} {}", name, t), &w);
            let wd = winds.at(t, &w);
            println!("G wind {} {} {} {} {}", name, t, wd.dir, wd.strength, wd.gust);
        }
        // gustAt: 20,000 times
        for _ in 0..20000 {
            let t = rng.unit() * 200000.0;
            println!("G gust {} {} {}", name, t, gust_at(t, &seed));
        }
        // strikesIn: 100 windows per seed, some with negative places
        for _ in 0..100 {
            let t0 = rng.unit() * 200000.0;
            let t1 = t0 + 60.0 + rng.unit() * 900.0;
            let x = (rng.unit() * 2.0 - 1.0) * 30000.0;
            let y = (rng.unit() * 2.0 - 1.0) * 30000.0;
            let r = 2000.0 + rng.unit() * 7000.0;
            let mut out: Vec<Strike> = Vec::new();
            strikes_in(t0, t1, &seed, x, y, r, &mut out);
            print!("G strikes {} {} {} {} {} {} {}", name, t0, t1, x, y, r, out.len());
            for i in 0..out.len() {
                let s = out[i];
                print!(" {} {} {} {} {}", s.t, s.x, s.y, s.power, s.spikes);
            }
            println!();
        }
        // stepCover: four runs of 1500 steps (short steps in the first two, long ones after)
        for run in 0..4 {
            let start = [0.0, 60000.0, 120000.0, 180000.0][run];
            let dt = if run < 2 { 1.7 } else { 12.5 };
            let mut cover = 0.0;
            for step in 0..1500 {
                let t = start + (step as f64) * dt;
                let w = tl.at(t);
                cover = step_cover(cover, &w, dt);
                println!("G cover {} {} {} {} {} {}", name, run, step, t, dt, cover);
            }
        }
        // wetness: 2000 steps of a random intensity (0 and 1 often) and step
        let mut wet = 0.0;
        for step in 0..2000 {
            let r = rng.unit();
            let intensity = if r < 0.3 {
                0.0
            } else if r < 0.5 {
                1.0
            } else {
                rng.unit()
            };
            let dt = if rng.unit() < 0.1 { 0.0 } else { rng.unit() * 30.0 };
            wet = wetness(wet, intensity, dt);
            println!("G wet {} {} {} {} {}", name, step, intensity, dt, wet);
        }
    }
    // hash32 on the keys the game hashes (JSON text, a pipe and a field)
    for k in 0..NAMES.len() {
        for cx in -3..4 {
            for w in 0..10 {
                let text = format!("[\"{}\",{},{},{}]|strike", NAMES[k], cx, -2 * cx, w);
                println!("G hash {} {}", text, hash32(&text));
            }
        }
    }
    // the scalar functions, over grids with out-of-range inputs
    for i in 0..21 {
        for j in 0..21 {
            let rain = -0.5 + 0.1 * (i as f64);
            let storm = -0.5 + 0.1 * (j as f64);
            println!("G stormdim {} {} {}", rain, storm, storm_dim(rain, storm));
        }
    }
    for i in 0..86 {
        let d = -500.0 + 100.0 * (i as f64);
        println!("G brightness {} {}", d, strike_brightness(d));
    }
    for k in 0..2u32 {
        let spikes = 2 + k;
        for i in 0..284 {
            let age = -10.0 + 2.5 * (i as f64);
            println!("G flash {} {} {}", age, spikes, flash_envelope(age, spikes));
        }
    }
    for cx in -5..6 {
        for cy in -5..6 {
            for w in 0..100 {
                let id = format!("{}:{}:{}", cx, cy, w);
                println!("G spikes {} {}", id, strike_spikes(&id));
            }
        }
    }
    for i in 0..15 {
        for j in 0..15 {
            let a = -0.2 + 0.1 * (i as f64);
            let b = -0.2 + 0.1 * (j as f64);
            println!("G blizzard {} {} {}", a, b, blizzard_amount(a, b));
            println!("G gustlift {} {} {}", a, b, gust_lift(a, b));
            println!("G windlevel {} {} {}", a, b, wind_level(a, b));
            println!("G windpitch {} {} {}", a, b, wind_pitch(a, b));
            println!("G cutoff {} {} {}", a, b, enclosure_cutoff(a, b));
            println!("G enclosed {} {} {}", a, b, enclosure_gain(a, b));
        }
    }
    for i in 0..41 {
        let s = -0.5 + 0.05 * (i as f64);
        println!("G slant {} {}", s, snow_slant(s));
        println!("G sway {} {}", s, sway_gain(s));
    }
    for i in 0..29 {
        let c = -0.2 + 0.05 * (i as f64);
        println!("G thaw {} 0 {}", c, thaw_intensity(c, false));
        println!("G thaw {} 1 {}", c, thaw_intensity(c, true));
    }
    for i in 0..141 {
        let d = -200.0 + 100.0 * (i as f64);
        let power = 0.5 + 0.1 * ((i % 7) as f64);
        println!("G thunder {} {} {} {} {} {}", d, power, thunder_delay(d), thunder_level(d, power), crack_share(d), rumble_seconds(d));
    }
    let words = ["clear", "windy", "rain", "storm", "snow", "blizzard", "fog", ""];
    for k in 0..words.len() {
        let word = words[k];
        let v = match spell_named(word) {
            Some(s) => s as i64,
            None => -1,
        };
        println!("G named {} {}", word, v);
    }
}

// The self-check: the promises of the rules, in the words of the original.
fn self_check() -> u32 {
    let mut tal = Tally { n: 0, fails: 0 };
    for k in 0..NAMES.len() {
        let name = NAMES[k];
        let seed = Seed::new(name);
        // continuity: 4 hours in steps of 0.1 s, no jump of intensity, storm or wind strength bigger than 0.02
        let mut tl = Timeline::new(&seed);
        let winds = Winds::new(&seed);
        let mut prev = tl.at(0.0);
        let mut prev_wind = winds.at(0.0, &prev);
        let mut max_i = 0.0f64;
        let mut max_s = 0.0f64;
        let mut max_w = 0.0f64;
        for step in 1..144001 {
            let t = (step as f64) * 0.1;
            let w = tl.at(t);
            let wd = winds.at(t, &w);
            max_i = max_i.max((w.intensity - prev.intensity).abs());
            max_s = max_s.max((w.storm - prev.storm).abs());
            max_w = max_w.max((wd.strength - prev_wind.strength).abs());
            prev = w;
            prev_wind = wd;
        }
        let ok = max_i <= 0.02 && max_s <= 0.02 && max_w <= 0.02;
        tal.check(&format!("continuous {}", name), ok, &format!("largest step: intensity {} storm {} wind {}", max_i, max_s, max_w));
        // asked out of order: the same answers as asked in order
        let mut a = Timeline::new(&seed);
        let mut b = Timeline::new(&seed);
        let n = 20011usize;
        let mut forward: Vec<Weather> = Vec::new();
        for i in 0..n {
            forward.push(a.at((i as f64) * 7.3));
        }
        let mut bad = 0u32;
        for j in 0..n {
            let idx = (j * 7919) % n;
            if b.at((idx as f64) * 7.3) != forward[idx] {
                bad += 1;
            }
        }
        tal.check(&format!("out of order {}", name), bad == 0, &format!("{} times, {} different", n, bad));
        // the flash limiter: strikes over 4 hours at the origin, each flash accepted only a second after the last spike
        let mut all: Vec<Strike> = Vec::new();
        let mut tmp: Vec<Strike> = Vec::new();
        for w in 0..720 {
            strikes_in((w as f64) * 20.0, (w as f64) * 20.0 + 20.0, &seed, 0.0, 0.0, 9000.0, &mut tmp);
            for i in 0..tmp.len() {
                all.push(tmp[i]);
            }
        }
        let mut raw: Vec<f64> = Vec::new();
        let mut kept: Vec<f64> = Vec::new();
        let mut last = -1.0e18f64;
        let mut refused = 0u32;
        for i in 0..all.len() {
            let s = all[i];
            let now = s.t * 1000.0;
            for j in 0..s.spikes as usize {
                raw.push(now + spike_ms(s.spikes, j));
            }
            if now + spike_ms(s.spikes, 0) < last + SAFE_GAP_MS {
                refused += 1;
                continue;
            }
            last = now + last_spike_ms(s.spikes);
            for j in 0..s.spikes as usize {
                kept.push(now + spike_ms(s.spikes, j));
            }
        }
        let limited = most_in_a_second(&kept);
        let unlimited = most_in_a_second(&raw);
        tal.check(
            &format!("flash limiter {}", name),
            limited <= 3,
            &format!("{} strikes, {} refused, most spikes in a second {} (without the limiter {})", all.len(), refused, limited, unlimited),
        );
    }
    // forced: each word is the spell it names, at full strength
    let strengths = [0.0, 0.7, 0.5, 0.9, 0.25, 1.0];
    let mut bad = 0u32;
    for i in 0..6 {
        let w = forced(i as u8);
        let rain = i == 2 || i == 3;
        let snow = i == 4 || i == 5;
        let want_count = if i == 0 { 0 } else { 1 };
        let ok = w.spell == i as u8
            && w.raining == rain
            && w.snowing == snow
            && w.intensity == if rain || snow { 1.0 } else { 0.0 }
            && w.storm == if i == 3 { 1.0 } else { 0.0 }
            && (w.sight - if rain { 0.65 } else { 1.0 }).abs() < 1e-12
            && w.pull_count == want_count
            && (want_count == 0 || (w.pulls[0].strength == strengths[i] && w.pulls[0].blend == 1.0));
        if !ok {
            bad += 1;
        }
    }
    tal.check("forced spells", bad == 0, "every word: its kind, intensity, storm, sight and wind");
    tal.check("spell names", spell_named("storm") == Some(STORM) && spell_named("fog").is_none() && spell_named("clear") == Some(CLEAR), "");
    tal.check("spell numbers", RAIN == 2 && WINDY == 1 && SNOW == 4 && BLIZZARD == 5, "");
    // the look numbers keep their bounds and their known values
    let mut envelope_ok = flash_envelope(0.0, 3) == 0.0 && flash_envelope(600.0, 3) == 0.0 && flash_envelope(650.0, 2) == 0.0;
    let mut age = 0.0;
    while age < 600.0 {
        let v = flash_envelope(age, 3);
        if !(v >= 0.0 && v <= 1.0) {
            envelope_ok = false;
        }
        age += 0.5;
    }
    tal.check("flash envelope", envelope_ok, "0 at the start and past 600 ms, 0..1 between");
    tal.check("strike brightness", strike_brightness(0.0) == 1.0 && (strike_brightness(6000.0) - 0.15).abs() < 1e-12, "1 near, 0.15 far");
    tal.check("storm dim", storm_dim(0.0, 0.0) == 0.0 && (storm_dim(1.0, 1.0) - 0.5).abs() < 1e-12, "0 in clear weather, 0.5 in a full storm");
    let mut exp_ok = true;
    let xs = [1e-9, 0.001, 0.1, 0.5, 0.9, 1.0];
    for k in 0..xs.len() {
        let x = xs[k];
        if (exp(ln(x)) - x).abs() > 1e-12 * x {
            exp_ok = false;
        }
    }
    let constants_ok = (exp(1.0) - 2.718281828459045).abs() < 1e-14 && (ln(2.0) - 0.6931471805599453).abs() < 1e-14;
    tal.check("exp and ln series", exp_ok && constants_ok, "round trips on 1e-9 .. 1");
    socks::check(&mut tal);
    cold::check(&mut tal);
    if tal.fails == 0 {
        println!("ALL PASS ({} checks)", tal.n);
    } else {
        println!("{} of {} checks FAILED", tal.fails, tal.n);
    }
    tal.fails
}

// The most spikes in any one second (the t of the window's end, t - 1000 < s <= t): the flash safety rule's count.
fn most_in_a_second(times: &Vec<f64>) -> u32 {
    let mut most = 0u32;
    for i in 0..times.len() {
        let t = times[i];
        let mut count = 0u32;
        for j in 0..times.len() {
            if times[j] > t - 1000.0 && times[j] <= t {
                count += 1;
            }
        }
        if count > most {
            most = count;
        }
    }
    most
}

fn main() {
    if std::env::args().any(|a| a == "golden") {
        golden();
        return;
    }
    let fails = self_check();
    if fails > 0 {
        std::process::exit(1);
    }
}
