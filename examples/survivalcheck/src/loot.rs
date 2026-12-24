// The loot slice's checks: what is dropped lies there and can be picked up, a new life finds things near it, a real house is
// walked into and searched, what was taken stays taken after the house was unloaded, the order of the visits changes nothing,
// searches stop as they should, bodies can be searched, and what 200 houses of the world hold on average. `golden` prints the
// tables and rolls for tools/golden/survival-loot.mjs.

use fang::host::{KEY_BRAKE, KEY_E, KEY_I, KEY_UP};
use fang::math::{atan2, cos, sin, PI};
use fang::rng::Rng;
use survival::foe;
use survival::bag::Stack;
use survival::item;
use survival::loot::{self, Rolled};
use survival::senses::Mind;
use worldgen::furnish::{front_of, Piece};
use worldgen::houseplan::OPEN_FRONT;
use worldlib::character::Boom;
use worldlib::game::{Game, MOUSE_SENS};
use worldlib::housewalk::{self, PlanSlot};
use worldlib::survive::{Action, EventKind};
use worldlib::survive_loot::{room_things, BodyRef};
use worldlib::town::HouseSpec;

use crate::harness::{frame, input, new_game, report, seen, set_all_doors, survival, survival_mut, Check, DT};

const HOUSES: usize = 200;
const SECOND: u32 = 60; // frames

// Frames with `keys`, nobody about.
fn quiet(g: &mut Game, keys: u64, n: u32) {
    for _i in 0..n {
        survival_mut(g).foes.list.clear();
        frame(g, &input(keys, 0));
    }
}

fn press_e(g: &mut Game) {
    quiet(g, 0, 1);
    quiet(g, KEY_E, 1);
}

fn prompt(g: &Game) -> String {
    match survival(g).use_prompt() {
        Some(p) => p,
        None => String::new(),
    }
}

fn dropped(c: &mut Check) {
    let mut g = new_game();
    quiet(&mut g, 0, 1);
    survival_mut(&mut g).loot.ground.clear(); // the things near the start
    if let Some(s) = g.survival.as_mut() {
        s.command("give", "water 3");
    }
    quiet(&mut g, KEY_I, 1);
    c.line(survival(&g).bag_open && survival(&g).ui_open(), "I opens the bag");
    survival_mut(&mut g).act(Action::Select(0));
    quiet(&mut g, 0, 1);
    quiet(&mut g, KEY_BRAKE, 1);
    c.line(survival(&g).bag.count(item::WATER) == 0 && survival(&g).loot.ground.len() == 1, "X drops what is selected");
    quiet(&mut g, KEY_I, 1);
    quiet(&mut g, 0, 1);
    c.line(!survival(&g).bag_open && prompt(&g) == "Take water", "I closes it, and E would pick the thing up");
    frame(&mut g, &input(KEY_E, 0));
    c.line(survival(&g).bag.count(item::WATER) == 3 && survival(&g).loot.ground.is_empty() && seen(&g, EventKind::PickedUp) == 1, "E picks it up");
    report(&g);
}

// What one stands on can be picked up whichever way one faces; what lies a step behind cannot.
fn underfoot(c: &mut Check) {
    let mut all = true;
    let mut far = true;
    for k in 0..8 {
        for near in 0..2 {
            let mut g = new_game();
            quiet(&mut g, 0, 1);
            survival_mut(&mut g).loot.ground.clear();
            let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
            let a = g.ch.yaw + PI * 0.25 * (k as f32);
            let d = if near == 0 { 22.0 } else { 45.0 };
            let at = (x - (sin(a) as f64) * d, y - (cos(a) as f64) * d);
            survival_mut(&mut g).drop_stack(Stack { item: item::WATER, count: 1 }, at.0, at.1, z);
            quiet(&mut g, 0, 1);
            let offered = prompt(&g) == "Take water";
            if near == 0 {
                all = all && offered;
            } else if k >= 3 && k <= 5 {
                far = far && !offered;
            }
        }
    }
    c.line(all, "a thing at one's feet is offered whichever way one faces");
    c.line(far, "a thing a step behind is not");
}

fn start(c: &mut Check) {
    let mut g = new_game();
    quiet(&mut g, 0, 1);
    let s = survival(&g);
    let mut food = 0;
    let mut water = 0;
    let mut bat = 0;
    let mut near = true;
    for i in 0..s.loot.ground.len() {
        let t = s.loot.ground[i];
        let dx = t.x - g.ch.x;
        let dy = t.y - g.ch.y;
        let d = (dx * dx + dy * dy).sqrt();
        if d < 250.0 {
            if item::def(t.stack.item).kind == item::Kind::Food {
                food += 1;
            }
            if t.stack.item == item::WATER {
                water += 1;
            }
            if t.stack.item == item::BAT {
                bat += 1;
            }
            near = near && d > loot::REACH;
        }
    }
    c.line(food >= 1 && water >= 1 && bat >= 1 && near, "food, water and a bat lie a few steps from where a life begins");
}

