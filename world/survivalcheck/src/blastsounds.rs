// blastsounds - what is heard of the explosives (survive_sounds.rs, sounds/blast.patch): every kind of blast rings its preset, late and dull
// from far off and not at all from very far; the pin, the thud, the set-down, the charge's beeps, the pipe bomb's hiss and the tone in the ears
// each ring once, and none is louder than a charge near by. (How loud the samples are and that nothing clips is tools/hear.sh's to say.)

use survival::blast;
use survival::item;
use survival::weapon;
use worldlib::game::Game;
use worldlib::sounding::{self, Emitter};
use worldlib::survive::{Event, EventKind};
use worldlib::survive_blast::Lit;
use worldlib::survive_fight::Sent;
use worldlib::survive_sounds::{report_of, Once, Ring};
use worldlib::town;

use crate::doors::quiet;
use crate::harness::{new_game, survival_mut, Check, DT};

const METRE: f64 = 100.0 / 3.0; // game units
const PRESETS: [&str; 6] = ["grenade", "pipe", "charge", "gas", "fuel", "crash"]; // by survival::blast's kinds

// One event so far east of the player, and what rings and is heard of it.
fn heard(g: &mut Game, kind: EventKind, off: f64, amount: f64) -> (Once, Vec<Emitter>) {
    let (x, y, z) = (g.ch.x + off, g.ch.y, g.ch.z);
    survival_mut(g).events.clear();
    survival_mut(g).events.push(Event { kind: kind, x: x, y: y, z: z, amount: amount });
    let mut once = Once::new();
    let mut out = Vec::new();
    sounding::sounds(g, &mut once, DT, &mut out);
    out.retain(|e| e.patch == "blast");
    survival_mut(g).events.clear();
    (once, out)
}

fn ours(once: &Once) -> Vec<Ring> {
    once.rings.iter().filter(|r| r.patch == "blast").map(|r| r.clone()).collect()
}

fn input(r: &Ring, name: &str) -> f32 {
    r.inputs.iter().find(|i| i.0 == name).map_or(-1.0, |i| i.1)
}

fn lit(kind: u8, what: item::ItemId, id: u32, at: [f64; 3]) -> Lit {
    Lit { id: id, kind: kind, what: what, at: at, v: [0.0; 3], off: [0.0, 0.0, 1.0], yaw: 0.0, roll: 0.0, age: 0.0, left: 5.0, by: 0, lies: 0.0 }
}

// A shot: near by the gun's own sound, at once; from far off its report, as late as sound takes; from too far nothing, and it is said why.
fn shots(c: &mut Check, g: &mut Game) {
    let presets = std::fs::read_to_string("sounds/report.presets").unwrap_or(String::new());
    let rings = |g: &mut Game, w: u8, metres: f64| -> (Vec<Ring>, bool) {
        let once = heard(g, EventKind::NpcShot, metres * METRE, w as f64).0;
        let silent = once.quiet.iter().any(|q| q.0 == EventKind::NpcShot);
        (once.rings.iter().filter(|r| r.patch == "gun" || r.patch == "report").map(|r| r.clone()).collect(), silent)
    };
    let mut wrong: Vec<&str> = Vec::new();
    for w in 0..weapon::COUNT as u8 {
        let (preset, reach) = report_of(w);
        if !weapon::def(w).gun || reach <= 0.0 {
            continue; // (a crossbow has no report)
        }
        let (near, _) = rings(g, w, 30.0);
        let (far, _) = rings(g, w, 800.0);
        let (gone, said) = rings(g, w, reach as f64 * 1.4 + 20.0);
        let named = presets.lines().any(|l| l.trim_end() == format!("preset {}", preset));
        let ok = near.len() == 1 && near[0].patch == "gun" && near[0].age == 0.0 && far.len() == 1 && far[0].patch == "report" && far[0].preset == preset && (far[0].age + 2.34).abs() < 0.05;
        if !(ok && named && gone.is_empty() && said) {
            wrong.push(weapon::def(w).name);
        }
    }
    c.line(wrong.is_empty(), &format!("every gun is heard at once from 30 m, as a report 2.3 s later from 800 m, and not at all past its reach ({})", wrong.join(", ")));
}

