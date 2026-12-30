// Felled trees: a tree gives way to as many blows as before and falls; what it comes down on is hit once, people and things and a house; what
// it leans on can go; it is chopped into wood, kept beside a base, and a car fells one too.

use fang::host::{BUTTON_LEFT, KEY_RESTART, KEY_UP};
use survival::bag::{Cell, HANDS};
use survival::building::{self, SIDE};
use survival::foe;
use survival::framing;
use survival::item;
use survival::needs::Needs;
use survival::npc::{Level, Nature, Role};
use survival::senses::Mind;
use survival::timber;
use survival::weapon;
use worldlib::blocks::{self, Built};
use worldlib::breakwall::stuff_of;
use worldlib::game::Game;
use worldlib::housewalk::{to_local, to_world};
use worldlib::logs::{self, Log};
use worldlib::obstacle::{Obstacle, KIND_FENCE, KIND_TRUNK};
use worldlib::survive::{Blow, EventKind};
use worldlib::survive_npcs::Newcomer;

use crate::breaking::{arm, put};
use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

// A frame with nobody about who was not put there.
fn quiet(g: &mut Game, keys: u64, buttons: u8) {
    survival_mut(g).needs = Needs::new();
    frame(g, &input(keys, buttons));
}

fn game() -> Game {
    let mut g = new_game();
    g.world.set_rich(true);
    survival_mut(&mut g).foes.nobody = true;
    for _n in 0..60 {
        quiet(&mut g, 0, 0);
    }
    survival_mut(&mut g).foes.list.clear();
    g
}

// The same with the tall branching trees.
fn tall() -> Game {
    let mut g = game();
    g.world.set_forest(true);
    for _n in 0..60 {
        quiet(&mut g, 0, 0);
    }
    g
}

// The trees of the chunks there are, nearest the figure first.
fn trees(g: &Game) -> Vec<Obstacle> {
    let mut out: Vec<(f64, Obstacle)> = Vec::new();
    for i in 0..g.world.slots.len() {
        let s = &g.world.slots[i];
        for o in s.obs.iter() {
            if s.live && o.kind == KIND_TRUNK && s.cx == (o.x / 1000.0).floor() as i32 && s.cy == (o.y / 1000.0).floor() as i32 {
                out.push(((o.x - g.ch.x) * (o.x - g.ch.x) + (o.y - g.ch.y) * (o.y - g.ch.y), *o));
            }
        }
    }
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    out.iter().map(|t| t.1).collect()
}

fn there(g: &Game, o: &Obstacle) -> bool {
    let mut out = Vec::new();
    g.world.obstacles_near(o.x, o.y, 5.0, &mut out);
    out.iter().any(|q| q.kind == o.kind && (q.x - o.x).abs() < 0.01 && (q.y - o.y).abs() < 0.01)
}

fn high_of(g: &Game, o: &Obstacle) -> f64 {
    o.crown_top.max(o.top) - g.world.footing(o.x, o.y) - 20.0
}

const WAYS: [(f64, f64); 8] = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0), (0.7071067811865476, 0.7071067811865476), (-0.7071067811865476, 0.7071067811865476), (-0.7071067811865476, -0.7071067811865476), (0.7071067811865476, -0.7071067811865476)];

// A way from the tree along which the ground is level and nothing stands, `far` long and `wide` to either side.
fn open_way(g: &Game, o: &Obstacle, far: f64, wide: f64) -> Option<(f64, f64)> {
    let z = g.world.footing(o.x, o.y);
    let mut near = Vec::new();
    'ways: for way in WAYS {
        let mut d = 40.0;
        while d < far {
            for q in [-wide, 0.0, wide] {
                let (x, y) = (o.x + way.0 * d - way.1 * q, o.y + way.1 * d + way.0 * q);
                let (mut px, mut py) = (x, y);
                if (g.world.footing(x, y) - z).abs() > 8.0 || g.world.indoors(x, y, z + 30.0) || g.world.water_over(x, y) > 0.0 || g.world.collide_circle(&mut px, &mut py, 16.0, z, &mut near) {
                    continue 'ways;
                }
            }
            d += 20.0;
        }
        return Some(way);
    }
    None
}

// A tree with level open ground beside it, the `skip`th of them from the figure, of a height within these.
fn clear_tree(g: &Game, skip: usize, least: f64, most: f64) -> Option<(Obstacle, (f64, f64))> {
    let mut left = skip;
    for o in trees(g) {
        let high = high_of(g, &o);
        if high < least || high > most {
            continue;
        }
        if let Some(way) = open_way(g, &o, high * 1.05, 50.0) {
            if left == 0 {
                return Some((o, way));
            }
            left -= 1;
        }
    }
    None
}

// Fells it and answers which log it is. It is to stay whole (trees that break have checks of their own: logs.rs).
fn fell(g: &mut Game, o: &Obstacle, way: (f64, f64)) -> Option<usize> {
    let near = (g.ch.x, g.ch.y);
    if !g.world.fell_tree(o, way, 20.0, near) {
        return None;
    }
    let i = g.world.logs.list.len() - 1;
    g.world.logs.list[i].snaps = 0;
    Some(i)
}

// Frames until the log has come down and hit. True if it did, and nobody heard of it before it lay.
fn land(g: &mut Game, i: usize, hold: &[(u32, f64, f64, f64)]) -> (bool, u32) {
    for n in 0..600 {
        quiet(g, 0, 0);
        if seen(g, EventKind::TreeDown) > 0 && g.world.logs.list[i].told == logs::LANDED {
            return (g.world.logs.list[i].lies(), n + 1);
        }
        stay(g, hold);
    }
    (false, 600)
}

// Those who were put somewhere stay there.
fn stay(g: &mut Game, hold: &[(u32, f64, f64, f64)]) {
    let s = survival_mut(g);
    for z in s.foes.list.iter_mut() {
        for h in hold.iter() {
            if z.id == h.0 && z.alive() {
                z.x = h.1;
                z.y = h.2;
                z.z = h.3;
                z.mind = Mind::Idle;
                z.knock = 0.0;
            }
        }
    }
}

// The place `away` to the side of the log at `h`, on the ground.
fn beside(g: &Game, l: &Log, h: f64, away: f64) -> (f64, f64, f64) {
    let p = l.point(h);
    let (x, y) = (p[0] - l.uy * away, p[1] + l.ux * away);
    (x, y, g.world.footing(x, y))
}

fn zombie(g: &mut Game, kind: foe::FoeKind, at: (f64, f64, f64)) -> (u32, f64, f64, f64) {
    let id = survival_mut(g).foes.spawn(kind, at.0, at.1, at.2, 0.0, Mind::Idle, false);
    (id, at.0, at.1, at.2)
}

