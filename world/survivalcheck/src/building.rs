// Building: T, the left and the right button and the wheel; what a block costs and gives back; that walkers, zombies, sight, cars and the
// camera are stopped by blocks, that one climbs their stairs and comes down from them; that they are beaten and hacked to pieces; and
// that nothing is left of them in a new life.

use fang::batch::Batch;
use fang::host::{BUTTON_LEFT, BUTTON_RIGHT, KEY_1, KEY_DOWN, KEY_E, KEY_R, KEY_T, KEY_UP};
use fang::math::{atan2, cos, sin};
use survival::bag::Stack;
use survival::building::{self, SIDE};
use survival::foe;
use survival::item;
use survival::needs::Needs;
use survival::senses::Mind;
use worldlib::blocks::{self, Built};
use worldlib::cardrive::{self, CarState};
use worldlib::character::Boom;
use worldlib::doors::DoorAt;
use worldlib::game::Game;
use worldlib::housewalk::to_world;
use worldlib::survive::EventKind;
use worldlib::survive_window::Leap;

use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check, DT};

// Frames in which nobody is about and the player neither tires nor starves; the camera keeps this tilt.
fn calm(g: &mut Game, keys: u64, buttons: u8, tilt: f32, frames: u32) {
    for _n in 0..frames {
        survival_mut(g).foes.list.clear();
        survival_mut(g).needs = Needs::new();
        g.boom.shoulder = true;
        g.boom.tilt = tilt;
        frame(g, &input(keys, buttons));
    }
}

fn put(g: &mut Game, x: f64, y: f64, fx: f64, fy: f64) {
    let yaw = atan2(-fx as f32, -fy as f32);
    g.ch.place(x, y, yaw);
    g.ch.z = g.world.stand(x, y, 1.0e6);
    g.boom = Boom::new(yaw);
    calm(g, 0, 0, 0.0, 3);
}

fn fill(g: &mut Game) {
    let s = survival_mut(g);
    s.bag.clear();
    s.bag.slots[0] = Some(Stack { item: item::HATCHET, count: 1 });
    s.bag.slots[1] = Some(Stack { item: item::WOOD, count: 10 });
    s.bag.slots[2] = Some(Stack { item: item::SCRAP, count: 10 });
    s.hand = 0;
}

// A block on the lattice of the whole world, or of `like`, `right` and `up` blocks from it.
fn cube(g: &Game, kind: u8, x: f64, y: f64, z: f64) -> Built {
    Built { kind: kind, x: x, y: y, ux: 1.0, uy: 0.0, z: z, foot: z, turn: blocks::EAST, over: blocks::Blocks::is_over(z, g.world.footing(x, y)), left: 1.0, hid: 0, open: false }
}

// Level open ground near the figure: its middle.
fn field(g: &Game) -> Option<(f64, f64)> {
    let mut scratch = Vec::new();
    for ring in 0..40 {
        for k in 0..16 {
            let a = (k as f32) * 0.3927;
            let far = 60.0 + 40.0 * (ring as f64);
            let (x, y) = (((g.ch.x + (cos(a) as f64) * far) / 40.0).round() * 40.0, ((g.ch.y + (sin(a) as f64) * far) / 40.0).round() * 40.0);
            if !g.world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
                continue;
            }
            let z = g.world.footing(x, y);
            let mut level = z > g.world.water(x, y) + 1.0;
            for i in -6..7 {
                for j in -6..7 {
                    let (px, py) = (x + 40.0 * (i as f64), y + 40.0 * (j as f64));
                    level = level && (g.world.footing(px, py) - z).abs() < 7.0;
                }
            }
            if !level {
                continue;
            }
            g.world.obstacles_near(x, y, 260.0, &mut scratch);
            if scratch.is_empty() {
                return Some((x, y));
            }
        }
    }
    None
}

