// squad - Squad (worldlib's squad.rs): the mission begins as it should; the four by themselves bring it to an end; what a shot costs, that a wall stops it, that nobody walks
// farther than his points go; and Enter begins again. TRACE=1 tells what goes on; GAMES=n plays n missions and says how they went (for balancing).

use fang::host::{BUTTON_LEFT, KEY_1, KEY_2, KEY_3, KEY_C, KEY_FIRE, KEY_I, KEY_RESTART};
use survival::item;
use survival::squad as rules;
use worldlib::game::Game;
use worldlib::invwin::Rect;
use worldlib::squad::{Act, Phase, Squad};
use worldlib::squadplan::Order;
use worldlib::survive::Action;

use crate::harness::{input, Check};

const STEP: f32 = 1.0 / 30.0;
const LONG: f64 = 1500.0; // seconds: no mission takes longer

fn start() -> (Game, bool) {
    let mut g = Game::with_options(16, true, true, true);
    g.world.radius = 4;
    g.world.set_detail(16);
    g.world.set_rich(true);
    g.enable_houses();
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.world.large = true;
    g.set_roads(true);
    g.enable_cars();
    g.arms_on = true;
    let ok = g.enable_squad();
    (g, ok)
}

fn keys(g: &mut Game, frames: u32, keys: u64) {
    let mut i = input(keys, 0);
    i.dt = STEP;
    for _ in 0..frames {
        g.update(&i);
        g.update_horde(&i);
    }
}

// A click in the middle of that part of the panel.
fn click(g: &mut Game, on: Rect) {
    if let Some(q) = g.squad.as_mut() {
        q.view.pointer = [(on.x + on.w / 2) as f64, (on.y + on.h / 2) as f64];
    }
    let mut i = input(0, 0);
    i.dt = STEP;
    for b in [BUTTON_LEFT, 0] {
        i.buttons = b;
        g.update(&i);
        g.update_horde(&i);
    }
}

fn squad(g: &Game) -> &Squad {
    g.squad.as_ref().expect("a mission")
}

fn name(p: Phase) -> &'static str {
    match p {
        Phase::Brief => "brief",
        Phase::Free => "free",
        Phase::Ours => "ours",
        Phase::Theirs => "theirs",
        Phase::Stopped => "stopped",
        Phase::Over(true) => "won",
        Phase::Over(false) => "lost",
    }
}

fn tells(q: &Squad) {
    println!("  {:6.1} s {} round {} of {}, turn {}", q.took, name(q.phase), q.round, q.rounds, q.turn);
    for u in q.units.iter() {
        let act = match &u.act {
            None => String::new(),
            Some(Act::Walk { way, k, stuck, .. }) => format!("walks {} of {}, stuck {:.1}, to {:.0} {:.0}", k, way.len(), stuck, way[*k][0] - q.site[0], way[*k][1] - q.site[1]),
            Some(Act::Shoot { at, rounds, nth, t, out, .. }) => format!("shoots at {}, {} left after {}, {:.1} s, out {}", at, rounds, nth, t, out),
            Some(Act::Throw { t, .. }) => format!("throws {:.1}", t),
            Some(Act::Reload { t }) => format!("loads {:.1}", t),
            Some(_) => String::from("busy"),
        };
        println!("      {} {:9} {:5.0} {:5.0} up {:3.0} hp {:3.0}{} ap {:2} {}{}{}{}{} load {} spare {} \"{}\"", if u.ours { "+" } else { "-" }, u.f.name, u.at[0] - q.site[0], u.at[1] - q.site[1], u.at[2] - q.site[2], u.hp, if u.bleeds { "b" } else { " " }, u.ap,
            if u.alive { "" } else { "DEAD " }, if u.seen { "seen " } else { "" }, if u.alert { "alert " } else { "" }, if u.low { "low " } else { "" }, act, u.loaded, u.spare, if u.said_for > 0.0 { &u.said } else { "" });
    }
}

