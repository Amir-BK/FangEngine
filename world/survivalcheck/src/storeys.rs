// A house of one's own with more than its first floor (worldlib's storeys.rs, survive_raise.rs, cellways.rs): what stairs and roofs cost; the
// stairs walked up and down; an upper floor, its walls, the stairs and a roof planned and put up with the keys; where they may not go; what
// comes down when what holds it up is gone, with nothing lost or made; when one is indoors there and out of the rain; that zombies come up
// the stairs, and beat down the walls under somebody they cannot reach; and all of it kept in the text of a base.

use fang::batch::Batch;
use fang::host::{BUTTON_LEFT, BUTTON_RIGHT, KEY_E, KEY_T, KEY_UP};
use fang::math::{atan2, cos, sin};
use survival::blast;
use survival::building::{self, SIDE};
use survival::foe;
use survival::framing::{self, DECK, DOORWAY, FLIGHT, FLOOR, HIGH, HUNG, OPEN, ROOF, STOREY, WALL};
use survival::item::{self, ItemId};
use survival::needs::Needs;
use survival::senses::Mind;
use worldlib::blocks::{Built, WEST};
use worldlib::character::Boom;
use worldlib::game::Game;
use worldlib::survive::EventKind;

use crate::cabin::{boom, calm, counts, door, field, give, hut, look, piece, set_door, start};
use crate::harness::{frame, input, seen, survival, survival_mut, Check};

pub(crate) fn stand_at(g: &mut Game, x: f64, y: f64, z: f64, fx: f64, fy: f64) {
    let yaw = atan2(-fx as f32, -fy as f32);
    g.ch.place(x, y, yaw);
    g.ch.z = g.world.stand(x, y, z);
    g.boom = Boom::new(yaw);
    calm(g, 0, 0, 0.0, 3);
}

pub(crate) fn up(g: &Game, kind: u8, stage: u8, x: f64, y: f64, across: bool, z: f64) -> Built {
    let mut b = piece(g, kind, stage, x, y, across, z);
    b.foot = z;
    b.over = true;
    b
}

// A house of five tiles by three about (x, y) with two storeys, a flat roof, and stairs along its south side, up to the west: its first
// floor's height. The door is in the east wall. How many pieces stand, and did all fit?
pub(crate) fn house(g: &mut Game, x: f64, y: f64, stage: u8) -> (f64, usize, bool) {
    g.world.blocks.clear();
    let mut high = -1.0e9f64;
    for n in 0..99 {
        high = high.max(g.world.footing(x - 100.0 + 20.0 * ((n % 11) as f64), y - 80.0 + 20.0 * ((n / 11) as f64)));
    }
    let z = high + framing::RAISED;
    let mut all = Vec::new();
    for i in -2..3 {
        for j in -1..2 {
            let p = (x + SIDE * (i as f64), y + SIDE * (j as f64));
            all.push(piece(g, FLOOR, 1, p.0, p.1, false, z - DECK));
            if j != -1 || (i != 0 && i != -1) {
                all.push(up(g, FLOOR, 1, p.0, p.1, false, z + HIGH));
            }
            all.push(up(g, FLOOR, 1, p.0, p.1, false, z + HIGH + STOREY));
        }
    }
    for k in 0..2 {
        let lz = z + STOREY * (k as f64);
        let wall = |g: &Game, kind: u8, stage: u8, px: f64, py: f64, across: bool| if k == 0 { piece(g, kind, stage, px, py, across, lz) } else { up(g, kind, stage, px, py, across, lz) };
        for i in -2..3 {
            for side in [-60.0, 60.0] {
                all.push(wall(g, WALL, stage, x + SIDE * (i as f64), y + side, false));
            }
        }
        for j in -1..2 {
            all.push(wall(g, WALL, stage, x - 100.0, y + SIDE * (j as f64), true));
            let (kind, of) = if j == 0 && k == 0 { (DOORWAY, HUNG) } else { (WALL, stage) };
            all.push(wall(g, kind, of, x + 100.0, y + SIDE * (j as f64), true));
        }
    }
    let mut b = up(g, FLIGHT, 1, x, y - SIDE, false, z);
    b.turn = WEST;
    all.push(b);
    all.push(worldlib::storeys::other_half(&b));
    let mut good = true;
    for b in all.iter() {
        good = g.world.blocks.add(*b) && good;
    }
    g.world.blocks.settle();
    (z, g.world.blocks.list.len(), good && g.world.unborne().is_empty())
}

fn rules(c: &mut Check) {
    let of = |kind: u8, id: ItemId| -> u16 { (0..framing::stages(kind)).map(|n| framing::stage(kind, n).parts.iter().filter(|p| p.item == id).map(|p| p.count).sum::<u16>()).sum() };
    c.line(of(FLIGHT, item::WOOD) * 2 == 4 && of(FLIGHT, item::NAILS) * 2 == 8 && of(ROOF, item::WOOD) == 3 && of(ROOF, item::SCRAP) == 2, "stairs take 4 wood and 8 nails, a panel of the roof 3 wood, and 2 scrap for its metal");
}

