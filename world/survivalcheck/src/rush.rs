// rush - Onslaught (worldlib's rush.rs): the horde comes, bites and is shot from the gun in the hands; it breaks what stands in its way, and a house in the
// end; cards stop the world until one is taken; and the next run finds everything standing again.

use fang::host::{KEY_1, KEY_RESTART};
use survival::mode::ONSLAUGHT;
use worldlib::game::Game;
use worldlib::survive_sounds::Once;

use crate::harness::{input, survival, survival_mut, Check};

const STEP: f32 = 1.0 / 30.0;

fn start() -> Game {
    let mut g = Game::with_options(6, true, true, true);
    g.world.set_detail(16);
    g.world.set_rich(true);
    g.enable_houses();
    g.enable_cars();
    g.enable_rush();
    g
}

fn go(g: &mut Game, frames: u32, keys: u64) {
    let mut i = input(keys, 0);
    i.dt = STEP;
    for _ in 0..frames {
        g.update(&i);
        g.update_horde(&i);
    }
}

fn kills(g: &Game) -> u32 {
    g.rush.as_ref().map_or(0, |r| r.kills)
}

pub fn run(c: &mut Check) {
    let mut g = start();
    let whole = g.world.changes_left();
    c.line(g.mode.number == ONSLAUGHT.number && survival(&g).weapon() == survival::rush::GUNS[0].weapon, "a run begins with the pistol in the hands");
    // a card stops the world
    if let Some(r) = g.rush.as_mut() {
        let _ = r.kit.learn(10);
    }
    go(&mut g, 2, 0);
    let (lie, t) = (g.rush.as_ref().map_or(false, |r| r.choosing()), g.onslaught.time);
    go(&mut g, 30, 0);
    c.line(lie && g.onslaught.time == t, "cards lie there after a level, and the clock stands still");
    go(&mut g, 1, KEY_1);
    go(&mut g, 30, 0);
    c.line(g.onslaught.time > t, "one is taken with its key, and it goes on");
    // eight minutes in, a player that cannot be hurt: what the horde does to the town
    g.rush_later(480.0, true);
    let mut worst = 100.0f64;
    let mut once = Once::new();
    let mut heard = 0;
    for n in 0..90 {
        for _ in 0..30 {
            go(&mut g, 1, 0);
            once.step(&g, STEP);
            // (a voice that is cut off as soon as it begins never gets this old)
            heard += once.rings.iter().filter(|r| r.patch == "voice" && r.age > 0.5).count();
        }
        let s = survival_mut(&mut g);
        worst = worst.min(s.needs.health);
        s.needs.health = 100.0;
        if n % 15 == 14 {
            let (k, holes, ruins, left) = (kills(&g), whole - g.world.changes_left(), g.world.ruins.list.len(), g.world.changes_left());
            println!("      after {} s: {} killed, level {}, {} changes to the world, {} houses down, room for {} more changes", n + 1, k, g.rush.as_ref().map_or(0, |r| r.kit.level), holes, ruins, left);
        }
    }
    c.line(kills(&g) > 40, "the gun and what is thrown kill the horde");
    c.line(worst < 100.0, "the horde hurts the player");
    c.line(heard > 0, "the horde is heard");
    c.line(g.world.ruins.list.len() > 0 && g.world.doors.holes.len() > 0, "a house has come down, and there are holes in walls");
    // dead, and again
    survival_mut(&mut g).needs.health = 0.0;
    go(&mut g, 90, 0);
    let dead = survival(&g).dead;
    go(&mut g, 2, KEY_RESTART);
    c.line(dead && !survival(&g).dead && kills(&g) == 0 && g.onslaught.time < 1.0, "after death Enter begins the next run");
    let s = survival(&g);
    let burns = s.fires.burning.len() + s.blasts.booms.len();
    c.line(g.world.ruins.list.is_empty() && g.world.doors.holes.is_empty() && g.world.doors.burnt.is_empty() && !g.world.logs.any() && !s.blaze.any() && burns == 0 && g.world.changes_left() == whole, "and everything stands again, without a hole, a burnt room, a log or a fire");
}
