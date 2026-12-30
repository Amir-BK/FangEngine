// firesounds - a fire is heard: a catch and a hiss ring their presets of sounds/fire.patch, what burns is a loop of sounds/blaze.patch for as long
// as it does, at most three of them, the nearest, and dull through walls.

use survival::breaking;
use survival::needs::Needs;
use worldlib::game::Game;
use worldlib::housewalk::to_world;
use worldlib::sounding::{self, Emitter};
use worldlib::survive::{Event, EventKind};
use worldlib::survive_sounds::Once;
use worldlib::town::{self, HouseSpec};

use crate::harness::{frame, input, new_game, survival_mut, Check, DT};

fn wait(g: &mut Game, frames: u32) {
    for _n in 0..frames {
        survival_mut(g).needs = Needs::new();
        survival_mut(g).foes.list.clear();
        frame(g, &input(0, 0));
    }
}

fn heard(g: &mut Game, patch: &str) -> Vec<Emitter> {
    let mut once = Once::new();
    let mut out = Vec::new();
    sounding::sounds(g, &mut once, DT, &mut out);
    out.retain(|e| e.patch == patch);
    out
}

// Has sounds/NAME.presets each of these? (That the patches load and what they sound like is tools/hear.sh's.)
fn has(name: &str, wanted: &[&str]) -> bool {
    let presets = std::fs::read_to_string(format!("sounds/{}.presets", name)).unwrap_or(String::new());
    wanted.iter().all(|w| presets.lines().any(|l| l.trim_end() == format!("preset {}", w)))
}

pub fn run(c: &mut Check) {
    c.line(has("fire", &["bottle", "catches", "room", "hiss"]) && has("blaze", &["house", "open"]), "the fire's presets are there");
    let mut g = new_game();
    g.world.set_rich(true);
    survival_mut(&mut g).foes.nobody = true;
    survival_mut(&mut g).newcomer = false;
    wait(&mut g, 60);
    c.line(heard(&mut g, "blaze").is_empty(), "where nothing burns there is nothing to hear");

    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    let mut ok = true;
    for (kind, amount, preset) in [(EventKind::Catches, breaking::PARTITION as f64, "room"), (EventKind::Catches, breaking::PLANKS as f64, "catches"), (EventKind::Hisses, 0.0, "hiss")] {
        survival_mut(&mut g).events.clear();
        survival_mut(&mut g).events.push(Event { kind: kind, x: x + 100.0, y: y, z: z, amount: amount });
        let out = heard(&mut g, "fire");
        ok = ok && out.len() == 1 && out[0].preset == preset && out[0].once.is_some();
    }
    survival_mut(&mut g).events.clear();
    c.line(ok, "what takes fire and what is put out ring their presets");

    // four houses alight: three loops
    let mut all: Vec<HouseSpec> = Vec::new();
    for slot in g.world.slots.iter().filter(|s| s.live) {
        for h in slot.open.iter() {
            all.push(h.spec);
        }
    }
    let far = |s: &HouseSpec| -> f64 {
        let (a, b) = town::house_centre(s);
        (a - x) * (a - x) + (b - y) * (b - y)
    };
    all.sort_by(|a, b| far(a).partial_cmp(&far(b)).unwrap_or(std::cmp::Ordering::Equal));
    if all.len() < 4 {
        return c.line(false, "four houses with rooms to burn");
    }
    for spec in all.iter().take(4) {
        let (lx, ly) = to_world(spec, spec.shift - spec.w * 0.5 + 40.0, spec.front_b - 40.0);
        let s = g.survival.as_mut().unwrap();
        s.warm(&g.world, [lx, ly, spec.base + 60.0], 60.0, 10.0);
    }
    wait(&mut g, 20 * 60);
    let out = heard(&mut g, "blaze");
    let houses = out.iter().filter(|e| e.preset == "house").count();
    let sized = out.iter().all(|e| e.inputs.iter().any(|i| i.0 == "size" && i.1 > 0.0 && i.1 <= 1.0) && e.once.is_none());
    let apart = out.len() < 2 || out.iter().all(|e| out.iter().filter(|o| o.key == e.key).count() == 1);
    c.line(out.len() == 3 && houses >= 1 && sized && apart, &format!("with four houses alight {} loops are heard, {} of houses", out.len(), houses));
    let keys: Vec<u32> = out.iter().map(|e| e.key).collect();
    wait(&mut g, 1);
    let next: Vec<u32> = heard(&mut g, "blaze").iter().map(|e| e.key).collect();
    c.line(keys == next, "a loop keeps its name from one frame to the next");
    // a house just lit is closed up: from the street it is heard through its walls
    let dull = out.iter().filter(|e| e.preset == "house" && e.passes < 1000.0 && e.gain < 1.0).count();
    c.line(dull >= 1, &format!("a house newly alight is dull through its walls ({} of them)", dull));

    // dying from fire: catches on ignition, never plays bitten/hit_bullet, rings player_death
    let mut g2 = new_game();
    g2.world.set_rich(true);
    survival_mut(&mut g2).foes.nobody = true;
    survival_mut(&mut g2).newcomer = false;
    wait(&mut g2, 30);
    let (px, py, pz) = (g2.ch.x, g2.ch.y, g2.ch.z);
    survival_mut(&mut g2).set_fire(px, py, pz);
    survival_mut(&mut g2).needs.health = 4.0;
    let mut once = Once::new();
    let mut catches = 0;
    let mut bitten = 0;
    let mut death = 0;
    let mut falls = 0;
    for _n in 0..120 {
        frame(&mut g2, &input(0, 0));
        let mut emitters = Vec::new();
        sounding::sounds(&g2, &mut once, DT, &mut emitters);
        for e in emitters.iter() {
            if e.once == Some(0.0) {
                if e.patch == "fire" && e.preset == "catches" {
                    catches += 1;
                }
                if e.patch == "blow" && (e.preset == "bitten" || e.preset == "hit_bullet") {
                    bitten += 1;
                }
                if e.patch == "voice" && e.preset == "player_death" {
                    death += 1;
                }
                if e.patch == "blow" && e.preset == "falls" {
                    falls += 1;
                }
            }
        }
        if g2.survival.as_ref().map_or(false, |s| s.dead) {
            // let delayed sounds fire
            for _m in 0..40 {
                frame(&mut g2, &input(0, 0));
                let mut em = Vec::new();
                sounding::sounds(&g2, &mut once, DT, &mut em);
                for e in em.iter() {
                    if e.once == Some(0.0) {
                        if e.patch == "blow" && (e.preset == "bitten" || e.preset == "hit_bullet") {
                            bitten += 1;
                        }
                        if e.patch == "voice" && e.preset == "player_death" {
                            death += 1;
                        }
                        if e.patch == "blow" && e.preset == "falls" {
                            falls += 1;
                        }
                    }
                }
            }
            break;
        }
    }
    c.line(catches >= 1 && bitten == 0 && death == 1 && falls == 1, &format!("dying from fire: catches {}, bitten {}, player_death {}, falls {}", catches, bitten, death, falls));
}