fn climbing(c: &mut Check, g: &mut Game, x: f64, y: f64) {
    let (z, n, good) = house(g, x, y, 2);
    c.line(good, &format!("a house of two storeys stands, {} pieces, and all of it is held up", n));
    stand_at(g, x + 45.0, y - SIDE, z, -1.0, 0.0);
    let from = g.ch.z;
    let mut most = 0.0f64;
    let mut last = g.ch.z;
    for _n in 0..240 {
        calm(g, KEY_UP, 0, 0.0, 1);
        most = most.max((g.ch.z - last).abs());
        last = g.ch.z;
        if g.ch.x < x - 70.0 {
            break;
        }
    }
    let top = g.ch.z;
    c.line((from - z).abs() < 1.0 && (top - z - STOREY).abs() < 1.0 && most < 8.0, &format!("the stairs are walked up from floor to floor, without a jolt ({:.0} up, {:.1} at most in a frame)", top - from, most));
    stand_at(g, x - 70.0, y - SIDE, z + STOREY, 1.0, 0.0);
    for _n in 0..240 {
        calm(g, KEY_UP, 0, 0.0, 1);
        if g.ch.x > x + 40.0 {
            break;
        }
    }
    c.line((g.ch.z - z).abs() < 1.0 && g.ch.x > x + 38.0, &format!("and down again ({:.0} over the floor)", g.ch.z - z));
    // no further than the walls up there, whichever way one runs
    let mut out = 0;
    for k in 0..8 {
        let a = (k as f32) * 0.785;
        stand_at(g, x + 60.0, y + 20.0, z + STOREY, cos(a) as f64, sin(a) as f64);
        calm(g, KEY_UP, 0, 0.0, 150);
        out += ((g.ch.x - x).abs() > 100.0 || (g.ch.y - y).abs() > 60.0 || g.ch.z < z - 1.0) as i32;
    }
    c.line(out == 0, "the walls upstairs stop who runs against them");
}

// Plans what is chosen where the figure looks, brings what it takes and hammers it together.
fn put_up(g: &mut Game, kind: u8, tilt: f32) -> Option<Built> {
    survival_mut(g).raise_begin(kind);
    calm(g, 0, 0, tilt, 12);
    let spot = survival(g).building.spot?;
    if !spot.why.is_empty() {
        println!("      {} at tilt {:.2}: {}", framing::told_name(spot.block.kind), tilt, spot.why);
    }
    calm(g, 0, BUTTON_LEFT, tilt, 1);
    calm(g, KEY_T, 0, tilt, 1);
    calm(g, 0, 0, tilt, 4);
    calm(g, KEY_E, 0, tilt, 500);
    calm(g, 0, 0, tilt, 2);
    let b = spot.block;
    g.world.blocks.at(b.x, b.y, b.z).map(|i| g.world.blocks.list[i])
}

