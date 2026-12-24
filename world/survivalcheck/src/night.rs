// The night slice's checks: a whole day and night with its events, the pack's pulses and where they appear, a start inside the
// night, the console's clock, a car, days of other lengths, and the objective line.

use fang::host::KEY_RESTART;
use fang::math::{atan2, cos, sin};
use survival::needs::Needs;
use survival::night;
use worldlib::chunk::WATER_Y;
use worldlib::game::Game;
use worldlib::survive::EventKind;

use crate::harness::{input, new_game, seen, survival, survival_mut, Check};

const LONG: f32 = 0.1; // the longest step the rules take

// A step that keeps the player well and takes away every zombie but those `keep` leaves: only the night is looked at.
fn step(g: &mut Game) {
    let mut i = input(0, 0);
    i.dt = LONG;
    g.update(&i);
    g.update_horde(&i);
    survival_mut(g).needs = Needs::new();
}

// What happened over some steps: the night's events in order, and of the pack's arrivals what was wrong with them.
struct Seen {
    events: String,
    pulses: Vec<(f64, usize)>, // the hour of a Pack event and how many it said
    arrived: usize,
    near: f64,
    far: f64,
    off: f64, // the largest angle from the night's direction, radians
    in_view: usize,
    badly_placed: usize,
    long_lines: usize,
}

impl Seen {
    fn new() -> Seen {
        Seen { events: String::new(), pulses: Vec::new(), arrived: 0, near: 1.0e9, far: 0.0, off: 0.0, in_view: 0, badly_placed: 0, long_lines: 0 }
    }
}

fn degrees(radians: f64) -> u32 {
    (radians * 57.29577951308232) as u32
}

// The angle between two directions.
fn apart(a: f64, b: f64) -> f64 {
    let mut d = a - b;
    while d > 3.141592653589793 {
        d -= 6.283185307179586;
    }
    while d < -3.141592653589793 {
        d += 6.283185307179586;
    }
    d.abs()
}

fn watch(g: &mut Game, steps: usize, w: &mut Seen) {
    for _f in 0..steps {
        step(g);
        let s = survival(g);
        for i in 0..s.events.len() {
            let e = s.events[i];
            if e.kind == EventKind::NightWarning {
                w.events.push_str(&format!("warn{} ", e.amount as u32));
            } else if e.kind == EventKind::NightFalls {
                w.events.push_str(&format!("night{} ", e.amount as u32));
            } else if e.kind == EventKind::Pack {
                w.events.push_str("pack ");
                w.pulses.push((s.clock.hour, e.amount as usize));
            } else if e.kind == EventKind::Dawn {
                w.events.push_str(&format!("dawn{} ", e.amount as u32));
            }
        }
        let line = s.objective();
        if line.is_empty() || line.len() > 40 {
            w.long_lines += 1;
        }
        // the pack's, on the step each appeared (they are taken away again below)
        let eye = [g.cam.x, g.cam.y, g.cam.alt];
        let flat = cos(g.cam.pitch) as f64;
        let look = [-(sin(g.cam.yaw) as f64) * flat, -(cos(g.cam.yaw) as f64) * flat];
        let mut scratch = Vec::new();
        let n = survival(g).foes.list.len();
        for i in 0..n {
            let s = survival(g);
            let z = s.foes.list[i];
            if !z.pack {
                continue;
            }
            w.arrived += 1;
            let dx = z.x - g.ch.x;
            let dy = z.y - g.ch.y;
            let d = (dx * dx + dy * dy).sqrt();
            // one that has walked for a step is a few units nearer than it appeared
            w.near = w.near.min(d);
            w.far = w.far.max(d);
            let night_no = s.night.nights;
            let mut off = 10.0f64;
            for which in 0..night::directions(night_no) {
                off = off.min(apart(atan2(dy as f32, dx as f32) as f64, night::direction(s.seed, night_no, which)));
            }
            w.off = w.off.max(off);
            let ex = z.x - eye[0];
            let ey = z.y - eye[1];
            let ahead = ex * look[0] + ey * look[1] > 0.7 * (ex * ex + ey * ey).sqrt() * flat;
            if ahead && g.world.sight_blocked(eye, [z.x, z.y, z.z + 45.0], &mut scratch).is_none() {
                w.in_view += 1;
            }
            if z.z < WATER_Y || g.world.indoors(z.x, z.y, z.z + 30.0) || !g.world.has((z.x / 1000.0).floor() as i32, (z.y / 1000.0).floor() as i32) {
                w.badly_placed += 1;
            }
        }
        survival_mut(g).foes.list.clear();
    }
}

