// model - the slot for a model as the driver of an NPC (docs/design/npcs.md, "Hooking up a model"): the rows of numbers are always as long and mean the
// same, Controls come back out of a row as they went in, and the guide's example, a "model" of a few weights set by hand, really walks an NPC about, by both ways in: a
// function of its own, and from outside.

use fang::rng::Rng;
use survival::npc::{Level, Nature, Role};
use survival::npcio::{controls_from, view_columns, Controls, Hand, Row, View, ANSWER, GO_ON, HANDS, PLACES, STAY, TURN, VERSION, WORDS};
use worldlib::survive_npcs::{Driver, Newcomer};

use crate::arena::{fight_watched, goes_to, open_ground, Fight, Side, GUNS};
use crate::{arena, step, survival, Tally};

fn any(r: &mut Rng) -> Controls {
    let mut c = Controls::still();
    c.ahead = r.next_f32() * 2.0 - 1.0;
    c.aside = r.next_f32() * 2.0 - 1.0;
    c.turn = (r.next_f32() * 2.0 - 1.0) * TURN;
    c.tilt = (r.next_f32() * 2.0 - 1.0) * TURN;
    c.sprint = r.next_f32() < 0.5;
    c.sneak = r.next_f32() < 0.5;
    c.aim = r.next_f32() < 0.5;
    c.fire = r.next_f32() < 0.5;
    c.reload = r.next_f32() < 0.5;
    c.act = r.next_f32() < 0.5;
    c.hand = HANDS[(r.next_u32() % HANDS.len() as u32) as usize];
    let g = r.next_u32() as usize % (PLACES + 2);
    c.goal = if g < PLACES { g as u8 } else if g == PLACES { GO_ON } else { STAY };
    c.say = (r.next_u32() % WORDS as u32) as u8;
    c
}

fn alike(a: &Controls, b: &Controls) -> bool {
    (a.ahead - b.ahead).abs() < 1.0e-5 && (a.aside - b.aside).abs() < 1.0e-5 && (a.turn - b.turn).abs() < 1.0e-5 && (a.tilt - b.tilt).abs() < 1.0e-5 && a.sprint == b.sprint && a.sneak == b.sneak && a.aim == b.aim && a.fire == b.fire && a.reload == b.reload && a.act == b.act && a.hand == b.hand && a.goal == b.goal && a.say == b.say
}

// The columns a hand-set "model" looks at, found by their names.
struct Columns {
    way_on: usize,
    way_cos: usize,
    way_sin: usize,
    there: usize,
    place: usize, // place0 is somewhere to go
}

fn columns() -> Columns {
    let mut r = Row::new(true);
    r.view(&View::new(Role::Fighter, Nature::Friendly));
    let at = |name: &str| {
        for k in 0..r.names.len() {
            if r.names[k] == name {
                return k;
            }
        }
        println!("FAIL  there is no column {}", name);
        std::process::exit(3);
    };
    Columns { way_on: at("way_on"), way_cos: at("way_cos"), way_sin: at("way_sin"), there: at("way_there"), place: at("place0.what_0") }
}

// The guide's example: a row in, a row out. It goes to the best place there is, walks where the way leads, and does there what there is to do.
fn weights(row: &[f32], c: &Columns) -> Vec<f32> {
    let mut out = vec![0.0; ANSWER];
    out[0] = row[c.way_cos] * row[c.way_on]; // ahead
    out[1] = -row[c.way_sin] * row[c.way_on]; // aside
    out[2] = row[c.way_sin] * 0.4; // turn towards it
    out[9] = row[c.there]; // act
    out[10] = 1.0; // Hand::Keep
    out[15] = 1.0 - row[c.place]; // the first place, if there is one
    out[15 + PLACES] = 0.5; // else on to where it was going
    out[15 + PLACES + 2] = 1.0; // says nothing
    out
}

// As a function of its own: `state` is what it remembers between two steps. A real one would have its weights in an array beside it.
fn own(v: &View, state: &mut Vec<f32>) -> Controls {
    if state.len() == 0 {
        state.push(0.0);
    }
    state[0] += 1.0;
    let mut r = Row::new(false);
    r.view(v);
    controls_from(&weights(&r.values, &columns()))
}