fn by_hand(c: &mut Check, x: f64, y: f64) {
    let mut g = start();
    // (four tiles in a row: one before them, two of them, and one where they come up)
    let (z, _, _) = house(&mut g, x, y, 2);
    while let Some(i) = g.world.blocks.list.iter().position(|b| b.flight() || b.z > z + 1.0) {
        let _ = g.world.blocks.remove(i);
    }
    give(&mut g, 40, 90, 6, 0);
    let before = counts(&g);
    // stairs from the door to the west
    stand_at(&mut g, x + 80.0, y, z, -1.0, 0.0);
    let low = put_up(&mut g, FLIGHT, 0.45);
    let halves = g.world.blocks.list.iter().filter(|b| b.flight()).count();
    let even = counts(&g) == before;
    let end = low.map(|b| g.world.landing(&b));
    let laid = end.map_or(false, |o| g.world.blocks.at(o.x, o.y, o.z).is_some());
    c.line(laid && g.world.blocks.plans.is_empty(), "with them, from their foot, the tile that one comes up on");
    if let Some(o) = end {
        // (up at a walk, and a stop on the tile)
        stand_at(&mut g, x + 80.0, y, z, -1.0, 0.0);
        for _n in 0..400 {
            if (g.ch.x - o.x).abs() < 20.0 {
                break;
            }
            calm(&mut g, KEY_UP, 0, 0.0, 1);
        }
        calm(&mut g, 0, 0, 0.0, 30);
        println!("      stopped {:.0} from the middle of the tile", (g.ch.x - o.x).abs());
        c.line((g.ch.z - z - STOREY).abs() < 1.0, &format!("and one stands on it ({:.0} up)", g.ch.z - z));
        let _ = g.world.blocks.at(o.x, o.y, o.z).map(|i| g.world.blocks.remove(i));
        give(&mut g, 3, 6, 0, 0);
    }
    c.line(low.map_or(false, |b| (b.z - z).abs() < 1.0 && b.turn == WEST) && halves == 2 && even, &format!("stairs are planned the way one looks, both halves, and put up ({} halves)", halves));
    survival_mut(&mut g).raise_begin(FLIGHT);
    let told = survival(&g).raise_line().0;
    c.line(told.starts_with("Stairs: 4 wood, 8 nails"), &format!("what is told of them is what both halves cost ({})", told));
    survival_mut(&mut g).building.on = false;
    // and taken down from their foot, the upper half first
    stand_at(&mut g, x + 80.0, y, z, -1.0, 0.0);
    let seen = look(&mut g, 0.3);
    survival_mut(&mut g).raise_begin(WALL);
    for _n in 0..2 {
        calm(&mut g, 0, 0, 0.3, 3);
        calm(&mut g, 0, BUTTON_RIGHT, 0.3, 80);
    }
    survival_mut(&mut g).building.on = false;
    let halves = g.world.blocks.list.iter().filter(|b| b.flight()).count();
    c.line(seen && halves == 0 && counts(&g) == before, &format!("stairs are taken down from their foot, and all of it comes back ({} halves left)", halves));
    while let Some(i) = g.world.blocks.list.iter().position(|b| b.flight()) {
        let _ = g.world.blocks.remove(i);
    }
    // a floor on the walls that are looked up at
    let _ = hut(&mut g, x, y, 2, HUNG, 0);
    let z = door(&g).z;
    let before = counts(&g);
    stand_at(&mut g, x, y, z, 0.0, 1.0);
    let mut laid = None;
    for n in 0..6 {
        let tilt = -0.23 - 0.05 * (n as f32);
        survival_mut(&mut g).raise_begin(FLOOR);
        calm(&mut g, 0, 0, tilt, 12);
        println!("      tilt {:.2}: {:?}", tilt, survival(&g).building.spot.map(|s| (s.block.x - x, s.block.y - y, s.block.z - z, s.why)));
        if survival(&g).building.spot.map_or(false, |s| s.why.is_empty() && s.block.z > z + 1.0) {
            laid = put_up(&mut g, FLOOR, tilt);
            break;
        }
    }
    c.line(laid.map_or(false, |b| (b.z - z - HIGH).abs() < 1.0 && b.over) && counts(&g) == before, &format!("a floor is laid on the walls one looks up at ({:?})", laid.map(|b| (b.x - x, b.y - y, b.z - z))));
    // from up there: the next tile, and a wall on the edge
    let at = laid.map_or((x, y), |b| (b.x, b.y));
    stand_at(&mut g, at.0, at.1, z + STOREY, 0.0, -1.0);
    let high = (g.ch.z - z - STOREY).abs() < 1.0;
    let next = put_up(&mut g, FLOOR, 0.6);
    c.line(high && next.map_or(false, |b| (b.z - z - HIGH).abs() < 1.0), &format!("and from there the next one ({:?})", next.map(|b| (b.x - x, b.y - y, b.z - z))));
    stand_at(&mut g, at.0, at.1, z + STOREY, 0.0, 1.0);
    let wall = put_up(&mut g, WALL, 0.5);
    c.line(wall.map_or(false, |b| (b.z - z - STOREY).abs() < 1.0) && counts(&g) == before, &format!("a wall goes up on the upper floor ({:?})", wall.map(|b| (b.x - x, b.y - y, b.z - z))));
    // what is taken down from under them brings them down, and gives back what it cost itself
    let falls = {
        let mut h = start();
        let ground = h.world.footing(x, y) + framing::RAISED;
        let f = piece(&h, FLOOR, 1, x, y, false, ground - DECK);
        let w = piece(&h, WALL, 1, x, y + 20.0, false, ground);
        let r = up(&h, FLOOR, 1, x, y, false, ground + HIGH);
        for b in [f, w, r] {
            h.world.blocks.add(b);
        }
        stand_at(&mut h, x, y - 40.0, ground, 0.0, 1.0);
        let seen = look(&mut h, 0.1);
        let had = counts(&h);
        let wood = survival(&h).bag.count(item::WOOD);
        survival_mut(&mut h).raise_begin(WALL);
        calm(&mut h, 0, 0, 0.1, 3);
        calm(&mut h, 0, BUTTON_RIGHT, 0.1, 200);
        let (has, s) = (counts(&h), survival(&h));
        let lost: Vec<u8> = s.raise.lost.iter().map(|b| framing::kind_of(b.kind)).collect();
        println!("      seen {}, {} pieces, told {:?}, {} wood back, lost {:?}, {:?} of {:?}", seen, h.world.blocks.list.len(), s.fort.notice, s.bag.count(item::WOOD) - wood, lost, has, had);
        seen && h.world.blocks.list.len() == 1 && s.fort.notice.is_empty() && s.bag.count(item::WOOD) > wood && lost == [FLOOR] && (0..4).all(|k| has[k] <= had[k])
    };
    c.line(falls, "a wall taken down by hand comes back whole, and what rested on it falls, without a word; nothing is made of it");
    // a pitched roof
    let _ = hut(&mut g, x, y, 2, HUNG, 0);
    let before = counts(&g);
    stand_at(&mut g, x, y, z, 0.0, 1.0);
    let mut roof = None;
    for n in 0..6 {
        roof = put_up(&mut g, ROOF, -0.23 - 0.05 * (n as f32));
        if roof.is_some() {
            break;
        }
    }
    c.line(roof.map_or(false, |b| (b.z - z - HIGH).abs() < 1.0) && counts(&g) == before, &format!("and a panel of a pitched roof ({:?})", roof.map(|b| (b.x - x, b.y - y, b.z - z))));
}

