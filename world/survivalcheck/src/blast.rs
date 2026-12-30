// blast - checks of what goes up (worldlib survive_blast.rs, survival blast.rs): the hand that throws or lays it, the way it flies, its fuse, and what a blast does to who
// stands there, to what stands there and to what else can go up.

use fang::host::{BUTTON_LEFT, BUTTON_RIGHT, KEY_F, KEY_G, KEY_THRUST, KEY_UP};
use fang::math::{atan2, cos, sin, PI};
use flightlib::model::Crash;
use survival::craft::{self, PROP_CAMPFIRE};
use survival::loot::Rolled;
use survival::mode::{ARCADE, HARDCORE, ROYALE};
use survival::npc::{Level, Nature, Role};
use survival::weapon;
use survival::bag::Stack;
use survival::blast;
use survival::breaking;
use survival::crash;
use survival::building;
use survival::foe;
use survival::item;
use survival::needs::Needs;
use survival::senses::Mind;
use worldgen::edits::chunk_of;
use worldgen::furnish::Piece;
use worldgen::houseplan::{ROOM_BEDROOM, ROOM_KITCHEN};
use worldgen::terrain::Ctx;
use worldlib::blocks::{self, Built};
use worldlib::doors::Doors;
use worldlib::shelves::{Thing, NO_KEY};
use worldlib::airdrop::Air;
use worldlib::survive_blast::Hull;
use worldlib::survive_craft::Blueprint;
use worldlib::survive_loot::{explosives_in, item_meshes, lay_house_by, lay_house_with, round_table, things_in_with, Table};
use worldlib::{premises, roofs, sheds, ship, sites, town};
use worldlib::breakwall::outer_stuff;
use worldlib::cardrive::{HALF_LENGTH, HALF_WIDTH};
use worldlib::carmodel::{SEDAN, TRUCK};
use worldlib::game::Game;
use worldlib::housewalk::{to_local, to_world, Cut, HouseWalk, PlanSlot};
use worldlib::obstacle::{Obstacle, KIND_FENCE, KIND_TRUNK};
use worldlib::survive::EventKind;
use worldlib::survive_craft::CraftProp;
use worldlib::survive_loot::Ground;
use worldlib::survive_npcs::{Newcomer, PLAYER};
use worldlib::town::HouseSpec;

use crate::fight::{aim_at, arm, hold_still};
use crate::harness::{set_all_doors, frame, input, new_game, seen, survival, survival_mut, Check};

// A quiet game with nobody near and nothing in the bag, on open ground.
fn quiet() -> Game {
    let mut g = new_game();
    survival_mut(&mut g).director.on = false;
    for _n in 0..30 {
        frame(&mut g, &input(0, 0));
    }
    survival_mut(&mut g).foes.list.clear();
    survival_mut(&mut g).foes.nobody = true;
    survival_mut(&mut g).bag.clear();
    g
}

fn rules(c: &mut Check) {
    let mut ok = true;
    for k in 0..blast::KINDS as u8 {
        let b = blast::def(k);
        let (mut was, mut wall) = (1.0e9, 1.0e9);
        for d in 0..700 {
            let (h, w) = (blast::harm(&b, d as f64), blast::rounds(&b, d as f64));
            ok = ok && h <= was + 1.0e-9 && w <= wall + 1.0e-9 && h >= 0.0 && w >= 0.0;
            was = h;
            wall = w;
        }
        ok = ok && (blast::harm(&b, b.kills) - 100.0).abs() < 1.0e-6 && blast::harm(&b, b.hurts) == 0.0 && blast::rounds(&b, b.reach) == 0.0 && blast::named(b.name) == Some(k);
    }
    c.line(ok, "every kind takes less the farther off, 100 where it kills and nothing where it no longer hurts");
    let has = [true, false, true, false, false];
    let next = blast::chosen(item::FIRE_BOTTLE, &has, 1) == Some(item::PIPE_BOMB) && blast::chosen(item::PIPE_BOMB, &has, 1) == Some(item::FIRE_BOTTLE);
    let back = blast::chosen(item::FIRE_BOTTLE, &has, -1) == Some(item::PIPE_BOMB) && blast::chosen(item::GRENADE, &has, 0) == Some(item::PIPE_BOMB);
    c.line(next && back && blast::chosen(item::GRENADE, &[false; 5], 0).is_none(), "the wheel goes round what is there, and what has run out makes room for the next");
}

// G: a tap, held, put back, the wheel; the way that is shown is the way it goes; four seconds.
fn thrown(c: &mut Check) {
    let mut g = quiet();
    survival_mut(&mut g).bag.add(item::GRENADE, 3);
    survival_mut(&mut g).bag.add(item::FIRE_BOTTLE, 1);
    g.cam.pitch = 0.1;
    // held: the way it will go; the wheel; the right button
    for _n in 0..20 {
        frame(&mut g, &input(KEY_G, 0));
    }
    let bottle = survival(&g).blasts.chosen == item::FIRE_BOTTLE && survival(&g).blasts.arc.len() > 5;
    let mut i = input(KEY_G, 0);
    i.wheel = 1;
    frame(&mut g, &i);
    let hand = survival(&g).weapon();
    for _n in 0..3 {
        frame(&mut g, &input(KEY_G, 0));
    }
    c.line(bottle && survival(&g).blasts.chosen == item::GRENADE && survival(&g).weapon() == hand, "held, G shows where it will go, and the wheel takes the next kind and leaves the hands alone");
    frame(&mut g, &input(KEY_G, BUTTON_RIGHT));
    let mut none = 0;
    for n in 0..20 {
        frame(&mut g, &input(if n < 10 { KEY_G } else { 0 }, if n < 10 { BUTTON_LEFT } else { 0 }));
        none += seen(&g, EventKind::Throws) + seen(&g, EventKind::Swing);
    }
    c.line(none == 0 && survival(&g).bag.count(item::GRENADE) == 3 && survival(&g).blasts.arc.is_empty(), "the right button puts it back, and until G is let go the buttons do nothing else");
    // let go
    for _n in 0..20 {
        frame(&mut g, &input(KEY_G, 0));
    }
    let arc = survival(&g).blasts.arc.clone();
    let shown = survival(&g).blasts.on.last().copied().unwrap_or([0.0; 3]);
    frame(&mut g, &input(0, 0));
    let flew = seen(&g, EventKind::Throws) == 1 && survival(&g).blasts.lit.len() == 1 && survival(&g).bag.count(item::GRENADE) == 2;
    let (mut off, mut struck, mut first, mut up) = (0.0f64, 0, None, 0);
    let mut frames = 1;
    let mut lies = [0.0; 3];
    for _n in 0..400 {
        frame(&mut g, &input(0, 0));
        frames += 1;
        up += seen(&g, EventKind::Explodes);
        if seen(&g, EventKind::Bounces) > 0 {
            struck += 1;
            if first.is_none() {
                first = survival(&g).events.iter().find(|e| e.kind == EventKind::Bounces).map(|e| [e.x, e.y, e.z]);
            }
        }
        if let Some(l) = survival(&g).blasts.lit.first() {
            lies = l.at;
            if first.is_none() {
                // no farther from the way that was shown than it goes in a step of it
                let d = arc.iter().map(|p| ((p[0] - l.at[0]).powi(2) + (p[1] - l.at[1]).powi(2) + (p[2] - l.at[2]).powi(2)).sqrt()).fold(1.0e9, f64::min);
                off = off.max(d);
            }
        }
        if up > 0 {
            break;
        }
    }
    let (last, met) = (arc[arc.len() - 1], first.unwrap_or([0.0; 3]));
    let apart = ((last[0] - met[0]).powi(2) + (last[1] - met[1]).powi(2)).sqrt();
    let far = ((met[0] - g.ch.x).powi(2) + (met[1] - g.ch.y).powi(2)).sqrt();
    println!("      off the way shown {:.1}, it strikes {:.0} away and {:.1} from where that ends, {} blows, comes to lie {:.0} away", off, far, apart, struck, ((lies[0] - g.ch.x).powi(2) + (lies[1] - g.ch.y).powi(2)).sqrt());
    c.line(flew && off < 14.0 && apart < 20.0, "let go, the grenade goes the way that was shown");
    let low = g.world.stand(lies[0], lies[1], lies[2]);
    let rolled = ((lies[0] - g.ch.x).powi(2) + (lies[1] - g.ch.y).powi(2)).sqrt() - far;
    c.line(struck >= 2 && (lies[2] - low).abs() < 3.0 && rolled > 30.0 && rolled < 150.0, &format!("it bounces, rolls {:.1} m on and lies on the ground", rolled * 0.03));
    let beside = ((lies[0] - shown[0]).powi(2) + (lies[1] - shown[1]).powi(2)).sqrt();
    c.line(beside < 20.0, &format!("{:.2} m from where the ring was", beside * 0.03));
    c.line(up == 1 && (frames as f64 / 60.0 - 4.0).abs() < 0.05, &format!("and goes up {:.2} s after it left the hand", frames as f64 / 60.0));
    let made = survival(&g).blasts.lit.is_empty() && survival(&g).blasts.booms.len() == 1;
    for _n in 0..900 {
        frame(&mut g, &input(0, 0));
    }
    c.line(made && survival(&g).blasts.booms.is_empty(), "what is kept for the picture goes after a while");
}

// What is laid: a charge, that then burns down; a gas bottle, that is a thing on the ground.
fn laid(c: &mut Check) {
    let mut g = quiet();
    survival_mut(&mut g).bag.add(item::CHARGE, 1);
    survival_mut(&mut g).bag.add(item::GAS_BOTTLE, 1);
    g.cam.pitch = -0.7;
    for _n in 0..20 {
        frame(&mut g, &input(KEY_G, 0));
    }
    let shown = survival(&g).blasts.lays;
    frame(&mut g, &input(0, 0));
    let l = survival(&g).blasts.lit.first().copied();
    let ok = match (shown, l) {
        (Some(p), Some(l)) => {
            let low = g.world.stand(l.at[0], l.at[1], l.at[2]);
            (p.at[0] - l.at[0]).abs() < 1.0 && (p.at[1] - l.at[1]).abs() < 1.0 && l.at[2] - low < 4.0 && (l.at[0] - g.ch.x).hypot(l.at[1] - g.ch.y) < 95.0
        }
        _ => false,
    };
    c.line(ok && seen(&g, EventKind::Lays) == 1 && survival(&g).bag.count(item::CHARGE) == 0, "a charge is laid where the picture showed it, within reach");
    // (out of its way: the figure goes where it does not hurt)
    let (x, y) = (g.ch.x, g.ch.y);
    g.teleport(x + 900.0, y, 0.0);
    let mut beeps = 0;
    let mut secs = 0.0;
    for n in 0..700 {
        frame(&mut g, &input(0, 0));
        beeps += seen(&g, EventKind::Beeps);
        if seen(&g, EventKind::Explodes) > 0 && secs == 0.0 {
            secs = (n + 1) as f64 / 60.0;
        }
    }
    c.line((secs - 10.0).abs() < 0.05 && beeps >= 15, &format!("it is heard {} times while it burns down, and goes up after {:.2} s", beeps, secs));
    let before = survival(&g).loot.ground.len();
    for _n in 0..20 {
        frame(&mut g, &input(KEY_G, 0));
    }
    frame(&mut g, &input(0, 0));
    let there = survival(&g).loot.ground.iter().filter(|t| t.stack.item == item::GAS_BOTTLE).count();
    let s = survival(&g);
    c.line(there == 1 && s.loot.ground.len() == before + 1 && s.blasts.lit.is_empty() && s.bag.count(item::GAS_BOTTLE) == 0, "a gas bottle stands there as a thing that can be taken up again");
}

// ---- what a blast does

const NAMES: [&str; 6] = ["grenade", "pipe bomb", "charge", "gas bottle", "fuel", "crash"];

fn boom(g: &mut Game, kind: u8, at: [f64; 3], by: u32) {
    let mut s = g.survival.take();
    if let Some(s) = s.as_mut() {
        s.blast(&mut g.world, kind, at, by);
    }
    g.survival = s;
}

// The player whole again, with nothing that makes a blow count for less.
fn whole(g: &mut Game) {
    let s = survival_mut(g);
    s.needs = Needs::new();
    s.dead = false;
    s.newcomer = false;
    s.lying = false;
    s.blasts.dazed = 0.0;
}

// A way from the player with flat open ground for `len` units.
fn lane(g: &mut Game, len: f64) -> Option<(f64, f64)> {
    let mut scratch = Vec::new();
    let (px, py, pz) = (g.ch.x, g.ch.y, g.ch.z);
    for k in 0..64 {
        let a = 6.283185 * (k as f32) / 64.0;
        let (ux, uy) = (cos(a) as f64, sin(a) as f64);
        let mut free = true;
        let mut d = 20.0;
        while d <= len && free {
            let (x0, y0) = (px + ux * d, py + uy * d);
            let (mut x, mut y) = (x0, y0);
            let ground = g.world.footing(x, y);
            g.world.collide_circle(&mut x, &mut y, 25.0, ground, &mut scratch);
            free = x == x0 && y == y0 && (ground - pz).abs() < 14.0 && g.world.sight_blocked([px, py, pz + 20.0], [x0, y0, ground + 20.0], &mut scratch).is_none();
            d += 20.0;
        }
        if free {
            return Some((ux, uy));
        }
    }
    None
}

// The farthest, in steps of 5, at which one of a kind dies of what goes up at `at`, going off it along `way`. `kind` None: the player.
fn dies_within(g: &mut Game, what: u8, at: [f64; 3], way: (f64, f64), kind: Option<u8>, lies: bool) -> f64 {
    let mut far = -1.0;
    let mut d = 5.0;
    while d <= 320.0 {
        let (x, y) = (at[0] + way.0 * d, at[1] + way.1 * d);
        survival_mut(g).foes.list.clear();
        whole(g);
        let z = g.world.footing(x, y);
        let dead = match kind {
            Some(k) => {
                let id = survival_mut(g).foes.spawn(k, x, y, z, 0.0, Mind::Idle, false);
                boom(g, what, at, 0);
                !survival(g).foes.list.iter().any(|f| f.id == id && f.alive())
            }
            None => {
                // (the figure itself is put there and back: no step passes)
                let was = (g.ch.x, g.ch.y, g.ch.z);
                let s = survival_mut(g);
                s.player.x = x;
                s.player.y = y;
                s.player.z = z;
                s.player.low = if lies { 1.0 } else { 0.0 };
                s.lying = lies;
                boom(g, what, at, 0);
                let s = survival_mut(g);
                s.player.x = was.0;
                s.player.y = was.1;
                s.player.z = was.2;
                s.player.low = 0.0;
                s.needs.dead()
            }
        };
        if dead {
            far = d;
        }
        d += 5.0;
    }
    survival_mut(g).foes.list.clear();
    survival_mut(g).fires.burning.clear();
    whole(g);
    far
}

