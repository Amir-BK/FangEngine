// npccheck - the checks of the people who are not players, and the arena they are tried in (docs/design/npcs.md): no window, no graphics card.
//   npccheck                every check, PASS or FAIL
//   npccheck PART           one of them
//   npccheck duels|bands|royale|lives|soak ...   tables, no checks (arena.rs, lives.rs, comes.rs; tools/npc-arena.sh)
//   npccheck rows FILE LEVEL straight|flying [FIGHTS]   the scripted driver's Views and Controls, to train a model on (model.rs)
//   FANG_NPC_TUNE=veteran:reaction:0.3,all:sight:2000 changes the levels for any of them

mod aim;
mod arena;
mod comes;
mod day;
mod hands;
mod lives;
mod mind;
mod model;
mod senses;
mod struck;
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
    arena::tuned(&mut s.npcs.skills);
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
    if args.len() > 2 {
        match only.as_str() {
            "duels" => return arena::duels(&args[2..]),
            "bands" => return arena::bands(&args[2..]),
            "royale" => return arena::royale(&args[2..]),
            "lives" => return lives::run(&args[2..]),
            "soak" => return comes::soak(&args[2..]),
            "struck" => return struck::table(&args[2..]),
            "rows" if args.len() > 3 => return model::rows(&args[2..]),
            _ => {}
        }
    }
    let mut t = Tally { failures: 0 };
    let part = |name: &str| only.is_empty() || only == name;
    if part("walk") {
        walk::run(&mut t);
    }
    if part("mind") {
        mind::run(&mut t);
    }
    if part("senses") {
        senses::run(&mut t);
    }
    if part("model") {
        model::run(&mut t);
    }
    if part("comes") {
        comes::run(&mut t);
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
    if part("struck") {
        struck::run(&mut t);
    }
    if part("alone") {
        lives::check(&mut t);
    }
    if part("day") {
        day::run(&mut t);
    }
    for (name, flying) in [("straight", false), ("flying", true)] {
        if part(name) {
            arena::levels(&mut t, flying);
        }
    }
    if part("cost") {
        let mut g = arena(0.0, 0.0);
        println!("      16 in a fight: {} us for a step of a 30th of a second", arena::quick(&mut g).round());
        arena::horde();
        for wide in [64, 128] {
            println!("      a network with two hidden layers of {}: {:.1} us an answer, row and all", wide, model::cost(wide));
        }
    }
    if t.failures > 0 {
        println!("{} FAILED", t.failures);
        std::process::exit(1);
    }
    println!("ALL PASS");
}