// The point in front of a piece, in its house's frame, and the yaw that looks at the piece from there.
fn before(spec: &HouseSpec, p: &Piece) -> (f64, f64, f32) {
    let a0 = spec.shift - spec.w * 0.5;
    let f0 = spec.front_b - spec.d;
    let (dx, dy) = front_of(p.turn);
    let out = (dx * p.hx + dy * p.hy).abs() + 17.0;
    let a = a0 + p.x + dx * out;
    let f = f0 + p.y + dy * out;
    let (x, y) = housewalk::to_world(spec, a, f);
    let (tx, ty) = housewalk::to_world(spec, a0 + p.x, f0 + p.y);
    (a, f, atan2(-(tx - x) as f32, -(ty - y) as f32))
}

fn floor_z(spec: &HouseSpec) -> f64 {
    spec.base + housewalk::GROUND_UP
}

// Sets the figure down at a point of a house's frame, on the ground floor, facing `yaw`.
fn put(g: &mut Game, spec: &HouseSpec, a: f64, f: f64, yaw: f32) {
    let (x, y) = housewalk::to_world(spec, a, f);
    g.ch.place(x, y, yaw);
    g.ch.z = floor_z(spec);
    g.boom = Boom::new(yaw);
    quiet(g, 0, 2);
}

// The slot of the plan of an open house, if it is open and furnished.
fn open_house(g: &Game, spec: &HouseSpec) -> Option<usize> {
    for i in 0..g.world.slots.len() {
        let chunk = &g.world.slots[i];
        if !chunk.live {
            continue;
        }
        for k in 0..chunk.open.len() {
            if chunk.open[k].spec.lcx == spec.lcx && chunk.open[k].spec.lcy == spec.lcy {
                return match housewalk::find_plan(&g.world.plans, spec) {
                    Some(p) if g.world.plans[p].ready() => Some(p),
                    _ => None,
                };
            }
        }
    }
    None
}

// A way from outside the front door to (ga, gf) in the house's frame: waypoints, empty if none.
fn way_in(g: &Game, spec: &HouseSpec, plan_at: usize, ga: f64, gf: f64) -> Vec<(f64, f64)> {
    const STEP: f64 = 6.0;
    let plan = &g.world.plans[plan_at].plan;
    let a0 = spec.shift - spec.w * 0.5;
    let f0 = spec.front_b - spec.d;
    let z = floor_z(spec);
    let mut door: Option<(f64, f64, f64, f64)> = None; // just outside, just inside
    for n in 0..plan.floors[0].openings.len() {
        let o = plan.floors[0].openings[n];
        if o.kind == OPEN_FRONT && o.along_i {
            let a = a0 + (o.from + o.to) * 0.5 * spec.w / (plan.cw as f64);
            let line = f0 + o.at * spec.d / (plan.ch as f64);
            let out = if o.at > 0.5 * (plan.ch as f64) { 1.0 } else { -1.0 };
            door = Some((a, line + out * 40.0, a, line - out * 40.0));
        }
    }
    let mut way: Vec<(f64, f64)> = Vec::new();
    let (oa, of, ia, inner) = match door {
        Some(d) => d,
        None => return way,
    };
    // breadth first from just inside the door to the goal, over points where a walker is not pushed
    let nx = (spec.w / STEP) as usize;
    let ny = (spec.d / STEP) as usize;
    let at = |i: usize, j: usize| -> (f64, f64) { (a0 + (i as f64 + 0.5) * STEP, f0 + (j as f64 + 0.5) * STEP) };
    let free = |a: f64, f: f64| -> bool {
        let (mut x, mut y) = housewalk::to_world(spec, a, f);
        !g.world.push_houses(&mut x, &mut y, 12.5, z)
    };
    let cell = |a: f64, f: f64| -> usize {
        let i = (((a - a0) / STEP) as usize).min(nx - 1);
        let j = (((f - f0) / STEP) as usize).min(ny - 1);
        j * nx + i
    };
    let first = cell(ia, inner);
    let goal = cell(ga, gf);
    let mut from: Vec<usize> = vec![usize::MAX; nx * ny];
    let mut queue: Vec<usize> = Vec::new();
    from[first] = first;
    queue.push(first);
    let mut head = 0;
    while head < queue.len() && from[goal] == usize::MAX {
        let c = queue[head];
        head += 1;
        let (i, j) = (c % nx, c / nx);
        let next = [(i + 1, j), (i.wrapping_sub(1), j), (i, j + 1), (i, j.wrapping_sub(1))];
        for k in 0..4 {
            let (u, v) = next[k];
            if u >= nx || v >= ny || from[v * nx + u] != usize::MAX {
                continue;
            }
            let (a, f) = at(u, v);
            if v * nx + u == goal || free(a, f) {
                from[v * nx + u] = c;
                queue.push(v * nx + u);
            }
        }
    }
    if from[goal] == usize::MAX {
        return way;
    }
    let mut back: Vec<(f64, f64)> = Vec::new();
    let mut c = goal;
    while c != first {
        back.push(at(c % nx, c / nx));
        c = from[c];
    }
    way.push((oa, of));
    way.push((ia, inner));
    let mut i = back.len();
    while i > 0 {
        i -= 1;
        way.push(back[i]);
    }
    way.push((ga, gf));
    way
}