fn hp(g: &Game, id: u32) -> (bool, f64, f64) {
    for z in survival(g).foes.list.iter() {
        if z.id == id {
            return (z.alive(), z.hp, z.stagger);
        }
    }
    (false, -1.0, 0.0)
}

fn wood_lying(g: &Game, x: f64, y: f64, far: f64) -> u32 {
    let mut n = 0;
    for t in survival(g).loot.ground.iter() {
        if t.stack.item == item::WOOD && (t.x - x) * (t.x - x) + (t.y - y) * (t.y - y) < far * far {
            n += t.stack.count as u32;
        }
    }
    n
}

// The player stands here, on the ground or on what is there.
fn stand(g: &mut Game, at: (f64, f64, f64)) {
    g.ch.place(at.0, at.1, 0.0);
    g.ch.z = g.world.stand(at.0, at.1, at.2 + 1.0);
}

// Health lost as the log comes down once more on the player as he is.
fn loses(g: &mut Game, i: usize) -> f64 {
    let s = survival_mut(g);
    s.needs = Needs::new();
    let before = s.needs.health;
    g.world.logs.list[i].told = logs::HEARD;
    frame(g, &input(0, 0));
    before - survival(g).needs.health
}

// Blows, a notch, the creak and the fall.
fn felling(c: &mut Check, g: &mut Game) {
    let found = crate::breaking::find(g, survival::breaking::TREE, 0);
    let (o, fx, fy, off) = match found {
        Some(f) => f,
        None => {
            c.line(false, "there is a tree with room before it");
            return;
        }
    };
    let size = stuff_of(&o).map(|s| s.1).unwrap_or(1.0);
    let blows = survival::breaking::blows(weapon::HATCHET, survival::breaking::TREE) * size;
    let want = (blows - 1.0e-6).ceil() as u32;
    let creaks = (1..want).filter(|k| 1.0 - (*k as f64) / blows < timber::CREAKS).count() as u32;
    arm(g, item::HATCHET);
    put(g, o.x - fx * off, o.y - fy * off, 1.0e6, fx, fy);
    let from = survival(g).fight.swings;
    let broken = survival(g).breaking.broken;
    let wood = wood_lying(g, o.x, o.y, 200.0);
    let removals = g.world.edits.removals.len();
    let (mut heard, mut notched, mut breaks, mut fells) = (0, 0.0, 0, 0);
    let mut n = 0;
    while n < 1200 && g.world.logs.list.is_empty() {
        quiet(g, 0, BUTTON_LEFT);
        heard += seen(g, EventKind::TreeCreaks);
        breaks += seen(g, EventKind::Breaks);
        fells += seen(g, EventKind::TreeFalls);
        if let Some(t) = survival(g).notches().first() {
            notched = 1.0 - t.left;
        }
        n += 1;
    }
    let swings = survival(g).fight.swings - from;
    quiet(g, 0, 0);
    breaks += seen(g, EventKind::Breaks);
    fells += seen(g, EventKind::TreeFalls);
    if let Some(l) = g.world.logs.list.first_mut() {
        l.snaps = 0; // (whole: trees that break have checks of their own, logs.rs)
    }
    let down = g.world.logs.list.len() == 1 && !there(g, &o) && g.world.edits.removals.len() == removals + 1 && survival(g).breaking.broken == broken + 1;
    c.line(swings == want && down && fells == 1 && breaks == 0 && notched > 0.5 && survival(g).notches().is_empty(), &format!("a tree is felled at blow {} of the hatchet ({} by the rules), notched {:.0} of 100 before that, and falls", swings, want, notched * 100.0));
    c.line(creaks > 0 && heard == creaks, &format!("it creaks {} times in its last quarter", heard));
    let along = g.world.logs.list.first().map(|l| l.ux * fx + l.uy * fy).unwrap_or(0.0);
    c.line(along > 0.9 && wood_lying(g, o.x, o.y, 200.0) == wood, &format!("it falls away from the blow ({:.2} along it), and no wood lies at its foot", along));
    if let Some(l) = g.world.logs.list.first().copied() {
        let mut lies = l;
        lies.age = lies.takes + 1.0;
        let at = beside(g, &lies, l.high * 0.4, 0.0);
        let under = zombie(g, foe::WALKER, at);
        let (landed, _n) = land(g, 0, &[under]);
        c.line(landed && !hp(g, under.0).0, &format!("and this plain tree of {:.1} m kills a walker it comes down on", l.high * 0.03));
        survival_mut(g).foes.list.clear();
    }
    survival_mut(g).loot.ground.clear();
}