// A round that comes past the ear cracks before its gun is heard, also from near by; not one that flies away, goes into the ground or far to the side,
// and one slower than sound only hums.
fn cracks(c: &mut Check, g: &mut Game) {
    let mut past = |w: u8, metres: f64, to: [f64; 3]| -> (Option<Ring>, Option<Ring>) {
        // from a hand's height over the camera's, so far east, to a point `to` metres from the ear
        let by = [g.ch.x + metres * METRE, g.ch.y, g.ch.z];
        let from = [by[0], by[1], g.cam.alt];
        let d = [g.cam.x + to[0] * METRE - from[0], g.cam.y + to[1] * METRE - from[1], to[2] * METRE];
        let long = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        survival_mut(g).fight.sent.push(Sent { weapon: w, by: by, from: from, dir: [d[0] / long, d[1] / long, d[2] / long], sure: false });
        let once = heard(g, EventKind::NpcShot, metres * METRE, w as f64).0;
        survival_mut(g).fight.sent.clear();
        let of = |crack: bool| once.rings.iter().find(|r| (r.patch == "crack") == crack).map(|r| r.clone());
        (of(true), of(false))
    };
    let mut said = String::new();
    let mut ok = true;
    for metres in [30.0, 60.0] {
        match past(weapon::RIFLE, metres, [0.0, 1.5, 0.0]) {
            (Some(k), Some(gun)) => {
                ok = ok && k.preset == "rifle" && k.age < 0.0 && gun.age < k.age - 0.02 && k.reach > 0.0;
                said.push_str(&format!(" from {} m after {:.2} s and {:.2} s;", metres, -k.age, -gun.age));
            }
            _ => ok = false,
        }
    }
    c.line(ok, &format!("a rifle's round past the ear cracks, and then the gun is heard:{}", said));
    let away = past(weapon::RIFLE, 30.0, [500.0, 1.5, 0.0]);
    let earth = past(weapon::RIFLE, 60.0, [30.0, 0.0, -8.0]);
    let aside = past(weapon::RIFLE, 60.0, [0.0, 200.0, 0.0]);
    let none = [&away, &earth, &aside].iter().all(|r| r.0.is_none() && r.1.as_ref().map_or(false, |gun| gun.age > -0.02 || gun.patch == "report"));
    c.line(none, "one that flies away, goes into the ground or far to the side does not, and the gun is heard at once as ever");
    let slow = past(weapon::PISTOL, 50.0, [0.0, 1.0, 0.0]).0;
    c.line(slow.map_or(false, |r| r.preset == "hum"), "a pistol's from 50 m is slower than sound by then: it hums");
}