// Walks the figure along the way (sneaking, so as not to overshoot), steering with the mouse. False if it gets stuck.
fn walk(g: &mut Game, spec: &HouseSpec, way: &Vec<(f64, f64)>) -> bool {
    survival_mut(g).sneaking = true;
    let mut ok = true;
    for p in 1..way.len() {
        let (x, y) = housewalk::to_world(spec, way[p].0, way[p].1);
        let mut tries = 0;
        loop {
            let dx = x - g.ch.x;
            let dy = y - g.ch.y;
            if dx * dx + dy * dy < 25.0 {
                break;
            }
            tries += 1;
            if tries > 240 {
                ok = false;
                break;
            }
            let mut turn = atan2(-dx as f32, -dy as f32) - g.boom.yaw;
            while turn > PI {
                turn -= 2.0 * PI;
            }
            while turn < -PI {
                turn += 2.0 * PI;
            }
            survival_mut(g).foes.list.clear();
            let mut i = input(KEY_UP, 0);
            i.dt = DT * 0.5;
            i.dx = (-turn / MOUSE_SENS) as i32;
            frame(g, &i);
        }
        if !ok {
            break;
        }
    }
    survival_mut(g).sneaking = false;
    quiet(g, 0, 30);
    ok
}

// Stacks of one search's window, in words.
fn window(g: &Game) -> String {
    let mut out = String::new();
    if let Some(k) = &survival(g).loot.container {
        out.push_str(k.title);
        for i in 0..k.items.len() {
            out.push_str(&format!(", {} x{}", item::def(k.items[i].item).name, k.items[i].count));
        }
    }
    out
}

// The pieces of a house's ground floor that hold something, by place in the house's list.
fn stocked(g: &Game, spec: &HouseSpec, plan_at: usize) -> Vec<(usize, usize)> {
    let slot: &PlanSlot = &g.world.plans[plan_at];
    let house = survival(g).house_loot_seed(&g.world, spec);
    let mut counts: Vec<usize> = vec![0; slot.pieces.len()];
    let mut rolled: Vec<Rolled> = Vec::new();
    for room in 0..slot.plan.floors[0].rooms.len() {
        room_things(house, &slot.pieces, 0, room, slot.plan.floors[0].rooms[room].kind, &mut rolled);
        for i in 0..rolled.len() {
            if rolled[i].at != loot::NOWHERE {
                counts[rolled[i].at] += 1;
            }
        }
    }
    let mut out: Vec<(usize, usize)> = Vec::new();
    for n in 0..counts.len() {
        if counts[n] > 0 {
            out.push((n, counts[n]));
        }
    }
    out
}

// Puts the player before a cupboard with something in it, in an open house near by (life.rs).
pub fn stand_before_stock(g: &mut Game) -> bool {
    let mut specs: Vec<HouseSpec> = Vec::new();
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            specs.push(g.world.slots[i].open[k].spec);
        }
    }
    for h in 0..specs.len() {
        let at = match open_house(g, &specs[h]) {
            Some(p) => p,
            None => continue,
        };
        let full = stocked(g, &specs[h], at);
        for n in 0..full.len() {
            let piece = g.world.plans[at].pieces[full[n].0];
            if face(g, &specs[h], &piece) {
                return true;
            }
        }
    }
    false
}

// Faces a piece from in front of it; true if E would search it.
fn face(g: &mut Game, spec: &HouseSpec, p: &Piece) -> bool {
    let (a, f, yaw) = before(spec, p);
    put(g, spec, a, f, yaw);
    let want = format!("Search {}", loot::container_name(p.kind));
    prompt(g) == want
}

// Searches what E would act on and waits for it. The frames it took.
fn search(g: &mut Game) -> u32 {
    press_e(g);
    let mut n = 0;
    while survival(g).search_progress().is_some() && n < 8 * SECOND {
        quiet(g, 0, 1);
        n += 1;
    }
    n
}

struct Case {
    spec: HouseSpec,
    first: usize,  // a piece walked to and emptied
    second: usize, // another piece with something in it
}

