// royale - Battle Royale (worldlib's royale.rs, survival's royale.rs): each circle lies in the last; who is outside is hurt, who is inside
// is not; twelve begin with nothing on free ground, another town each round, and nobody else ever comes; a round ends with one winner within
// its time; a death is told with its place, and winning is told; the same seed plays the same; and bots far from where the player stands
// still walk and fight.

use fang::host::{KEY_E, KEY_RESTART};
use survival::item;
use survival::mode::{self, ROYALE};
use survival::needs::End;
use survival::npc::{Nature, Role};
use survival::royale::{self, Ring, SEATS, STAGES, START_R, TABLE};
use survival::weapon;
use worldgen::island;
use worldlib::game::Game;
use worldlib::royale::{By, Round};
use worldlib::survive_npcs::{AWAKE, PLAYER};

use crate::harness::{input, survival, survival_mut, Check};

const STEP: f32 = 1.0 / 30.0;

// As worldvk starts it, with `view` chunks of view distance.
fn start_seeing(seed: u32, view: i32) -> (Game, bool) {
    // (the ring of chunks is as the program's, FANG_VK_MAXVIEW's default; the view distance is what one sets in the menu)
    let mut g = Game::with_options(48, true, true, true);
    g.world.set_detail(16);
    g.world.radius = view;
    g.set_island(island::radius_from_km(10.0));
    g.world.set_rich(true);
    g.enable_houses();
    g.enable_cars();
    g.set_sea(true);
    g.set_roads(true);
    g.mode = ROYALE;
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
    c.line(ends == 4000 && long <= 8 * 60_000, &format!("it closes to nothing after {} s", long / 1000));
    let refused = !ROYALE.with_voxel_build(Some(true)).with_blueprint_build(Some(true)).builds();
    c.line(refused && mode::find("royale").is_none() && mode::numbered(ROYALE.number).is_none(), "no switch builds in a round, and a server does not offer the mode");
}

// Everybody on the ring as it should be; what is wrong.
fn seats(g: &mut Game) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let r = round(g);
    let at = r.at;
    let alive = r.alive;
    let s = survival(g);
    let mut places: Vec<[f64; 3]> = vec![[s.player.x, s.player.y, s.player.z]];
    let armed = s.npcs.list.iter().filter(|n| weapon::def(n.hands.weapon).gun || n.hands.weapon != weapon::FISTS).count();
    if armed > 0 || weapon::def(s.weapon()).gun || s.weapon() != weapon::FISTS {
        out.push(format!("{} armed", armed));
    }
    if s.npcs.list.iter().any(|n| n.role != Role::Fighter || n.nature != Nature::Hostile || n.band != 0) {
        out.push("not all lone fighters".to_string());
    }
    for n in s.npcs.list.iter() {
        places.push(n.place());
    }
    if alive != SEATS || places.len() != SEATS as usize {
        out.push(format!("{} alive, {} there", alive, places.len()));
    }
    let guns = s.loot.ground.iter().filter(|t| survival::item::def(t.stack.item).weapon != weapon::FISTS && weapon::def(survival::item::def(t.stack.item).weapon).gun).count();
    if guns < SEATS as usize * 3 {
        out.push(format!("only {} guns lie about", guns));
    }
    if !s.foes.list.is_empty() {
        out.push(format!("{} zombies", s.foes.list.len()));
    }
    let mut near = Vec::new();
    for i in 0..places.len() {
        let p = places[i];
        let d = ((p[0] - at[0]) * (p[0] - at[0]) + (p[1] - at[1]) * (p[1] - at[1])).sqrt();
        let (mut x, mut y) = (p[0], p[1]);
        let z = g.world.footing(x, y);
        if d > START_R as f64 || d < 0.5 * START_R as f64 {
            out.push(format!("{} stands {} from the middle", i, d as i64));
        }
        if g.world.water_over(x, y) > 0.0 || g.world.inside_building(x, y, z + 10.0, &mut near) || g.world.collide_circle(&mut x, &mut y, 10.0, z, &mut near) {
            out.push(format!("{} stands in something", i));
        }
        for k in 0..i {
            let q = places[k];
            if (p[0] - q[0]) * (p[0] - q[0]) + (p[1] - q[1]) * (p[1] - q[1]) < 900.0 * 900.0 {
                out.push(format!("{} beside {}", i, k));
            }
        }
    }
    out
}