fn refused(c: &mut Check, g: &mut Game, x: f64, y: f64) {
    let _ = hut(g, x, y, 2, HUNG, 0);
    let z = door(g).z;
    let row = |g: &mut Game, far: i32| -> bool {
        // a row of floors out from the east wall: how far does it go?
        let b = up(g, FLOOR, 1, x + 40.0 + SIDE * (far as f64), y, false, z + HIGH);
        let good = g.world.storeys_against(&b).is_empty();
        if good {
            g.world.blocks.add(b);
        }
        good
    };
    let reach: Vec<bool> = (0..5).map(|k| row(g, k)).collect();
    c.line(reach == vec![true, true, true, true, false] || reach == vec![true, true, true, false, false], &format!("a floor goes only so far out from a wall ({:?})", reach));
    let lone = up(g, WALL, 1, x - 20.0, y, true, z + STOREY);
    let floating = up(g, FLOOR, 1, x + 400.0, y, false, z + HIGH);
    let (one, two) = (g.world.storeys_against(&lone), g.world.storeys_against(&floating));
    c.line(!one.is_empty() && !two.is_empty(), &format!("no wall upstairs without a floor, no floor in the air (\"{}\", \"{}\")", one, two));
    let (z, _, _) = house(g, x, y, 2);
    let lid = up(g, FLOOR, 1, x, y - SIDE, false, z + HIGH);
    let across = piece(g, WALL, 1, x + 20.0, y - SIDE, true, z);
    let (one, two) = (g.world.storeys_against(&lid), g.world.storeys_against(&across));
    c.line(!one.is_empty() && !two.is_empty(), &format!("nor a floor over stairs, nor a wall at their foot (\"{}\", \"{}\")", one, two));
    // stairs along a row of four tiles, whose top is over the last one, and a tile farther on, where it is out of the house
    g.world.blocks.clear();
    for i in -2..2 {
        let b = piece(g, FLOOR, 1, x + SIDE * (i as f64), y, false, z - DECK);
        g.world.blocks.add(b);
    }
    let one = piece(g, FLIGHT, 1, x, y, false, z);
    let stairs = |far: f64| {
        let mut b = one;
        b.x = x - far;
        b.foot = z;
        b.turn = WEST;
        b
    };
    let (good, out) = (g.world.storeys_against(&stairs(0.0)), g.world.storeys_against(&stairs(SIDE)));
    c.line(good.is_empty() && !out.is_empty(), &format!("nor stairs that come up out of the house (\"{}\", \"{}\")", good, out));
    let mut tall = up(g, WALL, 1, x, y + 60.0, false, z + STOREY * 6.0);
    tall.foot = tall.z;
    c.line(!g.world.storeys_against(&tall).is_empty(), "nor anything too high up");
}

fn falling(c: &mut Check, g: &mut Game, x: f64, y: f64) {
    let (z, n, _) = house(g, x, y, 2);
    survival_mut(g).loot.ground.clear();
    stand_at(g, x + 60.0, y + 20.0, z + STOREY, -1.0, 0.0);
    let before = counts(g);
    // the walls of the first floor go, one after the other
    let mut went = 0;
    let mut floating = 0;
    let mut left = n;
    let mut made = 0;
    for _k in 0..40 {
        let i = match g.world.blocks.list.iter().position(|b| framing::upright(framing::kind_of(b.kind)) && (b.z - z).abs() < 1.0) {
            Some(i) => i,
            None => break,
        };
        let s = g.survival.as_mut().unwrap();
        let _ = s.wear_frame(&mut g.world, i, 5.0, false);
        calm(g, 0, 0, 0.0, 2);
        went += 1;
        floating += g.world.unborne().len();
        left = g.world.blocks.list.len();
        let now = counts(g);
        made += (0..4).filter(|k| now[*k] > before[*k]).count();
    }
    calm(g, 0, 0, 0.0, 120);
    let floors = g.world.blocks.list.iter().filter(|b| b.over && b.foot > b.z - 0.5 && !b.flight()).count();
    println!("      {:?} of {:?} is still there", counts(g), before);
    c.line(went >= 10 && floating == 0 && floors == 0 && made == 0, &format!("with the walls under it the upper storey comes down, and leaves no more than it was made of ({} of {} pieces stand)", left, n));
    c.line(g.ch.z < z + 30.0, &format!("and who stood on it is on the ground ({:.0} over the floor)", g.ch.z - z));
}

fn within(c: &mut Check, g: &mut Game, x: f64, y: f64) {
    let (z, _, _) = house(g, x, y, 2);
    let at = |g: &Game, k: f64| g.world.indoors(x + 60.0, y, z + STOREY * k + 20.0);
    let both = at(g, 0.0) && at(g, 1.0);
    let out = g.world.indoors(x + 160.0, y, z + 20.0);
    c.line(both && !out, "with a roof and walls all round one is indoors, on both floors");
    stand_at(g, x + 60.0, y, z, -1.0, 0.0);
    c.line(survival(g).player.indoors, "and the game takes it so");
    let find = |g: &Game, kind: u8, bz: f64| g.world.blocks.list.iter().position(|b| framing::kind_of(b.kind) == kind && (b.z - bz).abs() < 1.0);
    if let Some(i) = find(g, WALL, z + STOREY) {
        let b = g.world.blocks.list[i];
        g.world.blocks.become_kind(i, framing::code(WALL, 1), b.turn, 1.0);
        g.world.blocks.settle();
    }
    let studs = !at(g, 0.0) && !at(g, 1.0) && g.world.sheltered(x + 60.0, y, z + 20.0);
    c.line(studs, "with bare studs in one wall upstairs one is not, on either floor, but it does not rain in");
    let (z, _, _) = house(g, x, y, 2);
    let i = g.world.blocks.list.iter().position(|b| framing::kind_of(b.kind) == FLOOR && (b.z - z - HIGH - STOREY).abs() < 1.0 && b.x == x + 80.0 && b.y == y + 40.0);
    let _ = i.map(|i| g.world.blocks.remove(i));
    g.world.blocks.settle();
    c.line(i.is_some() && !g.world.indoors(x + 60.0, y, z + 20.0) && !g.world.sheltered(x + 80.0, y + 40.0, z + STOREY + 20.0) && g.world.sheltered(x + 40.0, y, z + STOREY + 20.0), "nor with a hole in the roof, and it rains in there only");
    // a hut with a pitched roof
    let _ = hut(g, x, y, 2, HUNG, 0);
    let z = door(g).z;
    let bare = g.world.sheltered(x, y, z + 20.0);
    for i in -1..2 {
        for j in -1..2 {
            let b = up(g, ROOF, 1, x + SIDE * (i as f64), y + SIDE * (j as f64), false, z + HIGH);
            g.world.blocks.add(b);
        }
    }
    g.world.blocks.settle();
    let (mid, rim) = (g.world.stand(x, y, 1.0e6), g.world.stand(x, y + 58.0, 1.0e6));
    c.line(!bare && mid > rim + 8.0 && g.world.sheltered(x, y, z + 20.0) && g.world.indoors(x, y, z + 20.0), &format!("a pitched roof rises to its middle by itself ({:.0} over its edge), and under it one is indoors, with a window as in any house", mid - rim));
    let mut out = Batch::new();
    g.world.blocks.list.iter().for_each(|b| worldlib::frames::draw_ghost(b, g.ox, g.oy, &mut out));
    c.line(out.triangle_count() > 500, &format!("and all of it is drawn ({} triangles)", out.triangle_count()));
}

