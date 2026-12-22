// The night slice's checks: dusk, the night's pack, dawn.

use worldlib::survive::EventKind;

use crate::harness::{frame, input, new_game, report, seen, survival, survival_mut, Check};

pub fn run(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).foes.list.clear();
    c.line(!survival(&g).clock.is_night() && survival(&g).clock.label() == "08:00", "a life starts at eight in the morning");
    survival_mut(&mut g).clock.set("18:59");
    let mut warned = 0;
    for _f in 0..300 {
        frame(&mut g, &input(0, 0));
        warned += seen(&g, EventKind::NightWarning);
    }
    c.line(warned == 1, "one warning at dusk");
    if let Some(s) = g.survival.as_mut() {
        s.command("night", "");
    }
    frame(&mut g, &input(0, 0));
    c.line(survival(&g).clock.is_night() && seen(&g, EventKind::NightFalls) == 1 && survival(&g).foes.alive() > 0, "night falls and the pack comes");
    report(&g);
    survival_mut(&mut g).foes.list.clear();
    survival_mut(&mut g).clock.set("05:29");
    let mut dawn = 0;
    for _f in 0..300 {
        frame(&mut g, &input(0, 0));
        dawn += seen(&g, EventKind::Dawn);
    }
    c.line(dawn == 1 && survival(&g).night.lived == 1, "dawn, one night lived through");
    report(&g);
}