// Who is under it, when it comes down.
fn hitting(c: &mut Check) {
    let mut g = tall();
    let (o, way) = match clear_tree(&g, 0, 250.0, 700.0) {
        Some(t) => t,
        None => {
            c.line(false, "there is a tree with level open ground beside it");
            return;
        }
    };
    stand(&mut g, (o.x - way.0 * 200.0, o.y - way.1 * 200.0, 0.0));
    let i = match fell(&mut g, &o, way) {
        Some(i) => i,
        None => return,
    };
    let l = g.world.logs.list[i];
    // where they are when it lies
    let mut lies = l;
    lies.age = lies.takes + 1.0;
    let under = beside(&g, &lies, l.high * 0.2, 0.0);
    let apart = beside(&g, &lies, l.high * 0.2, 60.0);
    let big = beside(&g, &lies, (l.crown * 0.8).max(l.high * 0.3), 0.0);
    let aside = (l.thick(l.high * 0.7) + timber::BESIDE + l.crown_r * timber::BOUGHS) * 0.5;
    let leafy = beside(&g, &lies, (l.crown + (l.high - l.crown) * 0.5).min(l.high * 0.85), aside);
    let walker = zombie(&mut g, foe::WALKER, under);
    let spared = zombie(&mut g, foe::WALKER, apart);
    let brute = zombie(&mut g, foe::BRUTE, big);
    let brushed = zombie(&mut g, foe::WALKER, leafy);
    let hold = [walker, spared, brute, brushed];
    let kills = survival(&g).kills;
    // until it lies nobody is hit
    let mut early = 0;
    let mut frames = 0;
    let mut stirs = 0.0;
    while frames < 600 {
        quiet(&mut g, 0, 0);
        frames += 1;
        if seen(&g, EventKind::TreeDown) > 0 {
            stirs = hp(&g, brushed.0).2;
            break;
        }
        early += hold.iter().filter(|h| !hp(&g, h.0).0 || hp(&g, h.0).1 < foe::def(foe::WALKER).hp).count();
        stay(&mut g, &hold);
    }
    let took = (frames as f64) / 60.0;
    c.line(early == 0 && (took - l.takes).abs() < 0.1, &format!("a tree of {:.0} m takes {:.1} s to come down, and nobody is hit before it is down", l.high * 0.03, took));
    let full = foe::def(foe::WALKER).hp;
    c.line(!hp(&g, walker.0).0 && survival(&g).kills == kills + 1, "a walker under the trunk is dead, and the kill is the player's");
    c.line(hp(&g, spared.0).0 && hp(&g, spared.0).1 == full, "one that stands 60 beside it is not hurt");
    let left = hp(&g, brute.0);
    c.line(left.0 && (left.1 - foe::def(foe::BRUTE).hp * timber::BRUTE_LOSES).abs() < 0.01, &format!("a brute under the trunk has lost half: {:.2} of {:.2} left", left.1, foe::def(foe::BRUTE).hp));
    let leaf = hp(&g, brushed.0);
    c.line(leaf.0 && (leaf.1 - full * (1.0 - timber::BRUSHED)).abs() < 0.01 && stirs > 0.5, &format!("one under the crown has lost a tenth, {:.2} left, and reels {:.1} s", leaf.1, stirs));
    survival_mut(&mut g).foes.list.clear();
    // the player
    stand(&mut g, under);
    let trunk = loses(&mut g, i);
    let named = survival(&g).blow == Blow::Tree;
    stand(&mut g, leafy);
    let crown = loses(&mut g, i);
    stand(&mut g, apart);
    let none = loses(&mut g, i);
    // one who lies under a log that has not reached down to him is not hit
    let mut shut = (0.0, 0.0);
    if let Some(cars) = g.cars.as_mut() {
        cars.put_driven(&g.world, under.0, under.1, 0.0, 0, 0);
        quiet(&mut g, 0, 0);
        shut.0 = loses(&mut g, i);
    }
    if let Some(cars) = g.cars.as_mut() {
        cars.put_driven(&g.world, leafy.0, leafy.1, 0.0, 0, 0);
        quiet(&mut g, 0, 0);
        shut.1 = loses(&mut g, i);
    }
    c.line(named && (trunk - timber::UNDER_TRUNK).abs() < 0.01 && (crown - timber::UNDER_CROWN).abs() < 0.01 && none == 0.0, &format!("the player loses {:.1} under the trunk, {:.1} under the crown, {:.1} beside it", trunk, crown, none));
    c.line(survival(&g).player.on_foot == false && (shut.0 - timber::SHUT_IN).abs() < 0.01 && shut.1 == 0.0, &format!("and in a car {:.1} under the trunk, {:.1} under the crown", shut.0, shut.1));
    c.line(!survival(&g).dead && survival(&g).events.iter().all(|e| e.kind != EventKind::Breaks), "nobody is left dead of it, and nothing else broke");
    // somebody else who plays
    stand(&mut g, apart);
    let who = Newcomer { role: Role::Scavenger, nature: Nature::Friendly, level: Level::Regular, band: 0, number: 0, at: [under.0, under.1, under.2], indoors: false, yaw: 0.0, kit: false };
    if let Some(s) = g.survival.as_mut() {
        let _ = s.npc_spawn(&g.world, who);
    }
    let before = survival(&g).npcs.list.last().map(|n| n.needs.health).unwrap_or(0.0);
    let _ = loses(&mut g, i);
    let lost = before - survival(&g).npcs.list.last().map(|n| n.needs.health).unwrap_or(0.0);
    c.line((lost - timber::UNDER_TRUNK).abs() < 0.5, &format!("an NPC under the trunk loses {:.1}", lost));
}

// A cube in the way of a falling tree: the figures under it, what it costs the cube, and what becomes of the log without it.
fn cube(c: &mut Check) {
    let mut g = tall();
    let (o, way) = match clear_tree(&g, 0, 280.0, 700.0) {
        Some(t) => t,
        None => {
            c.line(false, "there is a tree with level open ground beside it");
            return;
        }
    };
    stand(&mut g, (o.x - way.0 * 200.0, o.y - way.1 * 200.0, 0.0));
    let d = high_of(&g, &o) * 0.6;
    let (x, y) = (o.x + way.0 * d, o.y + way.1 * d);
    let ground = g.world.footing(x, y);
    let added = g.world.blocks.add(Built { kind: building::WOOD, x: x, y: y, ux: way.0, uy: way.1, z: ground + SIDE, foot: ground + SIDE, turn: blocks::WEST, over: true, left: 1.0, hid: 0 });
    let i = match fell(&mut g, &o, way) {
        Some(i) => i,
        None => return,
    };
    let l = g.world.logs.list[i];
    let shelter = zombie(&mut g, foe::WALKER, (x, y, ground));
    let out = zombie(&mut g, foe::WALKER, (x - way.1 * 34.0, y + way.0 * 34.0, ground));
    let hold = [shelter, out];
    let (landed, _n) = land(&mut g, i, &hold);
    let rest = g.world.logs.list[i].rest;
    let full = foe::def(foe::WALKER).hp;
    c.line(added && landed && rest < 1.45 && d > l.crown && hp(&g, shelter.0).1 == full && hp(&g, out.0).1 < full, &format!("under a cube that holds it up (at {:.2} of level) nobody is hit, beside the cube one is", rest / 1.6));
    let left = g.world.blocks.list.first().map(|b| b.left).unwrap_or(0.0);
    c.line((left - (1.0 - timber::CUBE_LOSES)).abs() < 0.01 && survival(&g).breaking.told == 0.0, &format!("the cube has lost half of its strength ({:.2} left), and the screen says nothing", left));
    survival_mut(&mut g).foes.list.clear();
    for _n in 0..30 {
        quiet(&mut g, 0, 0);
    }
    let held = g.world.logs.list[i].rest == rest;
    g.world.blocks.remove(0);
    let (mut falls, mut downs) = (0, 0);
    for _n in 0..300 {
        quiet(&mut g, 0, 0);
        falls += seen(&g, EventKind::TreeFalls);
        downs += seen(&g, EventKind::TreeDown);
    }
    let now = g.world.logs.list[i];
    c.line(held && falls == 1 && downs == 1 && now.lies() && now.rest > rest + 0.1, &format!("when the cube is gone it falls on, from {:.2} to {:.2} radians, and comes down again", rest, now.rest));
}

