// The dead and the ladders (worldlib's ladders.rs, survive_foes.rs): a hunter goes round a building to its ladder, up it and bites on the
// roof, and comes down again after somebody who has left; several climb one behind the other; one grabs at the legs of a climber who hangs
// over it; one shot off falls to the foot; who climbs has no hand for a weapon, so a gun's sights come down; and one shoots down from there. On a shop (`ladders`),
// and to a barn's loft (`loft`). And what the player builds: never in a ladder's way, and who falls off it falls past the ladder.

use fang::host::{BUTTON_LEFT, BUTTON_RIGHT, KEY_T, KEY_UP, KEY_Z};
use survival::building::{self, SIDE};
use survival::item;
use survival::needs::Needs;
use survival::senses::Mind;
use survival::weapon;
use worldgen::civic::BARN;
use worldgen::terrain::Ctx;
use worldlib::blocks::{self, Built};
use worldlib::character::Boom;
use worldlib::game::Game;
use worldlib::housewalk::{self, HouseWalk};
use worldlib::ladders::{mount, Hold};
use worldlib::survive::{Action, EventKind, CHEST};
use worldlib::survive_foes::{ALOFT, GOES_DOWN, GOES_UP, GROUNDED};
use worldlib::town::{openable_lots, HouseSpec};

use crate::doors::quiet;
use crate::foes::{find, flat, spawn};
use survival::bag::{Cell, HANDS};
use crate::harness::{frame, input, seen, set_all_doors, survival, survival_mut, Check};
use crate::sights;

// The survival game's island, and one of its buildings of a kind with its rooms, the figure on its deck by the ladder.
fn bring(kind: u8) -> Option<(Game, HouseSpec, Hold)> {
    let mut g = Game::with_options(6, true, true, true);
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_roads(true);
    g.enable_survival();
    survival_mut(&mut g).director.on = false;
    let seed = g.world.seed;
    let mut all = Vec::new();
    if kind == BARN {
        let lot = *g.world.cache.roads.as_ref()?.lots.iter().find(|l| l.civic == BARN)?;
        let (cx, cy) = ((lot.x / 1000.0).floor() as i32, (lot.y / 1000.0).floor() as i32);
        // (a lot near the edge of a chunk is listed in the one beside it)
        for y in cy - 1..cy + 2 {
            for x in cx - 1..cx + 2 {
                openable_lots(&Ctx::new(&seed, &mut g.world.cache, x, y), x, y, &mut all);
            }
        }
        all.sort_by(|a, b| (a.lcx - lot.x).hypot(a.lcy - lot.y).partial_cmp(&(b.lcx - lot.x).hypot(b.lcy - lot.y)).unwrap());
    } else {
        let t = g.towns_near()[0];
        let (cx, cy) = ((t.1 / 1000.0).floor() as i32, (t.2 / 1000.0).floor() as i32);
        for y in cy - 6..cy + 7 {
            for x in cx - 6..cx + 7 {
                openable_lots(&Ctx::new(&seed, &mut g.world.cache, x, y), x, y, &mut all);
            }
        }
    }
    let s = *all.iter().find(|s| s.civic == kind)?;
    let m = mount(&s)?;
    let (x, y) = housewalk::to_world(&s, m.a + m.oa * 60.0, m.f + m.of * 60.0);
    g.teleport(x, y, 0.0);
    for _n in 0..40 {
        quiet(&mut g, 0, 10);
        if walk_of(&g, &s).is_some() {
            break;
        }
    }
    let hold = walk_of(&g, &s)?.hold(0);
    set_all_doors(&mut g, true);
    Some((g, s, hold))
}

fn walk_of<'a>(g: &'a Game, s: &HouseSpec) -> Option<&'a HouseWalk> {
    g.world.slots.iter().filter(|c| c.live).flat_map(|c| c.open.iter()).find(|h| h.spec.lcx == s.lcx && h.spec.lcy == s.lcy)
}

fn put(g: &mut Game, hold: &Hold, out: f64, z: f64) {
    let (x, y) = hold.at(0.0, out);
    g.ch.place(x, y, hold.facing());
    g.ch.z = z;
    g.boom = Boom::new(hold.facing());
}