// One after somebody who stands at `at`: how long until it is there or the one it is after has come down, and with how many blows?
fn after(g: &mut Game, who: foe::FoeKind, at: [f64; 3], from: (f64, f64), most: f64, told: bool) -> (Option<f64>, u32) {
    stand_at(g, at[0], at[1], at[2], 1.0, 0.0);
    let (fx, fy) = (at[0] + from.0, at[1] + from.1);
    let z = g.world.footing(fx, fy);
    survival_mut(g).foes.spawn(who, fx, fy, z, 0.0, Mind::Hunt, true);
    let mut blows = 0;
    // (on a slope one stands lower than who is a step further up)
    let level = if g.world.blocks.flight_at(g.ch.x, g.ch.y, g.ch.z).is_some() { 40.0 } else { 12.0 };
    for n in 0..(most * 60.0) as u32 {
        let s = survival_mut(g);
        s.needs = Needs::new();
        s.foes.list.truncate(1);
        for f in s.foes.list.iter_mut() {
            f.hunt = 60.0;
            f.mind = Mind::Hunt;
        }
        frame(g, &input(0, 0));
        blows += seen(g, EventKind::Chop);
        if told && n % 120 == 0 {
            if let Some(f) = survival(g).foes.list.first() {
                println!("        {:.0} s: {:.0} {:.0} {:.0}", (n as f64) / 60.0, f.x - at[0], f.y - at[1], f.z - at[2]);
            }
        }
        if survival(g).foes.list.iter().any(|f| (f.x - g.ch.x) * (f.x - g.ch.x) + (f.y - g.ch.y) * (f.y - g.ch.y) < 2500.0 && (f.z - g.ch.z).abs() < level) {
            return (Some((n as f64) / 60.0), blows);
        }
    }
    (None, blows)
}

fn hunted(c: &mut Check, g: &mut Game, x: f64, y: f64) {
    let mut good = true;
    let mut told = String::new();
    for who in [foe::WALKER, foe::FERAL, foe::BRUTE] {
        for from in [(200.0, 0.0), (-220.0, 30.0), (20.0, -240.0)] {
            let (z, _, _) = house(g, x, y, 2);
            set_door(g, HUNG, OPEN);
            let (t, blows) = after(g, who, [x + 60.0, y + 20.0, z + STOREY], from, 60.0, false);
            good = good && t.is_some() && blows == 0;
            told.push_str(&format!(" {:.0}{}", t.unwrap_or(-1.0), if blows > 0 { "!" } else { "" }));
        }
    }
    c.line(good, &format!("in at the door and up the stairs they come, and break nothing (s:{})", told));
    // from all round, each a little beside the last: none cuts the corner at the head of the stairs and steps back on to them for good
    let (mut there, mut longest) = (0, 0.0f64);
    for n in 0..24 {
        let a = (n as f32) * 0.2618;
        let (z, _, _) = house(g, x, y, 2);
        set_door(g, HUNG, OPEN);
        let far = 150.0 + 7.0 * (n as f64);
        let (t, _) = after(g, foe::WALKER, [x + 60.0, y + 20.0, z + STOREY], (far * cos(a) as f64, far * sin(a) as f64), 40.0, false);
        there += t.is_some() as i32;
        longest = longest.max(t.unwrap_or(99.0));
    }
    c.line(there == 24, &format!("of 24 from all round {} get up there, the last after {:.0} s", there, longest));
    // on the stairs, at two heights
    let mut told = String::new();
    let mut good = true;
    for (k, step) in [(0, 20.0), (1, -20.0)] {
        for from in [(200.0, 0.0), (-220.0, 30.0)] {
            let (z, _, _) = house(g, x, y, 2);
            set_door(g, HUNG, OPEN);
            let (t, blows) = after(g, foe::WALKER, [x + step, y - SIDE, z + framing::RISE * (k as f64 + 0.5)], from, 40.0, false);
            good = good && t.is_some() && blows == 0;
            told.push_str(&format!(" {:.0}{}", t.unwrap_or(-1.0), if blows > 0 { "!" } else { "" }));
        }
    }
    c.line(good, &format!("and to one who stands on the stairs (s:{})", told));
    // and down again after one who has gone
    let (z, _, _) = house(g, x, y, 2);
    set_door(g, HUNG, OPEN);
    stand_at(g, x + 60.0, y + 20.0, z, 1.0, 0.0);
    survival_mut(g).foes.spawn(foe::WALKER, x - 60.0, y + 20.0, z + STOREY, 0.0, Mind::Hunt, true);
    let mut t = -1.0;
    for n in 0..2400 {
        let s = survival_mut(g);
        s.needs = Needs::new();
        s.foes.list.truncate(1);
        for f in s.foes.list.iter_mut() {
            f.hunt = 60.0;
            f.mind = Mind::Hunt;
        }
        frame(g, &input(0, 0));
        if survival(g).foes.list.iter().any(|f| (f.x - g.ch.x) * (f.x - g.ch.x) + (f.y - g.ch.y) * (f.y - g.ch.y) < 2500.0 && (f.z - g.ch.z).abs() < 12.0) {
            t = (n as f64) / 60.0;
            break;
        }
    }
    c.line(t >= 0.0, &format!("and down them again ({:.0} s)", t));
    // all shut: the door first, then up
    let (z, n, _) = house(g, x, y, 2);
    let (t, blows) = after(g, foe::WALKER, [x + 60.0, y + 20.0, z + STOREY], (200.0, 0.0), 150.0, false);
    c.line(t.map_or(false, |t| t > 10.0) && blows > 3 && g.world.blocks.list.len() + 3 > n, &format!("a shut door has to be beaten in first ({:.0} s, {} blows)", t.unwrap_or(-1.0), blows));
    // no stairs: what holds the floor up
    let (z, n, _) = house(g, x, y, 2);
    set_door(g, HUNG, OPEN);
    while let Some(i) = g.world.blocks.list.iter().position(|b| b.flight()) {
        let _ = g.world.blocks.remove(i);
    }
    let (t, blows) = after(g, foe::BRUTE, [x + 60.0, y + 20.0, z + STOREY], (200.0, 0.0), 400.0, false);
    println!("      {} of {} pieces stand", g.world.blocks.list.len(), n - 2);
    c.line(t.is_some() && blows > 10, &format!("without stairs they beat down the walls under one, until it all comes down ({:.0} s, {} blows)", t.unwrap_or(-1.0), blows));
}