fn living(c: &mut Check) {
    let mut g = quiet();
    let way = match lane(&mut g, 400.0) {
        Some(w) => w,
        None => return c.line(false, "there is open ground"),
    };
    let (x, y) = (g.ch.x + way.0 * 60.0, g.ch.y + way.1 * 60.0);
    let at = [x, y, g.world.footing(x, y) + 3.0];
    let mut table: Vec<[f64; 5]> = Vec::new();
    println!("      dies out to (units, 33 are a metre): player, walker, soldier, brute, player lying");
    for k in 0..blast::KINDS as u8 {
        let row = [dies_within(&mut g, k, at, way, None, false), dies_within(&mut g, k, at, way, Some(foe::WALKER), false), dies_within(&mut g, k, at, way, Some(foe::SOLDIER), false), dies_within(&mut g, k, at, way, Some(foe::BRUTE), false), dies_within(&mut g, k, at, way, None, true)];
        println!("      {:<10} {:>4} {:>4} {:>4} {:>4} {:>4}", NAMES[k as usize], row[0], row[1], row[2], row[3], row[4]);
        table.push(row);
    }
    let kills = (0..blast::KINDS).all(|k| (table[k][0] - blast::def(k as u8).kills).abs() <= 8.0 && (table[k][1] - blast::def(k as u8).kills).abs() <= 8.0);
    c.line(kills, "in the open a person and a walker die as far as the kind kills");
    let harder = (0..blast::KINDS).all(|k| table[k][2] < table[k][1] && table[k][3] < table[k][2] && table[k][4] < table[k][0]);
    c.line(harder && table[blast::GRENADE as usize][3] < 0.0, "a soldier and a brute take more, a brute lives through a grenade, and lying helps");

    // thrown, not only knocked over: how far the body of a walker lies from where it stood
    let mut flung: Vec<f64> = Vec::new();
    for (k, d) in [(blast::GRENADE, 40.0), (blast::CHARGE, 80.0), (blast::PIPE_BOMB, 90.0)] {
        survival_mut(&mut g).foes.list.clear();
        let (px, py) = (at[0] + way.0 * d, at[1] + way.1 * d);
        let z = g.world.footing(px, py);
        let id = survival_mut(&mut g).foes.spawn(foe::WALKER, px, py, z, 0.0, Mind::Idle, false);
        for _n in 0..2 {
            whole(&mut g);
            frame(&mut g, &input(0, 0));
        }
        let from = survival(&g).foes.list.iter().find(|f| f.id == id).map(|f| (f.x, f.y));
        let from = from.unwrap_or((px, py));
        boom(&mut g, k, at, 0);
        for _n in 0..240 {
            whole(&mut g);
            frame(&mut g, &input(0, 0));
        }
        let to = survival(&g).foes.list.iter().find(|f| f.id == id).map_or(from, |f| (f.x, f.y));
        flung.push((to.0 - from.0) * way.0 + (to.1 - from.1) * way.1);
    }
    c.line(flung.iter().all(|d| *d >= 55.0 && *d <= 150.0), &format!("the dead are thrown: {:.1}, {:.1} and {:.1} m away from it", flung[0] * 0.03, flung[1] * 0.03, flung[2] * 0.03));
    survival_mut(&mut g).foes.list.clear();
    survival_mut(&mut g).fires.burning.clear();

    // a zombie that lives through it staggers and knows who did it; the player's own counts for them and can kill them
    whole(&mut g);
    let (px, py) = (at[0] + way.0 * 140.0, at[1] + way.1 * 140.0);
    let z = g.world.footing(px, py);
    let id = survival_mut(&mut g).foes.spawn(foe::WALKER, px, py, z, 0.0, Mind::Idle, false);
    boom(&mut g, blast::GRENADE, at, PLAYER);
    let reels = survival(&g).foes.list.iter().find(|f| f.id == id).map_or(false, |f| f.alive() && f.stagger >= 0.79 && f.hp < 2.0 && f.after == 0);
    let kills = survival(&g).kills;
    let z = g.world.footing(at[0], at[1]);
    survival_mut(&mut g).foes.list.clear();
    let near = survival_mut(&mut g).foes.spawn(foe::WALKER, at[0] + way.0 * 30.0, at[1] + way.1 * 30.0, z, 0.0, Mind::Idle, false);
    boom(&mut g, blast::GRENADE, at, PLAYER);
    let counted = survival(&g).kills == kills + 1 && !survival(&g).foes.list.iter().any(|f| f.id == near && f.alive());
    c.line(reels && counted, "who lives through it reels, and who throws gets the kills");
    survival_mut(&mut g).foes.list.clear();
    whole(&mut g);
    let feet = [g.ch.x, g.ch.y, g.ch.z + 2.0];
    boom(&mut g, blast::GRENADE, feet, PLAYER);
    let own = survival(&g).needs.dead();
    whole(&mut g);
    let beside = [g.ch.x + way.0 * 170.0, g.ch.y + way.1 * 170.0, g.ch.z + 2.0];
    boom(&mut g, blast::GRENADE, beside, PLAYER);
    let s = survival(&g);
    let dazed = s.blasts.dazed;
    let hurt = 100.0 - s.needs.health;
    c.line(own && !s.needs.dead() && hurt > 30.0 && hurt < 80.0 && dazed > 0.5, &format!("one's own grenade kills, and {:.1} m off it takes {:.0} health and dazes by {:.2}", 170.0 * 0.03, hurt, dazed));
}

// A plain stretch of an outer wall of a house of this stuff: the middle of its longest run of whole columns, on the outer face.
#[derive(Clone, Copy)]
struct Face {
    spec: HouseSpec,
    at: (f64, f64),     // the middle of the run
    out: (f64, f64),    // away from the house
    along: (f64, f64),
    floor: f64,
    wide: f64,          // of the run
    end: (f64, f64),    // the house's corner at one end of the wall
}

fn face_of_house(h: &HouseWalk) -> Option<Face> {
    let floor = h.floor_z(0);
    let mut best: Option<Face> = None;
    for w in h.walls.iter() {
        if w.floor != 0 {
            continue;
        }
        let low = if w.along_i { w.b.f0 <= h.f0 + 0.01 } else { w.b.a0 <= h.a0 + 0.01 };
        let high = if w.along_i { w.b.f1 >= h.f1 - 0.01 } else { w.b.a1 >= h.a1 - 0.01 };
        if !low && !high {
            continue;
        }
        let (u0, u1, q0, q1) = if w.along_i { (w.b.a0, w.b.a1, w.b.f0, w.b.f1) } else { (w.b.f0, w.b.f1, w.b.a0, w.b.a1) };
        let face = if low { q0 } else { q1 };
        let at = |u: f64, v: f64| if w.along_i { to_world(&h.spec, u, v) } else { to_world(&h.spec, v, u) };
        let mut plain: Vec<(f64, f64)> = Vec::new();
        let mut u = u0 + 2.0;
        while u < u1 {
            let (p, q) = (at(u, q0 - 4.0), at(u, q1 + 4.0));
            let below = h.piece_met([p.0, p.1, floor + 15.0], [q.0, q.1, floor + 15.0], true);
            let above = h.piece_met([p.0, p.1, floor + 75.0], [q.0, q.1, floor + 75.0], true);
            if let (Some((_t, a, s)), Some((_u, b, s2))) = (below, above) {
                if s != breaking::WINDOW && s2 == s && (a.lo - b.lo).abs() < 0.1 && a.z0 < floor + 1.0 && !plain.iter().any(|c| (c.0 - a.lo).abs() < 0.1) {
                    plain.push((a.lo, a.hi));
                }
            }
            u += 4.0;
        }
        plain.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut n = 0;
        while n < plain.len() {
            let mut m = n;
            while m + 1 < plain.len() && (plain[m + 1].0 - plain[m].1).abs() < 0.2 {
                m += 1;
            }
            let (lo, hi) = (plain[n].0, plain[m].1);
            if best.map_or(true, |b| hi - lo > b.wide + 0.1) {
                let mid = at((lo + hi) * 0.5, face);
                let off = at((lo + hi) * 0.5, face + if low { -1.0 } else { 1.0 });
                let on = at((lo + hi) * 0.5 + 1.0, face);
                best = Some(Face { spec: h.spec, at: mid, out: (off.0 - mid.0, off.1 - mid.1), along: (on.0 - mid.0, on.1 - mid.1), floor: floor, wide: hi - lo, end: at(u0, face) });
            }
            n = m + 1;
        }
    }
    best
}

// The widest such stretch of a house of this stuff round here, the player brought near it; other places are tried if there is none.
fn face_of(g: &mut Game, stuff: u8, homes: bool) -> Option<Face> {
    let (hx, hy) = (g.ch.x, g.ch.y);
    for n in 0..60 {
        if n > 0 {
            let ring = (n + 4) / 8 + 1;
            let turn = (n % 8) as f32 * 0.785398;
            g.teleport(hx + (cos(turn) as f64) * 3500.0 * ring as f64, hy + (sin(turn) as f64) * 3500.0 * ring as f64, 0.0);
            for _k in 0..40 {
                whole(g);
                frame(g, &input(0, 0));
            }
        }
        let mut best: Option<Face> = None;
        for i in 0..g.world.slots.len() {
            for h in g.world.slots[i].open.iter() {
                if !g.world.slots[i].live || outer_stuff(&h.spec) != Some(stuff) || (homes && h.spec.civic != 0) {
                    continue;
                }
                if let Some(f) = face_of_house(h) {
                    if f.wide >= 70.0 && best.map_or(true, |b| f.wide > b.wide) {
                        best = Some(f);
                    }
                }
            }
        }
        if let Some(f) = best {
            g.teleport(f.at.0 + f.out.0 * 260.0, f.at.1 + f.out.1 * 260.0, 0.0);
            for _k in 0..40 {
                whole(g);
                frame(g, &input(0, 0));
            }
            return Some(f);
        }
    }
    None
}

fn same_piece(a: &Cut, b: &Cut) -> bool {
    a.along_i == b.along_i && a.floor == b.floor && (a.lo - b.lo).abs() < 0.1 && (a.t0 - b.t0).abs() < 0.1 && (a.z0 - b.z0).abs() < 0.1 && (a.hi - b.hi).abs() < 0.1
}

// The pieces of the house's walls that are broken, windows apart.
fn holes(g: &Game, spec: &HouseSpec) -> Vec<Cut> {
    let mut out = Vec::new();
    let h = g.world.slots.iter().flat_map(|s| s.open.iter()).find(|h| h.spec.lcx == spec.lcx && h.spec.lcy == spec.lcy);
    for w in g.world.doors.holes.iter() {
        if w.lot_x == spec.lcx && w.lot_y == spec.lcy && w.left <= 0.0 && h.map_or(true, |h| !h.cuts.iter().any(|c| !c.door && same_piece(c, &w.cut))) {
            out.push(w.cut);
        }
    }
    out
}

// How many columns wide and pieces high the hole is that a blast `off` units out from the face makes, at the height `up` over the floor.
fn hole_of(g: &mut Game, f: &Face, kind: u8, off: f64, up: f64) -> (usize, usize, usize) {
    g.world.mend_walls();
    whole(g);
    boom(g, kind, [f.at.0 + f.out.0 * off, f.at.1 + f.out.1 * off, f.floor + up], 0);
    let list = holes(g, &f.spec);
    // by columns: where each begins, and how many of its pieces are gone
    let mut across: Vec<(f64, usize)> = Vec::new();
    for c in list.iter() {
        // (those of the face itself: of its wall, on the ground floor)
        let mid = (c.lo + c.hi) * 0.5;
        let (x, y) = if c.along_i { to_world(&f.spec, mid, (c.t0 + c.t1) * 0.5) } else { to_world(&f.spec, (c.t0 + c.t1) * 0.5, mid) };
        if c.floor != 0 || ((x - f.at.0) * f.out.0 + (y - f.at.1) * f.out.1).abs() > 12.0 {
            continue;
        }
        match across.iter().position(|a| (a.0 - c.lo).abs() < 0.1) {
            Some(n) => across[n].1 += 1,
            None => across.push((c.lo, 1)),
        }
    }
    g.world.mend_walls();
    survival_mut(g).fires.burning.clear();
    (across.len(), across.iter().map(|a| a.1).max().unwrap_or(0), list.len())
}