fn fall(g: &mut Game, how_many: usize) {
    let s = survival_mut(g);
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
    let mut towns: Vec<(i32, i32)> = Vec::new();
    let mut full = room;
    for k in 0..7 {
        for w in seats(&mut g) {
            wrong.push(format!("round {}: {}", k, w));
        }
        towns.push(round(&g).town);
        // (something that the next round must not have)
        let (x, y, z) = (survival(&g).player.x, survival(&g).player.y, survival(&g).player.z);
        let _ = survival_mut(&mut g).loot.lay(x, y, z, survival::bag::Stack { item: survival::item::SAWN_OFF, count: 1 }, Vec::new());
        perish(&mut g);
        again(&mut g);
        full = full && !survival(&g).dead && !survival(&g).loot.ground.iter().any(|t| t.stack.item == survival::item::SAWN_OFF);
    }
    let mut other = 0;
    for i in 0..towns.len() {
        if !towns[..i].contains(&towns[i]) {
            other += 1;
        }
    }
    c.line(wrong.is_empty(), &format!("twelve begin unarmed on free ground round the ring, weapons lying about, no zombies ({} rounds{})", towns.len(), wrong.iter().take(6).map(|s| format!("; {}", s)).collect::<String>()));
    c.line(other >= 6 && full, &format!("after Enter the next round is another town, without the last one's things ({} towns in {} rounds)", other, towns.len()));
}

fn inside_and_outside(c: &mut Check) {
    let (mut g, _) = start(2);
    // (nobody sees him: what hurts is the circle alone)
    survival_mut(&mut g).npcs.ghost = true;
    run_on(&mut g, 150, 0);
    let inside = survival(&g).needs.health;
    let at = round(&g).at;
    let there = g.teleport(at[0] + START_R as f64 + 700.0, at[1], 0.0);
    let out = round(&g).outside(g.ch.x, g.ch.y);
    let before = survival(&g).needs.health;
    run_on(&mut g, 150, 0);
    let lost = before - survival(&g).needs.health;
    c.line(inside >= 99.9 && there && out.is_some() && lost > 4.0 && lost < 6.5, &format!("unhurt inside the circle, {:.0} health gone in 5 s outside it", lost));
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
    run_on(&mut g, 30, 0);
    fall(&mut g, 3);
    run_on(&mut g, 2, 0);
    let slain = survival(&g).npcs.slain;
    let alive = round(&g).alive;
    perish(&mut g);
    let d = round(&g).done;
    c.line(alive == 9 && slain == 3 && d.map_or(false, |d| !d.won && d.place == 9), &format!("with three down, dying is 9th of 12 ({} alive, {} by the player, place {})", alive, slain, d.map_or(0, |d| d.place)));
    again(&mut g);
    survival_mut(&mut g).npcs.ghost = true;
    run_on(&mut g, 30, 0);
    fall(&mut g, 11);
    run_on(&mut g, 2, 0);
    let d = round(&g).done;
    let won = d.map_or(false, |d| d.won && d.place == 1 && d.by == By::Nobody) && round(&g).winner == Some(PLAYER) && !survival(&g).dead;
    let kills = survival(&g).npcs.slain;
    let health = survival(&g).needs.health;
    run_on(&mut g, 30 * 400, 0);
    c.line(won && kills == 11 && !survival(&g).dead && survival(&g).needs.health >= health - 0.1, &format!("the last one alive is told that he won, and the circle leaves him be ({} kills)", kills));
    let number = g.royale.as_ref().map_or(0, |r| r.number);
    again(&mut g);
    let fresh = g.royale.as_ref().map_or(false, |r| r.number == number + 1) && round(&g).done.is_none() && round(&g).alive == SEATS;
    c.line(fresh, "Enter after a win begins the next round");
    // both in the same step
    survival_mut(&mut g).npcs.ghost = true;
    run_on(&mut g, 30, 0);
    fall(&mut g, 11);
    let s = survival_mut(&mut g);
    s.needs.health = 0.0;
    s.needs.end = End::Killed;
    run_on(&mut g, 2, 0);
    let tie = round(&g).done.map_or(false, |d| d.won && d.place == 1) && !survival(&g).dead && !survival(&g).needs.dead();
    c.line(tie, "if the last of the others and the player fall in the same step, the player has won");
}