// Walls of a house of one's own under falling trees: thin as they are, each holds its trunk up, and is worn by it.
fn thin_wall(c: &mut Check) {
    let mut g = tall();
    let (mut fell_on, mut held, mut worn) = (0, 0, 0);
    for k in 0..5 {
        let (o, way) = match clear_tree(&g, k, 280.0, 700.0) {
            Some(t) => t,
            None => break,
        };
        g.world.blocks.clear();
        stand(&mut g, (o.x - way.0 * 200.0, o.y - way.1 * 200.0, 0.0));
        let d = high_of(&g, &o) * 0.5 + 1.7 * k as f64;
        let (x, y) = (o.x + way.0 * d, o.y + way.1 * d);
        let ground = g.world.footing(x, y);
        let b = Built { kind: framing::code(framing::WALL, 3), x: x, y: y, ux: -way.1, uy: way.0, z: ground, foot: ground, turn: 0, over: false, left: 1.0, hid: 0 };
        let _ = g.world.blocks.add(b);
        let i = match fell(&mut g, &o, way) {
            Some(i) => i,
            None => continue,
        };
        fell_on += 1;
        let _ = land(&mut g, i, &[]);
        let l = g.world.logs.list[i];
        let p = l.point(d);
        held += (p[2] > b.top() - 2.0) as u32;
        worn += (g.world.blocks.list.first().map_or(true, |w| w.left < 1.0 || w.kind != b.kind)) as u32;
        println!("      a wall at {:.0}, its top {:.0} up: the trunk is {:.0} up there", d, b.top() - ground, p[2] - ground);
    }
    c.line(fell_on >= 3 && held == fell_on && worn == fell_on, &format!("{} trees come down on built walls: {} lie on them, {} walls are the worse for it", fell_on, held, worn));
}

// A tree that comes down on a fence.
fn fence(c: &mut Check) {
    let mut g = game();
    let mut found = None;
    let mut near = Vec::new();
    for o in trees(&g) {
        let high = high_of(&g, &o);
        g.world.obstacles_near(o.x, o.y, high, &mut near);
        for f in near.iter() {
            let d = ((f.x - o.x) * (f.x - o.x) + (f.y - o.y) * (f.y - o.y)).sqrt();
            if f.kind == KIND_FENCE && stuff_of(f).map(|s| s.0) == Some(survival::breaking::PLANKS) && d > 50.0 && d < high * 0.6 && found.is_none() {
                found = Some((o, *f, ((f.x - o.x) / d, (f.y - o.y) / d)));
            }
        }
        if found.is_some() {
            break;
        }
    }
    let (o, f, way) = match found {
        Some(t) => t,
        None => {
            c.line(false, "there is a tree with a fence in its reach");
            return;
        }
    };
    stand(&mut g, (o.x - way.0 * 150.0, o.y - way.1 * 150.0, 0.0));
    let removals = g.world.edits.removals.len();
    let wood = wood_lying(&g, f.x, f.y, 90.0);
    let i = match fell(&mut g, &o, way) {
        Some(i) => i,
        None => return,
    };
    let stamp = g.world.edits_stamp;
    let broken = survival(&g).breaking.broken;
    let (landed, _n) = land(&mut g, i, &[]);
    let gone = survival(&g).breaking.broken - broken;
    let more = wood_lying(&g, f.x, f.y, 90.0) - wood;
    c.line(landed && !there(&g, &f) && more >= 1 && gone >= 1 && gone as usize <= timber::THINGS && g.world.edits_stamp == stamp + 1 && survival(&g).breaking.told == 0.0, &format!("a fence under it goes and leaves its wood ({} there), and the screen says nothing: {} things in one change, {} lines of edits", more, gone, g.world.edits.removals.len() - removals - 1));
}

// The same tree standing at (x, y) instead: houses have none near enough.
fn moved(g: &Game, o: &Obstacle, x: f64, y: f64) -> Obstacle {
    let up = g.world.footing(x, y) - g.world.footing(o.x, o.y);
    Obstacle { x: x, y: y, z0: o.z0 + up, top: o.top + up, crown_z0: o.crown_z0 + up, crown_top: o.crown_top + up, ..*o }
}

// A tree that leans on a house.
fn house(c: &mut Check) {
    let mut g = tall();
    // (more houses open by and by)
    for _n in 0..120 {
        quiet(&mut g, 0, 0);
    }
    let tree = trees(&g).into_iter().find(|o| high_of(&g, o) > 380.0 && high_of(&g, o) < 520.0);
    let mut homes: Vec<(usize, usize)> = Vec::new();
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            if g.world.slots[i].open[k].spec.civic == 0 {
                homes.push((i, k));
            }
        }
    }
    let (mut leaning, mut holed, mut most, mut safe, mut sheltered, mut bricks, mut whole, mut said) = (0, 0, 0, 0, 0, 0, 0, 0);
    let mut near = Vec::new();
    for (i, k) in homes {
        let tree = match tree {
            Some(t) => t,
            None => break,
        };
        if leaning >= 3 {
            break;
        }
        // before the side wall at its low end, on open ground, falling square at it
        let house = &g.world.slots[i].open[k];
        let (spec, floor) = (house.spec, house.floor_z(0));
        let (a0, a1, f0, f1) = (house.a0, house.a1, house.f0, house.f1);
        let mid = (f0 + f1) * 0.5;
        let stump = to_world(&spec, a0 - 160.0, mid);
        let wall = to_world(&spec, a0, mid);
        let way = ((wall.0 - stump.0) / 160.0, (wall.1 - stump.1) / 160.0);
        let (mut x, mut y) = stump;
        let ground = g.world.footing(x, y);
        if g.world.indoors(x, y, ground + 30.0) || g.world.collide_circle(&mut x, &mut y, 16.0, ground, &mut near) || (ground - floor).abs() > 30.0 {
            continue;
        }
        stand(&mut g, (stump.0 - way.0 * 100.0, stump.1 - way.1 * 100.0, 0.0));
        let o = moved(&g, &tree, stump.0, stump.1);
        let n = match fell(&mut g, &o, way) {
            Some(n) => n,
            None => continue,
        };
        let l = g.world.logs.list[n];
        let mut lies = l;
        lies.age = lies.takes + 1.0;
        // somebody inside, under the log
        let mut inside = None;
        let mut h = 0.0;
        while h < l.high && inside.is_none() {
            let p = lies.point(h);
            let (a, f) = to_local(&spec, p[0], p[1]);
            if a > a0 + 20.0 && a < a1 - 20.0 && f > f0 + 20.0 && f < f1 - 20.0 {
                inside = Some((p[0], p[1], floor));
            }
            h += 6.0;
        }
        let holes = g.world.doors.holes.len();
        let who = inside.map(|at| zombie(&mut g, foe::WALKER, at));
        let hold: Vec<(u32, f64, f64, f64)> = who.iter().copied().collect();
        let (landed, _f) = land(&mut g, n, &hold);
        said += if survival(&g).breaking.told == 0.0 { 0 } else { 1 };
        let mine: Vec<_> = g.world.doors.holes[holes..].iter().filter(|w| w.lot_x == spec.lcx && w.lot_y == spec.lcy).collect();
        let rest = g.world.logs.list[n].rest;
        if landed && rest < 1.4 && who.is_some() {
            leaning += 1;
            let count = mine.len();
            holed += if count >= 1 && count <= 24 { 1 } else { 0 };
            most = most.max(count);
            bricks += mine.iter().filter(|w| w.left > 0.0).count();
            whole += mine.iter().filter(|w| w.left <= 0.0).count();
            if let Some(w) = who {
                sheltered += 1;
                safe += if hp(&g, w.0).1 == foe::def(foe::WALKER).hp { 1 } else { 0 };
            }
            println!("      a tree of {:.0} m leans on a house at {:.2} radians: {} pieces of the top of its wall struck", l.high * 0.03, rest, count);
        }
        survival_mut(&mut g).foes.list.clear();
    }
    c.line(leaning > 0 && holed == leaning && said == 0, &format!("on a house it comes down on the wall, and 1 to {} pieces under it are struck ({} at most; {} out, {} half broken): {} of {}", 24, most, whole, bricks, holed, leaning));
    c.line(sheltered > 0 && safe == sheltered, &format!("and nobody is hurt under its roof: {} of {}", safe, sheltered));
}

