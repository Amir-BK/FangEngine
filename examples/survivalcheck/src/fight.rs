// The fight slice's checks: fists connect and kill; a pistol is loaded and fired.

use fang::host::{BUTTON_LEFT, KEY_R};
use survival::weapon;
use worldlib::survive::EventKind;

use crate::harness::{aim_at_nearest, frame, input, new_game, report, seen, survival, survival_mut, Check};

pub fn run(c: &mut Check) {
    // fists, turning to whoever is nearest
    let mut g = new_game();
    crate::foes::hunters(&mut g);
    let mut swings = 0;
    let mut hits = 0;
    let mut deaths = 0;
    for _f in 0..3600 {
        let (dx, any) = aim_at_nearest(&g);
        if !any || survival(&g).dead {
            break;
        }
        let mut i = input(0, BUTTON_LEFT);
        i.dx = dx;
        frame(&mut g, &i);
        swings += seen(&g, EventKind::Swing);
        hits += seen(&g, EventKind::Hit);
        deaths += seen(&g, EventKind::ZombieDied);
    }
    c.line(swings > 0 && hits > 0, "a blow of the fists connects");
    c.line(deaths > 0 && survival(&g).kills == deaths, "fists kill, and the kills are counted");
    report(&g);

    // a pistol: given, loaded, fired
    let mut g = new_game();
    crate::foes::hunters(&mut g);
    if let Some(s) = g.survival.as_mut() {
        s.command("give", "pistol");
        s.command("give", "9mm_rounds 30");
    }
    c.line(survival(&g).weapon() == weapon::PISTOL && survival(&g).rounds() == (0, 30), "a pistol in the first pocket is in the hand");
    frame(&mut g, &input(KEY_R, 0));
    for _f in 0..120 {
        frame(&mut g, &input(0, 0));
    }
    c.line(survival(&g).rounds() == (12, 18), "R loads it from the bag");
    let mut shots = 0;
    let mut hits = 0;
    for f in 0..240 {
        let (dx, any) = aim_at_nearest(&g);
        if !any {
            break;
        }
        // a click every third of a second
        let mut i = input(0, if f % 20 < 5 { BUTTON_LEFT } else { 0 });
        i.dx = dx;
        frame(&mut g, &i);
        shots += seen(&g, EventKind::Shot);
        hits += seen(&g, EventKind::Hit);
    }
    c.line(shots > 0 && hits > 0, "a shot fired at a zombie hits it");
    report(&g);
    // the wheel changes to the fists and back
    let mut i = input(0, 0);
    i.wheel = 1;
    frame(&mut g, &i);
    let other = survival(&g).weapon();
    i.wheel = -1;
    frame(&mut g, &i);
    c.line(other == weapon::FISTS && survival(&g).weapon() == weapon::PISTOL, "the wheel changes the weapon and back");
    survival_mut(&mut g).hand = 1;
    c.line(survival(&g).weapon() == weapon::FISTS, "rounds in the hand are fists");
}