// With the back to a window upstairs the camera stays in the room, though the window has no glass.
fn seen_from(c: &mut Check, x: f64, y: f64) {
    let mut g = start();
    let (z, _, _) = house(&mut g, x, y, 2);
    let mut windows = 0;
    let mut out = 0;
    for i in 0..g.world.blocks.list.len() {
        let b = g.world.blocks.list[i];
        if framing::kind_of(b.kind) != WALL || b.z < z + STOREY - 1.0 {
            continue;
        }
        // (each wall in turn is one with a window)
        g.world.blocks.list[i].kind = framing::code(framing::WINDOW, 1);
        windows += 1;
        // (in from it, towards the middle of the house)
        let (dx, dy) = if b.ux.abs() > 0.5 { (0.0, (y - b.y).signum()) } else { ((x - b.x).signum(), 0.0) };
        for far in [16.0, 26.0, 40.0] {
            stand_at(&mut g, b.x + dx * far, b.y + dy * far, z + STOREY, dx, dy);
            calm(&mut g, 0, 0, -0.1, 40);
            let in_from = (g.cam.x - b.x) * dx + (g.cam.y - b.y) * dy;
            out += (in_from < 0.0) as i32;
        }
        g.world.blocks.list[i].kind = b.kind;
    }
    c.line(windows > 0 && out == 0, &format!("with one's back to a window upstairs the camera stays in ({} windows, {} times out)", windows, out));
}

// Fire at the foot of one wall takes all of it, both floors, the stairs and the roof, and nothing hangs in the air while it does.
fn ablaze(c: &mut Check, x: f64, y: f64) {
    let mut g = start();
    let (z, n, _) = house(&mut g, x, y, 2);
    let away = [x + 460.0, y, g.world.footing(x + 460.0, y)];
    let s = g.survival.as_mut().unwrap();
    s.warm(&g.world, [x - 40.0, y - 60.0, z + 2.0], 20.0, 10.0);
    let (mut hangs, mut upstairs, mut gone) = (0, false, 0);
    let (mut before, mut alone): (Vec<(f64, f64)>, usize) = (Vec::new(), 0);
    for t in 0..240 {
        stand_at(&mut g, away[0], away[1], away[2], -1.0, 0.0);
        survival_mut(&mut g).blaze.held = Some(([0.0, 0.0], 0.0)); // no wind, no rain
        calm(&mut g, 0, 0, 0.0, 60);
        hangs = hangs.max(g.world.unborne().len());
        upstairs = upstairs || survival(&g).blaze.parts.iter().any(|p| p.alight() && p.at[2] > z + STOREY - 1.0);
        // flames where a piece was that has come down: for no longer than they take to the ground
        let high: Vec<(f64, f64)> = survival(&g).blaze.parts.iter().filter(|p| p.alight() && p.at[2] > z + 12.0 && !g.world.blocks.stands_at(p.at)).map(|p| (p.at[0], p.at[1])).collect();
        alone += high.iter().filter(|q| before.contains(q)).count();
        before = high;
        if g.world.blocks.list.is_empty() {
            gone = t + 1;
            break;
        }
    }
    c.line(gone > 20 && upstairs && hangs == 0, &format!("fire at one wall takes the whole house of {} pieces in {} s, upstairs too, and never leaves one in the air ({} left, {} hung)", n, gone, g.world.blocks.list.len(), hangs));
    c.line(alone == 0, &format!("nor its flames ({})", alone));
}