// On ground that falls away, or rises, it lies along it.
fn slope(c: &mut Check, g: &mut Game) {
    let mut best: Option<(Obstacle, (f64, f64), f64)> = None;
    let mut near = Vec::new();
    for o in trees(g) {
        let high = high_of(g, &o);
        let z = g.world.footing(o.x, o.y);
        'ways: for way in WAYS {
            let fall = z - g.world.footing(o.x + way.0 * high * 0.8, o.y + way.1 * high * 0.8);
            if fall.abs() < high * 0.08 || best.map(|b| fall.abs() / high <= b.2).unwrap_or(false) {
                continue;
            }
            // (a slope that is even, with nothing on it)
            let mut d = 40.0;
            while d < high {
                let (x, y) = (o.x + way.0 * d, o.y + way.1 * d);
                let (mut px, mut py) = (x, y);
                if (z - g.world.footing(x, y) - fall * d / (high * 0.8)).abs() > 10.0 || g.world.collide_circle(&mut px, &mut py, 16.0, g.world.footing(x, y), &mut near) {
                    continue 'ways;
                }
                d += 20.0;
            }
            best = Some((o, way, fall.abs() / high));
        }
    }
    let (o, way, steep) = match best {
        Some(b) => b,
        None => {
            c.line(false, "there is a tree on a slope");
            return;
        }
    };
    let down = g.world.footing(o.x, o.y) > g.world.footing(o.x + way.0 * 100.0, o.y + way.1 * 100.0);
    let i = match fell(g, &o, way) {
        Some(i) => i,
        None => return,
    };
    let mut l = g.world.logs.list[i];
    l.age = l.takes + 1.0;
    let mut gap = 0.0f64;
    for part in [0.25, 0.5, 0.75] {
        let p = l.point(l.high * part);
        gap = gap.max((p[2] - l.thick(l.high * part) - g.world.footing(p[0], p[1])).abs());
    }
    let turns = if down { l.rest > 1.65 } else { l.rest < 1.55 };
    c.line(gap < 30.0 && turns, &format!("on a slope of {:.0} in 100, {}, it lies along it: {:.2} radians from upright, {:.0} off the ground at most", steep * 100.0, if down { "downhill" } else { "uphill" }, l.rest, gap));
}

// Chops at length `k` from beside it until something gives way: the blows. 0: nothing did.
fn chop(g: &mut Game, i: usize, k: u8) -> u32 {
    let l = g.world.logs.list[i];
    let (h0, h1) = l.ends(k);
    let at = beside(g, &l, (h0 + h1) * 0.5, l.thick((h0 + h1) * 0.5) + 28.0);
    put(g, at.0, at.1, at.2, l.uy, -l.ux);
    let from = survival(g).fight.swings;
    for _n in 0..70 {
        quiet(g, 0, 0);
    }
    let mut n = 0;
    while n < 3000 {
        quiet(g, 0, BUTTON_LEFT);
        if seen(g, EventKind::Breaks) > 0 {
            return survival(g).fight.swings - from;
        }
        n += 1;
    }
    0
}

// All of a log chopped from the stump on: the blows, the wood, and the stump that stays.
fn chopping(c: &mut Check, g: &mut Game, o: Obstacle, way: (f64, f64), what: &str) {
    stand(g, (o.x - way.0 * 100.0, o.y - way.1 * 100.0, 0.0));
    let i = match fell(g, &o, way) {
        Some(i) => i,
        None => return,
    };
    let _ = land(g, i, &[]);
    survival_mut(g).loot.ground.clear();
    arm(g, item::HATCHET);
    let l = g.world.logs.list[i];
    let each = (1.0 / timber::chop(weapon::HATCHET) - 1.0e-6).ceil() as u32;
    let (mut blows, mut wrong) = (0, 0);
    for k in 0..l.n {
        let took = chop(g, i, k);
        blows += took;
        wrong += if took == each && !g.world.logs.list[i].has(k) { 0 } else { 1 };
    }
    let mid = l.point(l.high * 0.5);
    let wood = wood_lying(g, mid[0], mid[1], l.high + 100.0);
    let want: u32 = (0..l.n).map(|k| timber::wood(k, l.n, l.r, l.crown / l.high) as u32).sum();
    let size = survival::breaking::tree_size(l.r);
    c.line(wrong == 0 && wood == want && want == l.n as u32 + timber::boughs(l.r) as u32 && g.world.logs.list[i].is_stump(), &format!("a {} tree (radius {:.0}, size {:.1}) is {} lengths, chopped with {} blows each, {} in all, for {} wood ({} by the rule), and the stump stays", what, l.r, size, l.n, each, blows, wood, want));
    for _n in 0..70 {
        quiet(g, 0, 0);
    }
    let mut struck = 0;
    put(g, o.x - way.0 * 30.0, o.y - way.1 * 30.0, 1.0e6, way.0, way.1);
    for _n in 0..90 {
        quiet(g, 0, BUTTON_LEFT);
        struck += seen(g, EventKind::Chop);
    }
    c.line(struck == 0, "and the stump is not struck");
}

