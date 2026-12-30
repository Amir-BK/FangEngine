// royale - Battle Royale (worldlib's royale.rs and airdrop.rs, survival's royale.rs): each circle lies in the last; who is outside is hurt,
// who is inside is not; twenty begin in the aeroplane with nothing, over another island each round, all of them come down on dry ground out of
// doors before the circle's clock begins, and nobody else ever comes; a round ends with one winner within its time; a death is told with its
// place, and winning is told; the same seed plays the same; and bots far from where the player stands still walk and fight.
// royalezombies, royalesiege - Zombie Royale, the same with zombies about.

use fang::host::{BUTTON_LEFT, KEY_E, KEY_FIRE, KEY_RESTART};
use survival::foe;
use survival::item;
use survival::mode::{self, ROYALE, ZOMBIE_ROYALE};
use survival::needs::{End, Needs};
use survival::npc::{Nature, Role};
use survival::royale::{self, Ring, SEATS, STAGES, TABLE};
use survival::senses::Mind;
use survival::weapon;
use worldlib::airdrop::Air;
use worldlib::flight::GU;
use worldlib::game::Game;
use worldlib::housewalk;
use worldlib::obstacle::KIND_TRUNK;
use worldlib::royale::{By, Round};
use worldlib::survive::EventKind;
use worldlib::survive_npcs::{AWAKE, PLAYER};
use worldlib::world::World;

use crate::harness::{input, seen, survival, survival_mut, Check};

const STEP: f32 = 1.0 / 30.0;

// As worldvk starts it, with `view` chunks of view distance.
fn start_seeing(seed: u32, view: i32) -> (Game, bool) {
    start_as(seed, view, ROYALE)
}

pub(crate) fn start_as(seed: u32, view: i32, mode: mode::Mode) -> (Game, bool) {
    let mut g = Game::with_options(worldlib::royale::VIEW, true, true, true);
    g.world.set_detail(16);
    g.world.radius = view;
    g.world.set_rich(true);
    g.enable_houses();
    g.enable_cars();
    g.set_sea(true);
    g.set_roads(true);
    g.mode = mode;
    g.arms_on = true;
    g.newcomers = true;
    g.begin_royale(seed);
    g.enable_survival();
    g.enable_bikes();
    let room = g.lay_royale();
    (g, room)
}

fn start(seed: u32) -> (Game, bool) {
    start_seeing(seed, 8)
}

fn run_on(g: &mut Game, frames: u32, keys: u64) {
    let mut i = input(keys, 0);
    i.dt = STEP;
    for _ in 0..frames {
        g.update(&i);
        g.update_horde(&i);
    }
}

fn round(g: &Game) -> &Round {
    match g.round() {
        Some(r) => r,
        None => std::process::exit(3),
    }
}

fn within(inner: Ring, outer: Ring, slack: f64) -> bool {
    let (dx, dy) = ((inner.x - outer.x) as f64, (inner.y - outer.y) as f64);
    (dx * dx + dy * dy).sqrt() + inner.r as f64 <= outer.r as f64 + slack
}

// The pure rule, over many seeds.
fn rule(c: &mut Check) {
    let mut outside = 0;
    let mut jumps = 0;
    let mut ends = 0;
    let mut long = 0;
    for k in 0..STAGES {
        long += TABLE[k].wait + TABLE[k].shrink;
    }
    for n in 0..4000u32 {
        let seed = n.wrapping_mul(0x9e37_79b9);
        let mut last = royale::FIRST;
        for k in 0..STAGES {
            let next = royale::inner(seed, k, last);
            if !within(next, last, 0.0) || next.r != TABLE[k].radius {
                outside += 1;
            }
            last = next;
        }
        // as it goes: it only ever draws in, and the next one is always inside it (but for a unit or two of rounding)
        let mut was = royale::at(seed, 0).current;
        let mut ms = 0;
        while ms <= long + 20_000 {
            let now = royale::at(seed, ms);
            if !within(now.current, was, 3.0) || !within(now.next, now.current, 3.0) {
                jumps += 1;
            }
            was = now.current;
            ms += 997;
        }
        if royale::at(seed, long).current.r == 0 {
            ends += 1;
        }
    }
    c.line(outside == 0, &format!("each next circle lies wholly in the last, for 4000 seeds ({} do not)", outside));
    c.line(jumps == 0, &format!("as time goes the circle only draws in, and the next is inside it ({} steps otherwise)", jumps));
    c.line(ends == 4000 && long <= 10 * 60_000, &format!("it closes to nothing after {} s", long / 1000));
    let refused = !ROYALE.with_voxel_build(Some(true)).with_blueprint_build(Some(true)).builds();
    c.line(refused && mode::find("royale").is_none() && mode::numbered(ROYALE.number).is_none(), "no switch builds in a round, and a server does not offer the mode");
}

// Dry ground out of doors with nothing on it?
fn good(w: &World, p: [f64; 3]) -> bool {
    let mut near = Vec::new();
    let (mut x, mut y) = (p[0], p[1]);
    let z = w.footing(x, y);
    w.water_over(x, y) <= 0.0 && !w.inside_building(x, y, z + 10.0, &mut near) && !w.collide_circle(&mut x, &mut y, 10.0, z, &mut near)
}