// How many things lie on the floors of a house.
fn lying(g: &Game, spec: &HouseSpec) -> usize {
    let mut n = 0;
    let s = survival(g);
    for i in 0..s.loot.ground.len() {
        let (a, f) = housewalk::to_local(spec, s.loot.ground[i].x, s.loot.ground[i].y);
        if (a - spec.shift).abs() < spec.w * 0.5 && f > spec.front_b - spec.d && f < spec.front_b {
            n += 1;
        }
    }
    n
}

// A real house: in at the front door on foot, search, take, leave until it is gone, come back.
fn house(c: &mut Check) -> Option<Case> {
    let mut g = new_game();
    quiet(&mut g, 0, 600);
    let mut specs: Vec<HouseSpec> = Vec::new();
    for i in 0..g.world.slots.len() {
        let chunk = &g.world.slots[i];
        for k in 0..chunk.open.len() {
            specs.push(chunk.open[k].spec);
        }
    }
    let mut walked: Option<Case> = None;
    let mut tried = 0;
    for h in 0..specs.len() {
        let spec = specs[h];
        let at = match open_house(&g, &spec) {
            Some(p) => p,
            None => continue,
        };
        let full = stocked(&g, &spec, at);
        if full.len() < 2 {
            continue;
        }
        // one of the pieces that can be walked to and is what E would search from in front of it
        for n in 0..full.len() {
            let piece = g.world.plans[at].pieces[full[n].0];
            if !face(&mut g, &spec, &piece) {
                continue;
            }
            let other = full[if n == 0 { 1 } else { 0 }].0;
            let p2 = g.world.plans[at].pieces[other];
            if !face(&mut g, &spec, &p2) {
                continue;
            }
            let (ga, gf, yaw) = before(&spec, &piece);
            set_all_doors(&mut g, true);
            let way = way_in(&g, &spec, at, ga, gf);
            if way.len() == 0 || tried >= 12 {
                continue;
            }
            tried += 1;
            put(&mut g, &spec, way[0].0, way[0].1, yaw);
            let outside = !survival(&g).player.indoors;
            if !walk(&mut g, &spec, &way) {
                continue;
            }
            let inside = survival(&g).player.indoors;
            // the last step: turn to the piece
            g.ch.yaw = yaw;
            g.boom = Boom::new(yaw);
            quiet(&mut g, 0, 2);
            if !inside || !outside || prompt(&g) != format!("Search {}", loot::container_name(piece.kind)) {
                continue;
            }
            walked = Some(Case { spec: spec, first: full[n].0, second: other });
            break;
        }
        if walked.is_some() {
            break;
        }
    }
    c.line(walked.is_some(), "a real house is walked into through its front door, to a cupboard with something in it");
    let case = walked?;
    let spec = case.spec;

    println!("      it stands at {} {}, turned {} degrees", g.ch.x.floor() as i64, g.ch.y.floor() as i64, (g.ch.yaw * 57.29578) as i32);
    press_e(&mut g);
    let started = seen(&g, EventKind::SearchStarted) == 1;
    let mut noises = 0;
    let mut loud = true;
    let mut frames = 0;
    while survival(&g).search_progress().is_some() && frames < 8 * SECOND {
        survival_mut(&mut g).foes.list.clear();
        frame(&mut g, &input(0, 0));
        frames += 1;
        let s = survival(&g);
        for i in 0..s.foes.noises.len() {
            noises += 1;
            loud = loud && s.foes.noises[i].radius == loot::NOISE_RADIUS;
        }
    }
    let found = window(&g);
    println!("      after {} frames: {}", frames, found);
    c.line(started && frames >= 148 && frames <= 152 && noises == 2 && loud, "E searches it for 2.5 s, heard twice from 220 units");
    let before_bag = survival(&g).loot.container.as_ref().map(|k| k.items.len()).unwrap_or(0);
    press_e(&mut g);
    let emptied = survival(&g).loot.container.as_ref().map(|k| k.items.len()) == Some(0);
    c.line(before_bag > 0 && emptied && survival(&g).left_in_piece(&spec, case.first) == Some(0) && prompt(&g) == "Close", "E takes all of it");
    press_e(&mut g);
    c.line(survival(&g).loot.container.is_none() && !survival(&g).ui_open(), "E closes the empty window");

    // away until the house and its plan are gone
    let home = (g.ch.x, g.ch.y);
    let ground = lying(&g, &spec);
    g.teleport(home.0 + 40000.0, home.1 + 40000.0, 0.0);
    quiet(&mut g, 0, 600);
    let gone = open_house(&g, &spec).is_none() && housewalk::find_plan(&g.world.plans, &spec).is_none();
    let built = g.world.interiors_built;
    g.teleport(home.0, home.1, 0.0);
    quiet(&mut g, 0, 900);
    let back = open_house(&g, &spec);
    c.line(gone && back.is_some() && g.world.interiors_built > built, "the house is unloaded and built again");
    let at = back?;
    let piece = g.world.plans[at].pieces[case.first];
    let again = face(&mut g, &spec, &piece);
    let gone_for_good = !again && survival(&g).left_in_piece(&spec, case.first) == Some(0) && lying(&g, &spec) == ground;
    let other = g.world.plans[at].pieces[case.second];
    let other_waits = face(&mut g, &spec, &other);
    c.line(gone_for_good && other_waits, "what was taken is still taken, and the piece not searched yet still is to search");

    // a full bag: what does not go in stays in the piece
    survival_mut(&mut g).bag.add(item::BAT, 10);
    search(&mut g);
    let found = window(&g);
    press_e(&mut g);
    let kept = window(&g) == found;
    survival_mut(&mut g).close_container();
    quiet(&mut g, 0, 2);
    let open = prompt(&g) == format!("Open {}", loot::container_name(other.kind));
    press_e(&mut g);
    c.line(found.contains(" x") && kept && open && window(&g) == found, "with a full bag it stays in the piece, to be opened again");
    Some(case)
}