// The four play it by themselves. What it came to, and that nobody ever had fewer points than none.
fn plays(g: &mut Game, trace: bool) -> bool {
    if let Some(q) = g.squad.as_mut() {
        q.auto = true;
    }
    let mut n = 0;
    let mut told = String::new();
    let mut round = (0, 0);
    while (n as f64) * (STEP as f64) < LONG && !squad(g).over() && n < round.1 + 3000 {
        let before: Vec<(f64, bool, i32, bool)> = if trace { squad(g).units.iter().map(|u| (u.hp, u.act.is_some(), u.ap, u.low)).collect() } else { Vec::new() };
        let was = std::time::Instant::now();
        let at = if trace { (squad(g).phase, squad(g).turn, squad(g).chosen) } else { (Phase::Free, 0, 0) };
        keys(g, 1, 0);
        let ms = was.elapsed().as_secs_f64() * 1000.0;
        if trace && ms > 60.0 {
            println!("  a frame of {:.0} ms, {} {} {}", ms, name(at.0), at.1, at.2);
        }
        let q = squad(g);
        if q.rounds != round.0 || q.phase == Phase::Free {
            round = (q.rounds, n);
        }
        if trace {
            for (u, b) in q.units.iter().zip(before.iter()) {
                let who = |k: usize| format!("{} {}", k, q.units[k].f.name);
                let k = q.units.iter().position(|o| o.id == u.id).unwrap_or(0);
                if (u.hp - b.0).abs() > 0.5 {
                    let by = g.survival.as_ref().and_then(|s| s.npcs.at(u.id).map(|k| s.npcs.list[k].hurt_by)).map_or(String::new(), |h| format!("{:?}", h));
                    println!("    {:6.1} {:7} {} {:.0} -> {:.0}, by {} (ids from {})", q.took, name(q.phase), who(k), b.0, u.hp, by, q.units[0].id);
                }
                if u.act.is_some() && !b.1 && q.in_turns() {
                    let what = match &u.act {
                        Some(Act::Walk { way, .. }) => way.last().map_or(String::new(), |p| format!("walks to {:.0} {:.0}", p[0] - q.site[0], p[1] - q.site[1])),
                        Some(Act::Shoot { at, rounds, aims, .. }) => format!("shoots {} at {}, {:.0} m, aimed {}{}", rounds, who(*at), u.metres(q.units[*at].at), aims, if q.units[*at].low { ", low" } else { "" }),
                        Some(Act::Throw { to, .. }) => format!("throws {:.0} m", u.metres(*to)),
                        Some(Act::Reload { .. }) => String::from("loads"),
                        Some(Act::Mend { whom, .. }) => format!("bandages {}", who(*whom)),
                        _ => String::from("frees"),
                    };
                    println!("    {:6.1} {:7} {} {} for {} of {}", q.took, name(q.phase), who(k), what, b.2 - u.ap, b.2);
                }
            }
            if n % 300 == 0 && std::env::var("ALL").is_ok() {
                tells(q);
            }
            if q.told != told {
                told = q.told.clone();
                println!("  {:6.1} s: {}", q.took, told);
            }
        }
        n += 1;
    }
    if !squad(g).over() {
        tells(squad(g)); // (a round that takes 100 seconds, or a mission that never ends)
    }
    squad(g).over()
}