// Everybody in the aeroplane as it should be; what is wrong.
fn seats(g: &Game) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let r = round(g);
    let s = survival(g);
    let armed = s.npcs.list.iter().filter(|n| n.hands.weapon != weapon::FISTS).count();
    if armed > 0 || s.weapon() != weapon::FISTS {
        out.push(format!("{} armed", armed));
    }
    if s.npcs.list.iter().any(|n| n.role != Role::Fighter || n.nature != Nature::Hostile || n.band != 0 || !matches!(n.air, Air::Aboard { .. })) {
        out.push("not all lone fighters in the aeroplane".to_string());
    }
    if r.alive != SEATS || s.npcs.list.len() != SEATS as usize - 1 || g.carried().is_none() || g.character_visible() {
        out.push(format!("{} alive, {} there", r.alive, s.npcs.list.len()));
    }
    let guns = s.loot.ground.iter().filter(|t| weapon::def(item::def(t.stack.item).weapon).gun).count();
    if guns < SEATS as usize * 3 {
        out.push(format!("only {} guns lie about", guns));
    }
    if !s.foes.list.is_empty() {
        out.push(format!("{} zombies", s.foes.list.len()));
    }
    // the way: over the island for a while, clear of its hills
    let over = r.line.shuts - r.line.opens;
    if over < 20.0 || r.line.opens < 3.0 || r.line.shuts > 60.0 {
        out.push(format!("over the island from {:.0} to {:.0} s", r.line.opens, r.line.shuts));
    }
    let mut least: f64 = 1.0e9;
    for k in 0..240 {
        let p = r.line.at(k as f64 * 0.25);
        least = least.min((p[2] - g.world.footing(p[0], p[1])) / GU);
    }
    if least < 290.0 {
        out.push(format!("{:.0} m over a hill", least));
    }
    // the island: a small one, all of it there, its last circles on land
    let n = (worldlib::royale::RADIUS as f64 / 1000.0) as i32;
    let gaps = (-n..n).flat_map(|y| (-n..n).map(move |x| (x, y))).filter(|c| {
        let (x, y) = (c.0 as f64 * 1000.0 + 500.0, c.1 as f64 * 1000.0 + 500.0);
        worldgen::island::on_land(&g.world.seed, x, y, 0.0) && !g.world.has(c.0, c.1)
    });
    let gaps = gaps.count();
    if gaps > 0 {
        out.push(format!("{} chunks of the island are not there", gaps));
    }
    out
}

// Until everybody is down.
fn land(g: &mut Game) {
    while round(g).drops() > 0.0 {
        run_on(g, 1, 0);
    }
}

fn fall(g: &mut Game, how_many: usize) {
    let s = survival_mut(g);
    for n in s.npcs.list.iter_mut() {
        n.air = Air::No; // (nothing happens to who is still in the aeroplane)
    }
    let mut left = how_many;
    for n in s.npcs.list.iter_mut() {
        if left > 0 && !n.dead {
            n.needs.health = 0.0;
            // (bled to death of a wound of the player's: his kill)
            n.needs.end = End::Bleeding;
            n.hurt_by = (PLAYER, n.age);
            left -= 1;
        }
    }
}

// Enter, and the next round is there.
fn again(g: &mut Game) {
    run_on(g, 1, 0);
    run_on(g, 1, KEY_RESTART);
    run_on(g, 1, 0);
}

// The player dies of what is put to him.
fn perish(g: &mut Game) {
    let s = survival_mut(g);
    s.needs.health = 0.0;
    s.needs.end = End::Killed;
    run_on(g, 2, 0);
}

fn rounds(c: &mut Check) {
    let (mut g, room) = start(1);
    let mut wrong: Vec<String> = Vec::new();
    let mut islands: Vec<u32> = Vec::new();
    let mut full = room;
    let (mut broke, mut bare, mut before) = (0, 0, 0);
    for k in 0..7 {
        for w in seats(&g) {
            wrong.push(format!("round {}: {}", k, w));
        }
        islands.push(round(&g).island);
        // (a tree is felled in every round, and the one before has left none lying)
        before += g.world.edits.removals.len() + g.world.logs.list.len();
        match g.world.slots.iter().flat_map(|s| s.obs.iter()).find(|o| o.kind == KIND_TRUNK).map(|o| (o.x, o.y, o.kind)) {
            Some(t) => broke += if g.world.break_things(&vec![t]) { 1 } else { 0 },
            None => bare += 1,
        }
        // (something that the next round must not have: it lies in the air, where the aeroplane was)
        let (x, y, z) = (survival(&g).player.x, survival(&g).player.y, survival(&g).player.z);
        let _ = survival_mut(&mut g).loot.lay(x, y, z, survival::bag::Stack { item: survival::item::SAWN_OFF, count: 1 }, Vec::new());
        perish(&mut g);
        again(&mut g);
        full = full && !survival(&g).dead && !survival(&g).loot.ground.iter().any(|t| t.z > 200.0 * GU);
    }
    let other = (0..islands.len()).filter(|i| !islands[..*i].contains(&islands[*i])).count();
    c.line(wrong.is_empty(), &format!("twenty begin unarmed in the aeroplane over an island that is all there, weapons lying about, no zombies ({} rounds{})", islands.len(), wrong.iter().take(6).map(|s| format!("; {}", s)).collect::<String>()));
    c.line(other == 7 && full, &format!("after Enter the next round is another island, without the last one's things ({} islands in {} rounds)", other, islands.len()));
    let text = format!("a tree can be felled in every round ({} of {}; {} islands without one), and the next finds them all standing ({} gone)", broke, 7 - bare, bare, before);
    c.line(broke + bare == 7 && broke >= 5 && before == 0, &text);
}

