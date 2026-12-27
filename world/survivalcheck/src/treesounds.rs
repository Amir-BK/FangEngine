// treesounds - the four events of a felled tree (survive.rs: TreeCreaks, TreeFalls, TreeDown, TreeSnaps) each ring their preset of sounds/timber.patch,
// at the tree's place, heard the farther the taller it is, and the fall of the tallest is kept until it lands.

use survival::timber;
use worldlib::sounding::{self, Emitter};
use worldlib::survive::{Event, EventKind};
use worldlib::survive_sounds::Once;

use crate::doors::quiet;
use crate::harness::{new_game, survival_mut, Check, DT};

pub fn run(c: &mut Check) {
    let mut g = new_game();
    quiet(&mut g, 0, 1);
    let (x, y, z) = (g.ch.x + 200.0, g.ch.y, g.ch.z);
    let presets = std::fs::read_to_string("sounds/timber.presets").unwrap_or(String::new());
    for (kind, preset, near) in [(EventKind::TreeCreaks, "creak", 8.0f32), (EventKind::TreeFalls, "falls", 14.0), (EventKind::TreeDown, "down", 13.0), (EventKind::TreeSnaps, "snap", 13.0)] {
        let mut ok = presets.lines().any(|l| l.trim_end() == format!("preset {}", preset));
        let mut said = String::new();
        // 3 m, 25 m, and taller than the patch's scale goes
        for (high, size, grown) in [(100.0, 0.0f32, 0.8f32), (833.0, 1.0, 1.2), (990.0, 1.0, 1.2)] {
            survival_mut(&mut g).events.clear();
            survival_mut(&mut g).events.push(Event { kind: kind, x: x, y: y, z: z, amount: high });
            let mut once = Once::new();
            let mut out = Vec::new();
            sounding::sounds(&g, &mut once, DT, &mut out);
            let heard: Vec<&Emitter> = out.iter().filter(|e| e.patch == "timber").collect();
            let rang = once.rings.iter().filter(|r| r.patch == "timber").count();
            ok = ok && rang == 1 && heard.len() == 1 && heard[0].preset == preset && (heard[0].near - near * grown).abs() < 0.01;
            ok = ok && heard.len() == 1 && heard[0].inputs.iter().any(|i| i.0 == "size" && (i.1 - size).abs() < 0.001);
            ok = ok && !once.quiet.iter().any(|q| q.0 == kind);
            if let Some(e) = heard.first() {
                said.push_str(&format!(" {:.1} m", e.near));
            }
        }
        c.line(ok, &format!("a felled tree's {} is heard, the taller the farther:{}", preset, said));
    }
    // the tallest: its fall is still in the list when it lands, and gone soon after
    let high = 990.0;
    let lands = timber::falls_in(high) as f32;
    survival_mut(&mut g).events.clear();
    survival_mut(&mut g).events.push(Event { kind: EventKind::TreeFalls, x: x, y: y, z: z, amount: high });
    let mut once = Once::new();
    once.step(&g, DT);
    survival_mut(&mut g).events.clear();
    let told = once.rings.iter().any(|r| r.patch == "timber" && r.inputs.iter().any(|i| i.0 == "falls_for" && (i.1 - lands).abs() < 0.001));
    let mut age = 0.0f32;
    while age < lands {
        once.step(&g, DT);
        age += DT;
    }
    let there = once.rings.iter().any(|r| r.patch == "timber");
    while age < lands + 1.0 {
        once.step(&g, DT);
        age += DT;
    }
    let gone = !once.rings.iter().any(|r| r.patch == "timber");
    c.line(told && there && gone, &format!("the fall of the tallest tree is kept until it lands, {:.1} s on (there {}, gone after {})", lands, there, gone));
}