// The same two pieces, searched in either order.
fn order(c: &mut Check, case: &Case) {
    let mut got: Vec<String> = Vec::new();
    for turn in 0..2 {
        let mut g = new_game();
        quiet(&mut g, 0, 600);
        let at = match open_house(&g, &case.spec) {
            Some(p) => p,
            None => break,
        };
        let picks = if turn == 0 { [case.first, case.second] } else { [case.second, case.first] };
        let mut words: Vec<String> = Vec::new();
        for k in 0..2 {
            let piece = g.world.plans[at].pieces[picks[k]];
            face(&mut g, &case.spec, &piece);
            search(&mut g);
            words.push(window(&g));
            survival_mut(&mut g).close_container();
        }
        if turn == 1 {
            words.swap(0, 1);
        }
        got.push(format!("{} | {}", words[0], words[1]));
    }
    if got.len() == 2 {
        println!("      {}", got[0]);
    }
    c.line(got.len() == 2 && got[0] == got[1] && got[0].contains(" x"), "the order of the searches changes nothing");
}

// A body before the player.
fn body(g: &mut Game, id: u32) {
    let yaw = g.ch.yaw;
    let x = g.ch.x - (sin(yaw) as f64) * 40.0;
    let y = g.ch.y - (cos(yaw) as f64) * 40.0;
    let z = g.ch.z;
    survival_mut(g).loot.bodies.clear();
    survival_mut(g).loot.bodies.push(BodyRef { id: id, kind: foe::POLICE, x: x, y: y, z: z });
}