fn by_hand(c: &mut Check, g: &mut Game, x: f64, y: f64) {
    put(g, x, y, 1.0, 0.0);
    fill(g);
    calm(g, KEY_T, 0, -0.1, 1);
    calm(g, 0, 0, -0.1, 20);
    let shown = survival(g).building.spot;
    c.line(survival(g).building.on && shown.map(|s| s.why.len() == 0).unwrap_or(false), "T begins to build, and the frame of a block is there");
    let mut drawn = Batch::new();
    survival(g).build_props(g.ox, g.oy, &mut drawn);
    c.line(drawn.triangle_count() > 0, "the frame is drawn");
    let mut placed = 0;
    let mut heard = false;
    for _n in 0..6 {
        calm(g, 0, BUTTON_LEFT, -0.1, 1);
        placed += seen(g, EventKind::Placed);
        heard = heard || survival(g).heard > 0.0;
        calm(g, 0, 0, -0.1, 9);
    }
    let n = g.world.blocks.list.len();
    for b in g.world.blocks.list.iter() {
        println!("      placed at {:.0} {:.0} {:.0}", b.x - g.ch.x, b.y - g.ch.y, b.z - g.ch.z);
    }
    if let Some(s) = survival(g).building.spot {
        println!("      next {:.0} {:.0} {:.0} {}", s.block.x - g.ch.x, s.block.y - g.ch.y, s.block.z - g.ch.z, s.why);
    }
    c.line(placed > 0 && placed as usize == n && survival(g).bag.count(item::WOOD) == 10 - placed && heard, &format!("the left button puts blocks there: {} of them for {} wood, and they are heard", n, 10 - survival(g).bag.count(item::WOOD)));
    let mut meet = false;
    for i in 0..n {
        for k in 0..i {
            meet = meet || g.world.blocks.list[i].meets(&g.world.blocks.list[k]);
        }
        let b = g.world.blocks.list[i];
        meet = meet || b.has(g.ch.x, g.ch.y) && b.z < g.ch.z + 50.0 && b.top() > g.ch.z + 1.0;
    }
    c.line(!meet, "no two are in each other, and none is where the player stands");
    let high = g.world.blocks.list.iter().map(|b| ((b.top() - g.ch.z) / SIDE).round() as i32).max().unwrap_or(0);
    c.line(high >= 2, &format!("looking straight ahead a wall rises ({} blocks high)", high));
    // the kinds
    calm(g, KEY_R, 0, -0.1, 1);
    let second = survival(g).building.kind;
    calm(g, 0, 0, -0.1, 1);
    let mut i = input(0, 0);
    i.wheel = 1;
    frame(g, &i);
    c.line(second == building::STAIRS && survival(g).building.kind == building::METAL, "R and the wheel go on to the next kind");
    c.line(survival(g).can_build() == 5, "ten scrap are five metal blocks");
    // taking back
    let wood = survival(g).bag.count(item::WOOD);
    calm(g, 0, 0, -0.1, 20);
    let back = survival(g).building.back;
    calm(g, 0, BUTTON_RIGHT, -0.1, 1);
    c.line(back.is_some() && g.world.blocks.list.len() == n - 1 && survival(g).bag.count(item::WOOD) == wood + 1, "the right button takes one back, with its wood");
    calm(g, 0, 0, -0.1, 20);
    if let Some(i) = survival(g).building.back {
        g.world.blocks.list[i].left = 0.3;
        let wood = survival(g).bag.count(item::WOOD);
        calm(g, 0, BUTTON_RIGHT, -0.1, 1);
        c.line(g.world.blocks.list.len() == n - 2 && survival(g).bag.count(item::WOOD) == wood, "one that is nearly broken gives nothing back");
    } else {
        c.line(false, "there is a second block to take back");
    }
    // without material
    survival_mut(g).bag.clear();
    calm(g, 0, BUTTON_LEFT, -0.1, 30);
    c.line(g.world.blocks.list.len() == n - 2 && survival(g).building.spot.map(|s| s.why) == Some("not enough"), "without material nothing is placed, and the screen says so");
    calm(g, KEY_1, 0, -0.1, 1);
    c.line(!survival(g).building.on && survival(g).building.spot.is_none(), "taking something in hand ends it");
    // under the feet
    g.world.blocks.clear();
    put(g, x, y, 1.0, 0.0);
    fill(g);
    calm(g, KEY_T, 0, 0.9, 1);
    let ground = g.ch.z;
    let mut most = 0.0f64;
    for _n in 0..4 {
        calm(g, 0, 0, 1.2, 12);
        if survival(g).building.spot.map(|s| s.lift).unwrap_or(false) {
            calm(g, 0, BUTTON_LEFT, 1.2, 1);
        }
        calm(g, 0, 0, 1.2, 12);
        most = most.max(g.ch.z - ground);
    }
    println!("      looking down at the feet: raised by {:.0}, {} blocks", most, g.world.blocks.list.len());
    c.line(most >= SIDE - 1.0, "a block put under the feet raises the player");
    calm(g, KEY_T, 0, 0.0, 1);
    g.world.blocks.clear();
}

