// npccheck - the checks of the people who are not players, and the arena they are tried in (docs/design/npcs.md): no window, no graphics card.
//   npccheck                every check, PASS or FAIL
//   npccheck PART           one of them

mod aim;
mod day;
mod hands;
mod walk;
mod ways;

use fang::host::Input;
use worldlib::game::Game;
use worldlib::survive::Survival;

pub const DT: f32 = 1.0 / 30.0;

pub struct Tally {
    pub failures: u32,
}

impl Tally {
    pub fn line(&mut self, ok: bool, what: &str) {
        println!("{}  {}", if ok { "PASS" } else { "FAIL" }, what);
        if !ok {
            self.failures += 1;
        }
    }
}

pub fn survival(g: &mut Game) -> &mut Survival {
    match g.survival.as_mut() {
        Some(s) => s,
        None => {
            println!("FAIL  no survival");
            std::process::exit(3);
        }
    }
}

// A game with NPCs in it and nobody else: no player to be seen, no zombies, and nobody comes by himself.
pub fn arena(x: f64, y: f64) -> Game {
    let mut g = Game::with_options(6, true, true, false);
    g.npcs_on = true;
    g.enable_survival();
    g.teleport(x, y, 0.0);
    let s = survival(&mut g);
    s.director.on = false;
    s.npcs.ghost = true;
    s.npcs.comes.on = false;
    g
}

// One step, with no zombies in it.
pub fn step(g: &mut Game) {
    survival(g).foes.list.clear();
    let i = Input::idle(DT);
    g.update(&i);
    g.update_horde(&i);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let only = if args.len() > 1 { args[1].clone() } else { String::new() };
    let mut t = Tally { failures: 0 };
    let part = |name: &str| only.is_empty() || only == name;
    if part("walk") {
        walk::run(&mut t);
    }
    if part("aim") {
        aim::run(&mut t);
    }
    if part("ways") {
        ways::run(&mut t);
    }
    if part("hands") {
        hands::run(&mut t);
    }
    if part("day") {
        day::run(&mut t);
    }
    if t.failures > 0 {
        println!("{} FAILED", t.failures);
        std::process::exit(1);
    }
    println!("ALL PASS");
}