// One layer of a real one: `weights` has a row of the outputs for each input, and then the biases. The inner loop goes over the outputs, so that the compiler
// takes several at a time. `bent`: x / (1 + |x|) after it, a bend that costs nothing and is the same in every build.
fn layer(input: &[f32], weights: &[f32], bent: bool, out: &mut Vec<f32>) {
    let n = weights.len() / (input.len() + 1);
    out.clear();
    out.extend_from_slice(&weights[input.len() * n..]);
    for i in 0..input.len() {
        let x = input[i];
        let row = &weights[i * n..i * n + n];
        for k in 0..n {
            out[k] += x * row[k];
        }
    }
    if bent {
        for k in 0..n {
            out[k] = out[k] / (1.0 + out[k].abs());
        }
    }
}

// What an answer costs with two hidden layers of `wide`, the row and the reading of the answer with it, in microseconds: the best of many.
pub fn cost(wide: usize) -> f64 {
    let mut dice = Rng::new(5);
    let mut some = |n: usize| -> Vec<f32> {
        let mut v = Vec::new();
        for _ in 0..n {
            v.push((dice.next_f32() - 0.5) * 0.2);
        }
        v
    };
    let (a, b, c) = (some((view_columns() + 1) * wide), some((wide + 1) * wide), some((wide + 1) * ANSWER));
    let v = View::new(Role::Bandit, Nature::Hostile);
    let mut r = Row::new(false);
    let (mut x, mut y, mut z) = (Vec::new(), Vec::new(), Vec::new());
    let mut best = 1.0e9;
    let mut kept = 0.0;
    for _ in 0..400 {
        let start = std::time::Instant::now();
        for _ in 0..10 {
            r.view(&v);
            layer(&r.values, &a, true, &mut x);
            layer(&x, &b, true, &mut y);
            layer(&y, &c, false, &mut z);
            kept += controls_from(&z).ahead;
        }
        best = start.elapsed().as_secs_f64().min(best);
    }
    // (so that nothing of it can be left out)
    if kept.is_nan() { -1.0 } else { best * 1.0e6 / 10.0 }
}

// How far it walks in 10 seconds, how many places it gets to, and how often it was asked.
fn walks(outside: bool) -> (f64, usize, f32) {
    let mut g = arena(0.0, 0.0);
    for _ in 0..60 {
        step(&mut g);
    }
    let (x, y) = (g.ch.x, g.ch.y);
    let s = g.survival.as_mut().unwrap();
    let id = s.npc_spawn(&g.world, Newcomer { role: Role::Fighter, nature: Nature::Friendly, level: Level::Regular, band: 0, number: 0, at: [x + 100.0, y, 0.0], indoors: false, yaw: 0.0, kit: false });
    let i = s.npcs.at(id).unwrap_or(0);
    s.npcs.list[i].driver = if outside { Driver::Outside } else { Driver::Own(own, Vec::new()) };
    let mut from = s.npcs.list[i].place();
    let mut far: f64 = 0.0;
    let mut got: Vec<(u8, u32)> = Vec::new();
    let mut r = Row::new(false);
    let c = columns();
    for _ in 0..300 {
        step(&mut g);
        let s = survival(&mut g);
        if outside {
            // whoever steps the game reads the View and answers for the next step: one call of a model for all the NPCs there are
            r.view(&s.npcs.list[i].view);
            s.npcs.list[i].controls = controls_from(&weights(&r.values, &c));
        }
        let n = &s.npcs.list[i];
        let p = n.place();
        far += ((p[0] - from[0]) * (p[0] - from[0]) + (p[1] - from[1]) * (p[1] - from[1])).sqrt();
        from = p;
        if let Some(goal) = n.going.goal {
            if n.going.there && !got.contains(&(goal.what, goal.id)) {
                got.push((goal.what, goal.id));
            }
        }
    }
    let steps = match &survival(&mut g).npcs.list[i].driver {
        Driver::Own(_, state) => state[0],
        _ => 300.0,
    };
    (far, got.len(), steps)
}