// Rounds that are left to run with the player standing where he began: they end, with one winner.
fn idle(c: &mut Check) {
    let mut long: f64 = 0.0;
    let mut bad: Vec<String> = Vec::new();
    let mut shot = 0;
    for seed in [4, 5, 6] {
        let (mut g, _) = start(seed);
        // (one where he began, whom the circle may take; two in the middle of the town, where the others come)
        if seed != 4 {
            let at = round(&g).at;
            g.teleport(at[0], at[1], 0.0);
        }
        let mut frames = 0;
        let mut most = 0;
        while frames < 30 * 445 && round(&g).winner.is_none() {
            run_on(&mut g, 30, 0);
            frames += 30;
            most = most.max(survival(&g).npcs.list.len() + survival(&g).foes.list.len() + survival(&g).npcs.comes.on as usize);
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
    c.line(bad.is_empty() && long <= 445.0, &format!("a round with a player who stands idle ends with one winner, at the latest after {:.0} s, and nobody else comes{}", long, bad.iter().map(|s| format!("; {}", s)).collect::<String>()));
    c.line(shot >= 1, &format!("who killed him is told: a bot with its name, level and weapon ({} of 3)", shot));
}

// The player at the ring's edge, unseen: the bots at the other side, farther than zombies and people wake elsewhere, walk and fight.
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
        let from = (g.ch.x, g.ch.y);
        let mut who: Vec<(u32, [f64; 3], f64, bool)> = Vec::new();
        for n in survival(&g).npcs.list.iter() {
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
                far += 1;
                // (30 m of walking in 75 s; 10 m for one who was killed on the way)
                let fallen = survival(&g).npcs.at(w.0).map_or(true, |i| survival(&g).npcs.list[i].dead);
                if w.2 > 1000.0 || fallen && w.2 > 330.0 {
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
        run_on(&mut g, 30 * 60, 0);
        let r = round(&g);
        let mut s = format!("{:?} {} {:.3}", r.town, r.alive, survival(&g).needs.health);
        for n in survival(&g).npcs.list.iter() {
            let p = n.place();
            s.push_str(&format!(" {},{},{:.1}", p[0] as i64, p[1] as i64, n.needs.health));
        }
        s
    };
    let (a, b, d) = (tell(9), tell(9), tell(10));
    c.line(a == b && a != d, "the same seed plays the same, another one does not");
}

pub fn run(c: &mut Check) {
    rule(c);
    rounds(c);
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
    for seed in [1, 5, 9] {
        let (mut g, _) = start(seed);
        survival_mut(&mut g).npcs.ghost = true;
        let at = round(&g).at;
        let seat = [survival(&g).player.x, survival(&g).player.y];
        let mut near: f64 = 1.0e9;
        for t in survival(&g).loot.ground.iter().filter(|t| gun(t.stack.item)) {
            near = near.min(((t.x - seat[0]).powi(2) + (t.y - seat[1]).powi(2)).sqrt());
        }
        let mut seen: Vec<(u64, u64)> = Vec::new();
        for k in 0..81 {
            let (dx, dy) = ((k % 9 - 4) as f64 * 1500.0, (k / 9 - 4) as f64 * 1500.0);
            if (dx * dx + dy * dy).sqrt() > START_R as f64 {
                continue;
            }
            g.teleport(at[0] + dx, at[1] + dy, 0.0);
            run_on(&mut g, 12, 0);
            for slot in g.world.slots.iter() {
                for h in slot.open.iter() {
                    let key = (h.spec.lcx.to_bits(), h.spec.lcy.to_bits());
                    if ((h.spec.lcx - at[0]).powi(2) + (h.spec.lcy - at[1]).powi(2)).sqrt() > START_R as f64 || !worldgen::civic::homes(h.spec.civic) || seen.contains(&key) {
                        continue;
                    }
                    if let Some(things) = survival(&g).things_in(&h.spec) {
                        seen.push(key);
                        let n = things.iter().filter(|t| gun(t.stack.item)).count();
                        homes += 1;
                        guns += n;
                        armed += (n > 0) as i32;
                        open += things.iter().any(|t| gun(t.stack.item) && !t.inside) as i32;
                        fed += things.iter().filter(|t| item::def(t.stack.item).food > 0.0 || t.stack.item == item::WATER).count();
                        for t in things.iter().filter(|t| gun(t.stack.item)) {
                            near = near.min(((t.x - seat[0]).powi(2) + (t.y - seat[1]).powi(2)).sqrt());
                        }
                    }
                }
            }
        }
        farthest = farthest.max(near);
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
    c.line(farthest * 0.03 < 60.0, &format!("and the nearest gun is never far from where the player begins: {:.0} m at most", farthest * 0.03));
}

// The long ones, parts of their own so that they run beside the others.
pub fn run_out(c: &mut Check) {
    idle(c);
}

pub fn run_far(c: &mut Check) {
    far_side(c);
    same(c);
}
