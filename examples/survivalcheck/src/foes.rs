// The foes slice's checks: zombies are there, they come, they bite, the player dies, and Enter starts again.

use fang::host::{KEY_RESTART, KEY_UP};
use worldlib::survive::EventKind;

use crate::harness::{frame, input, new_game, report, seen, survival, Check};

pub fn run(c: &mut Check) {
    let mut g = new_game();
    c.line(survival(&g).foes.alive() == 10 && survival(&g).needs.health >= 100.0, "a life starts with ten zombies and full health");
    report(&g);
    let seed = g.world.seed_idx;
    let idle = input(0, 0);
    let mut attacks = 0;
    let mut bites = 0;
    let mut first = -1;
    let mut died = 0;
    for f in 0..3600 {
        // Enter does nothing while alive
        let i = if f == 30 { input(KEY_RESTART, 0) } else { idle };
        frame(&mut g, &i);
        attacks += seen(&g, EventKind::Attack);
        bites += seen(&g, EventKind::Hurt);
        died += seen(&g, EventKind::PlayerDied);
        if first < 0 && survival(&g).needs.health < 100.0 {
            first = f;
            report(&g);
        }
        if survival(&g).dead {
            break;
        }
    }
    c.line(g.world.seed_idx == seed, "Enter while alive changes nothing");
    c.line(attacks > 0 && bites > 0 && first > 30, "they walk over and their bites lower health");
    c.line(survival(&g).dead && died == 1, "standing still, the player dies");
    report(&g);
    let (x, y) = (g.ch.x, g.ch.y);
    for _f in 0..60 {
        frame(&mut g, &input(KEY_UP, 0));
    }
    c.line((g.ch.x - x).abs() + (g.ch.y - y).abs() < 1.0, "the dead do not walk");
    frame(&mut g, &input(KEY_RESTART, 0));
    frame(&mut g, &idle);
    let s = survival(&g);
    c.line(!s.dead && s.needs.health >= 100.0 && s.foes.alive() == 10 && s.kills == 0 && g.world.seed_idx == seed, "Enter after death starts again, in the same world");
    report(&g);
}