fn walking(c: &mut Check, g: &mut Game, x: f64, y: f64) {
    let z = g.world.footing(x, y);
    // a wall across the way
    for k in -3..4 {
        for up in 0..2 {
            let b = cube(g, building::WOOD, x + 100.0, y + 40.0 * (k as f64), z + SIDE * (up as f64));
            g.world.blocks.add(b);
        }
    }
    put(g, x, y, 1.0, 0.0);
    calm(g, KEY_UP, 0, 0.0, 90);
    c.line(g.world.blocks.list.len() == 14 && g.ch.x > x + 60.0 && g.ch.x < x + 70.0, &format!("a wall of blocks stops the player ({:.1} before its face)", x + 80.0 - g.ch.x));
    let mut scratch = Vec::new();
    let a = [x, y, z + 40.0];
    let over = g.world.sight_blocked([x, y, z + 100.0], [x + 200.0, y, z + 100.0], &mut scratch).is_none();
    c.line(g.world.sight_blocked(a, [x + 200.0, y, z + 40.0], &mut scratch).is_some() && over, "it stops sight and shots, and over it they are free");
    c.line(g.world.house_enter(a, [x + 200.0, y, z + 40.0], 5.0) < 0.5, "and the camera");
    let car = CarState { x: x + 60.0, y: y, angle: 0.0, speed: 0.0, steer: 0.0 };
    let met = cardrive::blocked(&car, &g.world, None, &mut scratch);
    let all: Vec<Built> = g.world.blocks.list.clone();
    g.world.blocks.clear();
    c.line(met && !cardrive::blocked(&car, &g.world, None, &mut scratch), "and cars");
    // a roof two blocks up is walked under; one block up it is not
    let b = cube(g, building::WOOD, x + 100.0, y, z + 2.0 * SIDE);
    g.world.blocks.add(b);
    put(g, x, y, 1.0, 0.0);
    calm(g, KEY_UP, 0, 0.0, 60);
    let under = g.ch.x > x + 130.0;
    g.world.blocks.clear();
    let b = cube(g, building::WOOD, x + 100.0, y, z + SIDE);
    g.world.blocks.add(b);
    put(g, x, y, 1.0, 0.0);
    calm(g, KEY_UP, 0, 0.0, 60);
    c.line(under && g.ch.x < x + 70.0, "one walks under a block two up, and not under one that is one up");
    g.world.blocks.clear();
    // stairs, a landing, stairs again, and off the far end
    let plan = [(building::STAIRS, 60.0, 0.0), (building::WOOD, 100.0, 0.0), (building::STAIRS, 100.0, SIDE), (building::WOOD, 140.0, 0.0), (building::WOOD, 140.0, SIDE), (building::STAIRS, 140.0, 2.0 * SIDE), (building::WOOD, 180.0, 2.0 * SIDE)];
    for (kind, along, up) in plan {
        let b = cube(g, kind, x + along, y, z + up);
        g.world.blocks.add(b);
    }
    put(g, x, y, 1.0, 0.0);
    let mut top = 0.0f64;
    let mut jump = 0.0f64;
    let mut fall = 0;
    let mut hurt = 0;
    for _n in 0..150 {
        let was = g.ch.z;
        calm(g, KEY_UP, 0, 0.0, 1);
        top = top.max(g.ch.z - z);
        jump = jump.max((g.ch.z - was).abs());
        fall += if g.ch.drop > 0.0 { 1 } else { 0 };
        hurt += seen(g, EventKind::Hurt);
    }
    c.line((top - 3.0 * SIDE).abs() < 8.0, &format!("stairs are climbed: {:.0} up", top));
    c.line(g.ch.x > x + 210.0 && (g.ch.z - g.world.footing(g.ch.x, g.ch.y)).abs() < 1.0, "and one comes down on the far side");
    c.line(fall >= 8 && jump < 16.0, &format!("not at once: {} frames, at most {:.1} in one", fall, jump));
    c.line(hurt == 1, "a fall of three blocks hurts");
    // a jump out of a window has its own fall, which counts once
    put(g, x - 100.0, y - 100.0, 1.0, 0.0);
    let ground = g.world.footing(g.ch.x + 30.0, g.ch.y);
    let from = [g.ch.x, g.ch.y, ground + 150.0];
    let to = [g.ch.x + 30.0, g.ch.y, ground];
    survival_mut(g).leap = Some(Leap { from: from, to: to, t: 0.0 });
    let mut hurt = 0;
    for _n in 0..120 {
        calm(g, 0, 0, 0.0, 1);
        hurt += seen(g, EventKind::Hurt);
    }
    c.line(hurt == 1 && (g.ch.z - g.world.footing(g.ch.x, g.ch.y)).abs() < 1.0, &format!("a jump out of a window hurts once ({})", hurt));
    // from the side a flight is a wall where it is high
    put(g, x + 75.0, y - 60.0, 0.0, 1.0);
    calm(g, KEY_UP, 0, 0.0, 60);
    c.line(g.ch.y < y - 25.0, "a flight is not climbed from its side");
    // ground that is broken away elsewhere, and changes of the world's things, leave them alone
    let n = g.world.blocks.list.len();
    g.world.break_things(&vec![(x + 3000.0, y, 5)]);
    calm(g, 0, 0, 0.0, 5);
    c.line(g.world.blocks.list.len() == n, "breaking a fence leaves the blocks");
    g.world.blocks.clear();
    c.line(all.len() == 14, "the wall was whole");
}