pub fn run(t: &mut Tally) {
    let n = view_columns();
    let mut names = Row::new(true);
    names.view(&View::new(Role::Bandit, Nature::Hostile));
    let mut twice = 0;
    for a in 0..names.names.len() {
        for b in 0..a {
            if names.names[a] == names.names[b] {
                twice += 1;
            }
        }
    }
    t.line(names.values.len() == n && names.names.len() == n && twice == 0, &format!("a View is {} numbers, each with a name of its own", n));
    let mut r = Rng::new(77);
    // two inputs, three outputs: 2 * (1, 2, 3) - 1 * (4, 5, 6) + (0.5, 0.25, 0)
    let mut out = Vec::new();
    layer(&[2.0, -1.0], &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 0.5, 0.25, 0.0], false, &mut out);
    let plain = out == [-1.5, -0.75, 0.0];
    layer(&[2.0, -1.0], &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 0.5, 0.25, 0.0], true, &mut out);
    t.line(plain && (out[0] + 0.6).abs() < 1.0e-6 && out[2] == 0.0, "a layer of a network is its weights times its input, and its biases");
    let mut good = true;
    let mut row = Row::new(true);
    for _ in 0..2000 {
        let c = any(&mut r);
        row.controls(&c);
        good = good && row.values.len() == ANSWER && row.names.len() == ANSWER && alike(&c, &controls_from(&row.values));
    }
    t.line(good, &format!("Controls are {} numbers, and come out of them as they went in", ANSWER));
    let odd = [f32::NAN; ANSWER];
    let c = controls_from(&odd);
    t.line(c.ahead == 0.0 && c.turn == 0.0 && !c.fire && c.hand == Hand::Keep && controls_from(&[1.0; 3]) == Controls::still(), "numbers that are none, or too few, do nothing");
    let (far, got, steps) = walks(false);
    t.line(far > 300.0 && got > 0 && steps == 300.0, &format!("the guide's example walks as a function of its own: {} units and {} places in 10 seconds, asked {} times", far.round(), got, steps));
    let (far, got, _) = walks(true);
    t.line(far > 300.0 && got > 0, &format!("and from outside: {} units and {} places", far.round(), got));
}

// ---- rows to train one on ------------------------------------------------------------------------------------------------------------------------

// `npccheck rows FILE LEVEL straight|flying [FIGHTS]`: the scripted driver as a teacher. Fights of 1 to 3 against as many, with every gun at every distance; for every
// step of everybody in them a row of f32 (little-endian) goes to FILE: the fight, the NPC, its View and the Controls the script answered. FILE.txt names the columns.
pub fn rows(args: &[String]) {
    let level = Level::find(&args[1]).unwrap_or(Level::Elite);
    let flying = args.len() > 2 && args[2] == "flying";
    let fights = if args.len() > 3 { args[3].parse::<u32>().unwrap_or(20) } else { 20 };
    let mut g = arena(0.0, 0.0);
    let at = open_ground(&mut g);
    if !goes_to(&mut g, &at) {
        println!("no ground to fight on");
        return;
    }
    let mut names = Row::new(true);
    names.view(&View::new(Role::Fighter, Nature::Hostile));
    let mut told = format!("version {}\nfight\nnpc\n{}\n", VERSION, names.names.join("\n"));
    names.controls(&Controls::still());
    for n in names.names.iter() {
        told.push_str(&format!("answer.{}\n", n));
    }
    let mut bytes: Vec<u8> = Vec::new();
    let mut count = 0;
    let mut r = Row::new(false);
    for k in 0..fights {
        let mut dice = Rng::new(31 + k * 97);
        let gun = GUNS[(dice.next_u32() % GUNS.len() as u32) as usize];
        let size = 1 + (dice.next_u32() % 3) as usize;
        let side = || Side { levels: vec![level; size], gun: Some(gun.1) };
        let f = Fight { metres: gun.2[(dice.next_u32() % 3) as usize], flying: flying, limit: 60.0, seed: 40000 + k, prey: None, bandits: false };
        fight_watched(&mut g, &at, &[side(), side()], &f, &mut |n| {
            bytes.extend_from_slice(&(k as f32).to_le_bytes());
            bytes.extend_from_slice(&(n.id as f32).to_le_bytes());
            r.view(&n.view);
            for v in r.values.iter() {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
            r.controls(&n.controls);
            for v in r.values.iter() {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
            count += 1;
        });
    }
    let good = std::fs::write(&args[0], &bytes).is_ok() && std::fs::write(format!("{}.txt", args[0]), told).is_ok();
    println!("{} rows of {} numbers from {} fights{}", count, 2 + view_columns() + ANSWER, fights, if good { "" } else { ": could not be written" });
}
