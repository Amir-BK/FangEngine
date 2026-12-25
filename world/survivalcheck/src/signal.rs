// The radio tower's signal (docs/design/landmarks.md, "The signal"): its Morse reads back as its text, it fades with distance, the switch in
// the hall is reached on foot and toggles, the long night at full power, the answer and its big crate, and the car radio.

use fang::host::{Input, KEY_E, KEY_R, KEY_T, KEY_UP};
use fang::math::{atan2, PI};
use survival::item;
use survival::mode::{Mode, ARCADE, HARDCORE};
use survival::needs::Needs;
use survival::night;
use survival::signal::{self, METRE};
use worldgen::places::HALL;
use worldlib::game::Game;
use worldlib::survive::EventKind;
use worldlib::survive_crate::Crate;
use worldlib::survive_signal::{self, Station, AT_TOWER, CAR_RADIO, SILENT};
use worldlib::transmitter::SWITCH;

use crate::harness::{frame, new_game, set_all_doors, survival, survival_mut, Check};

const STEP: f32 = 0.1;

fn keys(k: u64) -> Input {
    let mut i = Input::idle(STEP);
    i.keys = k;
    i
}

// A step that keeps the player well and alone.
fn step(g: &mut Game, k: u64) {
    frame(g, &keys(k));
    survival_mut(g).needs = Needs::new();
    survival_mut(g).foes.list.clear();
}

fn put(g: &mut Game, p: (f64, f64)) {
    g.teleport(p.0, p.1, -PI / 2.0);
    for _f in 0..3 {
        step(g, 0);
    }
}

// What a listener makes of the key: by the lengths of what he hears and of the silences.
fn decode(text: &str) -> String {
    let each = signal::UNIT / 4.0;
    let mut out = String::new();
    let mut mark = String::new();
    let mut run = 0;
    let mut was = false;
    let steps = (signal::sent(text, 0.0).length / each) as usize + 40;
    for k in 0..steps {
        let down = signal::sent(text, (k as f64 + 0.5) * each).down;
        if down == was {
            run += 1;
            if !down && run == 8 && !mark.is_empty() {
                // two dots of silence end a letter
                for c in b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,".iter() {
                    if signal::code(*c) == mark.as_str() {
                        out.push(*c as char);
                    }
                }
                mark.clear();
            }
            continue;
        }
        if was {
            mark.push(if run > 8 { '-' } else { '.' });
        } else if run >= 20 && !out.is_empty() {
            out.push(' ');
        }
        was = down;
        run = 1;
    }
    out
}

fn island(mode: Mode) -> Game {
    let mut g = Game::with_options(6, true, true, true);
    g.mode = mode;
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_sea(true);
    g.set_roads(true);
    g.enable_survival();
    survival_mut(&mut g).director.on = false;
    step(&mut g, 0);
    g
}

// The night from just before it falls to just after dawn, at `from` of the tower; how many came.
fn night_at(g: &mut Game, from: (f64, f64)) -> (usize, u32) {
    night_with(g, from, |_g, _pulses| {})
}

// The same, with something done as soon as so many pulses of it have come.
fn night_with<F: Fn(&mut Game, usize)>(g: &mut Game, from: (f64, f64), then: F) -> (usize, u32) {
    survival_mut(g).clock.set("19:00");
    put(g, from);
    survival_mut(g).clock.set("19:59");
    let mut came = 0;
    let mut dawns = 0;
    let mut pulses = 0;
    for _f in 0..2500 {
        step(g, 0);
        if survival(g).night.pulses != pulses {
            pulses = survival(g).night.pulses;
            then(g, pulses);
        }
        for e in survival(g).events.iter() {
            if e.kind == EventKind::Pack {
                came += e.amount as usize;
            } else if e.kind == EventKind::Dawn {
                dawns += 1;
            }
        }
        if dawns > 0 {
            break;
        }
    }
    (came, dawns)
}