// The way down: the player jumps when he likes, or is put out; the bots come down where they mean to; nobody is hurt.
fn drop(c: &mut Check) {
    let mut wrong: Vec<String> = Vec::new();
    let mut off: Vec<f64> = Vec::new();
    let (mut town, mut all) = (0, 0);
    let mut last: f64 = 0.0;
    for seed in 20..26 {
        let (mut g, _) = start(seed);
        survival_mut(&mut g).npcs.ghost = true;
        let line = round(&g).line;
        let mut to: Vec<(u32, [f64; 2], bool)> = Vec::new();
        for n in survival(&g).npcs.list.iter() {
            if let Air::Aboard { to: t, .. } = n.air {
                to.push((n.id, t, false));
            }
        }
        // (over the sea the door is shut)
        run_on(&mut g, 2, 0);
        run_on(&mut g, 1, KEY_FIRE);
        run_on(&mut g, 1, 0);
        if g.carried().is_none() {
            wrong.push(format!("seed {}: out over the sea", seed));
        }
        // half of them jump, the others are put out at the far coast
        let when = if seed % 2 == 0 { line.opens + 6.0 } else { line.shuts };
        while round(&g).drops() > 0.0 {
            let now = round(&g).t;
            let jumps = seed % 2 == 0 && now >= when && g.carried().is_some();
            run_on(&mut g, 1, if jumps { KEY_FIRE } else { 0 });
            if now > when + 0.1 && now < when + 0.2 && (g.dive.is_none() || g.carried().is_some()) {
                wrong.push(format!("seed {}: the player has not jumped", seed));
            }
            for w in to.iter_mut() {
                let n = match survival(&g).npcs.at(w.0) {
                    Some(i) => &survival(&g).npcs.list[i],
                    None => continue,
                };
                if !w.2 && n.air == Air::No {
                    w.2 = true;
                    last = last.max(round(&g).t - line.shuts);
                    let p = n.place();
                    let d = ((p[0] - w.1[0]).powi(2) + (p[1] - w.1[1]).powi(2)).sqrt() / GU;
                    off.push(d);
                    all += 1;
                    town += ((p[0] * p[0] + p[1] * p[1]).sqrt() < 300.0 * GU) as i32;
                    if !good(&g.world, p) {
                        wrong.push(format!("seed {}: {} landed in something, {:.0} m off", seed, w.0, d));
                    }
                    // (unless somebody who was down before shot at him)
                    if n.needs.health < 99.0 && n.hurt_by.0 == 0 {
                        wrong.push(format!("seed {}: {} was hurt by the ground", seed, w.0));
                    }
                }
            }
        }
        let still = to.iter().filter(|w| !w.2).count();
        if still > 0 || g.dive.is_some() || survival(&g).needs.health < 99.0 {
            wrong.push(format!("seed {}: {} still in the air, the player {}, {:.0} health", seed, still, if g.dive.is_some() { "too" } else { "down" }, survival(&g).needs.health));
        }
    }
    off.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let (half, most) = (off[off.len() / 2], off[off.len() * 95 / 100]);
    c.line(wrong.is_empty(), &format!("all are down on dry open ground unhurt before the circle's clock begins, the last bot {:.0} s after the far coast{}", last, wrong.iter().take(8).map(|s| format!("; {}", s)).collect::<String>()));
    c.line(half < 25.0 && most < 80.0, &format!("the bots land where they mean to: half within {:.0} m, 95 % within {:.0} m; {} of {} in the town", half, most, town, all));
}

fn inside_and_outside(c: &mut Check) {
    let (mut g, _) = start(2);
    // (nobody sees him: what hurts is the circle alone)
    survival_mut(&mut g).npcs.ghost = true;
    land(&mut g);
    // the first circle holds the whole island: the clock is put on to where the second one stands
    let late = (TABLE[0].wait + TABLE[0].shrink) as f64 / 1000.0 + 1.0;
    if let Some(r) = survival_mut(&mut g).round.as_mut() {
        r.t += late;
    }
    run_on(&mut g, 1, 0);
    let ring = round(&g).placed(round(&g).now.current);
    g.teleport(ring[0], ring[1], 0.0);
    run_on(&mut g, 150, 0);
    let inside = survival(&g).needs.health;
    let mut there = false;
    for k in 0..16 {
        let a = k as f32 * 0.3927;
        let d = ring[2] + 1200.0;
        there = there || g.teleport(ring[0] + fang::math::cos(a) as f64 * d, ring[1] + fang::math::sin(a) as f64 * d, 0.0) && round(&g).outside(g.ch.x, g.ch.y).is_some() && !g.ch.swimming;
        if there {
            break;
        }
    }
    let out = round(&g).outside(g.ch.x, g.ch.y);
    let before = survival(&g).needs.health;
    run_on(&mut g, 150, 0);
    let lost = before - survival(&g).needs.health;
    c.line(inside >= 99.9 && there && out.is_some() && lost > 5.0 * TABLE[1].harm as f64 - 1.0 && lost < 5.0 * TABLE[1].harm as f64 + 1.5, &format!("unhurt inside the circle, {:.0} health gone in 5 s outside it", lost));
    // to the end of it
    survival_mut(&mut g).needs.health = 0.5;
    run_on(&mut g, 30, 0);
    let bots = survival(&g).npcs.alive() as u32;
    let told = round(&g).done.map_or(false, |d| !d.won && d.place == bots + 1 && d.by == By::Circle);
    c.line(survival(&g).dead && told, &format!("the circle's death is told, with the place ({} of {})", bots + 1, SEATS));
}