pub fn run(c: &mut Check) {
    let trace = std::env::var("TRACE").is_ok();
    let was = std::time::Instant::now();
    let (mut g, ok) = start();
    if trace {
        println!("  {:.0} ms to begin", was.elapsed().as_secs_f64() * 1000.0);
    }
    c.line(ok, "squad: the island has a base to raid");
    if !ok {
        return;
    }
    if let Some(n) = std::env::var("GAMES").ok().and_then(|v| v.parse::<u32>().ok()) {
        let mut won = 0;
        let skip = std::env::var("DICE").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) * 100;
        for _ in 0..skip {
            let _ = g.squad.as_mut().map(|q| q.stir());
        }
        for k in 0..n {
            if k > 0 {
                let _ = g.squad_again();
            }
            let over = plays(&mut g, trace);
            let q = squad(&g);
            won += if q.phase == Phase::Over(true) { 1 } else { 0 };
            println!("  game {}: {} after {} rounds, {:.0} s, {} of the four and {} of theirs left{}", k, name(q.phase), q.rounds, q.took, q.left(true), q.left(false), if over { "" } else { " NOT OVER" });
            if !over {
                tells(q);
            }
        }
        println!("  {} of {} won", won, n);
        return;
    }
    let q = squad(&g);
    if trace {
        tells(q);
        println!("  {} squares of {}", q.grid.free.iter().filter(|f| **f).count(), q.grid.free.len());
    }
    let ours = q.units.iter().filter(|u| u.ours).count();
    c.line(ours == 5 && q.left(false) >= 9 && q.captive().map_or(false, |k| q.units[k].bound), &format!("squad: {} of ours, {} of theirs and a captive, each on ground of his own", ours - 1, q.left(false)));
    let way = |q: &Squad| {
        let at = |u: &worldlib::squad::Unit| q.grid.nearest(u.at[0], u.at[1], 3, &[]);
        let f = match at(&q.units[0]) {
            Some(k) => q.grid.field(k, 1.0e6, &[]),
            None => return 0,
        };
        q.units.iter().filter(|u| at(*u).map_or(false, |k| f.reached(k))).count()
    };
    c.line(way(q) == q.units.len(), "squad: there is a way from the truck to every one of them, the captive in the barracks too");
    keys(&mut g, 2, 0);

    // before they go: Magpie takes a red dot from the truck and leaves her grenade there
    keys(&mut g, 2, KEY_2);
    keys(&mut g, 2, 0);
    let was = squad(&g).units[rules::MAGPIE].grenades;
    if let Some(s) = g.survival.as_mut() {
        let dot = s.loot.container.as_ref().and_then(|c| c.items.iter().position(|i| i.item == item::RED_DOT)).unwrap_or(0);
        s.act(Action::Take(dot));
        if let Some(c) = s.bag.find(item::GRENADE) {
            s.act(Action::Drop(c));
        }
    }
    keys(&mut g, 2, 0);
    if let Some(s) = g.survival.as_mut() {
        if let Some(c) = s.bag.find(item::RED_DOT) {
            s.act(Action::Use(c));
        }
    }
    keys(&mut g, 4, 0);
    keys(&mut g, 2, KEY_3);
    keys(&mut g, 2, 0);
    let open = g.survival.as_ref().map_or(0, |s| s.bag.count(item::MOSIN));
    keys(&mut g, 2, KEY_I);
    keys(&mut g, 2, 0);
    let shut = g.survival.as_ref().map_or(true, |s| !s.ui_open() && s.bag.count(item::MOSIN) == 0 && s.fitted.is_empty());
    if trace {
        let s = g.survival.as_ref().expect("a life");
        println!("  open {} container {} mosin {} fitted {}", s.bag_open, s.loot.container.is_some(), s.bag.count(item::MOSIN), !s.fitted.is_empty());
    }
    let m = &squad(&g).units[rules::MAGPIE];
    let better = rules::sight(&m.parts, 15.0) > 0.0;
    c.line(better && was == 1 && m.grenades == 0 && open == 1 && shut, &format!("squad: what one takes from the truck and leaves there counts in the fight (red dot {}, grenades {} and {}, the next one's bag {}, shut {})", better, was, m.grenades, open, shut));
    keys(&mut g, 5, KEY_FIRE);
    keys(&mut g, 60, 0);
    if trace {
        tells(squad(&g));
    }
    c.line(squad(&g).phase == Phase::Free, "squad: nobody sees them where they begin");

    let (card, crouch) = {
        let q = squad(&g);
        (q.card_place(rules::STITCH), q.button_place(q.buttons().iter().position(|b| b.key == KEY_C).unwrap_or(0)))
    };
    click(&mut g, card);
    click(&mut g, crouch);
    let low = squad(&g).units.iter().filter(|u| u.low).count();
    c.line(squad(&g).chosen == rules::STITCH && squad(&g).units[rules::STITCH].low && low == 1, "squad: a click on a card chooses, one on a button does what its key does");
    keys(&mut g, 2, KEY_C);
    keys(&mut g, 2, KEY_1);

    // the pointer on a comrade picks him, a step beside him it is the ground there: one walks past one's own people
    let mut on = [(0, 0); 2];
    for k in 0..squad(&g).units.len() {
        let (at, far) = (squad(&g).units[k].at, squad(&g).view.size.1 as f64 / 720.0 * 24.0);
        if !squad(&g).units[k].ours || squad(&g).units[k].bound || k == squad(&g).chosen {
            continue;
        }
        if let Some(p) = squad(&g).view.seen([at[0], at[1], at[2] + 32.0]) {
            for (n, side) in [0.0, far].iter().enumerate() {
                if let Some(q) = g.squad.as_mut() {
                    q.view.pointer = [p[0] + side, p[1]];
                }
                keys(&mut g, 1, 0);
                on[n].0 += 1;
                on[n].1 += (squad(&g).hover.unit == Some(k)) as i32;
            }
        }
    }
    c.line(on[0].0 >= 2 && on[0].1 == on[0].0 && on[1].1 == 0, &format!("squad: the pointer on a comrade picks him ({} of {}), just beside him it does not ({})", on[0].1, on[0].0, on[1].1));

    // a fight on order: one of theirs is put before the gate, twelve metres from Deacon
    let shot = {
        let Game { world, squad, survival, .. } = &mut g;
        let (q, s) = (squad.as_mut().expect("a mission"), survival.as_mut().expect("a life"));
        let at = q.units[rules::DEACON].at;
        let e = 5;
        // (round him, wherever no tree stands between)
        let (mut to, mut open) = (at, 0.0);
        for d in [(300.0, 0.0), (-300.0, 0.0), (0.0, 300.0), (200.0, 200.0), (-200.0, 200.0)] {
            if let Some(k) = q.grid.nearest(at[0] + d.0, at[1] + d.1, 6, &[]) {
                q.puts(world, s, e, q.grid.place(k), 0.0);
                let odds = q.odds(world, rules::DEACON, e, 3, 0);
                if odds > open {
                    open = odds;
                    to = q.grid.place(k);
                }
            }
        }
        // and through the wall of the base, from the same distance
        let behind = q.grid.nearest(q.site[0] + 700.0, q.site[1] + 1080.0, 4, &[]).map(|k| q.grid.place(k)).unwrap_or(at);
        let mut out = q.grid.nearest(q.site[0] + 700.0, q.site[1] + 1200.0, 4, &[]).map(|k| q.grid.place(k)).unwrap_or(at);
        out[2] = behind[2]; // (whatever the ground does there)
        q.puts(world, s, e, behind, 0.0);
        let was = q.units[rules::DEACON].at;
        q.units[rules::DEACON].at = out;
        let shut = q.odds(world, rules::DEACON, e, 3, 0);
        q.units[rules::DEACON].at = was;
        q.puts(world, s, e, to, 0.0);
        (open, shut)
    };
    c.line(shot.0 > 0.5 && shot.1 == 0.0, &format!("squad: in the open Deacon hits with {:.0} %, through the wall with none", shot.0 * 100.0));
    keys(&mut g, 12, 0);
    c.line(squad(&g).phase == Phase::Ours || squad(&g).phase == Phase::Theirs, "squad: whoever comes into sight begins the turns");
    let mut n = 0;
    while squad(&g).phase != Phase::Ours && n < 1800 {
        keys(&mut g, 1, 0);
        n += 1;
    }
    let (before, given) = {
        let Game { world, squad, .. } = &mut g;
        let q = squad.as_mut().expect("a mission");
        let ap = q.units[rules::BRICK].ap;
        let far = q.grid.nearest(q.site[0], q.site[1], 6, &[]).unwrap_or(0);
        let no = q.order(world, rules::BRICK, Order::Walk(far));
        let to = q.grid.nearest(q.units[rules::BRICK].at[0] - 100.0, q.units[rules::BRICK].at[1], 4, &[]).unwrap_or(0);
        let yes = q.order(world, rules::BRICK, Order::Walk(to));
        ((ap, no), yes)
    };
    let left = squad(&g).units[rules::BRICK].ap;
    c.line(!before.1 && given && left < before.0 && left >= before.0 - 6, &format!("squad: too far a walk is refused, a short one costs its metres ({} points, then {})", before.0, left));
    let over = plays(&mut g, trace);
    let q = squad(&g);
    println!("  the four by themselves: {} after {} rounds, {} of them and {} of theirs left", name(q.phase), q.rounds, q.left(true), q.left(false));
    c.line(over, "squad: played by itself the mission comes to an end");
    if let Some(q) = g.squad.as_mut() {
        q.auto = false;
    }
    keys(&mut g, 3, 0);
    keys(&mut g, 2, KEY_RESTART);
    let q = squad(&g);
    c.line(q.phase == Phase::Brief && q.units.iter().all(|u| u.alive && u.hp >= u.f.health) && q.left(false) >= 9, "squad: Enter begins it again, everybody back where he was and well");
}