// A zombie of this kind outside a closed ring of blocks of this kind, the player in it: seconds until the first is broken.
fn siege(g: &mut Game, x: f64, y: f64, kind: u8, who: foe::FoeKind, most: f64) -> Option<f64> {
    let z = g.world.footing(x, y);
    g.world.blocks.clear();
    for i in -1..2 {
        for j in -1..2 {
            for up in 0..2 {
                if i != 0 || j != 0 {
                    let b = cube(g, kind, x + 40.0 * (i as f64), y + 40.0 * (j as f64), z + SIDE * (up as f64));
                    g.world.blocks.add(b);
                }
            }
        }
    }
    let n = g.world.blocks.list.len();
    put(g, x, y, 1.0, 0.0);
    let zx = x + 150.0;
    let ground = g.world.footing(zx, y);
    survival_mut(g).foes.spawn(who, zx, y, ground, 0.0, Mind::Hunt, true);
    let mut t = 0.0;
    while t < most {
        for f in survival_mut(g).foes.list.iter_mut() {
            f.hunt = 60.0;
            f.mind = Mind::Hunt;
        }
        survival_mut(g).needs = Needs::new();
        frame(g, &input(0, 0));
        t += DT as f64;
        if g.world.blocks.list.len() < n {
            return Some(t);
        }
    }
    None
}

fn beaten(c: &mut Check, g: &mut Game, x: f64, y: f64) {
    let wood = siege(g, x, y, building::WOOD, foe::WALKER, 60.0);
    c.line(wood.map(|t| t > 12.0 && t < 30.0).unwrap_or(false), &format!("a walker beats its way through planks in {:.1} s", wood.unwrap_or(0.0)));
    let brute = siege(g, x, y, building::WOOD, foe::BRUTE, 60.0);
    c.line(brute.map(|t| t < wood.unwrap_or(0.0)).unwrap_or(false), &format!("a brute in {:.1} s", brute.unwrap_or(0.0)));
    let metal = siege(g, x, y, building::METAL, foe::WALKER, 45.0);
    c.line(metal.is_none(), "metal is whole after 45 s");
    let harmed = g.world.blocks.list.iter().any(|b| b.left < 1.0);
    c.line(harmed, "but has been struck");
    // a lone block is walked round
    g.world.blocks.clear();
    let z = g.world.footing(x, y);
    for up in 0..2 {
        let b = cube(g, building::WOOD, x + 100.0, y, z + SIDE * (up as f64));
        g.world.blocks.add(b);
    }
    put(g, x, y, 1.0, 0.0);
    let there = g.world.footing(x + 200.0, y);
    survival_mut(g).foes.spawn(foe::WALKER, x + 200.0, y, there, 0.0, Mind::Hunt, true);
    let mut near = 1.0e9f64;
    let mut struck = 0;
    for _n in 0..600 {
        for f in survival_mut(g).foes.list.iter_mut() {
            f.hunt = 60.0;
            f.mind = Mind::Hunt;
        }
        survival_mut(g).needs = Needs::new();
        frame(g, &input(0, 0));
        struck += seen(g, EventKind::Chop);
        for f in survival(g).foes.list.iter() {
            near = near.min((f.x - g.ch.x).abs().max((f.y - g.ch.y).abs()));
        }
    }
    c.line(near < 40.0 && struck == 0, &format!("a block that stands alone is walked round ({} blows, as near as {:.0})", struck, near));
    // the hatchet
    g.world.blocks.clear();
    let b = cube(g, building::WOOD, x + 50.0, y, z);
    g.world.blocks.add(b);
    put(g, x, y, 1.0, 0.0);
    fill(g);
    calm(g, 0, 0, 0.0, 40);
    let from = survival(g).fight.swings;
    let mut n = 0;
    for _n in 0..400 {
        calm(g, 0, BUTTON_LEFT, 0.0, 1);
        if g.world.blocks.list.is_empty() {
            n = survival(g).fight.swings - from;
            break;
        }
    }
    let lies: u32 = survival(g).loot.ground.iter().filter(|t| t.stack.item == item::WOOD && (t.x - x - 50.0).abs() < 30.0 && (t.y - y).abs() < 30.0).map(|t| t.stack.count as u32).sum();
    c.line(n == 3 && lies == 1, &format!("three blows of the hatchet break a wooden block, and leave its wood ({} blows, {} wood)", n, lies));
}

// A wall three wide and two high across the way, with a door or a window in its middle.
fn front(g: &mut Game, x: f64, y: f64, kind: u8, turn: u8) {
    let z = g.world.footing(x, y);
    g.world.blocks.clear();
    for k in -3..4 {
        for up in 0..2 {
            let mut b = cube(g, building::WOOD, x + 100.0, y + 40.0 * (k as f64), z + SIDE * (up as f64));
            if k == 0 && (kind == building::WINDOW || up == 0) {
                b.kind = kind;
                b.turn = turn;
            } else if k == 0 {
                continue;
            }
            g.world.blocks.add(b);
        }
    }
}