// Hardcore: the tower hums and sends as ever, but its switch is dead: nobody is sent by night and nothing falls from the sky.
fn hardcore(c: &mut Check) {
    let mut g = island(HARDCORE);
    let at = match to_switch(c, &mut g) {
        Some(a) => a,
        None => return,
    };
    let s = survival(&g);
    c.line(s.signal.at_switch && s.signal.source == AT_TOWER && s.use_prompt().unwrap_or_default() == "The switch is dead", "hardcore: the loudspeaker plays, and the switch says that it is dead");
    step(&mut g, KEY_E);
    let thrown = survival(&g).events.iter().any(|e| e.kind == EventKind::FullPower);
    let said = survival_mut(&mut g).command("tower", "on").unwrap_or_default();
    step(&mut g, 0);
    c.line(!thrown && !survival(&g).signal.full() && said == "not in hardcore survival", "neither E nor the console gives it full power");
    if let Some(s) = g.survival.as_mut() {
        s.find_note(&g.world);
    }
    c.line(!survival(&g).signal.note_found, "and no note in the hall speaks of it");
    survival_mut(&mut g).set_clock(Some("19:00".to_string()), Some("3".to_string()));
    let (came, dawns) = night_at(&mut g, (at.tower.0 + 1100.0, at.tower.1));
    c.line(dawns == 1 && came == 0 && survival(&g).drops.answer.is_none(), "a night under it: nobody comes and nothing answers");
}

fn pure(c: &mut Check) {
    let answer = signal::answer(30000.0, -30000.0);
    let mut all = true;
    for text in signal::MESSAGES.iter().copied().chain([answer.as_str(), "0123456789"]) {
        let back = decode(text);
        if back != text {
            println!("      sent {} read {}", text, back);
            all = false;
        }
    }
    c.line(all, "the Morse reads back as the text, answer and figures too");
    c.line(answer == "WE HEAR YOU. LOOK NORTH EAST, 1300 M.", &answer);
    let longest = signal::MESSAGES.iter().map(|m| signal::sent(m, 0.0).length).fold(0.0, f64::max);
    println!("      the longest message takes {:.0} s", longest);
    let mut last = 1.0;
    let mut falls = true;
    for k in 0..300 {
        let q = signal::reception(k as f64 * 100.0);
        falls = falls && q <= last && q > 0.0;
        last = q;
    }
    c.line(falls && signal::reception(1500.0) == 1.0 && (signal::reception(6000.0) - 0.5).abs() < 1.0e-9 && signal::reception(12000.0) < 0.1, "it is received worse the farther: clear to 1.5 km, half at 6 km, a trace beyond 12 km");
    let through = |q: f64| (0..2000).filter(|i| signal::gets(7, 1, *i, q)).count();
    c.line(through(1.0) == 2000 && through(0.5) > 900 && through(0.5) < 1100 && through(0.08) < 240, "so many of the letters get through");
    c.line(signal::which(0) == 0 && signal::which(5) == 5 && signal::which(6) == 3 && signal::which(9) == 3, "the messages in order, then the last three over and over");
    let gaps = (0..200).map(|n| signal::gap(99, n)).fold((1000.0, 0.0), |a: (f64, f64), v| (a.0.min(v), a.1.max(v)));
    c.line(gaps.0 >= 60.0 && gaps.1 <= 90.0, "a minute to a minute and a half of hum between them");
}