fn places_and_winning(c: &mut Check) {
    let (mut g, _) = start(3);
    survival_mut(&mut g).npcs.ghost = true;
    // (all of them still in the aeroplane or under a canopy: nobody has shot anybody yet)
    run_on(&mut g, 30, 0);
    fall(&mut g, 3);
    run_on(&mut g, 2, 0);
    let slain = survival(&g).npcs.slain;
    let alive = round(&g).alive;
    perish(&mut g);
    let d = round(&g).done;
    c.line(alive == SEATS - 3 && slain == 3 && d.map_or(false, |d| !d.won && d.place == SEATS - 3), &format!("with three down, dying is 17th of 20 ({} alive, {} by the player, place {})", alive, slain, d.map_or(0, |d| d.place)));
    again(&mut g);
    survival_mut(&mut g).npcs.ghost = true;
    run_on(&mut g, 30, 0);
    fall(&mut g, SEATS as usize - 1);
    run_on(&mut g, 2, 0);
    let d = round(&g).done;
    let won = d.map_or(false, |d| d.won && d.place == 1 && d.by == By::Nobody) && round(&g).winner == Some(PLAYER) && !survival(&g).dead;
    let kills = survival(&g).npcs.slain;
    let health = survival(&g).needs.health;
    run_on(&mut g, 30 * 620, 0);
    c.line(won && kills == SEATS - 1 && !survival(&g).dead && survival(&g).needs.health >= health - 0.1, &format!("the last one alive is told that he won, and the circle leaves him be ({} kills)", kills));
    let number = g.royale.as_ref().map_or(0, |r| r.number);
    again(&mut g);
    let fresh = g.royale.as_ref().map_or(false, |r| r.number == number + 1) && round(&g).done.is_none() && round(&g).alive == SEATS;
    c.line(fresh, "Enter after a win begins the next round");
    // both in the same step
    survival_mut(&mut g).npcs.ghost = true;
    run_on(&mut g, 30, 0);
    fall(&mut g, SEATS as usize - 1);
    let s = survival_mut(&mut g);
    s.needs.health = 0.0;
    s.needs.end = End::Killed;
    run_on(&mut g, 2, 0);
    let tie = round(&g).done.map_or(false, |d| d.won && d.place == 1) && !survival(&g).dead && !survival(&g).needs.dead();
    c.line(tie, "if the last of the others and the player fall in the same step, the player has won");
}

// Rounds that are left to run with the player standing where he came down: they end, with one winner.
fn idle(c: &mut Check) {
    let mut long: f64 = 0.0;
    let mut bad: Vec<String> = Vec::new();
    let mut shot = 0;
    let (mut gas_deaths, mut total_deaths) = (0, 0);
    for seed in [4, 5, 6] {
        let (mut g, _) = start(seed);
        // (one where he came down, whom the circle may take; two in the middle of the town, where the others come)
        if seed != 4 {
            land(&mut g);
            g.teleport(0.0, 0.0, 0.0);
        }
        let mut frames = 0;
        let mut most = 0;
        let mut counted: Vec<u32> = Vec::new();
        while frames < 30 * 730 && round(&g).winner.is_none() {
            run_on(&mut g, 30, 0);
            frames += 30;
            most = most.max(survival(&g).npcs.list.len() + survival(&g).foes.list.len() + survival(&g).npcs.comes.on as usize);
            let s = survival(&g);
            for n in s.npcs.list.iter().filter(|n| n.dead) {
                if !counted.contains(&n.id) {
                    counted.push(n.id);
                    total_deaths += 1;
                    let p = n.place();
                    if n.killer == 0 && round(&g).outside(p[0], p[1]).is_some() {
                        gas_deaths += 1;
                    }
                }
            }
        }
        let r = round(&g);
        long = long.max(r.t);
        let living = survival(&g).npcs.alive() + if survival(&g).dead { 0 } else { 1 };
        match r.winner {
            Some(w) if living <= 1 && (w != PLAYER) == survival(&g).dead => {}
            _ => bad.push(format!("seed {}: winner {}, {} living after {:.0} s", seed, r.winner.unwrap_or(0), living, r.t)),
        }
        if most > SEATS as usize - 1 {
            bad.push(format!("seed {}: somebody came ({})", seed, most));
        }
        match r.done.map(|d| d.by) {
            Some(By::Npc { .. }) => shot += 1,
            Some(_) => {}
            None => bad.push(format!("seed {}: the player's end is not told", seed)),
        }
    }
    c.line(bad.is_empty() && long <= 730.0, &format!("a round with a player who stands idle ends with one winner, at the latest after {:.0} s, and nobody else comes{}", long, bad.iter().map(|s| format!("; {}", s)).collect::<String>()));
    c.line(shot >= 1, &format!("who killed him is told: a bot with its name, level and weapon ({} of 3)", shot));
    c.line(gas_deaths <= 15, &format!("most bot deaths are from combat, not the gas ({} of {} died outside the circle)", gas_deaths, total_deaths));
}