pub fn run(c: &mut Check) {
    let mut g = new_game();
    quiet(&mut g, 0, 30);
    survival_mut(&mut g).bag.clear();
    let presets = std::fs::read_to_string("sounds/blast.presets").unwrap_or(String::new());
    let has = |name: &str| -> bool { presets.lines().any(|l| l.trim_end() == format!("preset {}", name)) };
    let all = ["pin", "bounce", "lay", "beep", "fuse", "ears"];
    let named = PRESETS.iter().chain(all.iter()).all(|p| has(p));
    c.line(named, "sounds/blast.presets has a preset for every kind of blast and for every other sound of the explosives");

    // near: at once, with its crack
    let mut ok = true;
    let mut loudest = 0.0f32;
    let mut said = String::new();
    for k in 0..blast::KINDS as u8 {
        let (once, out) = heard(&mut g, EventKind::Explodes, 10.0 * METRE, k as f64);
        let r = ours(&once);
        ok = ok && r.len() == 1 && out.len() == 1 && r[0].preset == PRESETS[k as usize] && r[0].age == 0.0 && input(&r[0], "far") == 0.0 && out[0].gain <= 1.0;
        if let Some(r) = r.first() {
            said.push_str(&format!(" {} {:.0} m", r.preset, r.near));
            if k != blast::CHARGE {
                loudest = loudest.max(r.near);
            }
        }
    }
    let charge = ours(&heard(&mut g, EventKind::Explodes, 10.0 * METRE, blast::CHARGE as f64).0);
    c.line(ok, &format!("every kind of blast is heard at once from 10 m:{}", said));
    let top = charge.len() == 1 && charge[0].near > loudest && charge[0].near >= 10.0;
    c.line(top, "a packed charge carries the farthest, and at 10 m it is at its full loudness");

    // far off: later, without the crack; too far off: not at all
    let r = ours(&heard(&mut g, EventKind::Explodes, 342.0 * METRE, blast::GRENADE as f64).0);
    let ear = r.first().map_or(0.0, |r| ((r.x - g.cam.x) * (r.x - g.cam.x) + (r.y - g.cam.y) * (r.y - g.cam.y)).sqrt()); // (the camera's, some metres from the player)
    let late = r.len() == 1 && (r[0].age as f64 + ear / 11400.0).abs() < 0.001 + DT as f64 && (input(&r[0], "far") as f64 - (ear - 2000.0) / 12000.0).abs() < 0.01;
    c.line(late, &format!("from 342 m it comes {:.2} s later and its crack is all but gone (far {:.2})", -r.first().map_or(0.0, |r| r.age), r.first().map_or(0.0, |r| input(r, "far"))));
    let (mut once, _) = heard(&mut g, EventKind::Explodes, 342.0 * METRE, blast::CHARGE as f64);
    let (mut waited, mut out) = (0.0f32, Vec::new());
    while out.is_empty() && waited < 3.0 {
        sounding::sounds(&g, &mut once, DT, &mut out);
        out.retain(|e| e.patch == "blast");
        waited += DT;
    }
    c.line(waited > 0.9 && waited < 1.1, &format!("nothing of it is heard before the sound has come: {:.2} s", waited));
    let r = ours(&heard(&mut g, EventKind::Explodes, 1500.0 * METRE, blast::CHARGE as f64).0);
    c.line(r.len() == 1 && (r[0].age + 4.39).abs() < 0.05 && r[0].reach > 1500.0, "from 1500 m a charge is heard, 4.4 s later");
    let (once, out) = heard(&mut g, EventKind::Explodes, 7100.0 * METRE, blast::CHARGE as f64);
    c.line(ours(&once).is_empty() && out.is_empty() && once.quiet.iter().any(|q| q.0 == EventKind::Explodes), "from 7100 m nothing is heard of it");
    shots(c, &mut g);
    cracks(c, &mut g);

    // in the open and in a house
    let open = ours(&heard(&mut g, EventKind::Explodes, 10.0 * METRE, 0.0).0);
    let house = g.world.slots.iter().flat_map(|s| s.open.iter()).map(|h| h.spec).next();
    match house {
        Some(s) => {
            let (x, y) = town::house_centre(&s);
            let z = s.base + worldlib::housewalk::GROUND_UP;
            let indoors = g.world.indoors(x, y, z);
            survival_mut(&mut g).events.clear();
            survival_mut(&mut g).events.push(Event { kind: EventKind::Explodes, x: x, y: y, z: z, amount: 0.0 });
            let mut once = Once::new();
            once.step(&g, DT);
            survival_mut(&mut g).events.clear();
            let r = ours(&once);
            let ok = indoors && r.len() == 1 && input(&r[0], "walls") == 1.0 && open.len() == 1 && input(&open[0], "walls") < 1.0;
            c.line(ok, &format!("in a house it rings among walls (walls 1), outside less (walls {:.1})", open.first().map_or(-1.0, |r| input(r, "walls"))));
        }
        None => c.line(false, "a house with rooms for a blast to go off in"),
    }

    // the thud by how hard, and a thing set down
    let soft = ours(&heard(&mut g, EventKind::Bounces, 100.0, 60.0).0);
    let hard = ours(&heard(&mut g, EventKind::Bounces, 100.0, 500.0).0);
    let ok = soft.len() == 1 && hard.len() == 1 && soft[0].preset == "bounce" && hard[0].gain > soft[0].gain && input(&hard[0], "hard") > input(&soft[0], "hard") && hard[0].gain <= 1.0;
    c.line(ok, "a thing that strikes is heard, the harder the louder and the brighter");
    let laid = ours(&heard(&mut g, EventKind::Lays, 60.0, item::CHARGE as f64).0);
    c.line(laid.len() == 1 && laid[0].preset == "lay", "a thing set down is heard");

    // a charge beeps; a pipe bomb only hisses
    let at = [g.ch.x + 100.0, g.ch.y, g.ch.z];
    survival_mut(&mut g).blasts.lit.push(lit(blast::CHARGE, item::CHARGE, 1, at));
    let r = ours(&heard(&mut g, EventKind::Beeps, 100.0, 4.0).0);
    let beeps = r.iter().filter(|r| r.preset == "beep").count() == 1;
    survival_mut(&mut g).blasts.lit.clear();
    survival_mut(&mut g).blasts.lit.push(lit(blast::PIPE_BOMB, item::PIPE_BOMB, 2, at));
    let (mut once, _) = heard(&mut g, EventKind::Beeps, 100.0, 4.0);
    let r = ours(&once);
    let silent = !r.iter().any(|r| r.preset == "beep");
    c.line(beeps && silent, "a charge is heard to beep, a pipe bomb not");

    // the pipe bomb's hiss: one, where the bomb is, as long as it burns
    let hiss = r.iter().filter(|r| r.preset == "fuse").count() == 1;
    for l in survival_mut(&mut g).blasts.lit.iter_mut() {
        l.at[0] += 50.0;
    }
    for _n in 0..30 {
        once.step(&g, DT);
    }
    let r = ours(&once);
    let follows = r.len() == 1 && r[0].preset == "fuse" && (r[0].x - (at[0] + 50.0)).abs() < 0.001;
    survival_mut(&mut g).blasts.lit.clear();
    once.step(&g, DT);
    c.line(hiss && follows && ours(&once).is_empty(), "a lit pipe bomb hisses, once, from where it is, until it is gone");

    // the pin: as a grenade is taken in the fist, once
    let mut once = Once::new();
    let mut pins = Vec::new();
    for (held, what) in [(0.1, item::GRENADE), (0.2, item::GRENADE), (0.0, item::GRENADE), (0.1, item::GRENADE), (0.1, item::PIPE_BOMB)] {
        survival_mut(&mut g).blasts.held = held;
        survival_mut(&mut g).blasts.chosen = what;
        once.step(&g, DT);
        pins.push(ours(&once).iter().filter(|r| r.preset == "pin").count());
    }
    survival_mut(&mut g).blasts.held = 0.0;
    c.line(pins == vec![1, 1, 1, 2, 2], &format!("the pin is heard as a grenade is taken in the fist, not while it stays there: {:?}", pins));

    // the ears: as one is dazed, once, and not through walls
    let mut once = Once::new();
    let mut tones = Vec::new();
    for dazed in [0.9, 0.89, 0.5, 0.0, 0.4] {
        survival_mut(&mut g).blasts.dazed = dazed;
        once.step(&g, DT);
        tones.push(ours(&once).iter().filter(|r| r.preset == "ears").count());
    }
    survival_mut(&mut g).blasts.dazed = 0.0;
    let r = ours(&once);
    let ok = tones == vec![1, 1, 1, 1, 2] && r.iter().all(|r| r.inside.is_none() && r.gain <= 1.0);
    c.line(ok, &format!("who is dazed hears the tone, once each time: {:?}", tones));
}