fn doors(c: &mut Check, g: &mut Game, x: f64, y: f64) {
    let mut scratch = Vec::new();
    let z = g.world.footing(x, y);
    // placed by hand
    g.world.blocks.clear();
    put(g, x, y, 1.0, 0.0);
    fill(g);
    calm(g, KEY_T, 0, -0.1, 1);
    survival_mut(g).building.kind = building::DOOR;
    calm(g, 0, 0, -0.1, 20);
    calm(g, 0, BUTTON_LEFT, -0.1, 1);
    let made = g.world.blocks.list.len() == 1 && g.world.blocks.list[0].kind == building::DOOR && survival(g).bag.count(item::WOOD) == 8;
    c.line(made && (g.world.blocks.list[0].top() - g.world.blocks.list[0].z - 2.0 * SIDE).abs() < 0.1, "a door is placed for two wood, two blocks high");
    // the wall round it goes on beside its upper half and over it, and nothing goes into it
    if made {
        let d = g.world.blocks.list[0];
        let mut in_it = d;
        in_it.kind = building::WOOD;
        in_it.z = d.z + SIDE;
        let mut over = in_it;
        over.z = d.z + 2.0 * SIDE;
        c.line(g.world.blocks.taken(&in_it) && !g.world.blocks.taken(&over), "its upper half is taken, and what is over it is free");
    }
    calm(g, KEY_T, 0, 0.0, 1);
    survival_mut(g).loot.ground.clear(); // (what lies there would be taken first)
    // from each side of it, whichever way it was built
    let mut fine = 0;
    let mut told = true;
    for turn in [blocks::EAST, blocks::WEST] {
        for back in 0..2 {
            front(g, x, y, building::DOOR, turn);
            let n = g.world.blocks.list.len();
            let way = if back == 0 { 1.0 } else { -1.0 };
            put(g, x + 100.0 - way * 100.0, y, way, 0.0);
            calm(g, KEY_UP, 0, 0.0, 90);
            let stopped = (x + 100.0 - g.ch.x) * way > -6.0; // (its leaf is at one side of its place)
            let dark = g.world.sight_blocked([x, y, z + 45.0], [x + 200.0, y, z + 45.0], &mut scratch).is_some();
            told = told && survival(g).use_prompt() == Some("Open door".to_string());
            calm(g, KEY_E, 0, 0.0, 1);
            calm(g, 0, 0, 0.0, 2);
            told = told && survival(g).use_prompt() == Some("Close door".to_string());
            let light = g.world.sight_blocked([x, y, z + 45.0], [x + 200.0, y, z + 45.0], &mut scratch).is_none();
            calm(g, KEY_UP, 0, 0.0, 60);
            let through = (g.ch.x - x - 100.0) * way > 45.0;
            // and shut again from the far side
            g.boom = Boom::new(atan2(way as f32, 0.0));
            put(g, x + 100.0 + way * 45.0, y, -way, 0.0);
            calm(g, KEY_E, 0, 0.0, 1);
            calm(g, 0, 0, 0.0, 2);
            let shut = g.world.sight_blocked([x, y, z + 45.0], [x + 200.0, y, z + 45.0], &mut scratch).is_some();
            if stopped && dark && light && through && shut && g.world.blocks.list.len() == n {
                fine += 1;
            } else {
                println!("      turn {} from {}: stopped {} dark {} open {} through {} shut {}", turn, back, stopped, dark, light, through, shut);
            }
        }
    }
    c.line(fine == 4, &format!("a door stops walkers and sight until E opens it, and E shuts it again ({} of 4)", fine));
    c.line(told, "and the screen says so");
    // shut on somebody: moved aside, to one side of it
    front(g, x, y, building::DOOR, blocks::EAST);
    let i = g.world.blocks.list.iter().position(|b| b.kind == building::DOOR).unwrap_or(0);
    g.world.blocks.list[i].open = true;
    put(g, x + 82.0, y, 1.0, 0.0);
    g.ch.z = z; // (put() sets one on the top of what is there)
    calm(g, 0, 0, 0.0, 2);
    calm(g, KEY_E, 0, 0.0, 1);
    let far = g.ch.x > x + 83.0; // (either side will do)
    calm(g, if far { KEY_UP } else { KEY_DOWN }, 0, 0.0, 40);
    c.line(!g.world.blocks.list[i].open && (g.ch.x - x - 83.0).abs() > 25.0, "one that is shut on the player lets them go");
    // zombies
    let bash = |g: &mut Game, open: bool, most: f64| -> (Option<f64>, bool) {
        front(g, x, y, building::DOOR, blocks::EAST);
        let i = g.world.blocks.list.iter().position(|b| b.kind == building::DOOR).unwrap_or(0);
        g.world.blocks.list[i].open = open;
        // the rest of a closed yard
        let ground = g.world.footing(x, y);
        for k in -3..4 {
            for up in 0..2 {
                let at = ground + SIDE * (up as f64);
                for (bx, by) in [(x - 100.0, y + 40.0 * (k as f64)), (x + 20.0 * (k as f64) * 2.0 - 20.0, y - 120.0), (x + 40.0 * (k as f64) - 20.0, y + 120.0)] {
                    let b = cube(g, building::METAL, bx, by, at);
                    g.world.blocks.add(b);
                }
            }
        }
        put(g, x, y, 1.0, 0.0);
        let there = g.world.footing(x + 200.0, y);
        survival_mut(g).foes.spawn(foe::WALKER, x + 200.0, y, there, 0.0, Mind::Hunt, true);
        let n = g.world.blocks.list.len();
        let mut t = 0.0;
        while t < most {
            for f in survival_mut(g).foes.list.iter_mut() {
                f.hunt = 60.0;
                f.mind = Mind::Hunt;
            }
            survival_mut(g).needs = Needs::new();
            frame(g, &input(0, 0));
            t += DT as f64;
            let inside = survival(g).foes.list.iter().any(|f| f.x < x + 60.0);
            if g.world.blocks.list.len() < n || inside {
                return (Some(t), inside);
            }
        }
        (None, false)
    };
    let (t, _in) = bash(g, false, 60.0);
    c.line(t.map(|t| t > 20.0 && t < 40.0).unwrap_or(false), &format!("a walker beats a shut one down in {:.1} s", t.unwrap_or(0.0)));
    let (t, inside) = bash(g, true, 15.0);
    c.line(inside, &format!("and comes in at an open one ({:.1} s)", t.unwrap_or(0.0)));
    // a window
    for turn in [blocks::EAST, blocks::NORTH] {
        front(g, x, y, building::WINDOW, turn);
        put(g, x, y, 1.0, 0.0);
        let mut seen = 0;
        for h in [15.0, 25.0, 50.0, 56.0, 65.0] {
            if g.world.sight_blocked([x, y, z + h], [x + 200.0, y, z + h], &mut scratch).is_none() {
                seen += 1;
            }
        }
        calm(g, KEY_UP, 0, 0.0, 90);
        if turn == blocks::EAST {
            c.line(seen == 5 && g.ch.x < x + 70.0, &format!("a window lets sight and shots through, and nobody ({} of 5 lines)", seen));
        } else {
            c.line(seen == 0, "but only the way it faces");
        }
    }
    let mut out = Batch::new();
    g.world.blocks.draw(x, y, x, y, &mut out);
    c.line(out.triangle_count() > 100, "they are drawn");
    g.world.blocks.clear();
}