fn walls(c: &mut Check) {
    let mut g = quiet();
    let kinds = [(breaking::SIDING, "siding", true), (breaking::RENDER, "render", true), (breaking::BRICK, "brick", true), (breaking::CONCRETE, "concrete", false)];
    println!("      holes, columns wide x pieces high (pieces in all), laid against the wall / from 1 m before it:");
    let mut table: Vec<Vec<(usize, usize, usize)>> = Vec::new();
    let mut far: Vec<Vec<(usize, usize, usize)>> = Vec::new();
    for (stuff, name, homes) in kinds {
        let f = match face_of(&mut g, stuff, homes) {
            Some(f) => f,
            None => {
                c.line(false, &format!("there is a wall of {}", name));
                return;
            }
        };
        let (mut near, mut off) = (Vec::new(), Vec::new());
        let mut line = format!("      {:<9} (a run {:.1} m)", name, f.wide * 0.03);
        for k in 0..blast::KINDS as u8 {
            let up = if k == blast::CHARGE { 40.0 } else { 10.0 };
            let a = hole_of(&mut g, &f, k, 2.0, up);
            let b = hole_of(&mut g, &f, k, 33.0, up);
            line.push_str(&format!("  {} {}x{}({})/{}x{}({})", NAMES[k as usize], a.0, a.1, a.2, b.0, b.1, b.2));
            near.push(a);
            off.push(b);
        }
        println!("{}", line);
        table.push(near);
        far.push(off);
    }
    let n = |t: &Vec<Vec<(usize, usize, usize)>>, stuff: usize, k: u8| t[stuff][k as usize].2;
    c.line(n(&table, 0, blast::GRENADE) > 0 && n(&table, 1, blast::GRENADE) > 0 && n(&table, 2, blast::GRENADE) == 0 && n(&table, 3, blast::GRENADE) == 0, "a grenade opens wood and render and nothing of brick or concrete");
    c.line(n(&table, 2, blast::PIPE_BOMB) > 0 && n(&table, 2, blast::CHARGE) >= 6 && n(&table, 3, blast::CHARGE) >= 4 && n(&table, 2, blast::CHARGE) > n(&table, 2, blast::PIPE_BOMB), "a pipe bomb opens brick close by, a charge tears a wide hole into brick and concrete");
    c.line((0..4).all(|s| (0..blast::KINDS).all(|k| far[s][k].0 <= table[s][k].0 && far[s][k].1 <= table[s][k].1)), "farther off the hole is no wider and no higher");
    // two grenades in one place open brick
    let brick = match face_of(&mut g, breaking::BRICK, true) {
        Some(f) => f,
        None => return c.line(false, "there is a brick home"),
    };
    g.world.mend_walls();
    let at = [brick.at.0 + brick.out.0 * 2.0, brick.at.1 + brick.out.1 * 2.0, brick.floor + 10.0];
    boom(&mut g, blast::GRENADE, at, 0);
    let first = holes(&g, &brick.spec).len();
    boom(&mut g, blast::GRENADE, at, 0);
    c.line(first == 0 && !holes(&g, &brick.spec).is_empty(), "two grenades in one place open brick");
    // a charge at a corner opens both walls
    g.world.mend_walls();
    let corner = (brick.end.0 + brick.out.0 * 8.0 - brick.along.0 * 8.0, brick.end.1 + brick.out.1 * 8.0 - brick.along.1 * 8.0);
    boom(&mut g, blast::CHARGE, [corner.0, corner.1, brick.floor + 30.0], 0);
    let list = holes(&g, &brick.spec);
    let both = list.iter().any(|h| h.along_i) && list.iter().any(|h| !h.along_i);
    c.line(both && list.len() >= 4, &format!("a charge at a corner opens both walls there, {} pieces", list.len()));
    // nobody dies behind a wall, whatever goes off outside it
    g.world.mend_walls();
    let mut behind: Vec<f64> = Vec::new();
    let mut open: Vec<f64> = Vec::new();
    for (stuff, _name, homes) in kinds {
        let f = match face_of(&mut g, stuff, homes) {
            Some(f) => f,
            None => continue,
        };
        for k in 0..blast::KINDS as u8 {
            g.world.mend_walls();
            survival_mut(&mut g).foes.list.clear();
            whole(&mut g);
            let at = [f.at.0 + f.out.0 * 2.0, f.at.1 + f.out.1 * 2.0, f.floor + 10.0];
            let id = survival_mut(&mut g).foes.spawn(foe::WALKER, f.at.0 - f.out.0 * 30.0, f.at.1 - f.out.1 * 30.0, f.floor, 0.0, Mind::Idle, false);
            boom(&mut g, k, at, 0);
            let z = survival(&g).foes.list.iter().find(|z| z.id == id).map(|z| z.hp);
            behind.push(foe::def(foe::WALKER).hp - z.unwrap_or(0.0));
            open.push(blast::harm(&blast::def(k), 32.0) * blast::ZOMBIE);
        }
    }
    let most = behind.iter().zip(open.iter()).map(|(b, o)| b / o).fold(0.0, f64::max);
    c.line(most > 0.05 && most < 0.11, &format!("behind a wall a tenth gets through ({:.2} at most), and nobody dies of it", most));
    survival_mut(&mut g).foes.list.clear();
    g.world.mend_walls();
}

// Which way is into the house from a window, and where the wall it is in stands.
fn window_side(h: &HouseWalk, w: &Cut) -> (f64, f64) {
    let low = if w.along_i { w.t0 < h.f0 + 1.0 } else { w.t0 < h.a0 + 1.0 };
    let inward = if low { 1.0 } else { -1.0 };
    let edge = if w.along_i { if low { h.f0 } else { h.f1 } } else if low { h.a0 } else { h.a1 };
    (inward, edge)
}

// From where something lies in a room: a place in it that is seen, and one within a grenade's reach behind a wall (well behind: who stands there
// shifts a little).
fn neighbours(g: &Game, h: &HouseWalk, lies: [f64; 3]) -> (Option<(f64, f64)>, Option<(f64, f64)>) {
    let floor = h.floor_z(0);
    let mut scratch = Vec::new();
    let (mut same, mut next) = (None, None);
    for n in 0..240 {
        let a = 6.283185 * (n % 40) as f32 / 40.0;
        let d = 25.0 + 14.0 * (n / 40) as f64;
        let (x, y) = (lies[0] + (cos(a) as f64) * d, lies[1] + (sin(a) as f64) * d);
        if !h.indoors(x, y, floor + 2.0) {
            continue;
        }
        let from = [lies[0], lies[1], lies[2] + 12.0];
        let chest = g.world.sight_blocked(from, [x, y, floor + 42.0], &mut scratch).is_none();
        let knees = g.world.sight_blocked(from, [x, y, floor + 16.0], &mut scratch).is_none();
        if chest && knees && same.is_none() {
            same = Some((x, y));
        }
        if !chest && !knees && next.is_none() && d <= 96.0 {
            let hidden = |dx: f64, dy: f64, scratch: &mut Vec<Obstacle>| [16.0, 42.0].iter().all(|up| g.world.sight_blocked(from, [x + dx, y + dy, floor + up], scratch).is_some());
            if hidden(12.0, 0.0, &mut scratch) && hidden(-12.0, 0.0, &mut scratch) && hidden(0.0, 12.0, &mut scratch) && hidden(0.0, -12.0, &mut scratch) {
                next = Some((x, y));
            }
        }
    }
    (same, next)
}

// The rooms: who is in the one a grenade goes off in dies, who is in the next one lives; panes, the door, the furniture.
fn indoors(c: &mut Check) {
    let mut g = quiet();
    if face_of(&mut g, breaking::SIDING, true).or_else(|| face_of(&mut g, breaking::RENDER, true)).is_none() {
        return c.line(false, "there is a home");
    }
    // a home with a window on the ground floor whose room has a neighbour behind an inner wall
    let mut chosen = None;
    for i in 0..g.world.slots.len() {
        for (k, h) in g.world.slots[i].open.iter().enumerate() {
            if !g.world.slots[i].live || h.spec.civic != 0 || chosen.is_some() {
                continue;
            }
            let floor = h.floor_z(0);
            for w in h.cuts.iter().filter(|w| !w.door && w.floor == 0) {
                let (inward, edge) = window_side(h, w);
                let mid = (w.lo + w.hi) * 0.5;
                let p = if w.along_i { to_world(&h.spec, mid, edge + inward * 45.0) } else { to_world(&h.spec, edge + inward * 45.0, mid) };
                if h.indoors(p.0, p.1, floor + 2.0) && neighbours(&g, h, [p.0, p.1, floor + 3.0]).1.is_some() {
                    chosen = Some((i, k, *w));
                    break;
                }
            }
        }
    }
    let (i, k, w) = match chosen {
        Some(v) => v,
        None => return c.line(false, "there is a room with a window and a neighbour"),
    };
    // a grenade thrown in through that window
    let h = &g.world.slots[i].open[k];
    let (spec, floor) = (h.spec, h.floor_z(0));
    let (a0, f0) = (h.a0, h.f0);
    let (inward, edge) = window_side(h, &w);
    let mid = (w.lo + w.hi) * 0.5;
    let spot = |d: f64| if w.along_i { to_world(&spec, mid, edge + inward * d) } else { to_world(&spec, edge + inward * d, mid) };
    let out = spot(-70.0);
    let in_at = spot(1.0);
    let z = (w.z0 + w.z1) * 0.5;
    let (dx, dy) = (in_at.0 - out.0, in_at.1 - out.1);
    let long = (dx * dx + dy * dy).sqrt();
    let speed = 560.0;
    let t = long / speed;
    survival_mut(&mut g).light(blast::GRENADE, item::GRENADE, [out.0, out.1, z], [dx / long * speed, dy / long * speed, 0.5 * blast::GRAVITY * t], 4.0, PLAYER);
    for _n in 0..180 {
        whole(&mut g);
        frame(&mut g, &input(0, 0));
    }
    let lies = survival(&g).blasts.lit.first().map(|l| l.at);
    let inside = lies.map_or(false, |p| g.world.slots[i].open[k].indoors(p[0], p[1], p[2]));
    c.line(inside, "a grenade goes in through an open window and lies in the room");
    let lies = match lies {
        Some(p) => p,
        None => return,
    };
    // one in the room with it and one behind the nearest inner wall
    let (same, next) = neighbours(&g, &g.world.slots[i].open[k], lies);
    let (same, next) = match (same, next) {
        (Some(a), Some(b)) => (a, b),
        _ => return c.line(false, "the room has a neighbour within the grenade's reach"),
    };
    survival_mut(&mut g).foes.list.clear();
    let one = survival_mut(&mut g).foes.spawn(foe::WALKER, same.0, same.1, floor, 0.0, Mind::Idle, false);
    let other = survival_mut(&mut g).foes.spawn(foe::WALKER, next.0, next.1, floor, 0.0, Mind::Idle, false);
    let pieces = |g: &Game| worldlib::housewalk::find_plan(&g.world.plans, &spec).map_or(0, |p| g.world.plans[p].pieces.iter().filter(|p| p.state != worldgen::furnish::REMOVED).count());
    let furniture = pieces(&g);
    let windows_whole = |g: &Game| g.world.slots[i].open[k].cuts.iter().filter(|w| !w.door && !g.world.wall_gone(&worldlib::breakwall::WallHit { t: 0.0, slot: i, house: k, cut: **w, stuff: breaking::WINDOW })).count();
    let glass = windows_whole(&g);
    whole(&mut g);
    for _n in 0..120 {
        whole(&mut g);
        frame(&mut g, &input(0, 0));
        if survival(&g).blasts.lit.is_empty() {
            break;
        }
    }
    let alive = |g: &Game, id: u32| survival(g).foes.list.iter().any(|z| z.id == id && z.alive());
    let breaks = seen(&g, EventKind::Breaks);
    c.line(!alive(&g, one) && alive(&g, other), "it kills who is in the room and leaves who is in the next one");
    for _n in 0..20 {
        whole(&mut g);
        frame(&mut g, &input(0, 0));
    }
    let left = windows_whole(&g);
    c.line(left < glass && left > 0, &format!("panes break where the blast sees them: {} of {} are left, with one sound of it ({})", left, glass, breaks));
    c.line(pieces(&g) < furniture, &format!("furniture in the room goes to pieces: {} of {} pieces left", pieces(&g), furniture));
    // a shut door, and what goes off on the doorstep
    g.world.mend_walls();
    crate::harness::set_all_doors(&mut g, false);
    for _n in 0..90 {
        whole(&mut g);
        frame(&mut g, &input(0, 0));
    }
    let h = &g.world.slots[i].open[k];
    let door = (0..h.doors.len()).find(|n| !h.doors[*n].open && h.cuts[h.doors[*n].cut].floor == 0 && h.cuts[h.doors[*n].cut].side >= 0);
    let door = match door {
        Some(n) => worldlib::doors::DoorAt { slot: i, house: k, n: n },
        None => return c.line(false, "the home has a shut door"),
    };
    let cut = h.cuts[h.doors[door.n].cut];
    let mid = (cut.lo + cut.hi) * 0.5;
    let low = if cut.along_i { cut.t0 < f0 + 1.0 } else { cut.t0 < a0 + 1.0 };
    let face = if low { cut.t0 - 10.0 } else { cut.t1 + 10.0 };
    let p = if cut.along_i { to_world(&spec, mid, face) } else { to_world(&spec, face, mid) };
    boom(&mut g, blast::GRENADE, [p.0, p.1, floor + 4.0], 0);
    c.line(g.world.door_holds(door).0 <= 0.0, "a grenade on the doorstep breaks a shut door");
    g.world.mend_walls();
}

// Cubes, trees, what is lit and what lies there.
fn things(c: &mut Check) {
    let mut g = quiet();
    let way = match lane(&mut g, 420.0) {
        Some(w) => w,
        None => return c.line(false, "there is open ground"),
    };
    // a wall of the player's cubes: three wide, two high
    let (x, y) = (g.ch.x + way.0 * 300.0, g.ch.y + way.1 * 300.0);
    let ground = g.world.footing(x, y);
    for n in -1..2 {
        for up in 0..2 {
            let (bx, by) = (x - way.1 * 40.0 * n as f64, y + way.0 * 40.0 * n as f64);
            let z = ground + 40.0 * up as f64;
            let _ = g.world.blocks.add(Built { kind: building::WOOD, x: bx, y: by, ux: way.0, uy: way.1, z: z, foot: z, turn: blocks::EAST, over: up > 0, left: 1.0, hid: 0 });
        }
    }
    let built = g.world.blocks.list.len();
    boom(&mut g, blast::GRENADE, [x - way.0 * 24.0, y - way.1 * 24.0, ground + 10.0], 0);
    let after = g.world.blocks.list.len();
    boom(&mut g, blast::CHARGE, [x - way.0 * 24.0, y - way.1 * 24.0, ground + 10.0], 0);
    c.line(built == 6 && after < built && after > 0 && g.world.blocks.list.is_empty(), &format!("cubes: a grenade takes {} of a wall of {}, a charge all of it", built - after, built));
    // a tree falls away from it
    let mut near: Vec<Obstacle> = Vec::new();
    let mut tree = None;
    for ring in 1..30 {
        g.world.obstacles_near(g.ch.x, g.ch.y, 200.0 * ring as f64, &mut near);
        tree = near.iter().find(|o| o.kind == KIND_TRUNK && o.hu < 12.0).copied();
        if tree.is_some() {
            break;
        }
    }
    let tree = match tree {
        Some(t) => t,
        None => return c.line(false, "there is a tree"),
    };
    let logs = g.world.logs.list.len();
    let at = [tree.x - tree.hu - 6.0, tree.y, tree.z0 + 8.0];
    boom(&mut g, blast::PIPE_BOMB, at, 0);
    let log = g.world.logs.list.get(logs).copied();
    c.line(log.map_or(false, |l| l.ux > 0.9), "a tree falls away from it");
    // what is lit or lies there goes up too, one a step
    survival_mut(&mut g).foes.list.clear();
    let (x, y) = (g.ch.x + way.0 * 420.0, g.ch.y + way.1 * 420.0);
    for n in 0..10 {
        let (px, py) = (x - way.0 * 40.0 * n as f64, y - way.1 * 40.0 * n as f64);
        let z = g.world.footing(px, py);
        let _ = survival_mut(&mut g).loot.lay(px, py, z, Stack { item: item::GAS_BOTTLE, count: 1 }, Vec::new());
    }
    let z = g.world.footing(x, y);
    survival_mut(&mut g).light(blast::GRENADE, item::GRENADE, [x + way.0 * 30.0, y + way.1 * 30.0, z + 2.0], [0.0, 0.0, 0.0], 0.1, 0);
    let (mut ups, mut most, mut first, mut last) = (0, 0, 0, 0);
    for n in 0..600 {
        whole(&mut g);
        frame(&mut g, &input(0, 0));
        most = most.max(seen(&g, EventKind::Explodes));
        // (a car that stands by may go up a while after them)
        let e = survival(&g).events.iter().filter(|e| e.kind == EventKind::Explodes && e.amount != blast::FUEL as f64).count();
        if e > 0 {
            ups += e;
            first = if first == 0 { n } else { first };
            last = n;
        }
    }
    let lay = survival(&g).loot.ground.iter().filter(|t: &&Ground| t.stack.item == item::GAS_BOTTLE).count();
    c.line(ups == 11 && most == 1 && lay == 0, &format!("ten gas bottles in a row go up like a string of beads, over {:.1} s, never two in a step", (last - first) as f64 / 60.0));
}