// The player where he came down when he was put out at the far coast, unseen: the bots at the other side, farther than zombies and people wake elsewhere, walk and fight.
fn far_side(c: &mut Check) {
    let mut far = 0;
    let mut walked = 0;
    let mut still: Vec<String> = Vec::new();
    let mut armed = 0;
    let mut fell = 0;
    for seed in [7, 8] {
        // (the least one can set: the far side of the circle is beyond it)
        let (mut g, _) = start_seeing(seed, 4);
        survival_mut(&mut g).npcs.ghost = true;
        land(&mut g);
        let from = (g.ch.x, g.ch.y);
        let mut who: Vec<(u32, [f64; 3], f64, bool)> = Vec::new();
        for n in survival(&g).npcs.list.iter().filter(|n| !n.dead) {
            let p = n.place();
            let d = ((p[0] - from.0) * (p[0] - from.0) + (p[1] - from.1) * (p[1] - from.1)).sqrt();
            who.push((n.id, p, 0.0, d > AWAKE));
        }
        for _ in 0..75 {
            run_on(&mut g, 30, 0);
            for w in who.iter_mut() {
                if let Some(i) = survival(&g).npcs.at(w.0) {
                    let n = &survival(&g).npcs.list[i];
                    let p = n.place();
                    w.2 += ((p[0] - w.1[0]) * (p[0] - w.1[0]) + (p[1] - w.1[1]) * (p[1] - w.1[1])).sqrt();
                    w.1 = p;
                }
            }
        }
        for w in who.iter() {
            if w.3 {
                // (30 m of walking in 75 s, unless he was killed on the way)
                let fallen = survival(&g).npcs.at(w.0).map_or(true, |i| survival(&g).npcs.list[i].dead);
                if fallen && w.2 <= 330.0 {
                    continue; // (killed where he had just come down)
                }
                far += 1;
                if w.2 > 1000.0 || fallen {
                    walked += 1;
                } else {
                    still.push(format!("seed {} number {} walked {}", seed, w.0, w.2 as i64));
                }
            }
        }
        let s = survival(&g);
        armed += s.npcs.list.iter().filter(|n| weapon::def(n.hands.weapon).gun).count();
        // (the first fall when they meet, after the first closing has begun)
        run_on(&mut g, 30 * 75, 0);
        fell += SEATS as usize - 1 - survival(&g).npcs.alive();
    }
    c.line(far >= 8 && walked == far, &format!("bots farther from the player than {:.0} m walk, also with the shortest view distance ({} of {}{})", AWAKE * 0.03, walked, far, still.iter().map(|s| format!("; {}", s)).collect::<String>()));
    c.line(armed >= 6 && fell >= 4, &format!("they arm themselves and fight ({} with guns after 75 s, {} down after 150 s)", armed, fell));
}

fn same(c: &mut Check) {
    let tell = |seed: u32| -> String {
        let (mut g, _) = start(seed);
        run_on(&mut g, 30 * 150, 0);
        let r = round(&g);
        let mut s = format!("{:?} {} {:.3}", r.island, r.alive, survival(&g).needs.health);
        for n in survival(&g).npcs.list.iter() {
            let p = n.place();
            s.push_str(&format!(" {},{},{:.1}", p[0] as i64, p[1] as i64, n.needs.health));
        }
        s
    };
    let (a, b, d) = (tell(9), tell(9), tell(10));
    c.line(a == b && a != d, "the same seed plays the same, another one does not");
}

// The aeroplane as it is drawn, from the eye and from the figure, metres.
fn drawn(g: &Game) -> Option<([f64; 3], [f64; 3])> {
    let m = g.plane_views().last()?.model.m;
    let at = [m[12] as f64 * 100.0 + g.ox, m[14] as f64 * 100.0 + g.oy, m[13] as f64 * 100.0];
    let from = |p: [f64; 3]| [(at[0] - p[0]) / GU, (at[1] - p[1]) / GU, (at[2] - p[2]) / GU];
    Some((from([g.cam.x, g.cam.y, g.cam.alt]), from([g.ch.x, g.ch.y, g.ch.z])))
}

fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

// No two frames of a real machine take the same time. The aeroplane must not shake before the eye of who sits in it, nor beside him once
// he is out: the camera, the figure and the aeroplane are drawn as they are at one and the same time.
fn smooth(c: &mut Check) {
    const TIMES: [f32; 7] = [0.007, 0.016, 0.006, 0.009, 0.033, 0.008, 0.012];
    let (mut g, _) = start(31);
    survival_mut(&mut g).npcs.ghost = true;
    let frame = |g: &mut Game, k: usize, keys: u64| -> f64 {
        let mut i = input(keys, 0);
        i.dt = TIMES[k % TIMES.len()];
        g.update(&i);
        g.update_horde(&i);
        i.dt as f64
    };
    let opens = round(&g).line.opens;
    let (mut frames, mut shakes) = (0, 0.0f64);
    let mut last: Option<[f64; 3]> = None;
    while round(&g).t < opens + 1.0 {
        frame(&mut g, frames, 0);
        if let Some((eye, _)) = drawn(&g) {
            shakes = shakes.max(last.map_or(0.0, |l| apart(l, eye)));
            last = Some(eye);
        }
        frames += 1;
    }
    c.line(last.is_some() && shakes < 0.005, &format!("the aeroplane stands still before the eye of who sits in it: it moves {:.3} m from one frame to the next at most, in {} uneven frames", shakes, frames));
    frame(&mut g, frames, KEY_FIRE);
    let out = g.dive.is_some();
    // (the picture of a fall begins with its second step)
    for k in 1..8 {
        frame(&mut g, frames + k, 0);
    }
    // (he falls away from it: the speed of that, m/s, grows evenly)
    let mut before = drawn(&g).map(|d| d.1);
    let mut fastest = 0.0f64;
    for k in 8..38 {
        let dt = frame(&mut g, frames + k, 0);
        let now = drawn(&g).map(|d| d.1);
        fastest = match (before, now) {
            (Some(a), Some(b)) => fastest.max(apart(a, b) / dt),
            _ => 1.0e9,
        };
        before = now;
    }
    c.line(out && fastest < 10.0, &format!("nor does it beside who has just jumped: {:.1} m/s apart at most in the first 0.4 s", fastest));
}