fn many(c: &mut Check, g: &mut Game, x: f64, y: f64) {
    let z = g.world.footing(x, y);
    g.world.blocks.clear();
    let before = g.fingerprint();
    let started = std::time::Instant::now();
    let mut n = 0;
    'all: for up in 0..12 {
        for i in 0..16 {
            for j in 0..16 {
                let b = cube(g, if (i + j) % 5 == 0 { building::METAL } else { building::WOOD }, x + 200.0 + 40.0 * (i as f64), y + 40.0 * (j as f64), z + SIDE * (up as f64));
                if !g.world.blocks.add(b) {
                    break 'all;
                }
                n += 1;
            }
        }
    }
    let built = started.elapsed().as_secs_f64() * 1000.0 / (n as f64);
    c.line(n == building::MOST, &format!("{} blocks, and then no more ({:.3} ms each)", n, built));
    let started = std::time::Instant::now();
    let mut scratch = Vec::new();
    let mut hits = 0;
    for k in 0..20000 {
        let (mut px, mut py) = (x + 100.0 + ((k * 37) % 900) as f64, y - 50.0 + ((k * 91) % 700) as f64);
        hits += if g.world.blocks.push(&mut px, &mut py, 12.0, z) { 1 } else { 0 };
    }
    let push = started.elapsed().as_secs_f64() * 1.0e6 / 20000.0;
    let started = std::time::Instant::now();
    for k in 0..2000 {
        let q = [x + 1000.0, y + ((k * 91) % 700) as f64, z + 60.0];
        hits += if g.world.sight_blocked([x, y + 100.0, z + 40.0], q, &mut scratch).is_some() { 1 } else { 0 };
    }
    let sight = started.elapsed().as_secs_f64() * 1.0e6 / 2000.0;
    let started = std::time::Instant::now();
    let mut out = Batch::new();
    g.world.blocks.draw(x, y, x, y, &mut out);
    let drawn = started.elapsed().as_secs_f64() * 1000.0;
    println!("      {} hits; a push {:.2} us, a line {:.1} us, the picture {:.2} ms, {} triangles", hits, push, sight, drawn, out.triangle_count());
    c.line(out.triangle_count() < 60000 && push < 40.0 && sight < 400.0 && drawn < 60.0, "so many are still asked and drawn quickly");
    c.line(g.fingerprint() != before, "what is built is in the world's fingerprint");
    g.world.reset_doors();
    c.line(!g.world.blocks.any() && g.fingerprint() == before, "a new life has none, and the fingerprint is as before");
    let mut out = Batch::new();
    g.world.blocks.draw(x, y, x, y, &mut out);
    c.line(out.triangle_count() == 0, "and nothing is drawn");
}