// A frame in which the player keeps its health; answers how much was bitten off.
fn play(g: &mut Game, keys: u64, buttons: u8) -> f64 {
    survival_mut(g).needs = Needs::new();
    let full = survival(g).needs.health;
    frame(g, &input(keys, buttons));
    let lost = full - survival(g).needs.health;
    lost.max(0.0) as f64
}

// Before the building's front, or for the barn at the other end of its hall.
fn far_side(s: &HouseSpec) -> (f64, f64) {
    housewalk::to_world(s, s.door(), if s.civic == BARN { s.front_b - 50.0 } else { s.front_b + 90.0 })
}

pub fn run(c: &mut Check, kind: u8) {
    let what = if kind == BARN { "a barn's loft" } else { "a shop's roof" };
    let (mut g, s, hold) = match bring(kind) {
        Some(b) => b,
        None => return c.line(false, &format!("{}: found", what)),
    };
    survival_mut(&mut g).foes.list.clear();

    // ---- up to somebody there, and down again after him
    put(&mut g, &hold, -hold.over - 40.0, hold.deck);
    let from = far_side(&s);
    let id = spawn(&mut g, from.0, from.1, 0.0, Mind::Hunt, true);
    let (mut up, mut bites, mut leap, mut frames, mut first) = (0, 0.0, 0.0f64, 0, 0);
    let mut last = find(&g, id);
    while frames < 3600 && bites == 0.0 {
        survival_mut(&mut g).foes.list.retain(|z| z.id == id);
        bites += play(&mut g, 0, 0);
        let z = find(&g, id);
        if let (Some(z), Some(l)) = (z, last) {
            if z.climbs() {
                up += 1;
                first = if first == 0 { frames } else { first };
                leap = leap.max((z.z - l.z).abs()).max(flat(z.x, z.y, l.x, l.y));
            }
        }
        last = z;
        frames += 1;
    }
    let there = find(&g, id).map_or(false, |z| z.rung == ALOFT && (z.z - hold.deck).abs() < 2.0);
    c.line(there && up > 60 && bites > 0.0 && leap < 4.0, &format!("{}: a hunter at the other side is at the ladder after {:.1} s, up it in {:.1} s, and bites there ({:.1} in a frame at most)", what, first as f64 / 60.0, up as f64 / 60.0, leap));
    // ---- after somebody who runs round the edge up there; and then it has lost interest
    let deck = walk_of(&g, &s).map(|h| h.decks[0]);
    let (mut off, mut leap, mut far, mut turns) = (0, 0.0f64, 0.0f64, 0);
    if let Some(b) = deck {
        let (a0, a1, f0, f1) = (b.a0 + 26.0, b.a1 - 26.0, b.f0 + 26.0, b.f1 - 26.0);
        let round = [(a0, f0), (a1, f0), (a1, f1), (a0, f1)];
        let mut last = find(&g, id);
        let mut at = 0.0f64;
        for n in 0..1500 {
            if n < 900 {
                // (150 a second, from corner to corner)
                let k = at as usize % 4;
                let (p, q) = (round[k], round[(k + 1) % 4]);
                let t = at - at.floor();
                let (x, y) = housewalk::to_world(&s, p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
                g.ch.x = x;
                g.ch.y = y;
                g.ch.z = hold.deck;
                at += 2.5 / (q.0 - p.0).abs().max((q.1 - p.1).abs()).max(1.0);
            } else if n == 900 {
                let away = hold.at(0.0, 1500.0);
                g.ch.place(away.0, away.1, 0.0);
            }
            if n >= 900 {
                for z in survival_mut(&mut g).foes.list.iter_mut() {
                    z.mind = Mind::Idle;
                    z.pack = false;
                }
            }
            survival_mut(&mut g).foes.list.retain(|z| z.id == id);
            play(&mut g, 0, 0);
            let z = find(&g, id);
            if let (Some(z), Some(l)) = (z, last) {
                let (a, f) = housewalk::to_local(&s, z.x, z.y);
                let on = a > b.a0 && a < b.a1 && f > b.f0 && f < b.f1 && (z.z - hold.deck).abs() < 2.0;
                off += (!z.climbs() && !on) as u32;
                turns += (z.rung != l.rung) as u32;
                leap = leap.max((z.z - l.z).abs());
                far = far.max(flat(z.x, z.y, hold.x, hold.y));
            } else {
                off += 1;
            }
            last = z;
        }
        for z in survival_mut(&mut g).foes.list.iter_mut() {
            z.mind = Mind::Hunt;
            z.pack = true;
        }
    }
    c.line(deck.is_some() && off == 0 && turns <= 2 && leap < 4.0 && far > 100.0, &format!("{}: after somebody who runs along its edge, and left alone there, it never leaves it ({} frames; as far as {:.0} from the ladder, {} times onto it or off)", what, off, far, turns));
    put(&mut g, &hold, 150.0, hold.foot);
    let (mut down, mut frames, mut bites, mut turns) = (0, 0, 0.0, 0);
    let mut last = ALOFT;
    while frames < 3600 && bites == 0.0 {
        survival_mut(&mut g).foes.list.retain(|z| z.id == id);
        bites += play(&mut g, 0, 0);
        let rung = find(&g, id).map_or(last, |z| z.rung);
        down += (rung == GOES_DOWN) as u32;
        turns += (rung != last) as u32;
        last = rung;
        frames += 1;
    }
    let z = find(&g, id);
    c.line(down > 60 && turns == 2 && bites > 0.0 && z.map_or(false, |z| z.rung == GROUNDED && (z.z - g.ch.z).abs() < 40.0), &format!("{}: it comes down after him in {:.1} s, by the ladder, and bites below", what, down as f64 / 60.0));

    // ---- four, one behind the other
    survival_mut(&mut g).foes.list.clear();
    put(&mut g, &hold, -hold.over - 40.0, hold.deck);
    let mut ids = Vec::new();
    for k in 0..4 {
        let p = hold.at(-30.0 + 20.0 * k as f64, 50.0 + 25.0 * (k % 2) as f64);
        ids.push(spawn(&mut g, p.0, p.1, 0.0, Mind::Hunt, true));
        survival_mut(&mut g).foes.list[k].z = hold.foot;
    }
    let (mut near, mut most, mut frames, mut all) = (1.0e9f64, 0, 0, 0);
    while frames < 3600 && all < 4 {
        survival_mut(&mut g).foes.list.retain(|z| ids.contains(&z.id));
        play(&mut g, 0, 0);
        let on: Vec<f64> = survival(&g).foes.list.iter().filter(|z| z.climbs()).map(|z| hold.along([z.x, z.y, z.z])).collect();
        for i in 0..on.len() {
            for j in 0..i {
                near = near.min((on[i] - on[j]).abs());
            }
        }
        most = most.max(on.len());
        all = survival(&g).foes.list.iter().filter(|z| z.rung == ALOFT).count();
        frames += 1;
    }
    c.line(all == 4 && most >= 2 && near > 55.0, &format!("{}: four are up in {:.0} s, {} at once on the ladder and {:.0} or more apart", what, frames as f64 / 60.0, most, near));

    // ---- one under somebody who hangs there; and he has no hand free
    survival_mut(&mut g).foes.list.clear();
    put(&mut g, &hold, 20.0, hold.foot);
    let mut n = 0;
    while n < 600 && g.ch.z < hold.foot + 100.0 {
        play(&mut g, KEY_UP, 0);
        survival_mut(&mut g).foes.list.clear();
        n += 1;
    }
    let (mut busy, mut shots) = (g.ch.climbing, 0);
    for _n in 0..30 {
        play(&mut g, 0, BUTTON_LEFT | BUTTON_RIGHT);
        survival_mut(&mut g).foes.list.clear();
        busy = busy && survival(&g).player.climbing && !survival(&g).player.aiming;
        shots += seen(&g, EventKind::Shot) + seen(&g, EventKind::Swing);
    }
    c.line(busy && shots == 0, &format!("{}: on the ladder nothing is aimed, fired or swung", what));
    // (what is let go of there would hang in the air, out of everybody's reach)
    let n = survival(&g).loot.ground.len();
    let s = survival_mut(&mut g);
    s.bag.add(item::BANDAGE, 1);
    let cell = s.bag.find(item::BANDAGE).unwrap_or(Cell::on(HANDS));
    s.act(Action::Drop(cell));
    play(&mut g, 0, 0);
    survival_mut(&mut g).foes.list.clear();
    let lies = survival(&g).loot.ground.get(n).map_or(1.0e9, |t| (t.z - hold.foot).abs().max(flat(t.x, t.y, hold.x, hold.y)));
    c.line(g.ch.climbing && g.ch.z - hold.foot > 90.0 && lies < 12.0, &format!("{}: what is dropped from {:.0} up it lies at its foot", what, g.ch.z - hold.foot));
    let p = hold.at(0.0, 60.0);
    let id = spawn(&mut g, p.0, p.1, 0.0, Mind::Hunt, true);
    survival_mut(&mut g).foes.list[0].z = hold.foot;
    let (mut bites, mut frames, mut gap) = (0.0, 0, 1.0e9f64);
    while frames < 1200 && bites == 0.0 {
        survival_mut(&mut g).foes.list.retain(|z| z.id == id);
        bites += play(&mut g, 0, 0);
        if let Some(z) = find(&g, id) {
            gap = gap.min(g.ch.z - z.z);
        }
        frames += 1;
    }
    c.line(bites > 0.0 && g.ch.climbing && gap > 55.0, &format!("{}: one climbs after him and gets at his legs, {:.0} under him", what, gap));

    // ---- shot off
    let high = find(&g, id).map_or(0.0, |z| z.z - hold.foot);
    let (x, y) = hold.at(0.0, 200.0);
    let killed = match survival(&g).foes.list.iter().position(|z| z.id == id && z.rung == GOES_UP) {
        Some(i) => {
            let world = &g.world;
            match &mut g.survival {
                Some(s) => s.hurt_zombie(world, i, 99.0, true, x, y, 0.3, 10.0),
                None => false,
            }
        }
        None => false,
    };
    for _n in 0..180 {
        survival_mut(&mut g).foes.list.retain(|z| z.id == id);
        play(&mut g, 0, 0);
    }
    let lies = find(&g, id).map_or(1.0e9, |z| z.z - hold.foot);
    c.line(killed && high > 25.0 && lies.abs() < 25.0, &format!("{}: shot {:.0} up the ladder it falls, and lies {:.0} over the foot", what, high, lies));
    aiming(c, &mut g, &hold, what);
    crawled(c, &mut g, &hold, what);
}

// Lying before the ladder (docs/design/arms.md) and crawling at it: nobody climbs on his belly. On his feet again he climbs.
fn crawled(c: &mut Check, g: &mut Game, hold: &Hold, what: &str) {
    g.arms_on = true;
    put(g, hold, 60.0, hold.foot);
    let alone = |g: &mut Game, keys: u64| {
        survival_mut(g).foes.list.clear();
        play(g, keys, 0);
        g.ch.climbing && (g.ch.prone > 0.0 || survival(g).lying)
    };
    alone(g, 0);
    alone(g, KEY_Z);
    for _n in 0..60 {
        alone(g, 0);
    }
    let lay = g.ch.prone >= 1.0;
    let (mut bad, mut n) = (false, 0);
    while n < 300 && !g.ch.climbing {
        bad = alone(g, KEY_UP) || bad;
        n += 1;
    }
    let straight = g.ch.climbing;
    if !straight {
        bad = alone(g, KEY_Z) || bad;
        for _n in 0..90 {
            bad = alone(g, KEY_UP) || bad;
        }
    }
    c.line(lay && !bad && g.ch.climbing && g.ch.prone == 0.0, &format!("{}: nobody climbs on his belly ({})", what, if straight { "at the ladder he is on his feet" } else { "he gets up first" }));
    g.arms_on = false;
    alone(g, 0);
}

// Down a gun's sights to the ladder and onto it; and from up there at somebody on the ground, with bullets that fly and without.
fn aiming(c: &mut Check, g: &mut Game, hold: &Hold, what: &str) {
    survival_mut(g).foes.list.clear();
    // (right before it: in the barn whoever walks up to it slowly, crouched too, is pushed past it from 30 out)
    put(g, hold, 12.0, hold.foot);
    g.sights_on = true;
    sights::arm(g, weapon::PISTOL);
    sights::hold(g, 2, 0, 0);
    sights::raise(g);
    // (raised this near a wall the view has turned to what the cross-hair was on, which was beside the ladder)
    sights::point_at(g, [hold.x, hold.y, hold.foot + 50.0], 0);
    let before = sights::up(g);
    let mut n = 0;
    while n < 600 && !(g.ch.climbing && g.ch.z > hold.foot + 60.0) {
        play(g, KEY_UP, 0);
        survival_mut(g).foes.list.clear();
        n += 1;
    }
    let lowered = g.ch.climbing && !sights::up(g);
    sights::hold(g, 4, 0, BUTTON_RIGHT);
    sights::hold(g, 10, 0, 0);
    c.line(before && lowered && g.ch.climbing && !sights::up(g) && g.boom.sights == 0.0, &format!("{}: a gun's sights come down on the ladder, and a tap there does not raise them", what));

    // somebody whom one sees from the edge
    put(g, hold, -hold.over - 12.0, hold.deck);
    let eye = [g.ch.x, g.ch.y, g.ch.z + 54.0];
    let mut scratch = Vec::new();
    let mut place = None;
    for k in 0..60 {
        let (x, y) = hold.at(((k % 5) as f64 - 2.0) * 60.0, 140.0 + (k / 5) as f64 * 40.0);
        if place.is_none() && g.world.sight_blocked(eye, [x, y, g.world.footing(x, y) + CHEST - 8.0], &mut scratch).is_none() {
            place = Some((x, y));
        }
    }
    let (x, y) = match place {
        Some(p) => p,
        None => return c.line(false, &format!("{}: somebody down there is seen from the edge", what)),
    };
    let mut took = [None, None];
    for k in 0..2 {
        g.set_ballistics(Some(k == 1));
        put(g, hold, -hold.over - 12.0, hold.deck);
        sights::arm(g, weapon::MOSIN);
        sights::hold(g, 5, 0, 0);
        sights::raise(g);
        let id = spawn(g, x, y, 0.0, Mind::Wander, false);
        survival_mut(g).foes.list.retain(|z| z.id == id);
        let z = g.world.footing(x, y);
        sights::point_at(g, [x, y, z + CHEST - 8.0], 0);
        survival_mut(g).foes.list.retain(|z| z.id == id);
        sights::hold(g, 1, 0, BUTTON_LEFT);
        for n in 0..60 {
            if took[k].is_none() && seen(g, EventKind::Hit) > 0 {
                took[k] = Some(n);
            }
            sights::hold(g, 1, 0, 0);
        }
    }
    g.set_ballistics(None);
    let far = flat(x, y, hold.x, hold.y);
    c.line(took[0] == Some(0) && took[1].map_or(false, |n| n < 20), &format!("{}: from the edge, down the sights, one hits somebody {:.0} out and {:.0} under him, at once or when the round is there {:?}", what, far, hold.deck - g.world.footing(x, y), took));
}

// Voxel Build Mode by a ladder, at its foot and on the roof.
pub fn built(c: &mut Check) {
    let (mut g, _s, hold) = match bring(worldgen::civic::SHOP) {
        Some(b) => b,
        None => return c.line(false, "a shop to build at: found"),
    };
    put(&mut g, &hold, -hold.over - 40.0, hold.deck);
    let lone = |g: &mut Game, keys: u64, buttons: u8, tilt: f32| -> f64 {
        survival_mut(g).foes.list.clear();
        g.boom.shoulder = true;
        g.boom.tilt = tilt;
        play(g, keys, buttons)
    };
    let mut off = 0.0f64;
    for _n in 0..30 {
        lone(&mut g, 0, 0, 0.0);
        off = off.max((g.ch.z - hold.deck).abs());
    }
    c.line(off < 0.01, &format!("on a roof one stands on what is drawn there ({:.2} off it)", off));

    // ---- nothing is built in its way
    let (mut refused, mut placed, mut barred) = (0, 0, 0);
    for (out, z, back) in [(95.0, hold.foot, 0.0f32), (-hold.over - 85.0, hold.deck, 3.1416f32)] {
        put(&mut g, &hold, out, z);
        let yaw = hold.facing() + back;
        g.ch.yaw = yaw;
        g.boom = Boom::new(yaw);
        lone(&mut g, KEY_T, 0, 0.1);
        for n in 0..60 {
            let bag = &mut survival_mut(&mut g).bag;
            bag.clear();
            bag.add(item::WOOD, 10);
            g.boom.yaw = yaw + 0.12 * ((n % 5) as f32 - 2.0);
            let tilt = 0.45 - 0.07 * ((n / 5) as f32);
            for _k in 0..12 {
                lone(&mut g, 0, 0, tilt);
            }
            if let Some(s) = survival(&g).building.spot {
                refused += (s.why == "a ladder is there") as u32;
            }
            let was = g.world.blocks.list.len();
            lone(&mut g, 0, BUTTON_LEFT, tilt);
            placed += g.world.blocks.list.len() - was;
        }
        lone(&mut g, KEY_T, 0, 0.0);
    }
    for b in g.world.blocks.list.iter() {
        for k in 0..60 {
            // (a climber, all the way up and over)
            let t = k as f64 / 59.0 * (hold.crest - hold.foot + hold.over);
            let over = (t - (hold.crest - hold.foot)).max(0.0);
            let (x, y) = hold.at(0.0, -over);
            let z = hold.foot + t.min(hold.crest - hold.foot);
            let (u, v) = b.local(x, y);
            if u.abs() < SIDE * 0.5 + 8.0 && v.abs() < SIDE * 0.5 + 8.0 && z < b.top() && z + 50.0 > b.z {
                barred += 1;
                break;
            }
        }
    }
    c.line(refused > 0 && placed > 0 && barred == 0, &format!("nothing is built in a ladder's way: {} times refused, {} built round it, {} in the way", refused, placed, barred));

    // ---- up it, with the hands busy
    put(&mut g, &hold, 4.0, hold.foot);
    lone(&mut g, KEY_T, 0, 0.0);
    let on = survival(&g).building.on;
    let mut busy = true;
    let mut n = 0;
    while n < 900 && !(n > 30 && !g.ch.climbing) {
        lone(&mut g, if n % 20 == 10 { KEY_UP | KEY_T } else { KEY_UP }, BUTTON_LEFT, 0.0);
        busy = busy && (!g.ch.climbing || n < 3 || !survival(&g).building.on);
        n += 1;
    }
    c.line(on && busy && (g.ch.z - hold.deck).abs() < 0.01, &format!("whoever takes hold of it stops building, and is on the roof after {:.1} s", n as f64 / 60.0));

    // ---- off a pile before it
    g.world.blocks.clear();
    let (x, y) = hold.at(0.0, SIDE * 0.5 + 16.0);
    for k in 0..3 {
        let z = hold.foot + SIDE * k as f64;
        g.world.blocks.add(Built { kind: building::WOOD, x: x, y: y, ux: hold.ox, uy: hold.oy, z: z, foot: z, turn: blocks::EAST, over: false, left: 1.0, hid: 0 });
    }
    let high = hold.foot + 3.0 * SIDE;
    put(&mut g, &hold, SIDE * 0.5 + 16.0, high);
    lone(&mut g, 0, 0, 0.0);
    let stood = (g.ch.z - high).abs() < 1.0;
    let (mut held, mut hurt, mut air, mut n) = (false, 0.0, 0, 0);
    while n < 300 && hurt == 0.0 {
        hurt += lone(&mut g, KEY_UP, 0, 0.0);
        air += (g.ch.drop > 0.0) as u32;
        held = held || (g.ch.climbing && g.ch.z > hold.foot + 20.0);
        n += 1;
    }
    c.line(stood && air > 5 && !held && hurt > 0.0, &format!("whoever falls beside it falls past it: {} frames in the air, and it hurts ({:.0})", air, hurt));
}