// The roof under it or over it: who lays something on tiles, or sets it off in the storey under them, opens them.
fn over_head(c: &mut Check) {
    let mut g = quiet();
    let mut homes: Vec<(HouseSpec, usize, f64)> = Vec::new();
    for _n in 0..600 {
        whole(&mut g);
        survival_mut(&mut g).foes.list.clear();
        frame(&mut g, &input(0, 0));
    }
    for h in g.world.slots.iter().filter(|s| s.live).flat_map(|s| s.open.iter()) {
        homes.push((h.spec, h.storeys, h.floor_z(h.storeys - 1)));
    }
    let mut ok = true;
    for (pitched, name) in [(true, "tiles"), (false, "a flat roof")] {
        let (s, _k, floor) = match homes.iter().find(|h| h.0.civic == 0 && h.0.pitched == pitched && h.1 > 1 && roofs::may_open(&h.0)) {
            Some(h) => *h,
            None => return c.line(false, &format!("a home of two storeys with {}", name)),
        };
        // halfway from the ridge to the eaves
        let (mx, my) = town::house_centre(&s);
        let aside = if s.ridge_lat { (0.0, s.d * 0.25) } else { (s.w * 0.25, 0.0) };
        let (x, y) = (mx - s.fy * aside.0 + s.fx * aside.1, my + s.fx * aside.0 + s.fy * aside.1);
        let z = town::house_obstacle(&s).roof_at(x, y);
        let mut wide = [[0.0f64; blast::KINDS]; 3];
        for (n, up) in [z + 2.0, floor + 2.0, floor - 90.0].iter().enumerate() {
            for k in 0..blast::KINDS {
                g.world.doors.roofs.clear();
                boom(&mut g, k as u8, [x, y, *up], 0);
                wide[n][k] = g.world.doors.roofs.first().map_or(0.0, |r| r.wide * 0.03);
                whole(&mut g);
            }
        }
        let line = |w: &[f64; blast::KINDS]| (0..blast::KINDS).map(|k| format!("{} {:.1}", NAMES[k], w[k])).collect::<Vec<_>>().join(", ");
        println!("      holes in {}, metres from the middle to the edge: laid on it {}; on the floor under it {}", name, line(&wide[0]), line(&wide[1]));
        ok = ok && wide[0].iter().all(|w| *w > 0.8 && *w < 5.0) && wide[2].iter().all(|w| *w == 0.0) && wide[1][0] == 0.0 && (pitched || wide[1][2] > 2.0);
        // and twice in one place makes no second one
        boom(&mut g, blast::CHARGE, [x, y, z + 2.0], 0);
        boom(&mut g, blast::CHARGE, [x, y, z + 2.0], 0);
        ok = ok && g.world.doors.roofs.len() == 1;
        g.world.renew();
    }
    c.line(ok, "what lies on a roof opens it, a charge on the floor under a flat one too, and nothing does from the storey below that");
    let hard = homes.iter().find(|h| breaking::CONCRETE == worldlib::ruins::stuff_of(&h.0).unwrap_or(breaking::CONCRETE));
    if let Some((s, _k, _f)) = hard {
        let (x, y) = town::house_centre(s);
        let z = town::house_obstacle(s).roof_at(x, y);
        boom(&mut g, blast::CHARGE, [x, y, z + 2.0], 0);
        c.line(g.world.doors.roofs.is_empty(), "a roof of concrete holds");
    }
}

// Charges against the outer walls, one after another, until the home cracks: how many it takes.
fn charges(c: &mut Check) {
    let mut g = quiet();
    let mut lines = Vec::new();
    let mut fell = 0;
    for (stuff, name) in [(breaking::SIDING, "wooden"), (breaking::RENDER, "rendered"), (breaking::BRICK, "brick")] {
        let f = match face_of(&mut g, stuff, true) {
            Some(f) => f,
            None => {
                lines.push(format!("no {} home", name));
                continue;
            }
        };
        g.world.mend_walls();
        let spec = f.spec;
        let h = g.world.slots.iter().flat_map(|s| s.open.iter()).find(|h| h.spec.lcx == spec.lcx && h.spec.lcy == spec.lcy);
        let (a0, a1, f0, f1, floor) = match h {
            Some(h) => (h.a0, h.a1, h.f0, h.f1, h.floor_z(0)),
            None => continue,
        };
        // the two short ends, a third and two thirds along each, then the same of the long sides
        let deep = f1 - f0;
        let wide = a1 - a0;
        let mut places = Vec::new();
        for side in [a0 - 4.0, a1 + 4.0] {
            for k in [0.28, 0.72] {
                places.push(to_world(&spec, side, f0 + deep * k));
            }
        }
        for side in [f1 + 4.0, f0 - 4.0] {
            for k in [0.28, 0.72] {
                places.push(to_world(&spec, a0 + wide * k, side));
            }
        }
        let mut used = 0;
        let mut gives = false;
        for p in places {
            used += 1;
            boom(&mut g, blast::CHARGE, [p.0, p.1, floor + 20.0], 0);
            let held = g.world.slots.iter().flat_map(|s| s.open.iter()).find(|h| h.spec.lcx == spec.lcx && h.spec.lcy == spec.lcy).map(|h| h.held(&g.world.doors));
            gives = held.map_or(false, |h| survival::collapse::state(&h, 0.0) == survival::collapse::GIVES_WAY);
            if gives {
                break;
            }
        }
        // and it does come down
        let mut down = false;
        for _n in 0..420 {
            whole(&mut g);
            survival_mut(&mut g).foes.list.clear();
            frame(&mut g, &input(0, 0));
            down = g.world.ruins.list.iter().any(|r| r.spec.lcx == spec.lcx && r.spec.lcy == spec.lcy);
            if down {
                break;
            }
        }
        fell += if down { 1 } else { 0 };
        lines.push(format!("{} {:.0} x {:.0} m, {} storey: {}{}", name, wide * 0.03, deep * 0.03, spec.storeys, used, if down { "" } else if gives { " and it has not fallen" } else { " and it stands" }));
    }
    println!("      charges against the outer walls, the ends first, two to a side: {}", lines.join("; "));
    c.line(fell == 3, "charges bring a home of each kind down");
}

// The middle of the narrowest way between two open houses, if it is narrower than a charge reaches from both walls.
fn between(g: &Game) -> Option<(f64, f64, f64)> {
    let list: Vec<&HouseWalk> = g.world.slots.iter().filter(|s| s.live).flat_map(|s| s.open.iter()).collect();
    let mut best: Option<(f64, f64, f64)> = None;
    for a in list.iter() {
        for b in list.iter() {
            if a.spec.lcx == b.spec.lcx && a.spec.lcy == b.spec.lcy {
                continue;
            }
            // along the outline of one, how near the footprint of the other comes
            for n in 0..40 {
                let k = (n % 10) as f64 / 9.0;
                let (u, v) = match n / 10 {
                    0 => (a.a0 + (a.a1 - a.a0) * k, a.f0),
                    1 => (a.a0 + (a.a1 - a.a0) * k, a.f1),
                    2 => (a.a0, a.f0 + (a.f1 - a.f0) * k),
                    _ => (a.a1, a.f0 + (a.f1 - a.f0) * k),
                };
                let p = to_world(&a.spec, u, v);
                let (pa, pf) = to_local(&b.spec, p.0, p.1);
                let q = to_world(&b.spec, pa.max(b.a0).min(b.a1), pf.max(b.f0).min(b.f1));
                let gap = (p.0 - q.0).hypot(p.1 - q.1);
                if gap > 20.0 && gap < 280.0 && best.map_or(true, |c| gap < c.2) {
                    best = Some(((p.0 + q.0) * 0.5, (p.1 + q.1) * 0.5, gap));
                }
            }
        }
    }
    best
}

// The two blasts whose cost is bounded.
fn costs(c: &mut Check) {
    let mut g = quiet();
    let face = match face_of(&mut g, breaking::SIDING, true).or_else(|| face_of(&mut g, breaking::RENDER, true)) {
        Some(f) => f,
        None => return c.line(false, "there is a home"),
    };
    // between two houses, if two stand so near to each other that it touches both; else by the one
    let (hx, hy) = (g.ch.x, g.ch.y);
    let mut at = None;
    for n in 0..25 {
        if n > 0 {
            g.teleport(hx + ((n % 5) as f64 - 2.0) * 2500.0, hy + ((n / 5) as f64 - 2.0) * 2500.0, 0.0);
            for _k in 0..40 {
                whole(&mut g);
                frame(&mut g, &input(0, 0));
            }
        }
        at = between(&g);
        if at.is_some() {
            break;
        }
    }
    let by_one = at.is_none();
    let at = match at {
        Some((x, y, gap)) => {
            println!("      (between two houses {:.1} m apart)", gap * 0.03);
            g.teleport(x + 200.0, y + 200.0, 0.0);
            for _k in 0..40 {
                whole(&mut g);
                frame(&mut g, &input(0, 0));
            }
            [x, y, g.world.footing(x, y) + 10.0]
        }
        None => [face.at.0 + face.out.0 * 40.0, face.at.1 + face.out.1 * 40.0, face.floor + 10.0],
    };
    if by_one {
        println!("      (no two houses near enough to each other: by the wall of one)");
    }
    // the whole step in which a lit one goes up, and the one after (the chunk is made again then): the first time and the best of twelve
    let mut first = [(0.0, 0.0); 2];
    let mut best = [(1.0e9, 1.0e9); 2];
    let mut quiet_frame = 1.0e9;
    let ms = |g: &mut Game| {
        let from = std::time::Instant::now();
        frame(g, &input(0, 0));
        from.elapsed().as_secs_f64() * 1000.0
    };
    for round in 0..12 {
        g.world.mend_walls();
        for (n, (kind, crowd)) in [(blast::CHARGE, 40), (blast::GRENADE, 20)].into_iter().enumerate() {
            let at = if n == 0 { at } else { [g.ch.x + 40.0, g.ch.y, g.ch.z + 3.0] };
            survival_mut(&mut g).foes.list.clear();
            for k in 0..crowd {
                let a = 6.283185 * k as f32 / crowd as f32;
                let d = 60.0 + 7.0 * (k % 13) as f64;
                let (x, y) = (at[0] + (cos(a) as f64) * d, at[1] + (sin(a) as f64) * d);
                let z = g.world.footing(x, y);
                let _ = survival_mut(&mut g).foes.spawn(foe::WALKER, x, y, z, 0.0, Mind::Idle, false);
            }
            for _k in 0..3 {
                whole(&mut g);
                quiet_frame = f64::min(quiet_frame, ms(&mut g));
            }
            whole(&mut g);
            survival_mut(&mut g).light(kind, item::GRENADE, at, [0.0, 0.0, 0.0], 0.001, 0);
            let up = ms(&mut g);
            whole(&mut g);
            let after = ms(&mut g);
            if round == 0 {
                first[n] = (up, after);
            }
            best[n] = (f64::min(best[n].0, up), f64::min(best[n].1, after));
            if round == 0 {
                println!("      ({}: {} pieces of walls open, {} zombies left)", kind, g.world.doors.holes.iter().filter(|h| h.left <= 0.0).count(), survival(&g).foes.list.iter().filter(|z| z.alive()).count());
            }
        }
    }
    println!("      the step in which it goes up / the next, ms (a quiet step: {:.2}): a charge with 40 zombies first {:.2} / {:.2}, best {:.2} / {:.2}; a grenade with 20 first {:.2} / {:.2}, best {:.2} / {:.2}", quiet_frame, first[0].0, first[0].1, best[0].0, best[0].1, first[1].0, first[1].1, best[1].0, best[1].1);
    let pieces = g.world.doors.holes.len();
    // for comparison: the step after one piece of a wall gives way without a blast, in which the chunk is made again too
    g.world.mend_walls();
    for _k in 0..5 {
        whole(&mut g);
        let _ = ms(&mut g);
    }
    let one = (0..8).find_map(|n| {
        let a = 6.283185 * n as f32 / 8.0;
        g.world.wall_met([at[0], at[1], at[2] + 20.0], [at[0] + (cos(a) as f64) * 250.0, at[1] + (sin(a) as f64) * 250.0, at[2] + 20.0], false)
    });
    let mut again = 0.0;
    if let Some(m) = one {
        g.world.hurt_wall(&m, 1.0);
        whole(&mut g);
        again = ms(&mut g);
    }
    println!("      (pieces of walls the world keeps after it: {}; the step after one piece alone gives way: {:.2} ms)", pieces, again);
    c.time(best[0].0 - quiet_frame < 8.0 && best[1].0 - quiet_frame < 1.0, &format!("a charge between houses with 40 near takes {:.2} ms (bound 8), a grenade with 20 {:.2} ms (bound 1)", best[0].0 - quiet_frame, best[1].0 - quiet_frame));
    // holding G: the whole way, every step
    survival_mut(&mut g).foes.list.clear();
    let _ = survival_mut(&mut g).bag.add(item::GRENADE, 1);
    survival_mut(&mut g).blasts.chosen = item::GRENADE;
    let mut held = 1.0e9;
    for n in 0..60 {
        whole(&mut g);
        let from = std::time::Instant::now();
        frame(&mut g, &input(KEY_G, 0));
        if n > 15 {
            held = from.elapsed().as_secs_f64().min(held / 1000.0) * 1000.0;
        }
    }
    let points = (survival(&g).blasts.arc.len(), survival(&g).blasts.on.len());
    c.line(points.0 > 5 && points.1 > 5, &format!("while G is held the way a grenade will go is shown: {} and {} points of it", points.0, points.1));
    c.time(held - quiet_frame < 1.0, &format!("that costs {:.2} ms a step (bound 1)", held - quiet_frame));
}