fn wood(c: &mut Check) {
    let mut g = tall();
    let mut by_size: Vec<(Obstacle, (f64, f64))> = Vec::new();
    for o in trees(&g).into_iter().take(150) {
        if let Some(way) = open_way(&g, &o, high_of(&g, &o) * 1.05, 70.0) {
            by_size.push((o, way));
        }
    }
    by_size.sort_by(|a, b| a.0.hu.partial_cmp(&b.0.hu).unwrap_or(std::cmp::Ordering::Equal));
    if by_size.len() < 2 {
        c.line(false, "there are trees to chop up");
        return;
    }
    let (small, big) = (by_size[0], by_size[by_size.len() - 1]);
    chopping(c, &mut g, small.0, small.1, "small");
    chopping(c, &mut g, big.0, big.1, "large");
    // with bare hands
    if let Some((o, way)) = clear_tree(&g, 0, 200.0, 700.0) {
        if let Some(i) = fell(&mut g, &o, way) {
            let _ = land(&mut g, i, &[]);
            let _ = survival_mut(&mut g).bag.lift(Cell::on(HANDS));
            let l = g.world.logs.list[i];
            let at = beside(&g, &l, l.high * 0.2, 30.0);
            put(&mut g, at.0, at.1, at.2, l.uy, -l.ux);
            for _n in 0..60 {
                quiet(&mut g, 0, BUTTON_LEFT);
            }
            c.line(g.world.logs.list[i].left == 1.0 && g.world.logs.list[i].gone == 0 && survival(&g).breaking.hard, "fists do a log no harm, and the screen says so");
        }
    }
}

// A log that hangs is cut through as a whole.
fn hanging(c: &mut Check) {
    let mut g = tall();
    let (o, way) = match clear_tree(&g, 0, 280.0, 700.0) {
        Some(t) => t,
        None => {
            c.line(false, "there is a tall tree to lean on a cube");
            return;
        }
    };
    stand(&mut g, (o.x - way.0 * 200.0, o.y - way.1 * 200.0, 0.0));
    let d = high_of(&g, &o) * 0.6;
    let (x, y) = (o.x + way.0 * d, o.y + way.1 * d);
    let ground = g.world.footing(x, y);
    let _ = g.world.blocks.add(Built { kind: building::WOOD, x: x, y: y, ux: way.0, uy: way.1, z: ground + SIDE, foot: ground + SIDE, turn: blocks::WEST, over: true, left: 1.0, hid: 0 });
    let i = match fell(&mut g, &o, way) {
        Some(i) => i,
        None => return,
    };
    let _ = land(&mut g, i, &[]);
    survival_mut(&mut g).loot.ground.clear();
    arm(&mut g, item::HATCHET);
    let l = g.world.logs.list[i];
    let took = chop(&mut g, i, 0);
    let each = (1.0 / timber::chop(weapon::HATCHET) - 1.0e-6).ceil() as u32;
    let mid = l.point(l.high * 0.5);
    let wood = wood_lying(&g, mid[0], mid[1], l.high + 100.0);
    let want: u32 = (0..l.n).map(|k| timber::wood(k, l.n, l.r, l.crown / l.high) as u32).sum();
    c.line(took == each * l.n as u32 && g.world.logs.list[i].is_stump() && wood == want, &format!("a log that hangs on something is cut through as a whole: {} lengths at {} blows, for {} wood", l.n, took, wood));
}

fn same(a: &Log, b: &Log) -> bool {
    let tree = match (&a.tree, &b.tree) {
        (Some(p), Some(q)) => p.x == q.x && p.y == q.y && p.h == q.h && p.height == q.height && p.spread == q.spread && p.species == q.species && p.variant == q.variant && p.turn == q.turn && p.leaf.g == q.leaf.g && p.bark.b == q.bark.b && p.thin == q.thin,
        (None, None) => true,
        _ => false,
    };
    a.x == b.x && a.y == b.y && a.z == b.z && a.ux == b.ux && a.uy == b.uy && a.r == b.r && a.cut == b.cut && a.high == b.high && a.crown == b.crown && a.crown_r == b.crown_r && a.rest == b.rest && a.takes == b.takes && a.n == b.n && a.gone == b.gone && a.at == b.at && a.left == b.left && tree
}

fn log_lines(text: &str) -> Vec<String> {
    let mut v: Vec<String> = text.lines().filter(|l| l.starts_with("log ") || l.starts_with("felled ")).map(|l| l.to_string()).collect();
    v.sort();
    v
}

// Kept beside a base, in both looks of the trees; a new life, and another world.
fn keeping(c: &mut Check, forest: bool) {
    let look = if forest { "branching trees" } else { "plain trees" };
    let mut g = if forest { tall() } else { game() };
    let all = trees(&g);
    let base = match clear_tree(&g, 0, 150.0, 700.0) {
        Some(t) => t,
        None => {
            c.line(false, &format!("there is a tree of the {} to keep", look));
            return;
        }
    };
    let (bx, by) = (base.0.x - base.1.0 * 80.0, base.0.y - base.1.1 * 80.0);
    let z = g.world.footing(bx, by);
    let built = g.world.blocks.add(Built { kind: building::WOOD, x: bx, y: by, ux: 1.0, uy: 0.0, z: z, foot: z, turn: blocks::WEST, over: false, left: 1.0, hid: 0 });
    let far = all.iter().find(|o| !g.world.is_kept(o.x, o.y)).copied();
    let _ = fell(&mut g, &base.0, base.1);
    if let Some(o) = far {
        let _ = fell(&mut g, &o, (0.6, 0.8));
    }
    // one of them with a length chopped off and another struck
    if let Some(l) = g.world.logs.list.first_mut() {
        l.gone = 1 << 1;
        l.at = 0;
        l.left = 1.0 - 0.25;
    }
    g.world.logs.touch();
    for _n in 0..60 {
        quiet(&mut g, 0, 0);
    }
    // (the first is still on its way down when the text is taken)
    let text = g.kept();
    for _n in 0..400 {
        quiet(&mut g, 0, 0);
    }
    let text_later = g.kept();
    let grown = g.world.logs.list.iter().filter(|l| l.tree.is_some()).count();
    let mut h = if forest { tall() } else { game() };
    let took = h.take_kept(&text);
    let back = h.world.logs.list.first().copied();
    let ok = back.map(|b| b.told == logs::LANDED && b.lies() && same(&b, &{
        let mut a = g.world.logs.list[0];
        a.gone = b.gone;
        a
    })).unwrap_or(false);
    let again_text = h.kept();
    let count = text.lines().filter(|l| l.starts_with("log ")).count();
    c.line(built && took == 1 && count == 1 && g.world.logs.list.len() == 2 && h.world.logs.list.len() == 1 && ok && log_lines(&again_text) == log_lines(&text) && log_lines(&text_later) == log_lines(&text), &format!("with {} a log beside a base is kept and read again as the same, one far off is not; it has come down then ({} of {} with a tree's own shape)", look, grown, g.world.logs.list.len()));
    // a line with a number out of sense is passed over, a log without its felled line dropped
    let line = text.lines().find(|l| l.starts_with("log ")).unwrap_or("").to_string();
    let mark = format!("world {}\n", h.mark());
    let block = text.lines().find(|l| l.starts_with("block ")).unwrap_or("").to_string();
    let felled: String = text.lines().filter(|l| l.starts_with("felled ")).map(|l| format!("{}\n", l)).collect();
    let mut words: Vec<String> = line.split_whitespace().map(|w| w.to_string()).collect();
    // (one game takes them all: none of them may put a log into it)
    let mut k = if forest { tall() } else { game() };
    let _ = k.take_kept(&format!("{}{}\n{}\n", mark, block, line));
    let lone = k.world.logs.list.len();
    for (n, v) in [(4, "7"), (8, "0"), (11, "9"), (12, "65535"), (13, "99"), (14, "2")] {
        let was = words[n].clone();
        words[n] = v.to_string();
        let _ = k.take_kept(&format!("{}{}\n{}{}\n", mark, block, felled, words.join(" ")));
        words[n] = was;
    }
    let bad = k.world.logs.list.len();
    // and the line as it was does put one there
    let _ = k.take_kept(&format!("{}{}\n{}{}\n", mark, block, felled, line));
    c.line(lone == 0 && bad == 0 && k.world.logs.list.len() == 1, "lines that make no sense are passed over, and a log without its felled line is dropped");
    // a new life: what was felled stays felled for the session, and so do the logs
    let lines = g.world.edits.removals.len();
    survival_mut(&mut g).dead = true;
    frame(&mut g, &input(KEY_RESTART, 0));
    let begun = !survival(&g).dead;
    for _n in 0..30 {
        quiet(&mut g, 0, 0);
    }
    let stays = begun && g.world.edits.removals.len() == lines && g.world.logs.list.len() == 2 && !there(&g, &base.0) && far.map_or(false, |o| !there(&g, &o));
    // (as `undo` does it for one of them)
    let mut undone = g.world.edits.clone();
    let second = g.world.logs.list.last().map(|l| (l.x, l.y)).unwrap_or((0.0, 0.0));
    undone.removals.retain(|r| r.x != second.0 || r.y != second.1);
    g.world.change_edits(undone);
    let one = g.world.logs.list.len();
    g.world.set_seed("another", 1);
    c.line(stays && one == 1 && !g.world.logs.any(), "in a new life the felled trees stay felled, far ones too, with their logs; a tree that stands again takes its log with it; another world has none");
}

