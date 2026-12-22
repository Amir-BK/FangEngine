// The needs-and-bag slice's checks: food and water run down, a hotbar key eats, sprinting costs stamina.

use fang::host::{KEY_1, KEY_THRUST, KEY_UP};
use survival::item;

use crate::harness::{frame, input, new_game, report, survival, survival_mut, Check};

pub fn run(c: &mut Check) {
    let mut g = new_game();
    // nobody to disturb the meal
    survival_mut(&mut g).foes.list.clear();
    for _f in 0..600 {
        frame(&mut g, &input(0, 0));
    }
    let s = survival(&g);
    c.line(s.needs.food < 100.0 && s.needs.water < s.needs.food, "food and water run down, water faster");
    if let Some(s) = g.survival.as_mut() {
        s.command("give", "canned_beans 2");
        s.needs.food = 40.0;
    }
    frame(&mut g, &input(KEY_1, 0));
    let s = survival(&g);
    c.line(s.needs.food > 70.0 && s.bag.count(item::BEANS) == 1, "key 1 eats from the first pocket");
    report(&g);
    for _f in 0..90 {
        frame(&mut g, &input(KEY_UP | KEY_THRUST, 0));
    }
    let tired = survival(&g).needs.stamina;
    c.line(tired < 80.0 && g.ch.speed > 200.0, "Shift sprints and uses stamina");
    for _f in 0..300 {
        frame(&mut g, &input(0, 0));
    }
    c.line(survival(&g).needs.stamina > tired, "stamina comes back");
    report(&g);
}