// In from the yard to the switch, on foot; where the tower and the switch are.
fn to_switch(c: &mut Check, g: &mut Game) -> Option<Station> {
    let at = survival(g).signal.station?;
    let yard = g.world.cache.laid(&g.world.seed).and_then(|r| r.places.tower.as_ref().map(|t| t.at))?;
    // the plan's x and y (worldlib's transmitter.rs) in the world, as in place_tower.rs
    let plan = |x: f64, y: f64| yard.at(HALL[0] - HALL[2] * 0.5 + x, HALL[1] + HALL[3] * 0.5 - y);
    put(g, plan(240.0, 560.0));
    for _f in 0..20 {
        step(g, 0);
    }
    set_all_doors(g, true);
    step(g, 0);
    c.line(!survival(g).signal.at_switch && !survive_signal::switch_in_reach(&g.world, &at, g.ch.x, g.ch.y, g.ch.z), "the switch is not worked from outside");
    // in at the door, round the tuning coil, up to the panel
    let ways = [plan(240.0, 470.0), plan(240.0, 380.0), plan(345.0, 300.0), plan(385.0, 80.0), plan(SWITCH[0], 45.0)];
    for p in ways {
        for _f in 0..400 {
            let (dx, dy) = (p.0 - g.ch.x, p.1 - g.ch.y);
            if dx * dx + dy * dy < 14.0 * 14.0 {
                break;
            }
            g.boom.yaw = atan2(-(dx as f32), -(dy as f32));
            step(g, KEY_UP);
        }
    }
    g.boom.yaw = atan2(-((at.switch.0 - g.ch.x) as f32), -((at.switch.1 - g.ch.y) as f32));
    for _f in 0..5 {
        step(g, 0);
    }
    Some(at)
}

fn hall(c: &mut Check, g: &mut Game) {
    let at = match to_switch(c, g) {
        Some(a) => a,
        None => return,
    };
    let prompt = survival(g).use_prompt().unwrap_or_default();
    println!("      at the switch: {} ({:.0} off)", prompt, ((g.ch.x - at.switch.0) * (g.ch.x - at.switch.0) + (g.ch.y - at.switch.1) * (g.ch.y - at.switch.1)).sqrt());
    c.line(prompt == "Switch the tower to full power" && survival(g).signal.in_hall && survival(g).signal.source == AT_TOWER, "from the door to the switch on foot, and the loudspeaker plays");
    step(g, KEY_E);
    let first = survival(g).events.iter().any(|e| e.kind == EventKind::FullPower && e.amount == 2.0);
    step(g, 0);
    c.line(first && survival(g).signal.full() && survival(g).use_prompt().unwrap_or_default() == "Switch the tower back to its hum", "E switches the tower to full power, and it is said");
    step(g, KEY_E);
    step(g, 0);
    c.line(!survival(g).signal.full(), "and E switches it back");
    if let Some(s) = g.survival.as_mut() {
        s.find_note(&g.world);
    }
    c.line(survival(g).note_text().0 == "The switch in the hall wakes all of them.", "the first drawer in the hall has the note about it");
}