// Inside a home, before a doorway to the outside: two blocks fill it, whether the door is open or shut, and wherever about it one looks.
fn doorways(c: &mut Check, g: &mut Game) {
    let mut tried = 0;
    let mut tight = 0;
    let mut scratch = Vec::new();
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            for n in 0..g.world.slots[i].open[k].doors.len() {
                let (spec, cut, floor) = {
                    let h = &g.world.slots[i].open[k];
                    (h.spec, h.cuts[h.doors[n].cut], h.floor_z(0))
                };
                if tried >= 24 || spec.civic != 0 || cut.side < 0 || cut.floor != 0 {
                    continue;
                }
                let mid = (cut.lo + cut.hi) * 0.5;
                let across = (cut.t0 + cut.t1) * 0.5;
                let inward = if cut.side == 0 || cut.side == 2 { 1.0 } else { -1.0 };
                let at = |u: f64, v: f64| -> (f64, f64) { if cut.along_i { to_world(&spec, u, v) } else { to_world(&spec, v, u) } };
                let who = at(mid, across + inward * 70.0);
                let open = tried % 2 == 0;
                g.world.set_door(DoorAt { slot: i, house: k, n: n }, open);
                let look = at(mid + ((tried % 5) as f64 - 2.0) * 21.0, across + inward * 20.0);
                let o = match g.world.opening_near(look, who, floor) {
                    Some(o) => o,
                    None => {
                        println!("      no doorway found at {:.0} {:.0}", look.0, look.1);
                        tried += 1;
                        continue;
                    }
                };
                for up in 0..2 {
                    let mut b = cube(g, building::METAL, o.0, o.1, floor + SIDE * (up as f64));
                    b.ux = o.2;
                    b.uy = o.3;
                    g.world.blocks.add(b);
                }
                if !open {
                    g.world.hit_door(DoorAt { slot: i, house: k, n: n }, 1000.0); // it is beaten down
                }
                // a zombie cannot get in along any line through the doorway
                let mut through = false;
                for s in -6..7 {
                    let from = at(mid + (s as f64) * 4.0, across - inward * 60.0);
                    let to = at(mid + (s as f64) * 4.0, across + inward * 60.0);
                    let (mut x, mut y) = from;
                    for _m in 0..90 {
                        x += (to.0 - from.0) / 60.0;
                        y += (to.1 - from.1) / 60.0;
                        g.world.collide_circle(&mut x, &mut y, 7.0, floor, &mut scratch);
                    }
                    let d = (x - who.0) * (x - who.0) + (y - who.1) * (y - who.1);
                    through = through || d < 45.0 * 45.0;
                }
                tried += 1;
                if through {
                    let q = worldlib::housewalk::to_local(&spec, o.0, o.1);
                    println!("      a way is left: side {}, along {:.0} to {:.0}, across {:.0} to {:.0}, looked {:.0} beside it, open {}; {} blocks, the first at {:.1} {:.1}, floor {:.1} {:.1}", cut.side, cut.lo, cut.hi, cut.t0, cut.t1, ((tried - 1) % 5) as f64 * 21.0 - 42.0, open, g.world.blocks.list.len(), q.0, q.1, floor, cut.z0);
                } else {
                    tight += 1;
                }
                g.world.blocks.clear();
            }
        }
    }
    c.line(tried > 3 && tight == tried, &format!("{} of {} front doorways are closed by two blocks", tight, tried));
}

