// The loot slice's checks: what is dropped from the bag lies there and can be picked up again.

use fang::host::{KEY_BRAKE, KEY_E, KEY_I};
use survival::item;
use worldlib::survive::{Action, EventKind};

use crate::harness::{frame, input, new_game, report, seen, survival, survival_mut, Check};

pub fn run(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).foes.list.clear();
    if let Some(s) = g.survival.as_mut() {
        s.command("give", "water 3");
    }
    frame(&mut g, &input(KEY_I, 0));
    c.line(survival(&g).bag_open && survival(&g).ui_open(), "I opens the bag");
    survival_mut(&mut g).act(Action::Select(0));
    frame(&mut g, &input(0, 0));
    frame(&mut g, &input(KEY_BRAKE, 0));
    c.line(survival(&g).bag.count(item::WATER) == 0 && survival(&g).loot.ground.len() == 1, "X drops what is selected");
    frame(&mut g, &input(KEY_I, 0));
    frame(&mut g, &input(0, 0));
    let prompt = survival(&g).use_prompt();
    c.line(!survival(&g).bag_open && prompt.is_some(), "I closes it, and E would pick the thing up");
    frame(&mut g, &input(KEY_E, 0));
    c.line(survival(&g).bag.count(item::WATER) == 3 && survival(&g).loot.ground.is_empty() && seen(&g, EventKind::PickedUp) == 1, "E picks it up");
    report(&g);
}