// What can go up besides what is thrown: a gas bottle that a round goes into, that burning petrol reaches or that stands by a campfire; a petrol
// station's pumps; a car; a wreck of an aircraft.
fn bottle(g: &mut Game, x: f64, y: f64) {
    let z = g.world.footing(x, y);
    let _ = survival_mut(g).loot.lay(x, y, z, Stack { item: item::GAS_BOTTLE, count: 1 }, Vec::new());
}

fn bottles(g: &Game) -> usize {
    survival(g).loot.ground.iter().filter(|t| t.stack.item == item::GAS_BOTTLE).count()
}

// Seconds until something goes up, at most `most`: None if nothing does.
fn goes_up_after(g: &mut Game, most: f64) -> Option<f64> {
    for n in 0..(most * 60.0) as u32 {
        whole(g);
        frame(g, &input(0, 0));
        if seen(g, EventKind::Explodes) > 0 {
            return Some((n + 1) as f64 / 60.0);
        }
    }
    None
}

fn settle(g: &mut Game, seconds: f64) {
    for _n in 0..(seconds * 60.0) as u32 {
        whole(g);
        frame(g, &input(0, 0));
    }
}

// Aims the pistol at the point and shoots until something goes up: how many shots it took.
fn shoot_at(g: &mut Game, at: [f64; 3], most: u32) -> Option<u32> {
    arm(g, weapon::PISTOL);
    let z = g.world.footing(at[0], at[1]);
    survival_mut(g).foes.spawn(foe::WALKER, at[0], at[1], z, 0.0, Mind::Idle, false);
    aim_at(g, at[2] - z, BUTTON_RIGHT);
    survival_mut(g).foes.list.clear();
    for shot in 1..most + 1 {
        whole(g);
        frame(g, &input(0, BUTTON_RIGHT | BUTTON_LEFT));
        let mut up = seen(g, EventKind::Explodes);
        for _n in 0..30 {
            whole(g);
            frame(g, &input(0, BUTTON_RIGHT));
            up += seen(g, EventKind::Explodes);
        }
        if up > 0 {
            return Some(shot);
        }
    }
    None
}

fn tank(g: &mut Game, at: [f64; 3]) {
    let mut s = g.survival.take();
    if let Some(s) = s.as_mut() {
        s.tank_goes_up(&g.world, at, 0);
    }
    g.survival = s;
}

// A car that stands at (x, y), across the way from the player.
fn stand_car(g: &mut Game, x: f64, y: f64, angle: f64, style: u8) {
    if let Some(cars) = g.cars.as_mut() {
        cars.put_driven(&g.world, x, y, angle, style, 0);
        cars.abandon(&mut g.world);
    }
}

// What is left of the car at (x, y), and the seconds since its engine died.
fn car_at(g: &Game, x: f64, y: f64) -> (f64, f64) {
    g.cars.as_ref().and_then(|c| c.harmed(x, y, 5.0).first().copied()).map_or((1.0, -1.0), |h| (h.whole, h.dead))
}

fn scrap_all(g: &mut Game) {
    if let Some(cars) = g.cars.as_mut() {
        for (s, _look) in cars.left_ones() {
            cars.scrap(&mut g.world, s.x, s.y);
        }
        cars.driven = None;
    }
    let s = survival_mut(g);
    s.foes.list.clear();
    s.fires.burning.clear();
    s.blasts.lit.clear();
    whole(g);
}

// Cars: what goes up beside one takes of it, and one that has burned for a while goes up itself, where the mode has that.
fn cars(c: &mut Check) {
    let mut g = quiet();
    let way = match lane(&mut g, 900.0) {
        Some(w) => w,
        None => return c.line(false, "there is open ground"),
    };
    let (px, py) = (g.ch.x, g.ch.y);
    let (x, y) = (px + way.0 * 700.0, py + way.1 * 700.0);
    let (dx, dy) = (-way.1, way.0); // along the car
    let angle = atan2(dy as f32, dx as f32) as f64;
    let z = g.world.footing(x, y);
    let mut said = Vec::new();
    let mut left = Vec::new();
    for style in [SEDAN, TRUCK] {
        for k in 0..blast::KINDS as u8 {
            stand_car(&mut g, x, y, angle, style);
            frame(&mut g, &input(0, 0));
            // on the ground close to its side
            boom(&mut g, k, [x - way.0 * (HALF_WIDTH + 6.0), y - way.1 * (HALF_WIDTH + 6.0), z + 3.0], 0);
            frame(&mut g, &input(0, 0));
            left.push(car_at(&g, x, y).0);
            said.push(format!("{} {:.2}", NAMES[k as usize], left[left.len() - 1]));
            scrap_all(&mut g);
        }
    }
    println!("      left of a sedan: {}; of a truck: {}", said[..6].join(", "), said[6..].join(", "));
    c.line(left[0] > 0.2 && left[0] < 0.4 && left[1] == 0.0 && left[2] == 0.0 && left[6] > 0.55 && left[7] > 0.0 && left[8] == 0.0, "a grenade beside a car takes seven tenths of it, a pipe bomb kills its engine; a truck bears one of those, but no charge");

    // the one the player sits in
    if let Some(cars) = g.cars.as_mut() {
        cars.put_driven(&g.world, x, y, angle, SEDAN, 0);
    }
    for _n in 0..3 {
        frame(&mut g, &input(0, 0));
    }
    boom(&mut g, blast::GRENADE, [x - way.0 * (HALF_WIDTH + 6.0), y - way.1 * (HALF_WIDTH + 6.0), z + 3.0], 0);
    frame(&mut g, &input(0, 0));
    let mine = g.cars.as_ref().and_then(|q| q.driven).map_or(1.0, |d| d.cond.whole);
    let health = survival(&g).needs.health;
    c.line(mine > 0.2 && mine < 0.7 && health > 20.0 && health < 90.0, &format!("so does one beside the car one sits in: {:.2} of it is left, and {:.0} of the driver", mine, health));
    scrap_all(&mut g);
    g.teleport(px, py, 0.0);

    // shot dead by the player: it goes up after its time, and what that kills counts for them
    let run = |g: &mut Game| -> (f64, u32, f64, usize, f64) {
        stand_car(g, x, y, angle, SEDAN);
        let near = (x + dx * (2.0 * HALF_LENGTH + 40.0), y + dy * (2.0 * HALF_LENGTH + 40.0));
        stand_car(g, near.0, near.1, angle, SEDAN);
        frame(g, &input(0, 0));
        let kills = survival(g).kills;
        survival_mut(g).foes.spawn(foe::WALKER, x - way.0 * 100.0, y - way.1 * 100.0, z, 0.0, Mind::Idle, false);
        if let Some(cars) = g.cars.as_mut() {
            cars.harm_at(&mut g.world, x, y, 1.0);
        }
        let mut at = 0.0;
        for n in 1..421 {
            hold_still(g);
            frame(g, &input(0, 0));
            if at == 0.0 && seen(g, EventKind::Explodes) > 0 {
                at = n as f64 / 60.0;
            }
        }
        let (_whole, dead) = car_at(g, x, y);
        (at, survival(g).kills - kills, dead, survival(g).fires.burning.len(), car_at(g, near.0, near.1).0)
    };
    let (at, kills, dead, fires, near) = run(&mut g);
    c.line((at - crash::GOES_UP).abs() < 0.1 && kills == 1 && dead >= crash::BURNS && fires == 1, &format!("in the arcade game a car goes up {:.2} s after its engine died, kills who stands 3 m off for whoever shot it, burns and is a black shell", at));
    c.line(near < 0.6 && near > 0.2, &format!("the next one in the row, 1.2 m from it, keeps {:.2}", near));
    scrap_all(&mut g);
    survival_mut(&mut g).mode = HARDCORE;
    let (at, kills, dead, fires, _near) = run(&mut g);
    c.line(at == 0.0 && kills == 0 && dead > crash::GOES_UP && dead < crash::BURNS && fires == 0, "in the hardcore game it burns out and nothing goes up");
    survival_mut(&mut g).mode = ARCADE;
    scrap_all(&mut g);

    // with somebody in it: who stays, and who gets out in time and runs
    let mut fate = Vec::new();
    for stays in [true, false] {
        g.teleport(x, y, 0.0);
        if let Some(cars) = g.cars.as_mut() {
            cars.put_driven(&g.world, x, y, angle, SEDAN, 0);
        }
        frame(&mut g, &input(0, 0));
        if let Some(d) = g.cars.as_mut().and_then(|q| q.driven.as_mut()) {
            d.cond.whole = 0.0;
            d.cond.dead = 0.0;
        }
        for n in 0..400 {
            let keys = if stays || n < 120 { 0 } else if n == 120 { KEY_F } else { KEY_UP | KEY_THRUST };
            frame(&mut g, &input(keys, 0));
        }
        fate.push((survival(&g).dead, survival(&g).needs.health));
        scrap_all(&mut g);
    }
    c.line(fate[0].0 && !fate[1].0 && fate[1].1 > 50.0, &format!("who stays in a burning car dies when it goes up; who gets out after two seconds and runs keeps {:.0} of 100", fate[1].1));
}

fn set_alight(c: &mut Check) {
    let mut g = quiet();
    let way = match lane(&mut g, 420.0) {
        Some(w) => w,
        None => return c.line(false, "there is open ground"),
    };
    let (x, y) = (g.ch.x + way.0 * 300.0, g.ch.y + way.1 * 300.0);
    g.boom.yaw = atan2(-(way.0 as f32), -(way.1 as f32));
    let z = g.world.footing(x, y);
    let mut shots = Vec::new();
    for flies in [false, true] {
        g.set_ballistics(Some(flies));
        bottle(&mut g, x, y);
        let kills = survival(&g).kills;
        let near = survival_mut(&mut g).foes.spawn(foe::WALKER, x + way.0 * 90.0, y + way.1 * 90.0, z, 0.0, Mind::Idle, false);
        let _ = near;
        arm(&mut g, weapon::PISTOL);
        survival_mut(&mut g).foes.spawn(foe::WALKER, x, y, z, 0.0, Mind::Idle, false);
        aim_at(&mut g, 8.0, BUTTON_RIGHT);
        survival_mut(&mut g).foes.list.clear();
        survival_mut(&mut g).foes.spawn(foe::WALKER, x + way.0 * 90.0, y + way.1 * 90.0, z, 0.0, Mind::Idle, false);
        let mut took = 0;
        let mut up = 0;
        while took < 4 && up == 0 {
            took += 1;
            for n in 0..30 {
                whole(&mut g);
                hold_still(&mut g);
                frame(&mut g, &input(0, if n == 0 { BUTTON_RIGHT | BUTTON_LEFT } else { BUTTON_RIGHT }));
                up += seen(&g, EventKind::Explodes);
            }
        }
        shots.push((took, up, bottles(&g), survival(&g).kills - kills));
        survival_mut(&mut g).foes.list.clear();
        survival_mut(&mut g).fires.burning.clear();
        settle(&mut g, 0.5);
    }
    g.set_ballistics(None);
    println!("      (shots, blasts, bottles left, the shooter's kills: without ballistics {:?}, with {:?})", shots[0], shots[1]);
    c.line(shots.iter().all(|s| s.0 <= 2 && s.1 == 1 && s.2 == 0 && s.3 == 1), "a round into a gas bottle sends it up, with and without ballistics, and the shooter gets the kills");

    bottle(&mut g, x, y);
    survival_mut(&mut g).set_fire(x + 40.0, y, z);
    let after = goes_up_after(&mut g, 8.0);
    c.line(after.map_or(false, |t| t >= 1.95 && t <= 4.1), &format!("burning petrol that reaches one sends it up after {:.2} s", after.unwrap_or(0.0)));
    survival_mut(&mut g).fires.burning.clear();
    settle(&mut g, 1.0);

    let fire = |g: &mut Game, on: bool| {
        let s = survival_mut(g);
        s.craft.props.clear();
        s.craft.props.push(CraftProp { id: 900, kind: PROP_CAMPFIRE, x: x + 30.0, y: y, z: z, yaw: 0.0, age: 0.0, hp: 10.0, on: on });
    };
    bottle(&mut g, x, y);
    fire(&mut g, true);
    let after = goes_up_after(&mut g, 25.0);
    c.line(after.map_or(false, |t| (t - 20.0).abs() < 0.1), &format!("one by a lit campfire goes up after {:.2} s", after.unwrap_or(0.0)));
    survival_mut(&mut g).fires.burning.clear();
    bottle(&mut g, x, y);
    fire(&mut g, true);
    let early = goes_up_after(&mut g, 10.0);
    fire(&mut g, false);
    let put_out = goes_up_after(&mut g, 15.0);
    fire(&mut g, true);
    survival_mut(&mut g).craft.props[0].x = x + 60.0;
    let far = goes_up_after(&mut g, 25.0);
    c.line(early.is_none() && put_out.is_none() && far.is_none() && bottles(&g) == 1, "a fire that is put out in time, or 60 units off, leaves it");
    survival_mut(&mut g).craft.props.clear();
    survival_mut(&mut g).loot.ground.retain(|t| t.stack.item != item::GAS_BOTTLE);

    // a car (the cars' side calls it)
    let at = [x, y, z];
    tank(&mut g, at);
    let arcade = goes_up_after(&mut g, 0.5).is_some();
    survival_mut(&mut g).fires.burning.clear();
    settle(&mut g, 1.0);
    survival_mut(&mut g).mode = HARDCORE;
    tank(&mut g, at);
    let hardcore = goes_up_after(&mut g, 0.5).is_some();
    survival_mut(&mut g).mode = ARCADE;
    c.line(arcade && !hardcore, "a car's tank goes up in arcade and not in hardcore");

    // an aircraft that crashes
    if let Some(f) = g.flight.as_mut() {
        if f.placed {
            f.plane.crash_into(Crash::Obstacle);
        }
    }
    let placed = g.flight.as_ref().map_or(false, |f| f.placed);
    let placed = placed
        || (g.teleport_airfield() && {
            settle(&mut g, 2.0);
            if let Some(f) = g.flight.as_mut() {
                f.plane.crash_into(Crash::Obstacle);
            }
            g.flight.as_ref().map_or(false, |f| f.placed)
        });
    if placed {
        let mut up = 0;
        for _n in 0..900 {
            whole(&mut g);
            frame(&mut g, &input(0, 0));
            up += seen(&g, EventKind::Explodes);
        }
        c.line(up == 1, "a wreck of an aircraft goes up, once");
    } else {
        println!("      (no aircraft stands near the start: the wreck is not checked here)");
    }
}

