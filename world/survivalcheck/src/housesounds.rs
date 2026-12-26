// housesounds - the three events of a house that will not stand (survive.rs: HouseGroans, HouseCracks, HouseFalls) each ring their preset of
// sounds/house.patch, undulled for who is in that house and through the walls for who is in another.

use survival::collapse;
use worldlib::housewalk;
use worldlib::sounding::{self, Emitter};
use worldlib::survive::{Event, EventKind};
use worldlib::survive_sounds::Once;
use worldlib::town::{self, HouseSpec};

use crate::doors::quiet;
use crate::harness::{new_game, survival_mut, Check, DT};

// What is heard of one event at the middle of house `s`, and what rings.
fn heard(g: &mut worldlib::game::Game, kind: EventKind, s: &HouseSpec, amount: f64) -> (Once, Vec<Emitter>) {
    let (x, y) = town::house_centre(s);
    survival_mut(g).events.clear();
    survival_mut(g).events.push(Event { kind: kind, x: x, y: y, z: s.base, amount: amount });
    let mut once = Once::new();
    let mut out = Vec::new();
    sounding::sounds(g, &mut once, DT, &mut out);
    out.retain(|e| e.patch == "house");
    survival_mut(g).events.clear();
    (once, out)
}

pub fn run(c: &mut Check) {
    let mut g = new_game();
    quiet(&mut g, 0, 900);
    // the house with rooms that is nearest, and the one nearest to that
    let mut all: Vec<HouseSpec> = Vec::new();
    for slot in g.world.slots.iter() {
        for h in slot.open.iter() {
            all.push(h.spec);
        }
    }
    let far = |s: &HouseSpec, x: f64, y: f64| -> f64 {
        let (a, b) = town::house_centre(s);
        (a - x) * (a - x) + (b - y) * (b - y)
    };
    let (px, py) = (g.ch.x, g.ch.y);
    all.sort_by(|a, b| far(a, px, py).partial_cmp(&far(b, px, py)).unwrap_or(std::cmp::Ordering::Equal));
    if all.len() < 2 {
        c.line(false, "two houses with rooms to hear from");
        return;
    }
    let own = all[0];
    let (ox, oy) = town::house_centre(&own);
    let mut rest: Vec<HouseSpec> = all[1..].to_vec();
    rest.sort_by(|a, b| far(a, ox, oy).partial_cmp(&far(b, ox, oy)).unwrap_or(std::cmp::Ordering::Equal));
    let next = rest[0];

    let presets = std::fs::read_to_string("sounds/house.presets").unwrap_or(String::new());
    for (kind, preset, near) in [(EventKind::HouseGroans, "groan", 14.0f32), (EventKind::HouseCracks, "cracks", 18.0), (EventKind::HouseFalls, "falls", 60.0)] {
        let mut ok = presets.lines().any(|l| l.trim_end() == format!("preset {}", preset));
        let mut said = String::new();
        // one storey of brick, three of wood
        for (amount, size, wood, grown) in [(100.0, 0.0f32, 0.0f32, 0.8f32), (-300.0, 1.0, 1.0, 1.2)] {
            let (once, out) = heard(&mut g, kind, &own, amount);
            ok = ok && out.len() == 1 && out[0].preset == preset && (out[0].near - near * grown).abs() < 0.01 && !once.quiet.iter().any(|q| q.0 == kind);
            for (name, v) in [("size", size), ("wood", wood), ("warn_for", collapse::CRACKS as f32), ("falls_for", collapse::TAKES as f32)] {
                ok = ok && out.len() == 1 && out[0].inputs.iter().any(|i| i.0 == name && (i.1 - v).abs() < 0.001);
            }
            if let Some(e) = out.first() {
                said.push_str(&format!(" {:.1} m", e.near));
            }
        }
        c.line(ok, &format!("a house's {} is heard, the bigger the farther:{}", preset, said));
    }

    // out of doors, then in the one house: its own fall, and the neighbour's
    let (x, y) = housewalk::to_world(&own, own.door(), own.front_b + 150.0);
    g.ch.place(x, y, 0.0);
    g.ch.z = own.base + housewalk::GROUND_UP;
    quiet(&mut g, 0, 2);
    let out = heard(&mut g, EventKind::HouseFalls, &own, 200.0).1;
    let street = !g.world.indoors(g.ch.x, g.ch.y, g.ch.z) && out.len() == 1 && out[0].gain == 1.0 && out[0].passes > 10000.0;
    c.line(street, "in the street it is heard as it is");
    g.ch.place(ox, oy, 0.0);
    g.ch.z = own.base + housewalk::GROUND_UP;
    quiet(&mut g, 0, 2);
    let inside = g.world.indoors(g.ch.x, g.ch.y, g.ch.z);
    let mine = heard(&mut g, EventKind::HouseFalls, &own, 200.0).1;
    let theirs = heard(&mut g, EventKind::HouseFalls, &next, 200.0).1;
    let say = |out: &Vec<Emitter>| -> String { out.first().map_or("nothing".to_string(), |e| format!("gain {:.2} up to {:.0} Hz", e.gain, e.passes)) };
    let ok = inside && mine.len() == 1 && mine[0].gain == 1.0 && mine[0].passes > 10000.0;
    c.line(ok, &format!("in the house that falls it is not dulled (indoors {}, {})", inside, say(&mine)));
    let ok = theirs.len() == 1 && theirs[0].gain < 0.9 && theirs[0].passes < 2000.0;
    c.line(ok, &format!("the neighbour's comes through the walls ({})", say(&theirs)));

    // the cracking is kept until it falls, and the fall until it has settled
    for (kind, lasts) in [(EventKind::HouseCracks, collapse::CRACKS as f32 + 0.3), (EventKind::HouseFalls, 5.4)] {
        let (mut once, _) = heard(&mut g, kind, &own, 200.0);
        let mut age = 0.0f32;
        while age < lasts {
            once.step(&g, DT);
            age += DT;
        }
        let there = once.rings.iter().any(|r| r.patch == "house");
        // (both are kept as long as the patch's `once`)
        while age < 6.0 {
            once.step(&g, DT);
            age += DT;
        }
        let gone = !once.rings.iter().any(|r| r.patch == "house");
        c.line(there && gone, &format!("and it is kept {:.1} s (there {}, gone at 6 s {})", lasts, there, gone));
    }
}