// In a home, looking at a window: blocks stand on the floor before it, one over the other, and close it.
fn panes(c: &mut Check, g: &mut Game) {
    let mut tried = 0;
    let mut right = 0;
    let mut scratch = Vec::new();
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            for n in 0..g.world.slots[i].open[k].cuts.len() {
                let (spec, cut, floor) = {
                    let h = &g.world.slots[i].open[k];
                    (h.spec, h.cuts[n], h.floor_z(0))
                };
                if tried >= 12 || spec.civic != 0 || cut.door || cut.floor != 0 || cut.side < 0 {
                    continue;
                }
                let mid = (cut.lo + cut.hi) * 0.5;
                let inward = if cut.side == 0 || cut.side == 2 { 1.0 } else { -1.0 };
                let at = |u: f64, v: f64| -> (f64, f64) { if cut.along_i { to_world(&spec, u, v) } else { to_world(&spec, v, u) } };
                let across = (cut.t0 + cut.t1) * 0.5;
                let who = at(mid, across + inward * 85.0);
                let to = at(mid, across);
                let (mut x, mut y) = who;
                if g.world.collide_circle(&mut x, &mut y, 13.0, floor, &mut scratch) {
                    continue; // (furniture)
                }
                // (and room for blocks before it)
                let row = ((cut.hi - cut.lo) / SIDE).ceil();
                let mut clear = true;
                for s in 0..(row as i32 * 2 + 3) {
                    let (mut x, mut y) = at(mid + (s as f64 - (row * 2.0 + 2.0) * 0.5) * SIDE * 0.5, across + inward * 32.0);
                    clear = clear && !g.world.collide_circle(&mut x, &mut y, 10.0, floor, &mut scratch);
                }
                if !clear {
                    continue;
                }
                g.world.blocks.clear();
                let yaw = atan2(-(to.0 - who.0) as f32, -(to.1 - who.1) as f32);
                g.ch.place(who.0, who.1, yaw);
                g.ch.z = floor;
                g.boom = Boom::new(yaw);
                calm(g, 0, 0, 0.0, 3);
                fill(g);
                survival_mut(g).bag.slots[1] = Some(Stack { item: item::WOOD, count: 40 });
                calm(g, KEY_T, 0, 0.0, 1);
                let mut inside = true;
                for s in 0..124 {
                    let k = s % 21; // from the middle outwards, to both sides
                    g.boom.yaw = yaw + (((k + 1) / 2) as f32) * (if k % 2 == 0 { 0.045 } else { -0.045 });
                    calm(g, 0, BUTTON_LEFT, 0.0, 1);
                    calm(g, 0, 0, 0.0, 13);
                }
                calm(g, KEY_T, 0, 0.0, 1);
                for b in g.world.blocks.list.iter() {
                    let q = worldlib::housewalk::to_local(&spec, b.x, b.y);
                    let v = if cut.along_i { q.1 } else { q.0 };
                    inside = inside && (v - across) * inward > 15.0 && b.z < floor + 94.0;
                }
                // no line from the room out of the window is left
                let mut seen = 0;
                for u in [cut.lo + 3.0, mid, cut.hi - 3.0] {
                    for up in [0.15, 0.5, 0.8] {
                        let h = cut.z0 + (cut.z1 - cut.z0) * up;
                        let (p, q) = (at(u, across + inward * 80.0), at(u, across - inward * 20.0));
                        seen += if g.world.blocks.enter([p.0, p.1, h], [q.0, q.1, h], 0.0).0 > 1.0 { 1 } else { 0 };
                    }
                }
                tried += 1;
                if inside && seen == 0 {
                    right += 1;
                } else {
                    println!("      a window {:.0} wide, sill {:.0} up to {:.0}: {} blocks, all inside {}, {} of 9 lines still out", cut.hi - cut.lo, cut.z0 - floor, cut.z1 - floor, g.world.blocks.list.len(), inside, seen);
                    for b in g.world.blocks.list.iter() {
                        let q = worldlib::housewalk::to_local(&spec, b.x, b.y);
                        let (u, v) = if cut.along_i { q } else { (q.1, q.0) };
                        println!("         {:.0} along, {:.0} in, {:.0} up", u - mid, (v - across) * inward, b.z - floor);
                    }
                }
                g.world.blocks.clear();
            }
        }
    }
    c.line(tried >= 3 && right == tried, &format!("{} of {} windows that were looked at are closed from inside", right, tried));
}

pub fn run(c: &mut Check) {
    println!("building:");
    c.line(building::next(building::WINDOW, 1) == building::WOOD && building::next(building::WOOD, -1) == building::WINDOW && building::next(building::METAL, 1) == building::DOOR, "the kinds go round");
    let mut g = new_game();
    calm(&mut g, 0, 0, 0.0, 5);
    let (x, y) = match field(&g) {
        Some(p) => p,
        None => {
            c.line(false, "there is level open ground near the start");
            return;
        }
    };
    println!("      the field: {} {}", x, y);
    by_hand(c, &mut g, x, y);
    walking(c, &mut g, x, y);
    beaten(c, &mut g, x, y);
    doors(c, &mut g, x, y);
    many(c, &mut g, x, y);
    let mut g = new_game();
    g.world.set_rich(true);
    calm(&mut g, 0, 0, 0.0, 300);
    doorways(c, &mut g);
    panes(c, &mut g);
}