fn stops(c: &mut Check) {
    let mut g = new_game();
    quiet(&mut g, 0, 5);
    survival_mut(&mut g).loot.ground.clear();
    body(&mut g, 3);
    quiet(&mut g, 0, 1);
    c.line(prompt(&g) == "Search body", "a body in front can be searched");
    press_e(&mut g);
    quiet(&mut g, 0, 30);
    let under_way = survival(&g).search_progress().is_some();
    quiet(&mut g, KEY_UP, 30);
    c.line(under_way && survival(&g).search_progress().is_none() && survival(&g).loot.container.is_none(), "walking off ends a search");

    body(&mut g, 4);
    quiet(&mut g, 0, 40);
    survival_mut(&mut g).sneaking = true;
    press_e(&mut g);
    let (x, y, z, yaw) = (g.ch.x, g.ch.y, g.ch.z, g.ch.yaw);
    let bx = x + (sin(yaw) as f64) * 30.0;
    let by = y + (cos(yaw) as f64) * 30.0;
    survival_mut(&mut g).foes.spawn(foe::WALKER, bx, by, z, yaw, Mind::Hunt, false);
    let mut struck = false;
    for _i in 0..(3 * SECOND) {
        frame(&mut g, &input(0, 0));
        if survival(&g).needs.health < 100.0 {
            struck = true;
            break;
        }
    }
    c.line(struck && survival(&g).search_progress().is_none() && survival(&g).loot.container.is_none(), "a bite ends a search");

    survival_mut(&mut g).needs.health = 100.0;
    survival_mut(&mut g).needs.bleeding = 0;
    body(&mut g, 5);
    quiet(&mut g, 0, 40);
    press_e(&mut g);
    let mut frames = 0;
    let mut quietly = 0;
    while survival(&g).search_progress().is_some() && frames < 8 * SECOND {
        survival_mut(&mut g).foes.list.clear();
        frame(&mut g, &input(0, 0));
        frames += 1;
        let s = survival(&g);
        for i in 0..s.foes.noises.len() {
            if s.foes.noises[i].radius == loot::NOISE_RADIUS * loot::SNEAK_NOISE {
                quietly += 1;
            }
        }
    }
    println!("      a body, sneaking, {} frames: {}", frames, window(&g));
    c.line(frames >= 178 && frames <= 182 && quietly == 3 && survival(&g).loot.container.is_some(), "sneaking, a body takes 3 s instead of 1.5 and is heard half as far");
    survival_mut(&mut g).act(Action::TakeAll);
    survival_mut(&mut g).act(Action::Close);
    quiet(&mut g, 0, 2);
    let left = prompt(&g);
    c.line(survival(&g).loot.container.is_none() && left != "Search body", "a searched and emptied body is done with");

    // the bag opened during a search goes into the container's window: E, which closes that, closes both
    body(&mut g, 6);
    quiet(&mut g, 0, 40);
    survival_mut(&mut g).sneaking = false;
    press_e(&mut g);
    quiet(&mut g, 0, 10);
    quiet(&mut g, KEY_I, 1);
    let early = survival(&g).bag_open && survival(&g).search_progress().is_some();
    quiet(&mut g, 0, 3 * SECOND);
    let shown = survival(&g).loot.container.is_some();
    survival_mut(&mut g).act(Action::TakeAll);
    quiet(&mut g, 0, 2);
    quiet(&mut g, KEY_E, 1);
    quiet(&mut g, 0, 1);
    c.line(early && shown && !survival(&g).ui_open(), "E closes a container and the bag that was opened during its search");

    // a real one: a walker in front is killed, and what it carried can be taken once
    survival_mut(&mut g).loot.bodies.clear();
    survival_mut(&mut g).sneaking = false;
    let (x, y, z, yaw) = (g.ch.x, g.ch.y, g.ch.z, g.ch.yaw);
    survival_mut(&mut g).foes.spawn(foe::WALKER, x - (sin(yaw) as f64) * 40.0, y - (cos(yaw) as f64) * 40.0, z, yaw, Mind::Idle, false);
    if let Some(s) = g.survival.as_mut() {
        let at = s.foes.list.len() - 1;
        s.hurt_zombie(&g.world, at, 1000.0, false, x, y, 0.0, 0.0);
    }
    for _i in 0..SECOND {
        frame(&mut g, &input(0, 0));
    }
    let offered = prompt(&g) == "Search body";
    frame(&mut g, &input(KEY_E, 0));
    for _i in 0..(3 * SECOND) {
        frame(&mut g, &input(0, 0));
    }
    println!("      a killed walker: {}", window(&g));
    c.line(offered && survival(&g).loot.container.is_some(), "a zombie that was killed can be searched");
}