pub fn run(c: &mut Check) {
    rule(c);
    rounds(c);
    smooth(c);
    drop(c);
    inside_and_outside(c);
    places_and_winning(c);
}

// The player stands beside a gun that lies open in this house, looks at it and takes it, then its rounds. None: no place to stand there.
fn takes(g: &mut Game, spec: &worldlib::town::HouseSpec) -> Option<bool> {
    let things = survival(g).things_in(spec)?.clone();
    let gun = things.iter().find(|t| !t.inside && !t.lean && weapon::def(item::def(t.stack.item).weapon).gun)?;
    let ammo = weapon::def(item::def(gun.stack.item).weapon).ammo;
    let mut had = true;
    for t in [Some(gun), things.iter().find(|t| !t.inside && t.stack.item == ammo && (t.x - gun.x).powi(2) + (t.y - gun.y).powi(2) < 200.0 * 200.0)] {
        let t = match t {
            Some(t) => t,
            None => continue,
        };
        let mut seen = false;
        let mut looks = 0;
        for k in 0..16 {
            let a = k as f32 * 0.785398;
            let far = if k < 8 { 35.0 } else { 50.0 };
            let (x, y) = (t.x + fang::math::cos(a) as f64 * far, t.y + fang::math::sin(a) as f64 * far);
            let floor = spec.level(0) + worldlib::housewalk::GROUND_UP;
            let (mut px, mut py) = (x, y);
            if t.z > floor + 60.0 || !g.world.indoors(x, y, floor + 5.0) || g.world.push_houses(&mut px, &mut py, 12.5, floor) {
                continue;
            }
            looks += 1;
            if looks > 8 {
                break;
            }
            g.ch.place(x, y, 0.0);
            g.ch.z = floor;
            crate::loot::point_at(g, t.x, t.y, t.z + 2.0);
            if survival(g).marked_thing() == Some(t.id) {
                seen = true;
                break;
            }
        }
        if !seen {
            return None;
        }
        let before = survival(g).bag.count(t.stack.item);
        run_on(g, 1, KEY_E);
        run_on(g, 20, 0);
        had = had && survival(g).bag.count(t.stack.item) > before;
    }
    Some(had && weapon::def(survival(g).weapon()).gun)
}

// Every house of the village of a few rounds, as the player finds it who comes by: how many have a gun, and how many of those lie open.
pub fn run_loot(c: &mut Check) {
    let gun = |id: u8| weapon::def(item::def(id).weapon).gun;
    let (mut homes, mut armed, mut open, mut guns, mut fed) = (0, 0, 0, 0, 0);
    let mut farthest: f64 = 0.0;
    let (mut tried, mut took) = (0, 0);
    let mut cupboards = [(0, 0); 2]; // (there, with something in it): in homes, in public buildings
    for seed in [1, 5, 9] {
        let (mut g, _) = start(seed);
        survival_mut(&mut g).npcs.ghost = true;
        let at = round(&g).at;
        let to: Vec<[f64; 2]> = survival(&g).npcs.list.iter().filter_map(|n| if let Air::Aboard { to, .. } = n.air { Some(to) } else { None }).collect();
        let mut near: Vec<f64> = vec![1.0e9; to.len()];
        let nearer = |near: &mut Vec<f64>, x: f64, y: f64| {
            for (i, p) in to.iter().enumerate() {
                near[i] = near[i].min(((x - p[0]).powi(2) + (y - p[1]).powi(2)).sqrt());
            }
        };
        for t in survival(&g).loot.ground.iter().filter(|t| gun(t.stack.item)) {
            nearer(&mut near, t.x, t.y);
        }
        let mut seen: Vec<(u64, u64)> = Vec::new();
        for k in 0..81 {
            let (dx, dy) = ((k % 9 - 4) as f64 * 1500.0, (k / 9 - 4) as f64 * 1500.0);
            g.teleport(at[0] + dx, at[1] + dy, 0.0);
            run_on(&mut g, 12, 0);
            for slot in g.world.slots.iter() {
                for h in slot.open.iter() {
                    let key = (h.spec.lcx.to_bits(), h.spec.lcy.to_bits());
                    if seen.contains(&key) {
                        continue;
                    }
                    if let Some(things) = survival(&g).things_in(&h.spec) {
                        seen.push(key);
                        let home = worldgen::civic::homes(h.spec.civic);
                        for o in survival(&g).openings_in(&h.spec).iter().flat_map(|l| l.iter()) {
                            let c = &mut cupboards[!home as usize];
                            c.0 += 1;
                            c.1 += things.iter().any(|t| t.inside && t.piece == o.key) as i32;
                        }
                        if !home {
                            continue;
                        }
                        let n = things.iter().filter(|t| gun(t.stack.item)).count();
                        homes += 1;
                        guns += n;
                        armed += (n > 0) as i32;
                        open += things.iter().any(|t| gun(t.stack.item) && !t.inside) as i32;
                        fed += things.iter().filter(|t| item::def(t.stack.item).food > 0.0 || t.stack.item == item::WATER).count();
                        for t in things.iter().filter(|t| gun(t.stack.item)) {
                            nearer(&mut near, t.x, t.y);
                        }
                    }
                }
            }
        }
        farthest = near.iter().fold(farthest, |a, b| a.max(*b));
        g.teleport(at[0], at[1], 0.0);
        run_on(&mut g, 20, 0);
        let specs: Vec<worldlib::town::HouseSpec> = g.world.slots.iter().flat_map(|s| s.open.iter().map(|h| h.spec)).collect();
        let enough = tried + 3;
        for spec in specs.iter() {
            if tried >= enough {
                break;
            }
            // (with empty hands each time)
            survival_mut(&mut g).bag = survival::bag::Bag::new();
            if let Some(ok) = takes(&mut g, spec) {
                tried += 1;
                took += ok as i32;
            }
        }
    }
    c.line(tried >= 6 && took == tried, &format!("a gun that lies in a house and its rounds are taken with E and it is in the hands ({} of {})", took, tried));
    c.line(homes >= 40 && open * 100 >= homes * 95 && fed == 0, &format!("in a round nearly every house has a gun that lies open: {} of {}, {} have one at all, {:.1} guns a house, {} things to eat", open, homes, armed, guns as f64 / homes.max(1) as f64, fed));
    let share = |c: (i32, i32)| c.1 * 100 / c.0.max(1);
    c.line(share(cupboards[0]) >= 25 && share(cupboards[1]) >= 25, &format!("cupboards and drawers are worth opening: {} of 100 hold something in homes, {} in public buildings", share(cupboards[0]), share(cupboards[1])));
    c.line(farthest * 0.03 < 250.0, &format!("and the nearest gun is never far from where one comes down: {:.0} m at most", farthest * 0.03));
}