// Whoever plans a roof from before the house gets it over the house first, from wherever and wherever he looks.
fn roof_first(c: &mut Check, x: f64, y: f64) {
    let (mut beside, mut all) = (0, 0);
    for k in 0..12 {
        let mut g = start();
        let _ = hut(&mut g, x, y, 2, HUNG, 0);
        let z = door(&g).z;
        let a = (k as f32) * 0.5236;
        let (ux, uy) = (cos(a) as f64, sin(a) as f64);
        let level = g.world.footing(x + ux * 118.0, y + uy * 118.0);
        stand_at(&mut g, x + ux * 118.0, y + uy * 118.0, level, -ux, -uy);
        survival_mut(&mut g).raise_begin(ROOF);
        for n in 0..4 {
            let tilt = 0.12 - 0.08 * (n as f32);
            calm(&mut g, 0, 0, tilt, 6);
            let spot = match survival(&g).building.spot {
                Some(s) if s.why.is_empty() => s.block,
                _ => continue,
            };
            all += 1;
            beside += ((spot.x - x).abs() > 41.0 || (spot.y - y).abs() > 41.0 || (spot.z - z - HIGH).abs() > 1.0) as i32;
            calm(&mut g, 0, BUTTON_LEFT, tilt, 1);
            calm(&mut g, 0, 0, tilt, 2);
        }
    }
    c.line(all > 30 && beside == 0, &format!("a roof is planned over the house first, not beside it ({} of {} beside)", beside, all));
}

// The stairs and the roof under a trunk, a grenade and an aeroplane: a trunk lies on their slope, both halves of the stairs take the same of a
// grenade on the floor beside them, and an aeroplane goes on through them.
fn struck(c: &mut Check, x: f64, y: f64) {
    let mut g = start();
    let (z, _, _) = house(&mut g, x, y, 2);
    let mut b = up(&g, FLIGHT, 1, x, y - SIDE, false, z);
    b.turn = WEST;
    let mut off = 0.0f64;
    let alone = |g: &mut Game, list: &[Built]| {
        g.world.blocks.clear();
        list.iter().for_each(|b| {
            let _ = g.world.blocks.add(*b);
        });
    };
    alone(&mut g, &[b, worldlib::storeys::other_half(&b)]);
    // (up to the west: from the foot of the lower half to the head of the upper one)
    for n in 0..15 {
        let far = 2.0 + 5.0 * (n as f64);
        let lies = g.world.blocks.ledge(x + SIDE * 0.5 - far, y - SIDE, 1.0e9, 1.0).unwrap_or(-1.0e9);
        off = off.max((lies - z - far * framing::RISE / SIDE).abs());
    }
    c.line(off < 1.0, &format!("a trunk lies on the slope of the stairs, {:.1} off it at most", off));
    let grenade = blast::def(blast::GRENADE);
    let d = building::def(b.kind);
    let full = blast::strength(d.stuff) * d.size;
    let mut far = 4.0;
    while far < grenade.reach && blast::rounds(&grenade, far) / full > 0.5 {
        far += 1.0;
    }
    let mut left = [0.0; 2];
    for k in 0..2 {
        let list = [b, worldlib::storeys::other_half(&b)];
        alone(&mut g, &list);
        let at = list[k].world(0.0, SIDE * 0.5 + far);
        boom(&mut g, blast::GRENADE, [at.0, at.1, z + 3.0]);
        left[k] = g.world.blocks.list.iter().find(|o| o.z == list[k].z).map_or(0.0, |o| o.left);
    }
    c.line(left[0] > 0.3 && left[0] < 0.9 && (left[0] - left[1]).abs() < 0.01, &format!("a grenade on the floor takes the same of both halves of the stairs beside it ({:.2} and {:.2} left)", left[0], left[1]));
    let mut g = start();
    stand_at(&mut g, x + 500.0, y, z, -1.0, 0.0);
    let (_, n, _) = house(&mut g, x, y, 2);
    let _ = g.dive_word(&format!("{} {} 0 2.2 42 13", x, y + 60.0));
    let (mut before, mut ups, mut stairs) = (0, 0, 2);
    let mut hangs = 0;
    for _n in 0..400 {
        survival_mut(&mut g).dead = false;
        // (what the blast itself takes does not count)
        let stood = (n - g.world.blocks.list.len(), g.world.blocks.list.iter().filter(|b| b.flight()).count());
        if ups == 0 {
            before = stood.0;
            stairs = stood.1;
        }
        calm(&mut g, 0, 0, 0.0, 1);
        ups += seen(&g, EventKind::Explodes);
        hangs = hangs.max(g.world.unborne().len());
    }
    let went = g.flight.as_ref().and_then(|f| f.ploughs[0]).map_or(0.0, |p| p.went);
    c.line(before >= 3 && stairs == 0 && ups == 1 && went > 4.0 && hangs == 0, &format!("an aeroplane goes in through a wall and the stairs behind it: {} pieces before it goes up, {:.1} m on ({} of the stairs left, {} hung)", before, went, stairs, hangs));
}