// The pumps of a station: their boxes, as the game keeps them.
fn pumps_near(g: &Game) -> Vec<Obstacle> {
    let mut list = Vec::new();
    g.world.obstacles_near(g.ch.x, g.ch.y, 2500.0, &mut list);
    list.retain(|o| o.hu == 13.0 && o.hv == 10.0);
    list
}

// A game beside a petrol station, and its pumps (none: there is no station within reach).
fn at_station() -> (Game, Vec<Obstacle>) {
    let mut g = quiet();
    let (hx, hy) = (g.ch.x, g.ch.y);
    let mut found = pumps_near(&g);
    for n in 0..120 {
        if !found.is_empty() {
            break;
        }
        let ring = n / 8 + 1;
        let turn = (n % 8) as f32 * 0.785398;
        g.teleport(hx + (cos(turn) as f64) * 4500.0 * ring as f64, hy + (sin(turn) as f64) * 4500.0 * ring as f64, 0.0);
        for _k in 0..30 {
            whole(&mut g);
            frame(&mut g, &input(0, 0));
        }
        found = pumps_near(&g);
    }
    (g, found)
}

// A car runs into a pump: petrol burns at its foot, and a while later it goes up, with the other one. A driver who backs off at once lives; a nudge does nothing.
fn pump_run_into(c: &mut Check) {
    for backs in [true, false] {
        let (mut g, found) = at_station();
        if found.is_empty() {
            return c.line(false, "there is a petrol station");
        }
        let p = found[0];
        g.enable_cars();
        // from the side with room, across the island
        let mut near = Vec::new();
        let mut from = None;
        for side in [1.0, -1.0] {
            let (dx, dy) = (-p.uy * side, p.ux * side);
            let free = (2..7).all(|n| {
                let (x, y) = (p.x + dx * 60.0 * n as f64, p.y + dy * 60.0 * n as f64);
                g.world.obstacles_near(x, y, 46.0, &mut near);
                near.iter().all(|q| q.rooftop)
            });
            if free && from.is_none() {
                from = Some((dx, dy));
            }
        }
        let (dx, dy) = match from {
            Some(f) => f,
            None => return c.line(false, "a car gets to the pump"),
        };
        let angle = atan2(-dy as f32, -dx as f32) as f64;
        let put = |g: &mut Game, speed: f64| {
            if let Some(cars) = g.cars.as_mut() {
                cars.put_driven(&g.world, p.x + dx * 200.0, p.y + dy * 200.0, angle, SEDAN, 0);
                if let Some(d) = cars.driven.as_mut() {
                    d.state.speed = speed;
                }
            }
        };
        if backs {
            put(&mut g, 150.0);
            let none = goes_up_after(&mut g, 5.0);
            c.line(none.is_none() && survival(&g).blasts.hulls.is_empty() && survival(&g).fires.burning.is_empty(), "a car that rolls against a pump does nothing to it");
        }
        put(&mut g, 430.0);
        let (mut met, mut up, mut booms) = (None, None, 0);
        let mut burns = false;
        for n in 0..420 {
            let s = survival_mut(&mut g);
            s.foes.list.clear();
            let keys = if backs && met.map_or(false, |m| n > m + 20) { fang::host::KEY_DOWN } else { 0 };
            frame(&mut g, &input(keys, 0));
            if met.is_none() && !survival(&g).fires.burning.is_empty() {
                met = Some(n);
                burns = survival(&g).blasts.hulls.is_empty();
            }
            let now = seen(&g, EventKind::Explodes);
            if now > 0 && up.is_none() {
                up = Some(n);
            }
            booms += now;
        }
        let after = match (met, up) {
            (Some(m), Some(u)) => (u - m) as f64 / 60.0,
            _ => 0.0,
        };
        let s = survival(&g);
        let left = g.cars.as_ref().and_then(|v| v.driven).map_or(0.0, |d| d.cond.whole);
        println!("      the driver {}: {:.0} of 100 health, {:.2} of the car", if backs { "backs off" } else { "stays" }, s.needs.health, left);
        if backs {
            c.line(burns && s.blasts.hulls.len() == 2 && booms >= 2 && after > 2.0 && after < 3.0, &format!("a car at 46 km/h breaks a pump: petrol burns there, {:.1} s later it goes up, and the other with it", after));
            c.line(!s.dead && s.needs.health > 40.0, "a driver who backs off after a third of a second lives");
        } else {
            c.line(left < 0.7 && (s.dead || s.needs.health < 40.0), "one who stays is badly hurt, and so is the car");
        }
    }
}

// The driven car at 46 km/h into `o`, coming from the side `from` and off its middle by `aside`. Whether it hit something, and whether something burns or is about to go up.
fn run_into(g: &mut Game, o: &Obstacle, from: (f64, f64), aside: (f64, f64)) -> (bool, bool) {
    if let Some(cars) = g.cars.as_mut() {
        cars.put_driven(&g.world, o.x + from.0 * 200.0 + aside.0, o.y + from.1 * 200.0 + aside.1, atan2(-from.1 as f32, -from.0 as f32) as f64, SEDAN, 0);
        if let Some(d) = cars.driven.as_mut() {
            d.state.speed = 430.0;
        }
    }
    let mut lit = false;
    for _n in 0..100 {
        survival_mut(g).foes.list.clear();
        frame(g, &input(0, 0));
        lit = lit || !survival(g).fires.burning.is_empty() || !survival(g).blasts.lit.is_empty();
    }
    (g.cars.as_ref().and_then(|v| v.driven).map_or(0.0, |d| d.cond.whole) < 1.0, lit)
}

// What only stands beside the pumps leaks nothing; the pump of an airfield's depot does as a station's.
fn posts_and_depot(c: &mut Check) {
    let (mut g, found) = at_station();
    g.enable_cars();
    let mut near = Vec::new();
    let mut got = Vec::new();
    if let Some(p) = found.first() {
        g.world.obstacles_near(p.x, p.y, 60.0, &mut near);
        if let Some(o) = near.iter().find(|o| o.hu == 5.0 && o.hv == 5.0).copied() {
            // (the post is 52 from the pump, less than a car is wide: with the car's one side, so that the other passes clear of the pump)
            let aside = ((o.x - p.x) * 0.5, (o.y - p.y) * 0.5);
            for side in [1.0, -1.0] {
                let from = (-p.uy * side, p.ux * side);
                let free = (2..7).all(|n| {
                    g.world.obstacles_near(o.x + from.0 * 60.0 * n as f64, o.y + from.1 * 60.0 * n as f64, 46.0, &mut near);
                    near.iter().all(|q| q.rooftop)
                });
                if free && got.is_empty() {
                    got.push(run_into(&mut g, &o, from, aside));
                }
            }
        }
    }
    c.line(got == [(true, false)], "a post of the station's roof costs the car, and nothing burns");
    let mut g = Game::with_options(6, true, true, true);
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_sea(true);
    g.set_roads(true);
    g.enable_cars();
    g.enable_survival();
    survival_mut(&mut g).foes.nobody = true;
    survival_mut(&mut g).newcomer = false;
    survival_mut(&mut g).director.on = false;
    let _ = g.teleport_airfield();
    let mut depot = None;
    for _n in 0..200 {
        frame(&mut g, &input(0, 0));
        depot = g.world.slots.iter().filter(|s| s.live).flat_map(|s| s.obs.iter()).find(|o| o.kind == KIND_FENCE && o.hu == 24.0 && o.hv == 16.0).copied();
        if depot.is_some() {
            break;
        }
    }
    let mut got = (false, false);
    if let Some(o) = depot {
        g.teleport(o.x + 300.0, o.y, 0.0);
        for _n in 0..100 {
            frame(&mut g, &input(0, 0));
        }
        // (down the lane between the tanks and the bank, which it stands in at one side)
        got = run_into(&mut g, &o, (-o.ux, -o.uy), (o.uy * 17.0, -o.ux * 17.0));
    }
    c.line(got == (true, true), "the pump of an airfield's depot breaks as well");
}

fn pumps(c: &mut Check) {
    let (mut g, found) = at_station();
    if found.is_empty() {
        return c.line(false, "there is a petrol station");
    }
    let (hx, hy) = (found[0].x + 9000.0, found[0].y);
    // the player off to a side from which the first is seen
    let p = found[0];
    let mid = [p.x, p.y, p.z0 + 44.0];
    let mut stood = false;
    let mut scratch = Vec::new();
    for k in 0..32 {
        let a = 6.283185 * k as f32 / 32.0;
        let (x, y) = (p.x + (cos(a) as f64) * 420.0, p.y + (sin(a) as f64) * 420.0);
        g.teleport(x, y, 0.0);
        settle(&mut g, 0.5);
        let eye = [g.ch.x, g.ch.y, g.ch.z + 50.0];
        let to = [mid[0] + (eye[0] - mid[0]) * 0.06, mid[1] + (eye[1] - mid[1]) * 0.06, mid[2]];
        if g.world.sight_blocked(eye, to, &mut scratch).is_none() {
            g.boom.yaw = atan2(-((p.x - g.ch.x) as f32), -((p.y - g.ch.y) as f32));
            stood = true;
            break;
        }
    }
    if !stood {
        return c.line(false, "a pump can be seen");
    }
    survival_mut(&mut g).foes.list.clear();
    let took = shoot_at(&mut g, mid, 6);
    let hulls = survival(&g).blasts.hulls.len();
    let burns = survival(&g).fires.burning.iter().map(|f| f.lasts).fold(0.0, f64::max);
    survival_mut(&mut g).set_fire(hx, hy, 0.0);
    let bottle_burns = survival(&g).fires.burning.last().map_or(1.0, |f| f.lasts);
    survival_mut(&mut g).fires.burning.pop();
    c.line(took == Some(3) && hulls >= 1 && (burns - 2.0 * bottle_burns).abs() < 0.01, &format!("{:?} pistol rounds send a pump up; it leaves its hull and burns {:.0} s, twice a bottle's", took, burns));
    // the other one is near enough to go with it
    settle(&mut g, 1.0);
    let both = survival(&g).blasts.hulls.len();
    let gap = if found.len() > 1 { (found[1].x - p.x).hypot(found[1].y - p.y) } else { 0.0 };
    let h = survival(&g).blasts.hulls.first().copied();
    c.line(both == 2 && h.map_or(false, |h| h.hu == 13.0 && h.hv == 10.0 && h.high == 68.0), &format!("the other, {:.1} m off, goes with it", gap * 0.03));
    survival_mut(&mut g).fires.burning.clear();
    settle(&mut g, 1.0);
    let again = shoot_at(&mut g, mid, 4);
    survival_mut(&mut g).set_fire(p.x, p.y, p.z0 + 10.0);
    let burnt = goes_up_after(&mut g, 6.0);
    c.line(again.is_none() && burnt.is_none() && survival(&g).blasts.hulls.len() == 2, "a burnt-out pump goes up no more");
}

// One that was found standing in a house goes up like one put down, and is gone from there.
fn house_bottle(c: &mut Check) {
    let mut g = quiet();
    let way = match lane(&mut g, 300.0) {
        Some(w) => w,
        None => return c.line(false, "there is open ground"),
    };
    let (x, y) = (g.ch.x + way.0 * 150.0, g.ch.y + way.1 * 150.0);
    let z = g.world.footing(x, y);
    // (one of a house's things is made a bottle and stood out in the open, where it can be shot)
    let put = survival_mut(&mut g).loot.shelves.houses.iter_mut().find(|h| !h.things.is_empty()).map(|h| {
        let mut t = h.things[0];
        t.stack = Stack { item: item::GAS_BOTTLE, count: 1 };
        t.id = 1 << 62;
        t.x = x;
        t.y = y;
        t.z = z;
        h.things.push(t);
        (h.hx, h.hy, t.id)
    });
    let (hx, hy, id) = match put {
        Some(p) => p,
        None => return c.line(false, "a house has things"),
    };
    let took = shoot_at(&mut g, [x, y, z + 9.0], 2);
    c.line(took == Some(1) && survival(&g).loot.shelves.thing(hx, hy, id).is_none(), "a bottle found standing in a house is shot like one put down, and is gone from there");
}

// A pipe bomb calls the dead off whom they hunt; people who are not players get away from what is lit.
fn hunters(g: &mut Game, way: (f64, f64), from: f64, n: u32, pack: bool) -> Vec<u32> {
    let mut ids = Vec::new();
    for k in 0..n {
        let side = (k as f64 - (n as f64 - 1.0) * 0.5) * 30.0;
        let back = from + 20.0 * (k % 3) as f64;
        let (x, y) = (g.ch.x + way.0 * back - way.1 * side, g.ch.y + way.1 * back + way.0 * side);
        let z = g.world.footing(x, y);
        let kind = if k == 0 { foe::BRUTE } else { foe::WALKER };
        ids.push(survival_mut(g).foes.spawn(kind, x, y, z, 0.0, Mind::Hunt, pack));
    }
    ids
}

// Of those, how many are within `r` of (x, y).
fn within(g: &Game, ids: &Vec<u32>, x: f64, y: f64, r: f64) -> usize {
    survival(g).foes.list.iter().filter(|z| z.alive() && ids.contains(&z.id) && (z.x - x).hypot(z.y - y) < r).count()
}