fn long_night(c: &mut Check, g: &mut Game) {
    let at = match survival(g).signal.station {
        Some(a) => a,
        None => return,
    };
    survival_mut(g).set_clock(Some("19:00".to_string()), Some("3".to_string()));
    let near = (at.tower.0 + 1100.0, at.tower.1);
    let far = (at.tower.0 + 300.0 * METRE, at.tower.1);

    let (came, dawns) = night_at(g, near);
    let n = survival(g).night.nights;
    println!("      night {}, at the tower, switch off: {} came", n, came);
    c.line(dawns == 1 && came == night::pack_size(n) && survival(g).drops.answer.is_none(), "with the switch off the night is as ever, and nothing answers");
    survival_mut(g).command("tower", "on");
    let (came, dawns) = night_at(g, far);
    let n = survival(g).night.nights;
    println!("      night {}, 300 m off at full power: {} came", n, came);
    c.line(dawns == 1 && came == night::pack_size(n) && survival(g).drops.answer.is_none(), "far from the tower at full power half of them, and no answer");

    // gone before the last pulse; and the switch thrown only when it is night already
    let (_, dawns) = night_with(g, near, |g, k| {
        if k == 2 {
            put(g, far);
        }
    });
    c.line(dawns == 1 && survival(g).drops.answer.is_none(), "who leaves before the last of them come has no answer");
    survival_mut(g).command("tower", "off");
    let (came, dawns) = night_with(g, near, |g, k| {
        if k == 1 {
            survival_mut(g).command("tower", "on");
        }
    });
    let n = survival(g).night.nights;
    let most = night::pulse_size(n, 0) + night::full_pulse(n, 1) + night::full_pulse(n, 2);
    c.line(dawns == 1 && came == most && survival(g).drops.answer.is_some() && survival(g).signal.full(), "who throws the switch when night has fallen is answered too");
    survival_mut(g).drops.answer = None;

    let (came, dawns) = night_at(g, near);
    let n = survival(g).night.nights;
    let full = night::full_pulse(n, 0) + night::full_pulse(n, 1) + night::full_pulse(n, 2);
    println!("      night {}, at the tower at full power: {} came", n, came);
    c.line(dawns == 1 && came == full && full == night::horde_size(n), "at the tower at full power all of them");
    let d = match survival(g).drops.answer {
        Some(d) => d,
        None => {
            c.line(false, "and after dawn the answer's crate");
            return;
        }
    };
    let off = ((d.x - g.ch.x) * (d.x - g.ch.x) + (d.y - g.ch.y) * (d.y - g.ch.y)).sqrt() / METRE;
    c.line(off > 990.0 && off < 1510.0 && !d.open, &format!("and after dawn the answer's crate, {:.0} m off", off));
    // one more has come down beside the player: the screen points to that until the message has been heard, 150 m from the tower
    let mut other: Crate = d;
    other.n = 0;
    other.x -= 300.0;
    survival_mut(g).drops.lying = Some(other);
    let small = survival(g).crate_ahead().map(|c| c.1) == Some(false);
    put(g, (at.tower.0 + 150.0 * METRE, at.tower.1));
    let before = survival(g).signal.all_said();
    let mut read = String::new();
    let mut hummed = 0;
    let mut steps = 0;
    while steps < 1200 && survival(g).signal.other_sender() {
        step(g, 0);
        if survival(g).signal.buzzing() && survival(g).signal.other_sender() {
            hummed += 1;
        }
        read = survival(g).signal.line().unwrap_or("").to_string();
        steps += 1;
    }
    println!("      heard 150 m from the tower: {}", read);
    c.line(read.starts_with("WE HEAR YOU. LOOK ") && hummed == 0, "the hum stops and another answers");
    c.line(small && !before && survival(g).crate_ahead().map(|c| c.0.n) == Some(d.n), "only then does the screen point to its crate, and until then to another one");
    survival_mut(g).drops.lying = None;
    let mut hum = 0;
    for _f in 0..100 {
        step(g, 0);
        if survival(g).signal.buzzing() {
            hum += 1;
        }
    }
    c.line(hum > 20 && survival(g).drops.answer.map(|x| x.n) == Some(d.n), "then the tower hums again, and it was one crate");

    let mut big = Vec::new();
    let mut usual = Vec::new();
    survival::loot::crate_contents(d.n, &mut big);
    for k in 0..3 {
        survival::loot::crate_contents(d.n - survival::loot::BIG_CRATE + k, &mut usual);
    }
    let count = |v: &Vec<survival::bag::Stack>| v.iter().map(|s| s.count as u32).sum::<u32>();
    let guns = big.iter().filter(|s| s.item == item::SMG || s.item == item::SHOTGUN || s.item == item::RIFLE).count();
    c.line(guns == 3 && count(&big) == count(&usual), &format!("it holds what three crates do: {} things, {}", count(&big), count(&usual)));

    // over there
    put(g, (d.x + 60.0, d.y));
    for _f in 0..100 {
        step(g, 0);
    }
    let d = survival(g).drops.answer.unwrap_or(d);
    let dry = d.z >= g.world.water(d.x, d.y) + 5.0 && d.high <= 0.0;
    put(g, (d.x + 46.0, d.y));
    g.boom.yaw = atan2((d.x + 46.0 - d.x) as f32, 0.0);
    for _f in 0..3 {
        step(g, 0);
    }
    let prompt = survival(g).use_prompt().unwrap_or_default();
    step(g, KEY_E);
    for _f in 0..80 {
        step(g, 0);
    }
    println!("      at the crate: {} at {:.0} {:.0}", prompt, d.x, d.y);
    c.line(dry && prompt == "Search supply crate" && survival(g).drops.answer.map(|x| x.open) == Some(true), "it lies dry where one can get at it, and opened it leaves the map");
}