// Whatever is pressed, on both floors, with every kind of piece: nothing is lost or made, nothing is in another, and nothing hangs in the air.
fn muddle(c: &mut Check, x: f64, y: f64) {
    let mut g = start();
    let (z, _, _) = house(&mut g, x, y, 2);
    while let Some(i) = g.world.blocks.list.iter().position(|b| b.flight() || (b.z > z + 1.0 && (b.x < x + 30.0 || (b.y - y).abs() < 1.0 || b.z > z + STOREY + 1.0))) {
        let _ = g.world.blocks.remove(i);
    }
    g.world.blocks.settle();
    let mut seed = 90125u32;
    let mut next = |n: u32| -> u32 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 12) % n
    };
    give(&mut g, 60, 120, 8, 2);
    stand_at(&mut g, x + 80.0, y, z, -1.0, 0.0);
    let _ = put_up(&mut g, FLIGHT, 0.45);
    let before = counts(&g);
    let (mut wrong, mut bad, mut hung) = (0, 0, 0);
    let mut stood = [0; framing::KINDS as usize];
    let mut tilt = 0.2;
    for _round in 0..1200 {
        if next(6) == 0 {
            let a = (next(63) as f32) * 0.1;
            let level = if next(2) == 0 { z } else { z + STOREY };
            stand_at(&mut g, x - 90.0 + next(180) as f64, y - 50.0 + next(100) as f64, level, cos(a) as f64, sin(a) as f64);
        }
        if next(3) == 0 {
            tilt = -0.45 + 0.1 * (next(12) as f32);
        }
        let hold = [2, 10, 90, 220][next(4) as usize];
        // (stairs find their four tiles seldom by chance)
        if next(12) == 0 {
            stand_at(&mut g, x + 80.0, y, z, -1.0, 0.0);
            tilt = 0.45;
            survival_mut(&mut g).raise_begin(FLIGHT);
            calm(&mut g, 0, 0, tilt, 8);
            calm(&mut g, 0, BUTTON_LEFT, tilt, 1);
            calm(&mut g, KEY_T, 0, tilt, 1);
            calm(&mut g, 0, 0, tilt, 2);
            calm(&mut g, KEY_E, 0, tilt, hold);
        }
        match next(9) {
            0 => calm(&mut g, KEY_T, 0, tilt, 1),
            1 | 2 | 3 => {
                let kind = [FLIGHT, FLOOR, ROOF, WALL, DOORWAY][next(5) as usize];
                survival_mut(&mut g).raise_begin(kind);
                calm(&mut g, 0, 0, tilt, 8);
                calm(&mut g, 0, BUTTON_LEFT, tilt, 1);
            }
            4 | 5 | 6 => {
                if survival(&g).building.on {
                    calm(&mut g, KEY_T, 0, tilt, 1);
                    calm(&mut g, 0, 0, tilt, 2);
                }
                calm(&mut g, KEY_E, 0, tilt, hold)
            }
            7 => calm(&mut g, 0, BUTTON_RIGHT, tilt, hold),
            _ => calm(&mut g, KEY_UP, 0, tilt, 10),
        }
        calm(&mut g, 0, 0, tilt, 2);
        wrong += (counts(&g) != before) as i32;
        hung += g.world.unborne().len();
        for i in 0..g.world.blocks.list.len() {
            let b = g.world.blocks.list[i];
            bad += (0..i).filter(|k| b.meets(&g.world.blocks.list[*k])).count();
            let k = framing::kind_of(b.kind) as usize;
            if b.z > z + 1.0 || b.flight() {
                stood[k] = stood[k].max(g.world.blocks.list.iter().filter(|o| framing::kind_of(o.kind) as usize == k && (o.z > z + 1.0 || o.flight())).count());
            }
        }
    }
    println!("      1200 things done; at most of each kind over the first floor: {:?}; {:?} of {:?}", stood, counts(&g), before);
    c.line(wrong == 0 && bad == 0 && hung == 0 && stood[FLIGHT as usize] >= 2 && stood[ROOF as usize] >= 1, &format!("whatever is pressed there, nothing is lost or made, no piece is in another, none hangs in the air ({}, {}, {})", wrong, bad, hung));
}

fn keeping(c: &mut Check, x: f64, y: f64) {
    let mut g = start();
    let (z, n, _) = house(&mut g, x, y, 2);
    let text = g.kept();
    let mut h = start();
    let took = h.take_kept(&text);
    println!("      {} of {} taken, text the same: {}, unborne {}, indoors {}", took, n, h.kept() == text, h.world.unborne().len(), h.world.indoors(x + 60.0, y, z + 20.0));
    let same = (0..n.min(h.world.blocks.list.len())).all(|i| {
        let (a, b) = (g.world.blocks.list[i], h.world.blocks.list[i]);
        a.kind == b.kind && (a.z - b.z).abs() < 0.01 && (a.foot - b.foot).abs() < 0.01 && a.turn == b.turn && a.over == b.over
    });
    c.line(took == n && same && h.kept() == text && h.world.unborne().is_empty() && h.world.indoors(x + 60.0, y, z + 20.0), &format!("the house is in the text of a base, and comes out of it the same ({} things)", took));
}

pub fn run(c: &mut Check) {
    println!("a house of one's own with an upper floor:");
    rules(c);
    let mut g = start();
    let (x, y) = match field(&g) {
        Some(p) => p,
        None => {
            c.line(false, "there is level open ground near the start");
            return;
        }
    };
    climbing(c, &mut g, x, y);
    by_hand(c, x, y);
    roof_first(c, x, y);
    refused(c, &mut g, x, y);
    falling(c, &mut g, x, y);
    within(c, &mut g, x, y);
    hunted(c, &mut g, x, y);
    seen_from(c, x, y);
    ablaze(c, x, y);
    struck(c, x, y);
    muddle(c, x, y);
    keeping(c, x, y);
}