fn lured(c: &mut Check) {
    let mut g = quiet();
    let way = match lane(&mut g, 420.0) {
        Some(w) => w,
        None => return c.line(false, "there is open ground"),
    };
    // a crowd hunting the player in the open, and one that has him within reach
    let ids = hunters(&mut g, way, 270.0, 9, true);
    let (bx, by) = (g.ch.x + way.0 * 390.0, g.ch.y + way.1 * 390.0);
    let (cx, cy) = (g.ch.x - way.0 * 50.0, g.ch.y - way.1 * 50.0);
    let z = g.world.footing(cx, cy);
    let close = survival_mut(&mut g).foes.spawn(foe::WALKER, cx, cy, z, 0.0, Mind::Hunt, true);
    let bz = g.world.footing(bx, by) + 3.0;
    survival_mut(&mut g).light(blast::PIPE_BOMB, item::PIPE_BOMB, [bx, by, bz], [0.0, 0.0, 0.0], 30.0, PLAYER);
    settle(&mut g, 0.8);
    // (who makes for the bomb before it calls)
    let early = survival(&g).foes.list.iter().filter(|z| z.mind == Mind::Investigate && (z.goal_x - bx).hypot(z.goal_y - by) < 30.0).count();
    settle(&mut g, 7.0);
    let came = within(&g, &ids, bx, by, 130.0);
    let stays = within(&g, &vec![close], g.ch.x, g.ch.y, 80.0);
    println!("      ({} of 9 make for it 0.8 s after the throw, {} are at it after 8 s; the one at the player's side {} by him)", early, came, stays);
    c.line(early == 0 && came == 9 && stays == 1, "a pipe bomb draws the crowd off the player, the brute too, and not the one that has him at hand");
    survival_mut(&mut g).blasts.lit.clear();
    survival_mut(&mut g).foes.list.clear();

    // a grenade calls nobody
    let ids = hunters(&mut g, way, 270.0, 9, true);
    survival_mut(&mut g).light(blast::GRENADE, item::GRENADE, [bx, by, bz], [0.0, 0.0, 0.0], 30.0, PLAYER);
    settle(&mut g, 4.0);
    c.line(within(&g, &ids, bx, by, 130.0) == 0, "a grenade calls nobody");
    survival_mut(&mut g).blasts.lit.clear();
    survival_mut(&mut g).foes.list.clear();

    // and they are gone with it: it goes up among them
    let ids = hunters(&mut g, way, 270.0, 9, true);
    let kills = survival(&g).kills;
    survival_mut(&mut g).light(blast::PIPE_BOMB, item::PIPE_BOMB, [bx, by, bz], [0.0, 0.0, 0.0], 8.0, PLAYER);
    settle(&mut g, 8.5);
    let dead = survival(&g).kills - kills;
    c.line(dead >= 7 && within(&g, &ids, bx, by, 1000.0) <= 2, &format!("and when it goes up {} of the 9 die of it", dead));
    survival_mut(&mut g).foes.list.clear();
    survival_mut(&mut g).blasts.lit.clear();
    survival_mut(&mut g).fires.burning.clear();

    door_lured(c);
}

// A crowd beating on the player's door is called off it.
fn door_lured(c: &mut Check) {
    let mut g = quiet();
    let face = match face_of(&mut g, breaking::SIDING, true).or_else(|| face_of(&mut g, breaking::RENDER, true)) {
        Some(f) => f,
        None => return c.line(false, "there is a home"),
    };
    let _ = face;
    // an outer door of a home: the player inside it, the crowd outside
    let mut chosen = None;
    for s in g.world.slots.iter() {
        for h in s.open.iter().filter(|h| s.live && h.spec.civic == 0) {
            for w in h.cuts.iter().filter(|w| w.door && w.floor == 0) {
                let (inward, edge) = window_side(h, w);
                let mid = (w.lo + w.hi) * 0.5;
                let spot = |d: f64| if w.along_i { to_world(&h.spec, mid, edge + inward * d) } else { to_world(&h.spec, edge + inward * d, mid) };
                let low = if w.along_i { w.t0 < h.f0 + 1.0 || w.t1 > h.f1 - 1.0 } else { w.t0 < h.a0 + 1.0 || w.t1 > h.a1 - 1.0 };
                if low && h.indoors(spot(60.0).0, spot(60.0).1, h.floor_z(0) + 2.0) && chosen.is_none() {
                    chosen = Some((spot(60.0), spot(-60.0), spot(-420.0), h.floor_z(0)));
                }
            }
        }
    }
    let (inside, out, far, floor) = match chosen {
        Some(v) => v,
        None => return c.line(false, "there is a home with a door"),
    };
    g.teleport(inside.0, inside.1, 0.0);
    set_all_doors(&mut g, false);
    settle(&mut g, 0.5);
    let mut ids = Vec::new();
    for k in 0..6 {
        let side = (k as f64 - 2.5) * 14.0;
        let dir = ((out.0 - inside.0) / 120.0, (out.1 - inside.1) / 120.0);
        let (x, y) = (out.0 - dir.1 * side + dir.0 * (k % 2) as f64 * 25.0, out.1 + dir.0 * side + dir.1 * (k % 2) as f64 * 25.0);
        let z = g.world.footing(x, y);
        ids.push(survival_mut(&mut g).foes.spawn(foe::WALKER, x, y, z, 0.0, Mind::Hunt, true));
    }
    let mut beat = 0;
    for _n in 0..240 {
        whole(&mut g);
        frame(&mut g, &input(0, 0));
        beat = beat.max(survival(&g).foes.list.iter().filter(|z| z.bash.beating()).count());
        if beat > 0 {
            // (now: a plain door holds six of them for three seconds, and inside they have the player at hand)
            break;
        }
    }
    let at_door = within(&g, &ids, out.0, out.1, 110.0);
    let z = g.world.footing(far.0, far.1);
    survival_mut(&mut g).light(blast::PIPE_BOMB, item::PIPE_BOMB, [far.0, far.1, z + 3.0], [0.0, 0.0, 0.0], 30.0, PLAYER);
    settle(&mut g, 9.0);
    let came = within(&g, &ids, far.0, far.1, 160.0);
    let beating = survival(&g).foes.list.iter().filter(|z| z.bash.beating()).count();
    println!("      ({} at the door, {} beating on it; 9 s after the bomb {} by the bomb, {} beating; {} units from the door to it)", at_door, beat, came, beating, (far.0 - out.0).hypot(far.1 - out.1) as i64);
    let _ = floor;
    c.line(beat >= 1 && at_door >= 4 && came >= 5 && beating == 0, "and a crowd that beats on the player's door leaves it for the bomb");
    survival_mut(&mut g).foes.list.clear();
    survival_mut(&mut g).blasts.lit.clear();
}

// A person who is not a player, `at` from the player's left or right, looking the way `yaw`.
fn person(g: &mut Game, x: f64, y: f64, yaw: f32) -> u32 {
    let z = g.world.footing(x, y);
    let who = Newcomer { role: Role::Scavenger, nature: Nature::Friendly, level: Level::Veteran, band: 0, number: 0, at: [x, y, z], indoors: false, yaw: yaw, kit: false };
    match g.survival.as_mut() {
        Some(sv) => {
            sv.npcs.on = true;
            sv.npc_spawn(&g.world, who)
        }
        None => 0,
    }
}

const FLEES_IT: u8 = 250; // (worldlib's survive_collapse.rs)

// Did the person get away from what lay there lit at (x, y), how far it was from it in the end, and did it die?
fn runs(kind: u8, what: item::ItemId, faces: bool) -> Option<(bool, f64, bool)> {
    let mut g = quiet();
    let way = lane(&mut g, 400.0)?;
    let (px, py) = (g.ch.x + way.0 * 90.0, g.ch.y + way.1 * 90.0);
    let (x, y) = (px + way.0 * 160.0, py + way.1 * 160.0);
    // (a yaw looks along (-sin, -cos))
    let at_it = atan2(-(way.0 as f32), -(way.1 as f32));
    let id = person(&mut g, px, py, if faces { at_it + PI } else { at_it });
    let id_at = |g: &Game| survival(g).npcs.at(id).map(|i| (survival(g).npcs.list[i].place(), survival(g).npcs.list[i].dead));
    // (it looks towards (x, y) when `faces`)
    let look = atan2(-((x - px) as f32), -((y - py) as f32));
    if let Some(i) = survival(&g).npcs.at(id) {
        survival_mut(&mut g).npcs.list[i].look = if faces { look } else { look + PI };
    }
    let z = g.world.footing(x, y) + 3.0;
    survival_mut(&mut g).light(kind, what, [x, y, z], [0.0, 0.0, 0.0], 3.5, 0);
    let mut fled = false;
    for _n in 0..200 {
        whole(&mut g);
        if let Some(i) = survival(&g).npcs.at(id) {
            // (it is held looking at the grenade, or away from it, until it has made up its mind)
            if kind == blast::GRENADE && !fled {
                survival_mut(&mut g).npcs.list[i].look = if faces { look } else { look + PI };
            }
        }
        frame(&mut g, &input(0, 0));
        // (what its way is for while it gets away: a number of its own)
        fled = fled || survival(&g).npcs.at(id).map_or(false, |i| survival(&g).npcs.list[i].going.goal.map_or(false, |s| s.what == FLEES_IT));
    }
    let (p, _) = id_at(&g)?;
    let far = (p[0] - x).hypot(p[1] - y);
    settle(&mut g, 1.0);
    let dead = id_at(&g).map_or(true, |v| v.1);
    Some((fled, far, dead))
}

fn people(c: &mut Check) {
    let seen = runs(blast::GRENADE, item::GRENADE, true);
    let unseen = runs(blast::GRENADE, item::GRENADE, false);
    let heard = runs(blast::CHARGE, item::CHARGE, false);
    println!("      (from 160 units, got away, how far 3.3 s later, died: who sees a grenade {:?}; who has it behind him {:?}; who has a charge behind him {:?})", seen, unseen, heard);
    c.line(seen.map_or(false, |r| r.0 && r.1 > 300.0 && !r.2), "a person runs from a grenade that lies where he sees it");
    c.line(heard.map_or(false, |r| r.0 && r.1 > 300.0), "and from a charge that he hears beep behind him");
    c.line(unseen.map_or(false, |r| !r.0), "a grenade behind his back he does not notice");
}

fn twice(c: &mut Check) {
    let run = || {
        let mut g = quiet();
        survival_mut(&mut g).bag.add(item::GRENADE, 1);
        g.cam.pitch = -0.2;
        frame(&mut g, &input(KEY_G, 0));
        for _n in 0..360 {
            frame(&mut g, &input(0, 0));
        }
        let (x, y) = (g.ch.x + 120.0, g.ch.y);
        let z = g.world.footing(x, y);
        for _n in 0..5 {
            let _ = survival_mut(&mut g).foes.spawn(foe::WALKER, x, y, z, 0.0, Mind::Idle, false);
        }
        boom(&mut g, blast::CHARGE, [x, y, z + 5.0], PLAYER);
        for _n in 0..120 {
            frame(&mut g, &input(0, 0));
        }
        g.fingerprint()
    };
    let (a, b) = (run(), run());
    c.line(a == b, "the same run twice gives the same fingerprint");
}

// The bots of a round run from it as anybody does: a charge lit beside one that has landed.
fn round_runs(c: &mut Check) {
    // (as worldvk starts one)
    let mut g = Game::with_options(worldlib::royale::VIEW, true, true, true);
    g.world.set_detail(16);
    g.world.radius = 8;
    g.world.set_rich(true);
    g.enable_houses();
    g.enable_cars();
    g.set_sea(true);
    g.set_roads(true);
    g.mode = ROYALE;
    g.arms_on = true;
    g.newcomers = true;
    g.begin_royale(7);
    g.enable_survival();
    g.enable_bikes();
    let room = g.lay_royale();
    let mut i = input(0, 0);
    i.dt = 1.0 / 30.0;
    let mut bot = None;
    for n in 0..6000 {
        g.update(&i);
        g.update_horde(&i);
        if n % 30 == 0 {
            bot = survival(&g).npcs.list.iter().find(|p| !p.dead && p.air == Air::No && !p.within && g.world.water(p.place()[0], p.place()[1]) < p.place()[2] - 10.0).map(|p| (p.id, p.place()));
            if bot.is_some() {
                break;
            }
        }
    }
    let (id, p) = match bot {
        Some(b) => b,
        None => return c.line(false, "a bot of a round comes down"),
    };
    let at = [p[0] + 100.0, p[1], g.world.footing(p[0] + 100.0, p[1]) + 3.0];
    survival_mut(&mut g).light(blast::CHARGE, item::CHARGE, at, [0.0, 0.0, 0.0], 30.0, 0);
    let mut fled = false;
    for _n in 0..150 {
        g.update(&i);
        g.update_horde(&i);
        fled = fled || survival(&g).npcs.at(id).map_or(false, |k| survival(&g).npcs.list[k].going.goal.map_or(false, |s| s.what == FLEES_IT));
    }
    let far = survival(&g).npcs.at(id).map_or(0.0, |k| (survival(&g).npcs.list[k].place()[0] - at[0]).hypot(survival(&g).npcs.list[k].place()[1] - at[1]));
    c.line(room && fled && far > 250.0, &format!("and in a round a bot runs from it too: {:.1} m off after 5 s", far * 0.03));
}

// ---- where they are found ------------------------------------------------------------------------------------------------

fn goes(id: item::ItemId) -> bool {
    id >= item::GRENADE && id <= item::GAS_BOTTLE
}

// Of 6000 rooms of a kind: in how many of a hundred there is a grenade, a charge, a gas bottle, and how many grenades a hundred have.
fn rates(kind: u8, arms: bool, much: f64) -> (f64, f64, f64, f64) {
    let pieces: Vec<Piece> = Vec::new();
    let mut rolled: Vec<Rolled> = Vec::new();
    let mut n = [0u32; 4];
    for k in 0..6000u32 {
        rolled.clear();
        explosives_in(k.wrapping_mul(0x9E3779B1), &pieces, 0, 1, kind, false, arms, much, &mut rolled);
        let of = |id: item::ItemId| rolled.iter().filter(|r| r.stack.item == id).count() as u32;
        n[0] += (of(item::GRENADE) > 0) as u32;
        n[1] += of(item::CHARGE);
        n[2] += of(item::GAS_BOTTLE);
        n[3] += of(item::GRENADE);
    }
    (n[0] as f64 / 60.0, n[1] as f64 / 60.0, n[2] as f64 / 60.0, n[3] as f64 / 60.0)
}

fn about(is: f64, meant: f64) -> bool {
    (is - meant).abs() <= 0.12 * meant
}