fn radio(c: &mut Check, g: &mut Game) {
    let at = match survival(g).signal.station {
        Some(a) => a,
        None => return,
    };
    let mut quality = [0.0f64; 2];
    let mut read = [0usize; 2];
    let places = [at.tower.0 + 500.0 * METRE, at.tower.0 - 2500.0 * METRE];
    survival_mut(g).drops.wait = 1.0e9;
    let start = (at.tower.0 + 300.0 * METRE, at.tower.1);
    put(g, start);
    step(g, KEY_T);
    c.line(!survival(g).signal.radio && survival(g).signal.source == SILENT, "on foot there is no radio");
    for turn in 0..2 {
        let x = places[turn];
        put(g, (x, at.tower.1));
        let (px, py) = (g.ch.x, g.ch.y);
        if let Some(cars) = g.cars.as_mut() {
            cars.put_driven(&g.world, px, py, 0.0, 0, 0);
        }
        step(g, 0);
        if turn == 0 {
            step(g, KEY_T);
            step(g, 0);
            step(g, KEY_R); // (the gun's)
            step(g, 0);
        }
        quality[turn] = survival(g).signal.quality;
        c.line(survival(g).signal.radio && survival(g).signal.source == CAR_RADIO, if turn == 0 { "T turns the radio on in a car, and R leaves it on" } else { "and it is on in the next one" });
        for _f in 0..2000 {
            step(g, 0);
            if let Some(line) = survival(g).signal.line() {
                read[turn] = read[turn].max(line.bytes().filter(|b| *b != b'.' && *b != b' ').count());
            }
        }
        if let Some(cars) = g.cars.as_mut() {
            cars.driven = None;
        }
        step(g, 0);
    }
    println!("      reception {:.2} at 0.5 km with {} letters read, {:.2} at 2.5 km with {}", quality[0], read[0], quality[1], read[1]);
    c.line(quality[0] == 1.0 && quality[1] < 1.0 && read[0] > 10, "near the tower the messages are read in the car");
}

pub fn run(c: &mut Check) {
    pure(c);
    let mut g = island(ARCADE);
    c.line(survival(&g).signal.station.is_some(), "the island's tower is on the air");
    hall(c, &mut g);
    long_night(c, &mut g);
    radio(c, &mut g);
    hardcore(c);

    let mut g = new_game();
    let (x, y) = (g.ch.x, g.ch.y);
    if let Some(cars) = g.cars.as_mut() {
        cars.put_driven(&g.world, x, y, 0.0, 0, 0);
    }
    step(&mut g, 0);
    step(&mut g, KEY_T);
    let mut any = false;
    for _f in 0..1200 {
        step(&mut g, 0);
        any = any || survival(&g).signal.buzzing() || survival(&g).signal.keyed() || survival(&g).signal.line().is_some();
    }
    c.line(survival(&g).signal.station.is_none() && survival(&g).signal.source == CAR_RADIO && survival(&g).signal.quality == 0.0 && !any, "without the tower the radio has only noise");
    let said = survival_mut(&mut g).command("tower", "on").unwrap_or_default();
    c.line(said == "no radio tower here" && !survival(&g).signal.full(), "and no switch");
}