fn same_part(a: &Log, b: &Log) -> bool {
    let line = a.x == b.x && a.y == b.y && a.z == b.z && a.ux == b.ux && a.uy == b.uy && a.r == b.r && a.cut == b.cut && a.high == b.high && a.crown == b.crown && a.crown_r == b.crown_r && a.rest == b.rest;
    let lengths = a.part == b.part && a.first == b.first && a.end == b.end && a.n == b.n && a.gone == b.gone && a.at == b.at && a.left == b.left && a.snaps == b.snaps;
    let (p, q) = (a.in_the_end().point(a.top()), b.in_the_end().point(b.top()));
    line && lengths && a.off.at == b.off.at && p == q
}

// A tree in parts beside a base, kept and read again; and `undo`, which takes all of it.
fn keeping_parts(c: &mut Check) {
    let mut g = tall();
    let base = match clear_tree(&g, 0, 500.0, 900.0) {
        Some(t) => t,
        None => {
            c.line(false, "there is a tall tree to keep in parts");
            return;
        }
    };
    let (bx, by) = (base.0.x - base.1 .0 * 80.0, base.0.y - base.1 .1 * 80.0);
    let z = g.world.footing(bx, by);
    let built = g.world.blocks.add(Built { kind: building::WOOD, x: bx, y: by, ux: 1.0, uy: 0.0, z: z, foot: z, turn: blocks::WEST, over: false, left: 1.0, hid: 0 });
    let turn = base.1 .0.atan2(-base.1 .1) * 57.29577951308232;
    let word = format!("{} {} turn {} breaks 2 4", base.0.x, base.0.y, turn);
    let said = g.fell_word(&word, [g.ch.x, g.ch.y, g.ch.z + 55.0], [1.0, 0.0, 0.0]);
    let parts = g.world.logs.list.len();
    // one length of the part on the stump chopped off, and another struck
    if let Some(l) = g.world.logs.list.first_mut() {
        l.gone = 1 << 0;
        l.at = 1;
        l.left = 0.5;
    }
    g.world.logs.touch();
    for _n in 0..60 {
        quiet(&mut g, 0, 0);
    }
    let text = g.kept();
    let mut h = tall();
    let _ = h.take_kept(&text);
    let again = h.kept();
    let equal = h.world.logs.list.len() == parts && g.world.logs.list.iter().all(|a| h.world.logs.list.iter().any(|b| same_part(a, b) && b.lies() && b.told == logs::LANDED));
    let count = text.lines().filter(|l| l.starts_with("log ")).count();
    c.line(built && parts == 3 && count == 3 && equal && log_lines(&again) == log_lines(&text), &format!("a tree in {} parts, a length chopped ({}), is kept and read again as the same ({} lines; {})", parts, said, count, equal));
    // taken twice, it is there once
    let _ = h.take_kept(&text);
    c.line(h.world.logs.list.len() == parts, "read once more, nothing is there twice");
    // `undo`
    let mut undone = g.world.edits.clone();
    undone.removals.retain(|r| r.x != base.0.x || r.y != base.0.y);
    g.world.change_edits(undone);
    c.line(g.world.logs.list.is_empty(), "undone, no part of it is left");
    // one that is kept while it still has to break breaks when it is read back, without a sound
    let mut g = tall();
    let _ = g.world.blocks.add(Built { kind: building::WOOD, x: bx, y: by, ux: 1.0, uy: 0.0, z: z, foot: z, turn: blocks::WEST, over: false, left: 1.0, hid: 0 });
    let word = format!("{} {} turn {} snaps 2", base.0.x, base.0.y, turn);
    let _ = g.fell_word(&word, [g.ch.x, g.ch.y, g.ch.z + 55.0], [1.0, 0.0, 0.0]);
    quiet(&mut g, 0, 0);
    let text = g.kept();
    let mut h = tall();
    let _ = h.take_kept(&text);
    let (mut snaps, mut downs) = (0, 0);
    for _n in 0..60 {
        quiet(&mut h, 0, 0);
        snaps += seen(&h, EventKind::TreeSnaps);
        downs += seen(&h, EventKind::TreeDown);
    }
    c.line(g.world.logs.list.len() == 1 && h.world.logs.list.len() == 2 && h.world.logs.list.iter().all(|l| l.snaps == 0 && l.told == logs::LANDED) && snaps == 0 && downs == 0, &format!("one written while it has still to break lies broken when read back ({} parts), and nobody hears of it ({} {})", h.world.logs.list.len(), snaps, downs));
}