// A new life with a day of `minutes`, its clock at `time`.
fn game(time: &str, minutes: &str) -> Game {
    let mut g = new_game();
    survival_mut(&mut g).set_clock(Some(time.to_string()), Some(minutes.to_string()));
    survival_mut(&mut g).foes.list.clear();
    for _f in 0..30 {
        g.update(&input(0, 0));
    }
    g
}

fn steps_for(minutes: f64, hours: f64) -> usize {
    (hours / 24.0 * minutes * 60.0 / (LONG as f64)) as usize
}

fn sizes(w: &Seen) -> String {
    let mut t = String::new();
    for i in 0..w.pulses.len() {
        let m = (w.pulses[i].0 * 60.0) as u32;
        t.push_str(&format!("{} at {}h{}; ", w.pulses[i].1, m / 60, m % 60));
    }
    t
}

fn pulses_are(w: &Seen, nth: u32) -> bool {
    if w.pulses.len() != 3 {
        return false;
    }
    for p in 0..3 {
        if w.pulses[p].1 != night::pulse_size(nth, p) {
            return false;
        }
    }
    true
}

pub fn run(c: &mut Check) {
    let mut table = String::new();
    for n in 1..9 {
        table.push_str(&format!("{}: {} ({}+{}+{})  ", n, night::pack_size(n), night::pulse_size(n, 0), night::pulse_size(n, 1), night::pulse_size(n, 2)));
    }
    println!("      pack by night  {}", table);
    c.line(night::directions(3) == 1 && night::directions(4) == 2 && apart(night::direction(7, 4, 0), night::direction(7, 4, 1)) > 3.1, "two opposite directions on every fourth night");
    c.line(night::sight_scale(12.0) == 1.0 && night::sight_scale(23.0) == night::NIGHT_SIGHT && night::sight_scale(19.2) < 1.0 && night::sight_scale(19.2) > night::NIGHT_SIGHT, "sight falls over dusk to 55 percent");

    // a whole day and night, two minutes of play long
    let mut g = game("08:00", "2");
    c.line(survival(&g).clock.label() == "08:00" && survival(&g).objective().starts_with("Find food and a weapon"), "a life starts at eight with something to do");
    let mut w = Seen::new();
    watch(&mut g, steps_for(2.0, 24.0), &mut w);
    println!("      {}", w.events);
    println!("      pulses {} arrivals {} at {} to {}, {} degrees off", sizes(&w), w.arrived, w.near as u32, w.far as u32, degrees(w.off));
    c.line(w.events == "warn1 night1 pack pack pack dawn1 ", "warning, night, three pulses, dawn: once each, in order");
    c.line(pulses_are(&w, 1) && w.arrived == night::pack_size(1), "the pulses of the first night have their numbers");
    c.line(w.pulses.len() == 3 && (w.pulses[0].0 - 20.0).abs() < 0.3 && (w.pulses[1].0 - 22.375).abs() < 0.3 && (w.pulses[2].0 - 1.225).abs() < 0.3, "they come at 0, 25 and 55 percent of the night");
    c.line(w.near > 1350.0 && w.far < 1810.0 && w.off < 0.65, "they appear 1400 to 1800 away, from the night's direction");
    c.line(w.in_view == 0 && w.badly_placed == 0, "nobody appears in view, in water, in a house or off the map");
    c.line(w.long_lines == 0, "the objective line is always there and short");
    c.line(survival(&g).clock.day == 2 && survival(&g).night.lived == 1 && survival(&g).night.nights == 1, "the second day, one night lived through");

    // looking the way they come: they wait, then come from elsewhere
    let mut g = game("19:59", "30");
    let from = night::direction(survival(&g).seed, 1, 0);
    g.boom.yaw = atan2(-(cos(from as f32)), -(sin(from as f32)));
    for _f in 0..30 {
        g.update(&input(0, 0));
    }
    let mut w = Seen::new();
    watch(&mut g, 600, &mut w);
    println!("      facing them: {} arrived, {} in view, {} degrees off", w.arrived, w.in_view, degrees(w.off));
    c.line(w.in_view == 0 && w.arrived == night::pulse_size(1, 0), "watched from their side, none appears before your eyes");

    // a start inside the night
    let mut g = game("21:30", "3");
    let mut w = Seen::new();
    watch(&mut g, steps_for(3.0, 9.0), &mut w);
    println!("      from 21:30: {} {}", w.events, sizes(&w));
    c.line(w.events == "night1 pack pack pack dawn1 " && pulses_are(&w, 1) && w.in_view == 0, "a start at 21:30: that night's pack still comes, all of it");
    c.line(w.pulses.len() == 3 && (w.pulses[1].0 - 23.5).abs() < 0.4, "its pulses spread over the time left");

    // the console's clock
    let mut g = game("12:00", "30");
    let mut w = Seen::new();
    survival_mut(&mut g).clock.set("21:00");
    watch(&mut g, 20, &mut w);
    survival_mut(&mut g).clock.set("12:00");
    watch(&mut g, 20, &mut w);
    c.line(w.events == "night1 pack dawn0 " && survival(&g).night.lived == 0, "the clock set into the night and out of it: no night lived through");
    survival_mut(&mut g).command("night", "");
    let mut w = Seen::new();
    watch(&mut g, 20, &mut w);
    c.line(w.events == "warn2 night2 pack ", "the console's `night` brings the next one");

    // dawn: what is left of the pack gives up
    let mut g = game("20:00", "30");
    let mut i = input(0, 0);
    i.dt = LONG;
    for _f in 0..5 {
        g.update(&i);
        g.update_horde(&i);
    }
    let mut pack = 0;
    for k in 0..survival(&g).foes.list.len() {
        if survival(&g).foes.list[k].pack {
            pack += 1;
        }
    }
    survival_mut(&mut g).clock.set("05:29");
    let mut dawn = 0;
    for _f in 0..200 {
        g.update(&i);
        g.update_horde(&i);
        survival_mut(&mut g).needs = Needs::new();
        dawn += seen(&g, EventKind::Dawn);
    }
    let mut still = 0;
    for k in 0..survival(&g).foes.list.len() {
        if survival(&g).foes.list[k].pack {
            still += 1;
        }
    }
    c.line(pack > 0 && still == 0 && dawn == 1 && survival(&g).night.lived == 1, "at dawn what is left of the pack is ordinary again");

    // the pack comes for a driver too, and is there when the player steps out
    let mut g = game("19:59", "30");
    let (x, y) = (g.ch.x, g.ch.y);
    if let Some(cars) = g.cars.as_mut() {
        cars.put_driven(&g.world, x, y, 0.0, 0, 0);
    }
    let mut w = Seen::new();
    watch(&mut g, 100, &mut w);
    let came = !survival(&g).player.on_foot && w.arrived == night::pulse_size(1, 0);
    if let Some(cars) = g.cars.as_mut() {
        cars.abandon(&mut g.world);
    }
    watch(&mut g, 100, &mut w);
    c.line(came && w.arrived == night::pulse_size(1, 0), "the pack comes round a car as well, once");

    // days of other lengths, and nights far along
    for whole in [5u32, 60] {
        let minutes = whole as f64;
        let mut g = game("18:00", &whole.to_string());
        let mut w = Seen::new();
        watch(&mut g, steps_for(minutes, 12.0), &mut w);
        println!("      FANG_DAY={}: {}", whole, w.events);
        c.line(w.events == "warn1 night1 pack pack pack dawn1 " && w.in_view == 0 && w.long_lines == 0, "a night in a day of another length");
    }
    let mut g = game("19:00", "2");
    survival_mut(&mut g).night.nights = 3;
    let mut w = Seen::new();
    watch(&mut g, steps_for(2.0, 12.0), &mut w);
    println!("      night 4: {} {}, {} degrees off", w.events, sizes(&w), degrees(w.off));
    c.line(pulses_are(&w, 4) && w.off < 0.65, "a long night: its numbers, from its two directions");

    // a new life with a clock that had already run (FANG_TIME taken late): no hours are gone over again
    let mut g = game("08:00", "2");
    let mut w = Seen::new();
    watch(&mut g, steps_for(2.0, 39.0), &mut w);
    survival_mut(&mut g).set_clock(Some("21:00".to_string()), None);
    survival_mut(&mut g).needs.health = 0.0;
    let mut i = input(0, 0);
    g.update(&i);
    g.update_horde(&i);
    i.keys = KEY_RESTART;
    g.update(&i);
    g.update_horde(&i);
    survival_mut(&mut g).foes.list.clear();
    let mut w = Seen::new();
    watch(&mut g, 10, &mut w);
    c.line(survival(&g).night.nights == 1 && survival(&g).night.lived == 0 && !w.events.contains("dawn") && !survival(&g).dead, "a new life goes over no hours of the old one");

    // the objective with things in the bag
    let mut g = game("12:00", "30");
    c.line(survival(&g).objective() == "Find food and a weapon", "nothing in the bag");
    survival_mut(&mut g).command("give", "bat");
    c.line(survival(&g).objective() == "Find food", "armed, no food");
    survival_mut(&mut g).needs.water = 30.0;
    c.line(survival(&g).objective() == "Find something to drink", "thirsty, nothing to drink");
    survival_mut(&mut g).needs.water = 100.0;
    survival_mut(&mut g).command("give", "beans");
    survival_mut(&mut g).needs.food = 30.0;
    c.line(survival(&g).objective() == "Hungry: eat something", "hungry, with beans");
    survival_mut(&mut g).needs.food = 100.0;
    c.line(survival(&g).objective() == "Dark in 10:00, stock up", "fed and armed: the countdown");
    survival_mut(&mut g).clock.set("18:30");
    let line = survival(&g).objective();
    println!("      {}", line);
    c.line(line == "Dark in 1:53, get indoors or be ready" && line.len() <= 40, "armed at dusk");
    survival_mut(&mut g).command("give", "bandage");
    survival_mut(&mut g).needs.bleed();
    c.line(survival(&g).objective().starts_with("Bleeding: press "), "bleeding, with a bandage");

    // steps longer than hours: nothing is missed
    let mut g = game("08:00", "0.02");
    let mut w = Seen::new();
    watch(&mut g, 120, &mut w);
    let s = survival(&g);
    let (mut warns, mut falls, mut dawns) = (0, 0, 0);
    for word in w.events.split(' ') {
        if word.starts_with("warn") {
            warns += 1;
        } else if word.starts_with("night") {
            falls += 1;
        } else if word.starts_with("dawn") {
            dawns += 1;
        }
    }
    println!("      steps of two hours: day {}, {} warnings, {} nights, {} dawns", s.clock.day, warns, falls, dawns);
    c.line(falls >= 9 && falls == s.night.nights && warns >= falls && warns <= falls + 1 && dawns == s.night.lived && falls - dawns <= 1, "long steps miss no warning, night or dawn");
}