// Zombies that go to look at something, or are after somebody, within `far` of the player.
fn called(g: &Game, far: f64) -> usize {
    let s = survival(g);
    s.foes.list.iter().filter(|z| z.alive() && (z.x - s.player.x).abs().max((z.y - s.player.y).abs()) < far && z.mind != Mind::Idle && z.mind != Mind::Wander).count()
}

// The player in a house of the town with a rifle that he fires now and then, all bots but two gone: how many are on their way a second after the first shot, how often
// they strike or climb into the house, and whether he is told what killed him.
fn siege(seed: u32, gunfire: f64, seconds: u32) -> Option<(usize, u32, u32, bool)> {
    let mut m = ZOMBIE_ROYALE;
    m.gunfire = gunfire;
    let (mut g, _) = start_as(seed, 8, m);
    while round(&g).drops() > 0.0 {
        run_on(&mut g, 1, 0);
        survival_mut(&mut g).needs = Needs::new(); // (they may be where he comes down)
    }
    let at = round(&g).at;
    let mut far: Vec<(f64, u32)> = survival(&g).npcs.list.iter().map(|n| ((n.place()[0] - at[0]).powi(2) + (n.place()[1] - at[1]).powi(2), n.id)).collect();
    far.sort_by(|a, b| b.0.total_cmp(&a.0));
    for n in survival_mut(&mut g).npcs.list.iter_mut().filter(|n| !far[..2].iter().any(|f| f.1 == n.id)) {
        n.needs.health = 0.0;
    }
    g.teleport(at[0], at[1], 0.0);
    for _ in 0..60 {
        run_on(&mut g, 1, 0);
        survival_mut(&mut g).needs = Needs::new();
    }
    let mut best: Option<(f64, worldlib::town::HouseSpec)> = None;
    for h in g.world.slots.iter().flat_map(|s| s.open.iter()).filter(|h| worldgen::civic::homes(h.spec.civic)) {
        let d = (h.spec.lcx - at[0]).powi(2) + (h.spec.lcy - at[1]).powi(2);
        if best.as_ref().map_or(true, |b| d < b.0) {
            best = Some((d, h.spec));
        }
    }
    let spec = best?.1;
    let floor = spec.base + housewalk::GROUND_UP;
    let (mut x, mut y) = housewalk::to_world(&spec, spec.door(), spec.front_b - 60.0);
    g.world.push_houses(&mut x, &mut y, 14.0, floor);
    g.ch.place(x, y, 0.0);
    g.ch.z = floor;
    let them = std::mem::take(&mut survival_mut(&mut g).foes.list);
    crate::fight::arm(&mut g, weapon::GARAND);
    survival_mut(&mut g).foes.list = them;
    run_on(&mut g, 30, 0);
    let (mut came, mut struck, mut inside) = (0, 0, 0);
    for k in 0..30 * seconds {
        if k % 300 == 0 {
            survival_mut(&mut g).fight.loaded[weapon::GARAND as usize] = 8;
        }
        let mut i = input(0, if k % 300 == 1 { BUTTON_LEFT } else { 0 });
        i.dt = STEP;
        g.update(&i);
        g.update_horde(&i);
        if k == 30 {
            came = called(&g, 3000.0);
        }
        struck += seen(&g, EventKind::DoorHit);
        inside += seen(&g, EventKind::Climbs) + seen(&g, EventKind::DoorBroken);
        if k + 30 * 15 < 30 * seconds {
            survival_mut(&mut g).needs = Needs::new();
        }
        if survival(&g).dead {
            break;
        }
    }
    // (whoever is left bites him to death)
    let p = (g.ch.x, g.ch.y, g.ch.z);
    survival_mut(&mut g).needs.health = 1.0;
    survival_mut(&mut g).foes.spawn(foe::WALKER, p.0 + 20.0, p.1, p.2, 0.0, Mind::Hunt, true);
    let mut k = 0;
    while !survival(&g).dead && k < 300 {
        run_on(&mut g, 1, 0);
        k += 1;
    }
    Some((came, struck, inside, round(&g).done.map_or(false, |d| d.by == By::Zombies)))
}