fn found(c: &mut Check) {
    let mut g = quiet();
    let specs = crate::loot::town_houses(&mut g, 300);
    let (_meshes, sizes) = item_meshes();
    let mut rolled: Vec<Rolled> = Vec::new();
    let (mut rooms, mut lay, mut moved, mut added, mut others, mut shelved, mut server) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    let mut per = [[0u32; 3]; 3];
    let mut fire = 0u32;
    const SEEDS: u32 = 16;
    for s in specs.iter() {
        let s = *s;
        let mut slot = PlanSlot::new(&g.world.seed, &s, 0, 0);
        while !slot.ready() {
            slot.furnish_next(&g.world.seed, &s);
        }
        let house = survival(&g).house_loot_seed(&g.world, &s);
        for floor in 0..(s.storeys as usize).min(slot.plan.floors.len()) {
            for room in 0..slot.plan.floors[floor].rooms.len() {
                rooms += 1;
                let kind = slot.plan.floors[floor].rooms[room].kind;
                // (many rolls of each room, or the rare ones are all chance)
                for k in 0..SEEDS {
                    let seed = house.wrapping_add(k.wrapping_mul(0x9E3779B1));
                    for m in 0..3 {
                        let much = if m == 0 { ARCADE.explosives } else if m == 1 { HARDCORE.explosives } else { ROYALE.explosives };
                        rolled.clear();
                        explosives_in(seed, &slot.pieces, floor, room, kind, m == 2, false, much, &mut rolled);
                        for r in rolled.iter() {
                            per[m][if r.stack.item == item::GRENADE { 0 } else if r.stack.item == item::CHARGE { 1 } else { 2 }] += 1;
                        }
                    }
                    things_in_with(s.civic, seed, &slot.pieces, floor, room, kind, round_table(seed, &slot.plan), &mut rolled);
                    fire += rolled.iter().filter(|r| r.stack.item == item::FIRE_BOTTLE).count() as u32;
                }
            }
        }
        // the same house laid with them and without: everything else lies where it lay
        let seed = g.world.seed;
        let ctx = Ctx::new(&seed, &mut g.world.cache, chunk_of(s.lcx), chunk_of(s.lcy));
        let mut doors = Doors::none();
        doors.worked = true;
        let mut walk = HouseWalk::new(&ctx, &s, &slot.plan, s.base - 10.0, g.world.pal.rich, &doors);
        walk.add_pieces(&slot.pieces);
        for table in [Table::Arms, round_table(house, &slot.plan)] {
            let mut bare: Vec<Thing> = Vec::new();
            let mut with: Vec<Thing> = Vec::new();
            lay_house_by(house, &walk, &slot.plan, &slot.pieces, &sizes, table, 0.0, &mut bare);
            lay_house_by(house, &walk, &slot.plan, &slot.pieces, &sizes, table, 1.0, &mut with);
            lay += bare.len() as u32;
            shelved += bare.iter().filter(|t| goes(t.stack.item)).count() as u32;
            for a in bare.iter() {
                moved += !with.iter().any(|b| b.id == a.id && b.x == a.x && b.y == a.y && b.z == a.z && b.stack.item == a.stack.item && b.stack.count == a.stack.count && b.turn == a.turn) as u32;
            }
            for b in with.iter() {
                if !bare.iter().any(|a| a.id == b.id) {
                    added += 1;
                    others += (!goes(b.stack.item) || (b.stack.item == item::GAS_BOTTLE && b.piece != NO_KEY)) as u32;
                }
            }
        }
        // (what a server lays for a shared world)
        let mut stock: Vec<Thing> = Vec::new();
        lay_house_with(house, &walk, &slot.plan, &slot.pieces, &sizes, true, &mut stock);
        server += stock.iter().filter(|t| goes(t.stack.item)).count() as u32;
    }
    let share = |n: u32| n as f64 * 100.0 / (rooms.max(1) * SEEDS) as f64;
    println!("      in {} rooms of {} houses of towns, per hundred rooms: grenades, charges, gas bottles", rooms, specs.len());
    for m in 0..3 {
        println!("        {:8} {:5.2} {:5.2} {:5.2}", ["arcade", "hardcore", "a round"][m], share(per[m][0]), share(per[m][1]), share(per[m][2]));
    }
    println!("      (a round has {:.2} fire bottles in them)", share(fire));
    c.line(moved == 0 && others == 0 && shelved == 0 && lay > 1000 && added > 20, &format!("what else lies in {} houses lies where it lay ({} things, {} moved), and {} that go up are added", specs.len(), lay, moved, added));
    let quarter = per[2][1] as f64 / per[2][0].max(1) as f64;
    c.line(per[2][0] < fire && per[2][0] * 2 > fire && (quarter - 0.25).abs() < 0.04, &format!("a round has grenades a little rarer than fire bottles, and {:.2} charges to a grenade", quarter));

    // the rooms that no town has, many of each
    use worldgen::civic::{POLICE, POWER};
    const SERVICE: u8 = premises::SALES - worldgen::civic::SHOP;
    let store = rates(SERVICE + sites::STORE, false, 1.0);
    let police = rates(SERVICE + POLICE, true, 1.0);
    let hold = rates(ship::HOLD, false, 1.0);
    let power = rates(SERVICE + POWER, false, 1.0);
    let kitchen = rates(ROOM_KITCHEN, false, 1.0);
    let back = [rates(premises::STOREROOM, false, 1.0), rates(premises::KITCHEN, false, 1.0), rates(sheds::SHED, false, 1.0)];
    let none = [rates(ROOM_BEDROOM, false, 1.0), rates(premises::BACKROOM, false, 1.0), rates(SERVICE + sites::HANGAR, false, 1.0), rates(SERVICE + POLICE, false, 1.0)];
    let half = (rates(SERVICE + sites::STORE, false, HARDCORE.explosives), rates(ROOM_KITCHEN, false, HARDCORE.explosives));
    println!("      of a hundred rooms: a store hut has a grenade in {:.1} ({:.1} grenades) and a charge in {:.1}, an evidence room {:.1}, a hold {:.1} charges, a power station {:.1}, a home's kitchen {:.1} gas bottles, the back rooms {:.1} {:.1} {:.1}", store.0, store.3, store.1, police.0, hold.1, power.1, kitchen.2, back[0].2, back[1].2, back[2].2);
    c.line(about(store.0, 33.3) && about(store.3, 50.0) && about(store.1, 20.0) && about(police.0, 10.0) && about(hold.1, 20.0) && about(power.1, 20.0) && about(kitchen.2, 11.1) && back.iter().all(|r| about(r.2, 33.3)) && police.1 + police.2 == 0.0 && hold.0 + hold.2 == 0.0, "each kind of room has them as often as it should");
    c.line(none.iter().all(|r| r.0 + r.1 + r.2 == 0.0) && about(half.0.0, 16.7) && about(half.0.1, 10.0) && about(half.1.2, 5.6), &format!("other rooms have none, and hardcore half as many: {:.1}, {:.1}, {:.1}", half.0.0, half.0.1, half.1.2));

    // a barracks and a police station: their arms room and no other
    let (mut built, mut grenades, mut many) = ([0u32; 2], [0u32; 2], 0u32);
    for k in 0..8 {
        let police = k % 2;
        let mut s = specs[k * 7];
        s.civic = if police == 1 { POLICE } else { worldgen::outposts::BASE };
        s.storeys = if police == 1 { 2 } else { 1 };
        let mut slot = PlanSlot::new(&g.world.seed, &s, 0, 0);
        while !slot.ready() {
            slot.furnish_next(&g.world.seed, &s);
        }
        let seed = g.world.seed;
        let ctx = Ctx::new(&seed, &mut g.world.cache, chunk_of(s.lcx), chunk_of(s.lcy));
        let doors = Doors::none();
        let walk = HouseWalk::new(&ctx, &s, &slot.plan, s.base - 10.0, g.world.pal.rich, &doors);
        let mut in_room: Vec<u64> = Vec::new();
        for n in 0..300u32 {
            let mut with: Vec<Thing> = Vec::new();
            lay_house_by(n.wrapping_mul(0x9E3779B1), &walk, &slot.plan, &slot.pieces, &sizes, Table::Arms, 1.0, &mut with);
            built[police] += 1;
            for t in with.iter().filter(|t| t.stack.item == item::GRENADE) {
                grenades[police] += 1;
                let room = t.id >> 24;
                if !in_room.contains(&room) {
                    in_room.push(room);
                }
            }
        }
        many = many.max(in_room.len() as u32);
    }
    let per = [0, 1].map(|n: usize| grenades[n] as f64 * 100.0 / built[n] as f64);
    c.line(many == 1 && about(per[0], 50.0) && (per[1] - 10.0).abs() < 3.0, &format!("they are in the arms room alone: {:.0} grenades in a hundred barracks, {:.0} in a hundred police stations", per[0], per[1]));

    // bodies and crates
    let mut g = quiet();
    let had = |g: &Game, kind: u8| (1..=8000u32).filter(|id| survival(g).body_holds(*id, kind).iter().any(|s| s.item == item::GRENADE)).count() as f64 / 80.0;
    let two = |g: &Game| (1..=2000u32).filter(|n| survival(g).crate_probe(*n).iter().filter(|s| s.item == item::GRENADE).map(|s| s.count).sum::<u16>() == 2).count() as f64 / 20.0;
    let (soldiers, walkers, crates) = (had(&g, foe::SOLDIER), had(&g, foe::WALKER), two(&g));
    survival_mut(&mut g).mode = HARDCORE;
    let fewer = had(&g, foe::SOLDIER);
    survival_mut(&mut g).mode = ARCADE;
    survival_mut(&mut g).loot.shelves.shared = true;
    let (none, no_crate) = (had(&g, foe::SOLDIER), two(&g));
    c.line(about(soldiers, 12.5) && walkers == 0.0 && about(fewer, 6.25) && about(crates, 50.0), &format!("a grenade is on {:.1} of a hundred dead soldiers ({:.1} in hardcore) and on no walker, two are in {:.0} of a hundred crates", soldiers, fewer, crates));
    c.line(none == 0.0 && no_crate == 0.0 && server == 0, "a shared world has none: not on the dead, not in a crate, not in a server's houses");
}

// ---- the pipe bomb is made -----------------------------------------------------------------------------------------------

fn made(c: &mut Check) {
    let mut g = quiet();
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    let listed = survival_mut(&mut g).craft_command("list").contains("pipe_bomb");
    survival_mut(&mut g).craft.put_blueprint(Blueprint { id: 0, recipe: craft::PIPE, x: x + 40.0, y: y, z: z, yaw: 0.0, filled: [0; craft::MAX_PARTS], progress: 0.0, noise_step: 0 });
    for (what, n) in [(item::SCRAP, 2), (item::TAPE, 1), (item::SHELLS, 4)] {
        survival_mut(&mut g).bag.add(what, n);
    }
    survival_mut(&mut g).craft_command("feed");
    let said = survival_mut(&mut g).craft_command("finish");
    let has = survival(&g).bag.count(item::PIPE_BOMB);
    let r = craft::def(craft::PIPE);
    c.line(listed && craft::find("pipe_bomb") == Some(craft::PIPE) && r.surface == craft::SURFACE_TABLE && r.seconds == 6.0 && has == 1 && survival(&g).bag.count(item::SHELLS) == 0, &format!("a pipe bomb is made of 2 scrap, tape and 4 shells, at a table ({})", said));
    survival_mut(&mut g).mode = HARDCORE;
    let hard = survival_mut(&mut g).craft_command("list").contains("pipe_bomb");
    let placed = match g.survival.as_mut() {
        Some(sv) => sv.craft_place(&g.world, craft::PIPE),
        None => Ok(0),
    };
    c.line(!hard && placed == Err("unknown recipe") && craft::count_with(true, false) == craft::count(true) && craft::count_with(false, true) == craft::count(false) + 1 && craft::nth_with(craft::count(false), false, true) == craft::PIPE, "and not in hardcore; the other recipes keep their numbers");
}

// ---- what is kept of it --------------------------------------------------------------------------------------------------

fn kept(c: &mut Check) {
    let mut g = quiet();
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    let block = Built { kind: building::WOOD, x: x + 200.0, y: y, ux: 1.0, uy: 0.0, z: z + 0.1, foot: z - 3.3, turn: blocks::WEST, over: false, left: 1.0, hid: 0 };
    let added = g.world.blocks.add(block);
    let hull = |at: f64| Hull { x: at, y: y, z: z, ux: 0.6, uy: 0.8, hu: 13.0, hv: 10.0, high: 68.0 };
    survival_mut(&mut g).blasts.hulls.push(hull(x + 400.0));
    survival_mut(&mut g).blasts.hulls.push(hull(x + 5000.0));
    survival_mut(&mut g).light(blast::GRENADE, item::GRENADE, [x + 600.0, y, z + 40.0], [0.0, 0.0, 0.0], 30.0, PLAYER);
    let text = g.kept();
    let lines = |t: &str, word: &str| t.lines().filter(|l| l.starts_with(word)).count();
    let mut h = new_game();
    let took = h.take_kept(&text);
    let back = survival(&h).blasts.hulls.iter().filter(|q| q.x == x + 400.0 && q.hu == 13.0 && q.ux == 0.6).count();
    c.line(added && took == 1 && lines(&text, "hull ") == 1 && back == 1 && survival(&h).blasts.hulls.len() == 1 && survival(&h).blasts.lit.is_empty(), "a burnt-out pump by a base is kept with it, one line; what is lit is not");
    survival_mut(&mut g).dead = true;
    frame(&mut g, &input(fang::host::KEY_RESTART, 0));
    for _n in 0..120 {
        frame(&mut g, &input(0, 0));
    }
    c.line(survival(&g).blasts.hulls.len() == 1 && survival(&g).blasts.hulls[0].x == x + 400.0 && survival(&g).blasts.lit.is_empty(), "a new life has it by the base, and every other pump whole");
}

pub fn run(c: &mut Check) {
    rules(c);
    thrown(c);
    laid(c);
    living(c);
    walls(c);
    indoors(c);
    things(c);
    charges(c);
    over_head(c);
    costs(c);
    cars(c);
    set_alight(c);
    house_bottle(c);
    pumps(c);
    pump_run_into(c);
    posts_and_depot(c);
    lured(c);
    people(c);
    round_runs(c);
    found(c);
    made(c);
    kept(c);
    twice(c);
}