// The share of `name` in a list of weights or chances.
fn of(list: &Vec<(&'static str, f64)>, name: &str) -> f64 {
    let mut sum = 0.0;
    for k in 0..list.len() {
        if list[k].0 == name {
            sum += list[k].1;
        }
    }
    sum
}

// What the tables lead one to expect of a room, by the original's name.
fn expected(room: u8, name: &str) -> f64 {
    let min = (loot::ZONE_MIN + loot::room_count(room)).max(0);
    let max = (loot::ZONE_MAX + loot::room_count(room)).max(min);
    let mut own: Vec<(&'static str, f64)> = Vec::new();
    loot::room_weights(room, &mut own);
    let mut total = 0.0;
    let mut mine = 0.0;
    for i in 0..loot::ZONE_DISTRIBUTION.len() {
        let (n, mut w) = loot::ZONE_DISTRIBUTION[i];
        for k in 0..own.len() {
            if own[k].0 == n {
                w *= own[k].1;
            }
        }
        total += w;
        if n == name {
            mine += w;
        }
    }
    for k in 0..own.len() {
        let mut in_zone = false;
        for i in 0..loot::ZONE_DISTRIBUTION.len() {
            in_zone = in_zone || loot::ZONE_DISTRIBUTION[i].0 == own[k].0;
        }
        if !in_zone {
            total += own[k].1;
            if own[k].0 == name {
                mine += own[k].1;
            }
        }
    }
    let mut chances: Vec<(&'static str, f64)> = Vec::new();
    loot::room_collection(room, &mut chances);
    for i in 0..loot::ZONE_COLLECTION.len() {
        chances.push(loot::ZONE_COLLECTION[i]);
    }
    0.5 * ((min + max) as f64) * mine / total + of(&chances, name) / 100.0
}

// 200 houses of the world's towns, through the same rolls as the game's.
fn census(c: &mut Check) {
    let mut g = new_game();
    quiet(&mut g, 0, 5);
    let mut specs: Vec<HouseSpec> = Vec::new();
    let home = (g.ch.x, g.ch.y);
    let mut hop = 0;
    while specs.len() < HOUSES && hop < 100 {
        for i in 0..g.world.slots.len() {
            let chunk = &g.world.slots[i];
            if !chunk.live {
                continue;
            }
            for k in 0..chunk.lots.len() {
                let s = chunk.lots[k];
                if specs.len() < HOUSES && housewalk::may_open(&s) && !specs.iter().any(|o| o.lcx == s.lcx && o.lcy == s.lcy) {
                    specs.push(s);
                }
            }
        }
        hop += 1;
        g.teleport(home.0 + 13000.0 * ((hop % 10) as f64), home.1 + 13000.0 * ((hop / 10) as f64), 0.0);
        g.world.stream((g.ch.x / 1000.0).floor() as i32, (g.ch.y / 1000.0).floor() as i32, 6, 0);
    }
    let names = ["food", "water", "bandage", "medkit", "bat", "knife", "shotgun", "rifle", "ammo9", "shells", "ammo308", "cloth"];
    let mut pieces_of = [0.0f64; item::COUNT]; // loot pieces (one stack) by item
    let mut hoped = [0.0f64; 12];
    let mut rooms = 0;
    let mut floor_things = 0;
    let mut has: Vec<(bool, bool)> = Vec::new(); // a pistol or bat, and rounds
    let mut rolled: Vec<Rolled> = Vec::new();
    for h in 0..specs.len() {
        let s = specs[h];
        let mut slot = PlanSlot::new(&g.world.seed, &s, 0, 0);
        while !slot.ready() {
            slot.furnish_next(&g.world.seed, &s);
        }
        let house = survival(&g).house_loot_seed(&g.world, &s);
        let mut weapon = false;
        let mut rounds = false;
        for floor in 0..(s.storeys as usize) {
            for room in 0..slot.plan.floors[floor].rooms.len() {
                let kind = slot.plan.floors[floor].rooms[room].kind;
                rooms += 1;
                for i in 0..names.len() {
                    hoped[i] += expected(kind, names[i]);
                }
                room_things(house, &slot.pieces, floor, room, kind, &mut rolled);
                for i in 0..rolled.len() {
                    let id = rolled[i].stack.item;
                    pieces_of[id as usize] += 1.0;
                    if rolled[i].at == loot::NOWHERE {
                        floor_things += 1;
                    }
                    weapon = weapon || id == item::BAT || id == item::PISTOL;
                    rounds = rounds || id == item::AMMO_9 || id == item::SHELLS || id == item::AMMO_308;
                }
            }
        }
        has.push((weapon, rounds));
    }
    let n = specs.len().max(1) as f64;
    println!("      {} houses, {:.2} rooms each, {:.2} things on the floor each", specs.len(), rooms as f64 / n, floor_things as f64 / n);
    println!("      item              per house   original's tables (pieces of loot)");
    let ids = [item::BEANS, item::WATER, item::BANDAGE, item::MEDKIT, item::BAT, item::KNIFE, item::SHOTGUN, item::RIFLE, item::AMMO_9, item::SHELLS, item::AMMO_308, item::CLOTH];
    for i in 0..ids.len() {
        let mut got = pieces_of[ids[i] as usize];
        if names[i] == "food" {
            got = 0.0;
            for id in 0..item::COUNT {
                if item::def(id as u8).kind == item::Kind::Food {
                    got += pieces_of[id];
                }
            }
        }
        println!("      {:<16}  {:9.3}   {:9.3}", names[i], got / n, hoped[i] / n);
    }
    println!("      {:<16}  {:9.3}   (ours)", "pistol", pieces_of[item::PISTOL as usize] / n);
    let groups = has.len() / 5;
    let mut good = 0;
    let mut pistols = 0;
    for k in 0..groups {
        let mut weapon = false;
        let mut rounds = false;
        for i in 0..5 {
            weapon = weapon || has[k * 5 + i].0;
            rounds = rounds || has[k * 5 + i].1;
        }
        if weapon && rounds {
            good += 1;
        }
    }
    for h in 0..has.len() {
        if has[h].0 {
            pistols += 1;
        }
    }
    println!("      a pistol or bat in {} of {} houses; with rounds too in {} of {} streets of five", pistols, has.len(), good, groups);
    c.line(specs.len() == HOUSES && groups > 0 && good * 10 >= groups * 9, "nine streets of five houses in ten have a pistol or bat and rounds");
}

pub fn run(c: &mut Check) {
    dropped(c);
    underfoot(c);
    start(c);
    if let Some(case) = house(c) {
        order(c, &case);
    }
    stops(c);
    census(c);
}

// `survivalcheck golden-loot`: prints the tables, and rolls with the numbers they were made from, for
// tools/golden/survival-loot.mjs. True if that was asked for.
pub fn golden_asked() -> bool {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "golden-loot" {
        golden();
        return true;
    }
    false
}

fn pairs(list: &Vec<(&'static str, f64)>) -> String {
    let mut out = String::from("-");
    for i in 0..list.len() {
        out.push_str(&format!(" {}:{}", list[i].0, list[i].1));
    }
    out
}

fn golden() {
    println!("search {} {} {} {} {} {} {} {}", loot::SEARCH_SECONDS, loot::BODY_SECONDS, loot::REACH, loot::BODY_REACH, loot::NOISE_RADIUS, loot::SNEAK_TIME, loot::SNEAK_NOISE, loot::MOVE_TOLERANCE);
    let mut zone: Vec<(&'static str, f64)> = Vec::new();
    let mut chances: Vec<(&'static str, f64)> = Vec::new();
    for i in 0..loot::ZONE_DISTRIBUTION.len() {
        zone.push(loot::ZONE_DISTRIBUTION[i]);
    }
    for i in 0..loot::ZONE_COLLECTION.len() {
        chances.push(loot::ZONE_COLLECTION[i]);
    }
    println!("zone {} {} {} | {}", loot::ZONE_MIN, loot::ZONE_MAX, pairs(&zone), pairs(&chances));
    let rooms = ["hall", "living", "kitchen", "bedroom", "bathroom"];
    for r in 0..rooms.len() {
        loot::room_weights(r as u8, &mut zone);
        loot::room_collection(r as u8, &mut chances);
        println!("room {} {} {} | {}", rooms[r], loot::room_count(r as u8), pairs(&zone), pairs(&chances));
    }
    let kinds = ["walker", "feral", "police", "soldier", "brute"];
    let ids = [foe::WALKER, foe::FERAL, foe::POLICE, foe::SOLDIER, foe::BRUTE];
    for k in 0..kinds.len() {
        loot::body_row(ids[k], &mut chances);
        println!("zombie {} {} | {}", kinds[k], pairs(&chances), loot::body_amount(ids[k], item::DIRTY_CLOTHES));
    }
    let pieces = [(loot::NIGHTSTAND, "nightstand"), (loot::WARDROBE, "wardrobe"), (loot::DRESSER, "dresser"), (loot::DESK, "desk"), (loot::BOOKSHELF, "bookshelf"), (loot::TV, "tvStand"), (loot::TABLE, "table"), (loot::COUNTER, "counter"), (loot::FRIDGE, "fridge"), (loot::SINK, "sinkUnit"), (loot::BASIN, "sinkUnit"), (loot::BATH, "bath"), (loot::TOILET, "toilet")];
    for i in 0..pieces.len() {
        let list = loot::loot_list(pieces[i].0);
        let mut line = format!("list {} ", pieces[i].1);
        for k in 0..list.len() {
            if !list[k].is_empty() {
                if k > 0 {
                    line.push(',');
                }
                line.push_str(list[k]);
            }
        }
        println!("{}", line);
    }
    let mut names: Vec<&'static str> = Vec::new();
    for case in 0..2000u32 {
        let room = (case % 5) as u8;
        let mut rng = Rng::new(case * 7 + 1);
        let mut copy = rng;
        loot::roll_room(&mut rng, room, &mut names);
        let mut rolls = String::new();
        while copy.state != rng.state {
            rolls.push_str(&format!(" {}", copy.next_f32() as f64));
        }
        println!("roll {} |{} | {}", rooms[room as usize], rolls, names.join(","));
    }
    for case in 0..1000u32 {
        let k = (case % 5) as usize;
        let mut rng = Rng::new(case * 11 + 5);
        let mut copy = rng;
        loot::roll_body(&mut rng, ids[k], &mut names);
        let mut rolls = String::new();
        while copy.state != rng.state {
            rolls.push_str(&format!(" {}", copy.next_f32() as f64));
        }
        let mut got = String::new();
        for i in 0..names.len() {
            // "?": a thing with no item here, so no amount
            let amount = match names[i] {
                "dirtyClothes" => format!("{}", loot::body_amount(ids[k], item::DIRTY_CLOTHES)),
                "ammo9" => format!("{}", loot::body_amount(ids[k], item::AMMO_9)),
                "shells" => format!("{}", loot::body_amount(ids[k], item::SHELLS)),
                "bandage" => format!("{}", loot::body_amount(ids[k], item::BANDAGE)),
                "mre" => format!("{}", loot::body_amount(ids[k], item::MRE)),
                "rationBar" => format!("{}", loot::body_amount(ids[k], item::RATION_BAR)),
                "chocolate" => format!("{}", loot::body_amount(ids[k], item::CHOCOLATE)),
                _ => String::from("?"),
            };
            if i > 0 {
                got.push(',');
            }
            got.push_str(&format!("{}:{}", names[i], amount));
        }
        println!("body {} |{} | {}", kinds[k], rolls, got);
    }
}