// Zombie Royale: they are all over the island from the start and in the last circles too, they and the bots kill each other, a round still ends in
// its time, and nobody eats. (That there are none in the other is seen by `rounds` and `idle`.)
pub fn run_zombies(c: &mut Check) {
    let refused = mode::find("zombie-royale").is_none() && mode::numbered(ZOMBIE_ROYALE.number).is_none() && !ZOMBIE_ROYALE.with_voxel_build(Some(true)).builds();
    c.line(refused && ZOMBIE_ROYALE.round && !ZOMBIE_ROYALE.hunts, "it is a round like the other, and a server does not offer it");
    let (mut few, mut most, mut crowded, mut late, mut long, mut open) = (usize::MAX, 0, 0, usize::MAX, 0.0f64, 0);
    let mut closed = 0;
    let (mut bitten, mut shot, mut food) = (0, 0, 0);
    let mut told: Vec<String> = Vec::new();
    for seed in [1, 3, 5] {
        let (mut g, _) = start_as(seed, 8, ZOMBIE_ROYALE);
        let up = survival(&g).foes.list.len();
        let (a, b) = (round(&g).at, 500.0 * GU);
        let country = survival(&g).foes.list.iter().filter(|z| (z.x - a[0]).abs().max((z.y - a[1]).abs()) > b).count();
        few = few.min(up);
        most = most.max(up);
        crowded = crowded.max(up - country);
        open += (country > 20) as i32;
        land(&mut g);
        perish(&mut g);
        let mut counted: Vec<u32> = Vec::new();
        let mut within = usize::MAX;
        while round(&g).winner.is_none() && round(&g).t < 730.0 {
            run_on(&mut g, 10, 0);
            let s = survival(&g);
            for n in s.npcs.list.iter().filter(|n| n.dead) {
                if !counted.contains(&n.id) {
                    counted.push(n.id);
                    let p = n.place();
                    shot += (n.killer != 0) as i32;
                    bitten += (n.killer == 0 && round(&g).outside(p[0], p[1]).is_none()) as i32;
                }
            }
            // (the 200 m circle, when it has just closed: later the last of the living shoot them, and most rounds are won before the next has closed)
            if within == usize::MAX && round(&g).now.stage == 2 && !round(&g).now.closing {
                let r = round(&g).placed(round(&g).now.current);
                within = s.foes.list.iter().filter(|z| z.alive() && (z.x - r[0]).powi(2) + (z.y - r[1]).powi(2) < r[2] * r[2]).count();
            }
        }
        if within != usize::MAX {
            late = late.min(within);
            closed += 1;
        }
        long = long.max(if round(&g).winner.is_some() { round(&g).t } else { 9999.0 });
        // what the dead of the island have on them: nothing to eat
        for n in 0..400 {
            food += survival(&g).body_holds(n, foe::WALKER).iter().filter(|st| item::def(st.item).food > 0.0 || item::def(st.item).water > 0.0).count();
        }
        told.push(format!("seed {}: {} up", seed, up));
    }
    c.line(few >= 150 && most < 700 && open == 3, &format!("they live all over the island from the start ({}, at most {} near the town)", told.join(", "), crowded));
    c.line(bitten >= 4 && shot >= 12, &format!("the bots fall to them and to each other ({} and {} in 3 rounds)", bitten, shot));
    c.line(long <= 730.0, &format!("a round still ends with a winner, at the latest after {:.0} s", long));
    c.line(closed > 0 && late >= 20, &format!("they follow into the last circles (at least {} within the one of 200 m, in the {} rounds that came so far)", if closed == 0 { 0 } else { late }, closed));
    c.line(food == 0, "nothing to eat on them");
}

// Shots bring them to the house that they came from.
pub fn run_siege(c: &mut Check) {
    let (mut far, mut near, mut struck, mut inside, mut by, mut houses) = (0, 0, 0, 0, 0, 0);
    for seed in [1, 2, 3] {
        if let (Some(a), Some(b)) = (siege(seed, ZOMBIE_ROYALE.gunfire, 75), siege(seed, 1.0, 2)) {
            houses += 1;
            far += a.0;
            near += b.0;
            struck += a.1;
            inside += a.2;
            by += a.3 as i32;
        }
    }
    c.line(houses == 3 && far >= 40 && far >= near * 2, &format!("shots in the town have brought many, more than twice those they bring elsewhere ({} and {}, 3 houses)", far, near));
    c.line(struck >= 15 && inside >= 4, &format!("they beat on that house and get in ({} blows at doors, {} times through one or a window)", struck, inside));
    c.line(by == 3, &format!("that zombies killed him is told ({} of 3)", by));
}

// The long ones, parts of their own so that they run beside the others.
pub fn run_out(c: &mut Check) {
    idle(c);
}

pub fn run_far(c: &mut Check) {
    far_side(c);
    same(c);
}