// More than a world keeps: trees that are felled where none are drawn serve as well.
fn many(c: &mut Check) {
    let mut g = game();
    let (px, py) = (g.ch.x, g.ch.y);
    let one = match trees(&g).first() {
        Some(o) => *o,
        None => {
            c.line(false, "there is a tree");
            return;
        }
    };
    let mut felled = 0;
    let far = (px + 9000.0, py + 9000.0);
    for k in 0..timber::MOST + 1 {
        // (the farthest is neither the first nor the last)
        let at = if k == 50 { far } else { (one.x + 7.0 * (k as f64), one.y) };
        let o = Obstacle { x: at.0, y: at.1, ..one };
        felled += if g.world.fell_tree(&o, (1.0, 0.0), 20.0, (px, py)) { 1 } else { 0 };
    }
    let kept = g.world.logs.list.len();
    let gone = !g.world.logs.list.iter().any(|l| l.x == far.0 && l.y == far.1);
    c.line(felled == timber::MOST + 1 && kept == timber::MOST && gone, &format!("{} trees felled leave {} logs, and the farthest goes", felled, kept));
}

// A slow car goes into a tree, `aside` of its middle line. (What a fast one does: knocks.rs.)
fn drive(g: &mut Game, o: &Obstacle, way: (f64, f64), aside: f64) -> (bool, f64, f64, u32) {
    let angle = fang::math::atan2(way.1 as f32, way.0 as f32) as f64;
    let from = (o.x - way.0 * 160.0 + way.1 * aside, o.y - way.1 * 160.0 - way.0 * aside);
    if let Some(cars) = g.cars.as_mut() {
        cars.put_driven(&g.world, from.0, from.1, angle, 0, 0);
        if let Some(d) = cars.driven.as_mut() {
            d.state.speed = 50.0;
        }
    }
    let logs = g.world.logs.list.len();
    let mut breaks = 0;
    let mut smashed = 0;
    for _n in 0..110 {
        if g.world.logs.list.len() == logs {
            if let Some(d) = g.cars.as_mut().and_then(|c| c.driven.as_mut()) {
                d.state.speed = 280.0; // (whatever the ground does)
            }
        }
        quiet(g, KEY_UP, 0);
        breaks += seen(g, EventKind::Breaks);
        smashed += seen(g, EventKind::Smash);
    }
    let (far, speed) = g.cars.as_ref().and_then(|c| c.driven).map(|d| ((d.state.x - from.0) * way.0 + (d.state.y - from.1) * way.1, d.state.speed)).unwrap_or((0.0, 0.0));
    (g.world.logs.list.len() == logs + 1 && !there(g, o) && breaks == 0 && smashed > 0, far, speed, smashed)
}

fn car(c: &mut Check) {
    let mut g = game();
    let mut picks: Vec<(Obstacle, (f64, f64))> = Vec::new();
    for o in trees(&g) {
        if o.hu >= 14.0 || picks.len() >= 2 {
            continue;
        }
        // (a run up to it and past it)
        for way in WAYS {
            let mut near = Vec::new();
            let clear = (1..21).all(|k| {
                let d = (k as f64) * 30.0 - 200.0;
                let (mut x, mut y) = (o.x + way.0 * d, o.y + way.1 * d);
                d.abs() < 60.0 || !g.world.collide_circle(&mut x, &mut y, 45.0, g.world.footing(o.x, o.y), &mut near)
            });
            if clear && (g.world.footing(o.x - way.0 * 200.0, o.y - way.1 * 200.0) - g.world.footing(o.x, o.y)).abs() < 20.0 {
                picks.push((o, way));
                break;
            }
        }
    }
    if picks.len() < 2 {
        c.line(false, "there are two young trees with a run up to them");
        return;
    }
    let mut all = true;
    let mut sides = 0;
    let mut told = String::new();
    for (n, aside) in [(0, 14.0), (1, -14.0)] {
        let (o, way) = picks[n];
        let (felled, far, speed, _s) = drive(&mut g, &o, way, aside);
        let l = g.world.logs.list.last().copied();
        let (along, side) = l.map(|l| (l.ux * way.0 + l.uy * way.1, l.ux * -way.1 + l.uy * way.0)).unwrap_or((0.0, 0.0));
        // the trunk is on the other side of the car's middle line than the car was moved to
        let on = (o.x - (o.x + way.1 * aside)) * -way.1 + (o.y - (o.y - way.0 * aside)) * way.0;
        sides += if side * on > 0.0 { 1 } else { 0 };
        all = all && felled && (along - 0.342).abs() < 0.08 && far > 60.0 && speed > 150.0;
        told.push_str(&format!(" [{:.2} along, {:.2} aside, {:.0} on at {:.0}]", along, side, far, speed));
    }
    c.line(all && sides == 2, &format!("a slow car fells a tree to the side it is on, 70 degrees from its way, and drives on:{}", told));
}

// Nothing felled: nothing is other than it was.
fn untouched(c: &mut Check) {
    let mut g = game();
    let stamp = g.world.logs.stamp;
    for _n in 0..30 {
        quiet(&mut g, 0, 0);
    }
    let found = trees(&g).first().copied();
    c.line(found.is_some() && !g.world.logs.any() && g.world.logs.stamp == stamp && g.kept().is_empty() && g.world.tree_near(found.map(|o| o.x).unwrap_or(0.0), found.map(|o| o.y).unwrap_or(0.0), 10.0).is_some(), "with no tree felled there is no log, and nothing to keep");
}

// A tree that the world's editor has set there stays down as well, also when its chunk is made again.
fn placed(c: &mut Check) {
    let mut g = game();
    let (x, y) = (g.ch.x + 60.0, g.ch.y + 60.0);
    let text = format!("world dead-signal organic\nplace tree leafy {} {}\n", x, y);
    let e = match worldlib::editfile::parse(&text) {
        Ok(e) => e,
        Err(errors) => return c.line(false, &format!("the check's own edits ({})", errors[0])),
    };
    g.world.change_edits(e);
    for _n in 0..90 {
        quiet(&mut g, 0, 0);
    }
    let stood = trees(&g).into_iter().find(|o| (o.x - x).abs() < 1.0 && (o.y - y).abs() < 1.0);
    let gone = stood.map(|o| {
        let done = g.world.break_things(&vec![(o.x, o.y, KIND_TRUNK)]);
        for _n in 0..90 {
            quiet(&mut g, 0, 0);
        }
        (done, there(&g, &o))
    });
    c.line(gone == Some((true, false)), &format!("a tree set there by the editor is felled for good ({:?}: felled, there again)", gone));
}

pub fn run(c: &mut Check) {
    println!("timber:");
    let mut g = game();
    felling(c, &mut g);
    let mut g = game();
    slope(c, &mut g);
    untouched(c);
    placed(c);
    hitting(c);
    cube(c);
    thin_wall(c);
    fence(c);
    house(c);
    wood(c);
    hanging(c);
    keeping(c, false);
    keeping(c, true);
    keeping_parts(c);
    many(c);
    car(c);
}
