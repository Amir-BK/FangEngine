// The loot slice's checks: what is dropped lies there and can be picked up, a new life finds things near it, a real house is
// walked into and a thing on its furniture picked up, what was taken stays taken after the house was unloaded, the order of the
// visits changes nothing, searches of bodies stop as they should, what 200 houses of the world hold on average, and that in 200
// houses every thing lies on something, stands in nothing and can be reached. `golden` prints the tables and rolls for
// tools/golden/survival-loot.mjs.

use std::time::Instant;
use fang::host::{KEY_BRAKE, KEY_E, KEY_F, KEY_I, KEY_RESTART, KEY_UP};
use fang::math::{atan2, cos, sin, PI};
use fang::rng::Rng;
use survival::foe;
use survival::bag::Stack;
use survival::{fit, item, weapon};
use survival::loot::{self, Rolled};
use survival::senses::Mind;
use worldgen::edits::chunk_of;
use worldgen::furnish::{Piece, REMOVED};
use worldgen::terrain::Ctx;
use worldlib::doors::Doors;
use worldlib::furniture::{add_fronts, add_hollow, add_piece, opens, Place};
use worldlib::gfx::Pal;
use worldlib::shapes::pt;
use worldlib::spots::{Bounds, LEAN};
use fang::batch::Batch;
use worldlib::mats::MAT_INDOOR;
use worldgen::houseplan::OPEN_FRONT;
use worldlib::character::Boom;
use worldlib::game::{Game, MOUSE_SENS};
use worldlib::housewalk::{self, HouseWalk, PlanSlot};
use worldlib::survive::{Action, Aim, EventKind};
use worldlib::doorways::Seeker;
use worldlib::shelves::{place_vertex, Shelves, Thing, NO_KEY, ON_GROUND};
use worldlib::walker;
use worldlib::survive_loot::{item_meshes, lay_house, lay_house_with, roll_for, things_in, BodyRef};
use worldlib::town::HouseSpec;

use survival::bag::{Cell, BACK, FITTED, HANDS, TOP};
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
        s.command("give", "water 1");
    }
    quiet(&mut g, KEY_I, 1);
    c.line(survival(&g).bag_open && survival(&g).ui_open(), "I opens the bag");
    let cell = survival(&g).bag.find(item::WATER).unwrap_or(Cell::on(HANDS));
    survival_mut(&mut g).act(Action::Select(cell));
    quiet(&mut g, 0, 1);
    quiet(&mut g, KEY_BRAKE, 1);
    c.line(survival(&g).bag.count(item::WATER) == 0 && survival(&g).loot.ground.len() == 1, "X drops what is selected");
    quiet(&mut g, KEY_I, 1);
    quiet(&mut g, 0, 1);
    c.line(!survival(&g).bag_open && prompt(&g) == "Take water", "I closes it, and E would pick the thing up");
    frame(&mut g, &input(KEY_E, 0));
    c.line(survival(&g).bag.count(item::WATER) == 1 && survival(&g).loot.ground.is_empty() && seen(&g, EventKind::PickedUp) == 1, "E picks it up");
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
        let t = &s.loot.ground[i];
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
pub(crate) fn open_house(g: &Game, spec: &HouseSpec) -> Option<usize> {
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

// Stacks of the window of a search, in words.
pub(crate) fn window(g: &Game) -> String {
    let mut out = String::new();
    if let Some(k) = &survival(g).loot.container {
        out.push_str(k.title);
        for i in 0..k.items.len() {
            out.push_str(&format!(", {} x{}", item::def(k.items[i].item).name, k.items[i].count));
        }
    }
    out
}

// The things lying in an open house, waiting until they are laid out.
pub(crate) fn things_of(g: &mut Game, spec: &HouseSpec) -> Vec<Thing> {
    for _n in 0..40 {
        if let Some(t) = survival(g).things_in(spec) {
            return t.clone();
        }
        quiet(g, 0, 1);
    }
    Vec::new()
}

// Things in words, in the order of their ids.
pub(crate) fn told(list: &Vec<Thing>) -> String {
    let mut sorted = list.clone();
    sorted.sort_by_key(|t| t.id);
    let mut out = String::new();
    for t in sorted.iter() {
        out.push_str(&format!(" {} x{}", item::def(t.stack.item).name, t.stack.count));
    }
    out
}

// The storey of a house that something at height z is on.
fn storey_of(spec: &HouseSpec, z: f64) -> usize {
    spec.storey_at(z - housewalk::GROUND_UP + 2.0)
}

// Turns the camera so that the middle of the view is on (x, y, z), as a hand on the mouse would.
pub(crate) fn point_at(g: &mut Game, x: f64, y: f64, z: f64) {
    g.ch.yaw = atan2(-(x - g.ch.x) as f32, -(y - g.ch.y) as f32);
    g.boom = Boom::new(g.ch.yaw);
    quiet(g, 0, 3);
    for _n in 0..5 {
        let (dx, dy, dz) = (x - g.cam.x, y - g.cam.y, z - g.cam.alt);
        let mut turn = atan2(-dx as f32, -dy as f32) - g.cam.yaw;
        while turn > PI {
            turn -= 2.0 * PI;
        }
        while turn < -PI {
            turn += 2.0 * PI;
        }
        let pitch = atan2(dz as f32, (dx * dx + dy * dy).sqrt() as f32);
        let tilt = g.boom.tilt + (g.cam.pitch - pitch);
        g.boom.yaw += turn;
        g.boom.look(0.0, tilt - g.boom.tilt);
        quiet(g, 0, 2);
    }
}

// The middle of a thing, where one looks to take it (in a drawer: with the drawer out).
fn middle(t: &Thing) -> (f64, f64, f64) {
    if t.inside {
        let at = t.out(1.0);
        (at.0, at.1, t.z + t.tall * 0.5)
    } else if t.lean {
        let out = 0.5 * t.tall / (sin(LEAN) as f64) * (cos(LEAN) as f64);
        (t.x + (cos(t.turn) as f64) * out, t.y + (sin(t.turn) as f64) * out, t.z + t.tall * 0.5)
    } else {
        (t.x, t.y, t.z + t.tall * 0.5)
    }
}

// How far the front of the piece kept under `key` is open, in an open house; None if it has no such piece.
fn swing_of(g: &Game, spec: &HouseSpec, key: u32) -> Option<f64> {
    survival(g).openings_in(spec)?.iter().find(|o| o.key == key).map(|o| o.swing)
}

// Sets the figure down where a walker can stand before the front of the piece kept under `key` and looks at it, until E would
// work that one. False if there is no such place.
fn stand_at_front(g: &mut Game, spec: &HouseSpec, key: u32) -> bool {
    let (cx, cy, z, fx, fy, out, up) = match survival(g).openings_in(spec).and_then(|l| l.iter().find(|o| o.key == key)) {
        Some(o) => {
            let p = &o.piece;
            let d = if p.turn % 2 == 0 { p.hy * 2.0 } else { p.hx * 2.0 };
            (o.cx, o.cy, o.z, o.fx, o.fy, d * 0.5, (p.height * 0.5).min(45.0))
        }
        None => return false,
    };
    let floor = spec.level(storey_of(spec, z) as i32) + housewalk::GROUND_UP;
    let mut tries = 0;
    for far in [20.0, 30.0, 14.0, 40.0] {
        for side in [0.0, 10.0, -10.0, 20.0, -20.0] {
            let (x, y) = (cx + fx * (out + far) + fy * side, cy + fy * (out + far) - fx * side);
            let (mut px, mut py) = (x, y);
            if !g.world.indoors(x, y, floor + 5.0) || g.world.push_houses(&mut px, &mut py, 12.5, floor) || (g.world.stand(x, y, floor) - floor).abs() > 2.0 {
                continue;
            }
            g.ch.place(x, y, 0.0);
            g.ch.z = floor;
            point_at(g, cx + fx * out, cy + fy * out, z + up);
            if survival(g).marked_front() == Some(key) {
                return true;
            }
            tries += 1;
            if tries > 8 {
                return false;
            }
        }
    }
    false
}

// Opens a shut piece with E, as a player would.
fn open_piece(g: &mut Game, spec: &HouseSpec, key: u32) -> bool {
    if swing_of(g, spec, key) == Some(1.0) {
        return true;
    }
    if !stand_at_front(g, spec, key) {
        return false;
    }
    press_e(g);
    quiet(g, 0, 30);
    swing_of(g, spec, key) == Some(1.0)
}

// Sets the figure down where a walker can stand near the thing and looks at it, until E would take that thing. False if there is
// no such place.
pub(crate) fn stand_to_take(g: &mut Game, spec: &HouseSpec, t: &Thing) -> bool {
    if t.inside && !open_piece(g, spec, t.piece) {
        return false;
    }
    let k = storey_of(spec, t.z);
    let z = spec.level(k as i32) + housewalk::GROUND_UP;
    let (tx, ty, tz) = middle(t);
    let mut tries = 0;
    for r in [24.0, 34.0, 16.0, 44.0, 10.0] {
        for n in 0..16 {
            let a = (n as f32) * 0.3927;
            let (x, y) = (tx + (cos(a) as f64) * r, ty + (sin(a) as f64) * r);
            let (mut px, mut py) = (x, y);
            if !g.world.indoors(x, y, z + 5.0) || g.world.push_houses(&mut px, &mut py, 12.5, z) || (g.world.stand(x, y, z) - z).abs() > 2.0 {
                continue;
            }
            let (sx, sy) = if t.inside { t.front } else { (tx, ty) };
            if g.world.sight_blocked([x, y, z + 40.0], [sx, sy, tz], &mut Vec::new()).is_some() {
                continue;
            }
            g.ch.place(x, y, 0.0);
            g.ch.z = z;
            point_at(g, tx, ty, tz);
            if survival(g).marked_thing() == Some(t.id) {
                return true;
            }
            tries += 1;
            if tries > 12 {
                return false;
            }
        }
    }
    false
}

// Picks a thing up as a player would; true if it is gone from the house.
pub(crate) fn take(g: &mut Game, spec: &HouseSpec, t: &Thing) -> bool {
    if !stand_to_take(g, spec, t) {
        return false;
    }
    press_e(g);
    !things_of(g, spec).iter().any(|o| o.id == t.id)
}

// The open houses, near first.
pub(crate) fn open_specs(g: &Game) -> Vec<HouseSpec> {
    let mut specs: Vec<HouseSpec> = Vec::new();
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            specs.push(g.world.slots[i].open[k].spec);
        }
    }
    let (x, y) = (g.ch.x, g.ch.y);
    specs.sort_by(|a, b| ((a.lcx - x).abs() + (a.lcy - y).abs()).total_cmp(&((b.lcx - x).abs() + (b.lcy - y).abs())));
    specs
}

struct Case {
    spec: HouseSpec,
    first: Thing,  // walked to and taken
    second: Thing, // another, on another piece
}

fn same_place(a: &Thing, b: &Thing) -> bool {
    a.x == b.x && a.y == b.y && a.z == b.z && a.turn == b.turn && a.stack.item == b.stack.item && a.stack.count == b.stack.count
}

// A real house: in at the front door on foot, pick up, leave until it is gone, come back.
fn house(c: &mut Check) -> Option<Case> {
    let mut g = new_game();
    quiet(&mut g, 0, 600);
    survival_mut(&mut g).loot.ground.clear();
    let specs = open_specs(&g);
    let mut walked: Option<Case> = None;
    let mut tried = 0;
    for h in 0..specs.len() {
        let spec = specs[h];
        let at = match open_house(&g, &spec) {
            Some(p) => p,
            None => continue,
        };
        // things on furniture of the ground floor, on two pieces
        let mut on: Vec<Thing> = things_of(&mut g, &spec);
        on.retain(|t| t.piece != NO_KEY && !t.inside && storey_of(&spec, t.z) == 0);
        for n in 0..on.len() {
            let t = on[n];
            let other = match on.iter().find(|o| o.piece != t.piece) {
                Some(o) => *o,
                None => break,
            };
            if !stand_to_take(&mut g, &spec, &t) {
                continue;
            }
            let (ga, gf) = housewalk::to_local(&spec, g.ch.x, g.ch.y);
            set_all_doors(&mut g, true);
            let way = way_in(&g, &spec, at, ga, gf);
            if way.len() == 0 || tried >= 12 {
                continue;
            }
            tried += 1;
            put(&mut g, &spec, way[0].0, way[0].1, 0.0);
            let outside = !survival(&g).player.indoors;
            if !walk(&mut g, &spec, &way) {
                continue;
            }
            let inside = survival(&g).player.indoors;
            let (x, y, z) = middle(&t);
            point_at(&mut g, x, y, z);
            if !inside || !outside || survival(&g).marked_thing() != Some(t.id) {
                continue;
            }
            walked = Some(Case { spec: spec, first: t, second: other });
            break;
        }
        if walked.is_some() {
            break;
        }
    }
    c.line(walked.is_some(), "a real house is walked into through its front door, up to a thing that lies on its furniture");
    let case = walked?;
    let spec = case.spec;
    let first = case.first;
    println!("      it stands at {} {}: {} on a piece, {} units up", g.ch.x.floor() as i64, g.ch.y.floor() as i64, item::def(first.stack.item).name, (first.z - floor_z(&spec)).floor() as i64);
    c.line(prompt(&g) == format!("Take {}", short(first.stack.item)), &format!("E offers to take it: {}", prompt(&g)));
    let before = survival(&g).bag.count(first.stack.item);
    quiet(&mut g, 0, 1);
    frame(&mut g, &input(KEY_E, 0));
    let s = survival(&g);
    let there = s.events.iter().any(|e| e.kind == EventKind::PickedUp && e.x == first.x && e.y == first.y && e.z == first.z);
    c.line(s.bag.count(first.stack.item) == before + first.stack.count as u32 && there && s.loot.search.is_none() && s.loot.container.is_none(), "E picks it up at once, heard from where it lay: no search, no window");
    let kept = things_of(&mut g, &spec);
    c.line(!kept.iter().any(|t| t.id == first.id), "and it is gone from where it lay");

    // away until the house and its plan are gone
    let home = (g.ch.x, g.ch.y);
    g.teleport(home.0 + 40000.0, home.1 + 40000.0, 0.0);
    quiet(&mut g, 0, 600);
    let gone = open_house(&g, &spec).is_none() && housewalk::find_plan(&g.world.plans, &spec).is_none() && survival(&g).things_in(&spec).is_none();
    let built = g.world.interiors_built;
    g.teleport(home.0, home.1, 0.0);
    quiet(&mut g, 0, 900);
    c.line(gone && open_house(&g, &spec).is_some() && g.world.interiors_built > built, "the house is unloaded and built again");
    let again = things_of(&mut g, &spec);
    let as_left = again.len() == kept.len() && kept.iter().all(|k| again.iter().any(|a| a.id == k.id && same_place(a, k)));
    c.line(as_left && !again.iter().any(|t| t.id == first.id), "what was taken is still taken, and everything else lies where it lay");

    // a full bag: the thing stays
    survival_mut(&mut g).bag.clear(); // (or rounds would still go onto those of their kind)
    survival_mut(&mut g).bag.add(item::NAILS, 60000);
    let second = case.second;
    let can = stand_to_take(&mut g, &spec, &second);
    let had = survival(&g).bag.count(second.stack.item);
    press_e(&mut g);
    let stays = things_of(&mut g, &spec).iter().any(|t| t.id == second.id && same_place(t, &second));
    let full = survival(&g).bag.count(second.stack.item) == had;
    c.line(can && (full == stays), "with a full bag what does not go in stays where it lies");
    Some(case)
}

// How many vertices the things and fronts round the player are drawn with.
fn drawn(g: &Game) -> usize {
    let mut b = Batch::new();
    survival(g).props(g.ox, g.oy, &mut b);
    b.positions.len()
}

// Opening and shutting: a house with a thing behind a door that swings.
// Before a piece that opens, looking at its front and never moving: E opens it, E again takes what is in it, thing by thing, and only
// then E shuts it.
fn emptied_then_shut(c: &mut Check) {
    let mut g = new_game();
    quiet(&mut g, 0, 600);
    survival_mut(&mut g).loot.ground.clear();
    let specs = open_specs(&g);
    let (mut tried, mut good, mut most) = (0, 0, 0);
    let mut bad = String::new();
    for h in 0..specs.len() {
        let spec = specs[h];
        let list = things_of(&mut g, &spec);
        let mut keys: Vec<u32> = Vec::new();
        for t in list.iter() {
            if t.inside && !keys.contains(&t.piece) {
                keys.push(t.piece);
            }
        }
        for key in keys {
            if tried >= 30 || swing_of(&g, &spec, key) != Some(0.0) || !stand_at_front(&mut g, &spec, key) {
                continue;
            }
            tried += 1;
            survival_mut(&mut g).bag.clear();
            survival_mut(&mut g).bag.add(item::TACTICAL_PACK, 1);
            let count = list.iter().filter(|t| t.inside && t.piece == key).count();
            most = most.max(count);
            press_e(&mut g);
            quiet(&mut g, 0, 30);
            let mut n = 0;
            while n < count && survival(&g).marked_front() != Some(key) {
                press_e(&mut g);
                quiet(&mut g, 0, 30);
                n += 1;
            }
            let left = things_of(&mut g, &spec).iter().filter(|t| t.inside && t.piece == key).count();
            let words = prompt(&g);
            press_e(&mut g);
            quiet(&mut g, 0, 30);
            if left == 0 && words.starts_with("Close ") && swing_of(&g, &spec, key) == Some(0.0) {
                good += 1;
            } else {
                bad.push_str(&format!(" [{} left of {}, then {}]", left, count, words));
            }
        }
    }
    println!("      {} of {} pieces, the fullest with {} things{}", good, tried, most, bad);
    c.line(tried >= 5 && good == tried, "E, again and again before a front: opened, emptied, then shut");
}

// Before a shut front with several things behind it, so that some are left when one is taken: its house and one of them.
fn before_a_front(g: &mut Game) -> Option<(HouseSpec, Thing)> {
    for (n, (x, y)) in crate::harness::STREETS.iter().enumerate() {
        if n > 0 {
            g.teleport(*x, *y, 0.0);
        }
        quiet(g, 0, 600);
        survival_mut(g).loot.ground.clear();
        let specs = open_specs(g);
        for h in 0..specs.len() {
            let list = things_of(g, &specs[h]);
            for t in list.iter() {
                let behind = list.iter().filter(|o| o.piece == t.piece && o.inside).count();
                if behind >= 2 && t.inside && swing_of(g, &specs[h], t.piece) == Some(0.0) && stand_at_front(g, &specs[h], t.piece) {
                    return Some((specs[h], *t));
                }
            }
        }
    }
    None
}

// A jacket and a pack in a wardrobe that stands open, out of the bag's window onto the body: dragged there, or taken by a click with
// a bat in the hands. Each leaves the wardrobe once, and the T-shirt is not lost.
fn clothes_from_the_window(c: &mut Check, dragged: bool) {
    let mut g = new_game();
    let t = match before_a_front(&mut g) {
        Some(v) => v.1,
        None => {
            c.line(false, "a house with two things behind a shut front");
            return;
        }
    };
    press_e(&mut g);
    quiet(&mut g, 0, 30);
    let mut kinds = vec![item::DAYPACK, item::JACKET];
    let mut put: Vec<u64> = Vec::new();
    for h in survival_mut(&mut g).loot.shelves.houses.iter_mut() {
        for o in h.things.iter_mut() {
            if o.piece == t.piece && o.inside && (o.x - t.x).abs().max((o.y - t.y).abs()) < 200.0 {
                if let Some(what) = kinds.pop() {
                    o.stack = Stack { item: what, count: 1 };
                    put.push(o.id);
                }
            }
        }
    }
    survival_mut(&mut g).bag = survival::bag::Bag::new();
    if !dragged {
        survival_mut(&mut g).bag.add(item::BAT, 1);
    }
    quiet(&mut g, KEY_I, 1);
    quiet(&mut g, 0, 2);
    let mut asked = 0;
    for (what, place) in [(item::JACKET, TOP), (item::DAYPACK, BACK)] {
        let id = survival(&g).loot.within.iter().find(|w| w.stack.item == what && put.contains(&w.n)).map(|w| w.id);
        if let Some(id) = id {
            asked += 1;
            survival_mut(&mut g).act(if dragged { Action::TakeGround { id: id, to: Cell::on(place), turned: false, count: 1 } } else { Action::PickUp(id) });
            quiet(&mut g, 0, 2);
        }
    }
    let s = survival(&g);
    let on = |p: u8| s.bag.list.iter().find(|e| e.place == p).map(|e| e.item);
    let still = s.loot.shelves.houses.iter().map(|h| h.things.iter().filter(|o| put.contains(&o.id) && (o.x - t.x).abs().max((o.y - t.y).abs()) < 200.0).count()).sum::<usize>();
    let once = s.bag.count(item::JACKET) == 1 && s.bag.count(item::DAYPACK) == 1 && still == 0 && !s.loot.within.iter().any(|w| put.contains(&w.n));
    let shirts = s.loot.ground.iter().filter(|o| o.stack.item == item::TEE).count();
    let shirt = if dragged { on(HANDS) == Some(item::TEE) && shirts == 0 } else { on(HANDS) == Some(item::BAT) && shirts == 1 && s.bag.count(item::TEE) == 0 };
    println!("      on the body {:?} and {:?}, in the hands {:?}, left in it {}, T-shirts on the ground {}", on(TOP).map(|i| item::def(i).name), on(BACK).map(|i| item::def(i).name), on(HANDS).map(|i| item::def(i).name), still, shirts);
    c.line(asked == 2 && on(TOP) == Some(item::JACKET) && on(BACK) == Some(item::DAYPACK) && once && shirt, if dragged { "a jacket and a pack are dragged out of an open wardrobe onto the body, the T-shirt into the hands" } else { "with a bat in hand a click on each puts them on, and the T-shirt lies on the ground" });
}

// A suppressor in a wardrobe that stands open, and a pistol in the hands: the gun's row takes it once it is in the bag and not before
// (docs/design/arms.md), as with things on the ground.
fn a_part_from_the_window(c: &mut Check) {
    let mut g = new_game();
    g.arms_on = true;
    let t = match before_a_front(&mut g) {
        Some(v) => v.1,
        None => {
            c.line(false, "a house with two things behind a shut front");
            return;
        }
    };
    press_e(&mut g);
    quiet(&mut g, 0, 30);
    let mut put = None;
    for h in survival_mut(&mut g).loot.shelves.houses.iter_mut() {
        for o in h.things.iter_mut() {
            if put.is_none() && o.piece == t.piece && o.inside && (o.x - t.x).abs().max((o.y - t.y).abs()) < 200.0 {
                o.stack = Stack { item: item::SUPPRESSOR, count: 1 };
                put = Some(o.id);
            }
        }
    }
    survival_mut(&mut g).bag = survival::bag::Bag::new();
    survival_mut(&mut g).bag.add(item::PISTOL, 1);
    quiet(&mut g, KEY_I, 1);
    quiet(&mut g, 0, 2);
    let id = survival(&g).loot.within.iter().find(|w| Some(w.n) == put).map_or(0, |w| w.id);
    let on = |g: &Game| survival(g).fitted.on(weapon::PISTOL)[fit::MUZZLE];
    survival_mut(&mut g).act(Action::TakeGround { id: id, to: Cell::new(FITTED, fit::MUZZLE as u8, 0), turned: false, count: 1 });
    quiet(&mut g, 0, 1);
    let s = survival(&g);
    let stays = s.gun_in_hands() == Some(weapon::PISTOL) && s.loot.within.iter().any(|w| w.id == id) && on(&g).is_none() && s.bag.count(item::SUPPRESSOR) == 0 && !s.events.iter().any(|e| e.kind == EventKind::NoRoom);
    survival_mut(&mut g).act(Action::PickUp(id));
    quiet(&mut g, 0, 2);
    let cell = survival(&g).bag.find(item::SUPPRESSOR);
    if let Some(at) = cell {
        survival_mut(&mut g).act(Action::Use(at));
    }
    quiet(&mut g, 0, 2);
    let s = survival(&g);
    println!("      in the window {}, stays where it is {}, in the bag {}, on the gun {}", id != 0, stays, cell.is_some(), on(&g) == Some(item::SUPPRESSOR));
    c.line(id != 0 && stays && cell.is_some() && on(&g) == Some(item::SUPPRESSOR) && s.bag.count(item::SUPPRESSOR) == 0 && !s.loot.within.iter().any(|w| w.id == id), "a part in an open wardrobe goes onto the gun in the hands once it is in the bag, not before");
}

// The things of a house in the bag's window: those behind a front are in its list while that stands open, and can be taken from it.
fn from_the_window(c: &mut Check) {
    let mut g = new_game();
    let (spec, t) = match before_a_front(&mut g) {
        Some(v) => v,
        None => {
            c.line(false, "a house with two things behind a shut front");
            return;
        }
    };
    let mine: Vec<Thing> = things_of(&mut g, &spec).iter().filter(|o| o.piece == t.piece && o.inside).map(|o| *o).collect();
    let _ = stand_at_front(&mut g, &spec, t.piece);
    let left = |g: &mut Game| -> usize { things_of(g, &spec).iter().filter(|o| o.piece == t.piece && o.inside).count() };
    // which of them the window has: (its id there, the item)
    let listed = |g: &Game| -> Vec<(u32, item::ItemId)> {
        let s = survival(g);
        let view = s.window_view(worldlib::people::Outfit::default());
        let theirs = |id: u32| s.loot.within.iter().any(|w| w.id == id && mine.iter().any(|o| o.id == w.n));
        view.near.iter().filter(|n| theirs(n.id)).map(|n| (n.id, n.item)).collect()
    };
    survival_mut(&mut g).bag.list.clear();
    quiet(&mut g, KEY_I, 1);
    quiet(&mut g, 0, 2);
    let hidden = survival(&g).ui_open() && listed(&g).is_empty();
    quiet(&mut g, KEY_I, 1);
    quiet(&mut g, 0, 2);
    let forgotten = survival(&g).loot.within.is_empty();
    let _ = stand_at_front(&mut g, &spec, t.piece);
    press_e(&mut g);
    quiet(&mut g, 0, 30);
    quiet(&mut g, KEY_I, 1);
    quiet(&mut g, 0, 2);
    let first = listed(&g);
    println!("      {} things behind the front, {} in the window once it is open", mine.len(), first.len());
    c.line(hidden && forgotten && first.len() == mine.len(), "the bag's window lists what is in a piece while its front stands open");
    survival_mut(&mut g).bag.list.clear();
    if first.len() > 0 {
        survival_mut(&mut g).act(Action::PickUp(first[0].0));
    }
    quiet(&mut g, 0, 1);
    let took = first.len() > 0 && survival(&g).bag.count(first[0].1) > 0;
    let rest = listed(&g);
    c.line(took && left(&mut g) == mine.len() - 1 && rest.len() == first.len() - 1 && rest.iter().all(|r| first.contains(r)), "a click takes one of them, and the others stay what they were");
    survival_mut(&mut g).bag.list.clear();
    if rest.len() > 0 {
        survival_mut(&mut g).act(Action::TakeGround { id: rest[0].0, to: Cell::on(HANDS), turned: false, count: 1 });
    }
    quiet(&mut g, 0, 1);
    let held = rest.len() > 0 && survival(&g).bag.hand().map(|e| (e.item, e.count)) == Some((rest[0].1, 1));
    c.line(held, "and one is dragged into the hands");
    // far away it cannot be asked for any more
    let again = listed(&g);
    let (x, y) = (g.ch.x, g.ch.y);
    let before = left(&mut g);
    g.teleport(x + 400.0, y + 400.0, 0.0);
    for l in first.iter().chain(again.iter()) {
        survival_mut(&mut g).act(Action::PickUp(l.0));
    }
    quiet(&mut g, 0, 1);
    c.line(left(&mut g) == before, "nor is one taken from afar");
}

fn fronts_work(c: &mut Check) {
    let mut g = new_game();
    quiet(&mut g, 0, 600);
    survival_mut(&mut g).loot.ground.clear();
    let specs = open_specs(&g);
    let mut found: Option<(HouseSpec, Thing)> = None;
    for h in 0..specs.len() {
        let spec = specs[h];
        let list = things_of(&mut g, &spec);
        for t in list.iter() {
            if t.inside && t.slide == (0.0, 0.0) && swing_of(&g, &spec, t.piece) == Some(0.0) && stand_at_front(&mut g, &spec, t.piece) {
                found = Some((spec, *t));
                break;
            }
        }
        if found.is_some() {
            break;
        }
    }
    let (spec, t) = match found {
        Some(v) => v,
        None => {
            c.line(false, "a house with a thing behind a shut door");
            return;
        }
    };
    let mine: Vec<Thing> = things_of(&mut g, &spec).iter().filter(|o| o.piece == t.piece && o.inside).map(|o| *o).collect();
    let (meshes, _sizes) = item_meshes();
    let own: usize = mine.iter().map(|o| meshes[o.stack.item as usize].positions.len()).sum();
    println!("      behind a shut front: {}; E: {}", told(&mine), prompt(&g));
    c.line(prompt(&g).starts_with("Open "), "a shut piece offers to be opened");
    // nothing behind it is offered from anywhere before it
    let (tx, ty, tz) = middle(&t);
    let mut offered = false;
    let z = spec.level(storey_of(&spec, t.z) as i32) + housewalk::GROUND_UP;
    for r in [24.0, 34.0, 44.0] {
        for n in 0..16 {
            let a = (n as f32) * 0.3927;
            let (x, y) = (t.front.0 + (cos(a) as f64) * r, t.front.1 + (sin(a) as f64) * r);
            let (mut px, mut py) = (x, y);
            if g.world.indoors(x, y, z + 5.0) && !g.world.push_houses(&mut px, &mut py, 12.5, z) {
                g.ch.place(x, y, 0.0);
                g.ch.z = z;
                point_at(&mut g, tx, ty, tz);
                offered = offered || mine.iter().any(|o| survival(&g).marked_thing() == Some(o.id));
            }
        }
    }
    c.line(!offered, "what is behind a shut front cannot be taken");

    let back = stand_at_front(&mut g, &spec, t.piece);
    quiet(&mut g, 0, 1);
    let before = drawn(&g);
    frame(&mut g, &input(KEY_E, 0));
    let s = survival(&g);
    let opened = s.events.iter().any(|e| e.kind == EventKind::Opened && e.amount == 1.0);
    let heard = s.foes.noises.iter().filter(|n| n.radius == loot::NOISE_RADIUS).count();
    quiet(&mut g, 0, 6);
    let half = swing_of(&g, &spec, t.piece).map_or(false, |w| w > 0.2 && w < 0.8);
    quiet(&mut g, 0, 24);
    let after = drawn(&g);
    println!("      opened: {} more vertices are drawn, the things in it have {}", after as i64 - before as i64, own);
    c.line(back && opened && heard == 1 && half && swing_of(&g, &spec, t.piece) == Some(1.0), "E opens it in 0.3 s, with one noise of the loot's radius");
    c.line(after == before + own, "what is behind a shut front is not drawn, and is when it is open");
    let got = take(&mut g, &spec, &t);
    c.line(got, "a thing inside is picked up");

    // away and back: it stands open still, and what was taken is gone
    let home = (g.ch.x, g.ch.y);
    g.teleport(home.0 + 40000.0, home.1 + 40000.0, 0.0);
    quiet(&mut g, 0, 600);
    g.teleport(home.0, home.1, 0.0);
    quiet(&mut g, 0, 900);
    let still = things_of(&mut g, &spec);
    c.line(swing_of(&g, &spec, t.piece) == Some(1.0) && !still.iter().any(|o| o.id == t.id), "after the house is built again it stands open and the thing is still gone");

    // emptied (E takes what is in it before it shuts it), and shut again
    for o in mine.iter() {
        if o.id != t.id {
            take(&mut g, &spec, o);
        }
    }
    let at = stand_at_front(&mut g, &spec, t.piece);
    let words = prompt(&g);
    if at {
        press_e(&mut g);
    }
    let s = survival(&g);
    let shut = s.events.iter().any(|e| e.kind == EventKind::Opened && e.amount == 0.0);
    let silent = s.foes.noises.iter().all(|n| n.radius != loot::NOISE_RADIUS);
    quiet(&mut g, 0, 30);
    c.line(at && words.starts_with("Close ") && shut && silent && swing_of(&g, &spec, t.piece) == Some(0.0), &format!("E shuts it, unheard: {}", words));

    // sneaking, the noise is half
    survival_mut(&mut g).sneaking = true;
    let at = stand_at_front(&mut g, &spec, t.piece);
    survival_mut(&mut g).sneaking = true;
    quiet(&mut g, 0, 1);
    frame(&mut g, &input(KEY_E, 0));
    let heard = survival(&g).foes.noises.iter().any(|n| n.radius == loot::NOISE_RADIUS * loot::SNEAK_NOISE);
    c.line(at && heard, "sneaking, opening it is heard half as far");
    let told = survival(&g).drawers;
    for _k in 0..4 {
        survival_mut(&mut g).close_container();
        press_e(&mut g);
        quiet(&mut g, 0, 30);
    }
    let turns = survival(&g).drawers_seen.len();
    c.line(told >= 1 && turns >= 1 && survival(&g).drawers == told, &format!("opened again and again it holds no new note: {} pieces, {} drawers", turns, told));

    // in a car the fronts are kept too: forgotten and laid out again from the driver's seat
    if g.cars.is_none() {
        g.enable_cars();
    }
    let there = g.teleport_car();
    quiet(&mut g, 0, 5);
    quiet(&mut g, KEY_F, 1);
    quiet(&mut g, 0, 30);
    survival_mut(&mut g).loot.shelves.houses.clear();
    quiet(&mut g, 0, 300);
    let near = open_specs(&g);
    let (mut houses, mut bare) = (0, 0);
    for s in near.iter() {
        let at = match housewalk::find_plan(&g.world.plans, s) {
            Some(p) if g.world.plans[p].ready() => p,
            _ => continue,
        };
        if (s.lcx - g.ch.x).abs() > 900.0 || (s.lcy - g.ch.y).abs() > 900.0 {
            continue;
        }
        let want = g.world.plans[at].pieces.iter().filter(|p| opens(p.kind) && p.state != REMOVED && p.floor < s.storeys as usize).count();
        houses += 1;
        bare += (survival(&g).openings_in(s).map_or(0, |l| l.len()) != want) as u32;
    }
    c.line(there && g.driving() && houses > 0 && bare == 0, "from a car every open house about has its fronts");

    // death and a new life: the piece left open is shut
    g.teleport(home.0, home.1, 0.0);
    quiet(&mut g, 0, 900);
    things_of(&mut g, &spec);
    let open = swing_of(&g, &spec, t.piece) == Some(1.0);
    survival_mut(&mut g).dead = true;
    frame(&mut g, &input(KEY_RESTART, 0));
    quiet(&mut g, 0, 30);
    g.teleport(home.0, home.1, 0.0);
    quiet(&mut g, 0, 900);
    things_of(&mut g, &spec);
    c.line(open && !survival(&g).dead && swing_of(&g, &spec, t.piece) == Some(0.0), "after death, in the new life, it is shut");
}

// The same house, after others in another order, and its things taken in either order.
fn order(c: &mut Check, case: &Case) {
    let mut got: Vec<String> = Vec::new();
    for turn in 0..2 {
        let mut g = new_game();
        quiet(&mut g, 0, 600);
        survival_mut(&mut g).loot.ground.clear();
        let home = (g.ch.x, g.ch.y);
        if turn == 1 {
            // other houses first
            g.teleport(home.0 + 13000.0, home.1, 0.0);
            quiet(&mut g, 0, 600);
            g.teleport(home.0, home.1, 0.0);
            quiet(&mut g, 0, 900);
        }
        let all = things_of(&mut g, &case.spec);
        let picks = if turn == 0 { [case.first, case.second] } else { [case.second, case.first] };
        let mut ok = true;
        for k in 0..2 {
            ok = take(&mut g, &case.spec, &picks[k]) && ok;
        }
        let left = things_of(&mut g, &case.spec);
        let mut words = format!("{} things, taken {}:", all.len(), ok);
        for (list, what) in [(&all, "all"), (&left, "left")] {
            let mut sorted = list.clone();
            sorted.sort_by_key(|t| t.id);
            words.push_str(&format!(" {}", what));
            for t in sorted.iter() {
                words.push_str(&format!(" {}x{}@{},{},{}", t.stack.item, t.stack.count, t.x.floor() as i64, t.y.floor() as i64, t.z.floor() as i64));
            }
        }
        got.push(words);
    }
    c.line(got.len() == 2 && got[0] == got[1] && got[0].contains("taken true"), "the order of the visits and of the takings changes nothing");
}

// A batch's vertices and colours, to the bit.
fn bits(b: &Batch) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    for v in b.positions.iter() {
        out.push(v.x.to_bits());
        out.push(v.y.to_bits());
        out.push(v.z.to_bits());
    }
    for c in b.colors.iter() {
        out.push(((c.r as u32) << 16) | ((c.g as u32) << 8) | c.b as u32);
    }
    out
}

// What lies on the ground in a shared world (shelves.rs), with no server: kept as told, found by E, and drawn as the game for one draws it.
fn lies(c: &mut Check) {
    let mut g = new_game();
    quiet(&mut g, 0, 5);
    let (px, py, pz) = (g.ch.x, g.ch.y, g.ch.z);
    let grid = |v: f64| (v * 256.0 + 2147483648.0).floor() as u32;
    let at = [grid(px), grid(py), grid(pz)];
    let (x, y, z) = walker::lies_at(at);
    let mut shelves = Shelves::new(0);
    shelves.lies(7, item::APPLE, 1, at);
    shelves.lies(9, item::WATER, 2, at);
    shelves.lies(7, item::WATER, 3, at);
    let kept = shelves.lying.len() == 2 && shelves.lying[0].id == 7 && shelves.lying[0].stack.item == item::WATER && shelves.lying[0].stack.count == 3;
    shelves.lies(9, item::WATER, 0, at);
    shelves.lies(8, item::COUNT as u8, 1, at);
    c.line(kept && shelves.lying.len() == 1 && shelves.lying[0].id == 7, "a shared world's ground keeps a thing by its id, and only one that the game has");

    let who = Seeker { x: px, y: py, z: pz, gaze: 0.0, yaw: g.ch.yaw, struck: None };
    let aim = Aim::from_eye(&g.cam);
    let mut things = Vec::new();
    shelves.near_things(&who, &mut things);
    let found = shelves.find_target(&g.world, &who, &aim, &things, &Vec::new(), &mut Vec::new()).0;
    let good = found.map_or(false, |t| t.key.what == ON_GROUND && t.key.n == 7 && shelves.words(&t) == Some("Take water".to_string()) && shelves.wish(&t).is_none());
    c.line(good, "E would take what lies at the feet there, in the same words");

    survival_mut(&mut g).loot.shelves.houses.clear();
    survival_mut(&mut g).loot.ground.clear();
    let _ = survival_mut(&mut g).loot.lay(x, y, z, Stack { item: item::WATER, count: 3 }, Vec::new());
    let (mut one, mut many) = (Batch::new(), Batch::new());
    survival(&g).loot_props(px, py, &mut one);
    let s = &survival(&g).player;
    shelves.draw(s.x, s.y, px, py, None, &mut many);
    c.line(one.triangle_count() > 0 && bits(&one) == bits(&many), "it is drawn as the game for one draws it");
    shelves.forget_all();
    c.line(shelves.lying.is_empty(), "a new line knows of nothing on the ground");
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

// Does a triangle touch the box of half sizes `half` about the origin? (the separating axis test)
fn touches(tri: &[[f64; 3]; 3], half: [f64; 3]) -> bool {
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let edges = [sub(tri[1], tri[0]), sub(tri[2], tri[1]), sub(tri[0], tri[2])];
    let mut axes: Vec<[f64; 3]> = vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], cross(edges[0], edges[1])];
    for e in edges {
        for u in 0..3 {
            let mut unit = [0.0; 3];
            unit[u] = 1.0;
            axes.push(cross(e, unit));
        }
    }
    for a in axes {
        if dot(a, a) < 1.0e-9 {
            continue;
        }
        let r = half[0] * a[0].abs() + half[1] * a[1].abs() + half[2] * a[2].abs();
        let p = [dot(tri[0], a), dot(tri[1], a), dot(tri[2], a)];
        if p[0].min(p[1]).min(p[2]) >= r || p[0].max(p[1]).max(p[2]) <= -r {
            return false;
        }
    }
    true
}

// The height of a triangle under (x, y), if (x, y) is over it.
fn under(tri: &[[f64; 3]; 3], x: f64, y: f64) -> Option<f64> {
    let (a, b, c) = (tri[0], tri[1], tri[2]);
    let det = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
    if det.abs() < 1.0e-6 {
        return None;
    }
    let u = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / det;
    let v = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / det;
    if u < -0.001 || v < -0.001 || u + v > 1.001 {
        return None;
    }
    Some(u * a[2] + v * b[2] + (1.0 - u - v) * c[2])
}

// What is wrong with where things lie, counted over many houses.
struct Faults {
    hanging: u32,
    in_furniture: u32,
    in_walls: u32,
    in_things: u32,
    out_of_reach: u32,
    things: u32,
    on_furniture: u32,
    inside: u32,
    said: String,
}

impl Faults {
    fn note(&mut self, what: &str, h: usize, t: &Thing) {
        if self.said.len() < 600 {
            self.said.push_str(&format!(" [{} {}: house {} {} at {:.1} {:.1} {:.1}]", what, item::def(t.stack.item).name, h, t.piece, t.x, t.y, t.z));
        }
    }
}

// One thing as triangles' corners in the plan's frame, heights above the ground floor.
fn corners(walk: &HouseWalk, t: &Thing, mesh: &Batch, q: &Bounds) -> Vec<[f64; 3]> {
    let unit = pt(1.0, 0.0, 0.0).x as f64;
    mesh.positions.iter().map(|v| {
        let (x, y, z) = place_vertex(t, q, v.x as f64 / unit, v.z as f64 / unit, v.y as f64 / unit);
        let (a, f) = housewalk::to_local(&walk.spec, x, y);
        [a - walk.a0, f - walk.f0, z - walk.floor_z(0)]
    }).collect()
}

fn bounds_of(list: &Vec<[f64; 3]>) -> ([f64; 3], [f64; 3]) {
    let mut lo = [1.0e12f64; 3];
    let mut hi = [-1.0e12f64; 3];
    for p in list {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}

// The furniture of a house as triangles: its fronts `open` or shut.
fn triangles(pieces: &Vec<Piece>, pal: &Pal, open: f64) -> Vec<(u32, [[f64; 3]; 3])> {
    let unit = pt(1.0, 0.0, 0.0).x as f64;
    let mut solid: Vec<(u32, [[f64; 3]; 3])> = Vec::new();
    for (n, p) in pieces.iter().enumerate() {
        let key = worldlib::survive_loot::piece_key(n, p);
        if p.state == REMOVED {
            continue;
        }
        let mut b = Batch::new();
        if opens(p.kind) {
            add_hollow(&mut b, p, &Place::flat(), pal);
            add_fronts(&mut b, p, &Place::flat(), pal, open, MAT_INDOOR);
        } else {
            add_piece(&mut b, p, &Place::flat(), pal);
        }
        for i in 0..b.colors.len() {
            let mut tri = [[0.0; 3]; 3];
            for k in 0..3 {
                let v = b.positions[b.indices[3 * i + k] as usize];
                tri[k] = [v.x as f64 / unit, v.z as f64 / unit, v.y as f64 / unit];
            }
            solid.push((key, tri));
        }
    }
    solid
}

// The things of one house against its furniture, its walls and each other, and whether each can be got at.
fn examine(walk: &HouseWalk, pieces: &Vec<Piece>, pal: &Pal, meshes: &Vec<Batch>, bounds: &Vec<Bounds>, things: &Vec<Thing>, h: usize, out: &mut Faults) {
    let shut = triangles(pieces, pal, 0.0);
    let open = triangles(pieces, pal, 1.0);
    // (rounded to the single-precision of the meshes, a place in the house is good to a hundredth)
    let mut boxes: Vec<([f64; 3], [f64; 3])> = Vec::new();
    for t in things.iter() {
        out.things += 1;
        out.on_furniture += (t.piece != NO_KEY) as u32;
        // one in a drawer is looked at with the drawer out, the others as they lie behind shut fronts
        let mut there = *t;
        let drawn = t.slide.0 != 0.0 || t.slide.1 != 0.0;
        if drawn {
            let at = t.out(1.0);
            there.x = at.0;
            there.y = at.1;
        }
        // (that drawer alone: a wardrobe's door beside it may swing over it)
        let own = |k: u32| drawn && k == t.piece;
        let solid: Vec<[[f64; 3]; 3]> = shut.iter().filter(|q| !own(q.0)).chain(open.iter().filter(|q| own(q.0))).map(|q| q.1).collect();
        out.inside += t.inside as u32;
        let points = corners(walk, &there, &meshes[t.stack.item as usize], &bounds[t.stack.item as usize]);
        let (lo, hi) = bounds_of(&points);
        let k = storey_of(&walk.spec, t.z);
        let floor = walk.spec.level(k as i32) - walk.spec.base;
        // on something
        let mid = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5];
        let held = if t.lean || t.piece == NO_KEY {
            lo[2] - floor < 1.6 && lo[2] - floor > -0.1
        } else {
            // (under its middle, or a hand's breadth beside it: a bat may lie across the seam between two cushions)
            let mut top = -1.0e12f64;
            for tri in solid.iter() {
                for by in [(0.0, 0.0), (1.5, 0.0), (-1.5, 0.0), (0.0, 1.5), (0.0, -1.5)] {
                    if let Some(z) = under(tri, mid[0] + by.0, mid[1] + by.1) {
                        if z <= lo[2] + 0.2 {
                            top = top.max(z);
                        }
                    }
                }
            }
            lo[2] - top < 0.6
        };
        if !held {
            out.hanging += 1;
            out.note("hangs", h, t);
        }
        // in no furniture: its own box, turned as it is
        let (dx, dy) = housewalk::to_local(&walk.spec, walk.spec.lcx + cos(t.turn) as f64, walk.spec.lcy + sin(t.turn) as f64);
        let turned = |p: [f64; 3], c: [f64; 3]| {
            let (x, y, z) = (p[0] - c[0], p[1] - c[1], p[2] - c[2]);
            if t.lean {
                [x, y, z]
            } else {
                [x * dx + y * dy, -x * dy + y * dx, z]
            }
        };
        let centre = [mid[0], mid[1], (lo[2] + hi[2]) * 0.5];
        let local: Vec<[f64; 3]> = points.iter().map(|p| turned(*p, centre)).collect();
        let (llo, lhi) = bounds_of(&local);
        let shrink = 0.4;
        let half = [((lhi[0] - llo[0]) * 0.5 - shrink).max(0.05), ((lhi[1] - llo[1]) * 0.5 - shrink).max(0.05), ((lhi[2] - llo[2]) * 0.5 - shrink).max(0.05)];
        let off = [(llo[0] + lhi[0]) * 0.5, (llo[1] + lhi[1]) * 0.5, (llo[2] + lhi[2]) * 0.5];
        let cut = solid.iter().any(|tri| {
            let mut m = [[0.0; 3]; 3];
            for i in 0..3 {
                let p = turned(tri[i], centre);
                m[i] = [p[0] - off[0], p[1] - off[1], p[2] - off[2]];
            }
            // (a rug is under what lies on it)
            touches(&m, half)
        });
        // a leaning thing's box is wider than itself: of it only the corners' own middle line is tried
        let cut = if t.lean { false } else { cut };
        if cut {
            out.in_furniture += 1;
            out.note("in furniture", h, t);
        }
        let hits = |b0: [f64; 3], b1: [f64; 3], by: f64| (0..3).all(|i| lo[i] < b1[i] - by && b0[i] < hi[i] - by);
        let walls = walk.walls.iter().any(|w| hits([w.b.a0 - walk.a0, w.b.f0 - walk.f0, w.b.z0 - walk.floor_z(0)], [w.b.a1 - walk.a0, w.b.f1 - walk.f0, w.b.z1 - walk.floor_z(0)], 0.3))
            || walk.stairs.iter().any(|s| s.floor == k && hits([s.b.a0 - walk.a0, s.b.f0 - walk.f0, s.b.z0 - walk.floor_z(0)], [s.b.a1 - walk.a0, s.b.f1 - walk.f0, s.b.z1 - walk.floor_z(0)], 0.3));
        if walls {
            out.in_walls += 1;
            out.note("in a wall", h, t);
        }
        if boxes.iter().any(|b| hits(b.0, b.1, 0.3)) {
            out.in_things += 1;
            out.note("in a thing", h, t);
        }
        boxes.push((lo, hi));
        // reached from somewhere a walker can stand
        let z = walk.floor_z(k);
        let (mut tx, mut ty, tz) = middle(t);
        if t.inside {
            tx = t.front.0;
            ty = t.front.1;
        }
        let mut got = false;
        'all: for r in [14.0, 18.0, 24.0, 30.0, 34.0, 42.0, 44.0, 6.0, 49.0] {
            for n in 0..24 {
                let a = (n as f32) * 0.2618;
                let (x, y) = (tx + (cos(a) as f64) * r, ty + (sin(a) as f64) * r);
                let (mut px, mut py) = (x, y);
                let stands = walk.indoors(x, y, z + 5.0) && !walk.push(&mut px, &mut py, 12.0, z) && walk.surface(x, y, z).map_or(false, |v| v.1 && (v.0 - z).abs() < 2.0);
                if stands && (t.x - x) * (t.x - x) + (t.y - y) * (t.y - y) <= loot::REACH * loot::REACH && t.z - z <= 70.0 && walk.sight_walls([x, y, z + 40.0], [tx, ty, tz]) >= 1.0 {
                    got = true;
                    break 'all;
                }
            }
        }
        if !got {
            out.out_of_reach += 1;
            out.note("out of reach", h, t);
        }
    }
}

// The first `count` houses that may be walked into, of the world's towns round where a life begins.
pub(crate) fn town_houses(g: &mut Game, count: usize) -> Vec<HouseSpec> {
    let mut specs: Vec<HouseSpec> = Vec::new();
    let home = (g.ch.x, g.ch.y);
    let mut hop = 0;
    while specs.len() < count && hop < 100 {
        for i in 0..g.world.slots.len() {
            let chunk = &g.world.slots[i];
            if !chunk.live {
                continue;
            }
            for k in 0..chunk.lots.len() {
                let s = chunk.lots[k];
                if specs.len() < count && housewalk::may_open(&s) && !specs.iter().any(|o| o.lcx == s.lcx && o.lcy == s.lcy) {
                    specs.push(s);
                }
            }
        }
        hop += 1;
        g.teleport(home.0 + 13000.0 * ((hop % 10) as f64), home.1 + 13000.0 * ((hop / 10) as f64), 0.0);
        g.world.stream((g.ch.x / 1000.0).floor() as i32, (g.ch.y / 1000.0).floor() as i32, 6, 0);
    }
    specs
}

// Whatever one can wear is rolled in some kind of room, of a home or of a place.
fn wardrobes(c: &mut Check) {
    let mut found = [false; item::COUNT];
    let kinds: Vec<u8> = vec![loot::WARDROBE, loot::DRESSER, loot::DESK, loot::TABLE];
    let mut rolled: Vec<Rolled> = Vec::new();
    for kind in 0..128u8 {
        for n in 0..1000u32 {
            roll_for(n.wrapping_mul(0x9E3779B1) ^ 0x41ace, kind, &kinds, &mut rolled);
            for r in rolled.iter() {
                found[r.stack.item as usize] = true;
            }
        }
    }
    let missing: Vec<&str> = crate::clothes_report::GARMENTS.iter().filter(|id| !found[**id as usize] && **id != item::DIRTY_CLOTHES).map(|id| item::def(*id).name).collect();
    c.line(missing.is_empty(), &format!("every garment can be found somewhere ({})", missing.join(", ")));
}

// 200 houses of the world's towns, through the same rolls as the game's.
fn census(c: &mut Check) {
    let mut g = new_game();
    quiet(&mut g, 0, 5);
    let specs = town_houses(&mut g, HOUSES);
    let names = ["food", "water", "bandage", "medkit", "bat", "knife", "shotgun", "rifle", "ammo9", "shells", "ammo308", "cloth"];
    let mut pieces_of = [0.0f64; item::COUNT]; // loot pieces (one stack) by item
    let mut hoped = [0.0f64; 12];
    let mut rooms = 0;
    let mut floor_things = 0;
    let mut has: Vec<(bool, bool)> = Vec::new(); // a pistol or bat, and rounds
    let mut packs: Vec<bool> = Vec::new(); // a pack of any size
    let mut rolled: Vec<Rolled> = Vec::new();
    let (meshes, sizes) = item_meshes();
    let mut faults = Faults { hanging: 0, in_furniture: 0, in_walls: 0, in_things: 0, out_of_reach: 0, things: 0, on_furniture: 0, inside: 0, said: String::new() };
    let mut lost = 0;
    let mut things: Vec<Thing> = Vec::new();
    let (mut openable, mut empty) = (0u32, 0u32);
    let (mut newer, mut stirred) = (0u32, 0u32);
    let mut laying = 0.0;
    for h in 0..specs.len() {
        let s = specs[h];
        let mut slot = PlanSlot::new(&g.world.seed, &s, 0, 0);
        while !slot.ready() {
            slot.furnish_next(&g.world.seed, &s);
        }
        let house = survival(&g).house_loot_seed(&g.world, &s);
        let mut weapon = false;
        let mut rounds = false;
        let mut pack = false;
        for floor in 0..(s.storeys as usize) {
            for room in 0..slot.plan.floors[floor].rooms.len() {
                let kind = slot.plan.floors[floor].rooms[room].kind;
                rooms += 1;
                for i in 0..names.len() {
                    hoped[i] += expected(kind, names[i]);
                }
                things_in(s.civic, house, &slot.pieces, floor, room, kind, &mut rolled);
                for i in 0..rolled.len() {
                    let id = rolled[i].stack.item;
                    pieces_of[id as usize] += 1.0;
                    if rolled[i].at == loot::NOWHERE {
                        floor_things += 1;
                    }
                    weapon = weapon || id == item::BAT || id == item::PISTOL;
                    pack = pack || id == item::DAYPACK || id == item::FIELD_PACK || id == item::HIKING_PACK || id == item::TACTICAL_PACK;
                    rounds = rounds || id == item::AMMO_9 || id == item::SHELLS || id == item::AMMO_308;
                }
            }
        }
        has.push((weapon, rounds));
        packs.push(pack);
        // and where they lie
        let seed = g.world.seed;
        let ctx = Ctx::new(&seed, &mut g.world.cache, chunk_of(s.lcx), chunk_of(s.lcy));
        let mut doors = Doors::none();
        doors.worked = true;
        let mut walk = HouseWalk::new(&ctx, &s, &slot.plan, s.base - 10.0, g.world.pal.rich, &doors);
        walk.add_pieces(&slot.pieces);
        let start = Instant::now();
        lay_house(house, &walk, &slot.plan, &slot.pieces, &sizes, &mut things);
        laying += start.elapsed().as_secs_f64() * 1000.0;
        // with the newer weapons about, everything lies where it lay
        let mut armed: Vec<Thing> = Vec::new();
        lay_house_with(house, &walk, &slot.plan, &slot.pieces, &sizes, true, &mut armed);
        newer += armed.len() as u32 - things.len() as u32;
        for t in things.iter() {
            stirred += !armed.iter().any(|a| a.id == t.id && a.x == t.x && a.y == t.y && a.z == t.z && a.stack.item == t.stack.item && a.turn == t.turn) as u32;
        }
        let mut want = [0i32; item::COUNT];
        for floor in 0..(s.storeys as usize) {
            for room in 0..slot.plan.floors[floor].rooms.len() {
                things_in(s.civic, house, &slot.pieces, floor, room, slot.plan.floors[floor].rooms[room].kind, &mut rolled);
                for r in rolled.iter() {
                    want[r.stack.item as usize] += 1;
                }
            }
        }
        for t in things.iter() {
            want[t.stack.item as usize] -= 1;
        }
        lost += want.iter().map(|n| n.unsigned_abs()).sum::<u32>();
        for n in 0..slot.pieces.len() {
            if opens(slot.pieces[n].kind) && slot.pieces[n].floor < walk.storeys {
                let key = worldlib::survive_loot::piece_key(n, &slot.pieces[n]);
                openable += 1;
                empty += !things.iter().any(|t| t.inside && t.piece == key) as u32;
            }
        }
        examine(&walk, &slot.pieces, &g.world.pal, &meshes, &sizes, &things, h, &mut faults);
    }
    c.line(stirred == 0 && newer > 0, "in those houses the newer weapons come beside what lies there, and nothing moves");
    let n = specs.len().max(1) as f64;
    println!("      {} houses, {:.2} rooms each, {:.2} things rolled onto the floor each", specs.len(), rooms as f64 / n, floor_things as f64 / n);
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
    // the longest walk from house to house, round the list, on which no pack turns up
    let (mut run, mut longest) = (0, 0);
    for h in 0..2 * packs.len() {
        run = if packs[h % packs.len()] { 0 } else { run + 1 };
        longest = longest.max(run);
    }
    c.line(packs.contains(&true) && longest < 40, &format!("whoever goes from house to house has a pack before the fortieth ({} without one at most)", longest));
    println!("      {} things laid out, {} of them on or in furniture, {} behind fronts{}", faults.things, faults.on_furniture, faults.inside, faults.said);
    c.line(lost == 0 && faults.things > 0, &format!("every thing a room holds lies somewhere, by item ({} missing or extra)", lost));
    c.line(faults.on_furniture * 2 > faults.things, "more than half of them lie on furniture");
    let open = faults.things - faults.inside;
    c.line(open * 100 >= faults.things * 55 && open * 100 <= faults.things * 78, "about two in three lie in the open, the rest behind a front");
    println!("      laying out one house takes {:.3} ms", laying / n);
    println!("      {} pieces that open, {} with nothing behind their fronts", openable, empty);
    c.line(openable > 0 && empty * 2 > openable, "most cupboards are empty");
    c.line(faults.hanging == 0, &format!("nothing hangs in the air ({})", faults.hanging));
    c.line(faults.in_furniture == 0, &format!("nothing stands in a piece of furniture ({})", faults.in_furniture));
    c.line(faults.in_walls == 0, &format!("nothing cuts through a wall or a stair ({})", faults.in_walls));
    c.line(faults.in_things == 0, &format!("nothing stands in another thing ({})", faults.in_things));
    c.line(faults.out_of_reach == 0, &format!("every thing can be reached from somewhere a player can stand ({})", faults.out_of_reach));
}

// The prompt's word for an item.
fn short(id: item::ItemId) -> &'static str {
    worldlib::survive_loot::word(id)
}

// What the things cost a frame in a town: finding what E would act on, and drawing them. The times are on lines the two
// compilers' texts are not compared by.
fn costs(c: &mut Check) {
    let mut g = new_game();
    let towns = g.towns_near();
    if !towns.is_empty() {
        g.teleport(towns[0].1, towns[0].2, 0.0);
    }
    quiet(&mut g, 0, 900);
    let specs = open_specs(&g);
    let mut all = 0;
    let mut found = false;
    for h in 0..specs.len() {
        all += survival(&g).things_in(&specs[h]).map_or(0, |l| l.len());
    }
    for h in 0..specs.len().min(12) {
        let list = things_of(&mut g, &specs[h]);
        if list.iter().any(|t| stand_to_take(&mut g, &specs[h], t)) {
            found = true;
            break;
        }
    }
    let eye = [g.cam.x, g.cam.y, g.cam.alt];
    let cp = cos(g.cam.pitch) as f64;
    let look = [-(sin(g.cam.yaw) as f64) * cp, -(cos(g.cam.yaw) as f64) * cp, sin(g.cam.pitch) as f64];
    let aim = Aim { chest: [g.ch.x, g.ch.y, g.ch.z + 40.0], dir: look, eye: eye, look: look, target: [eye[0] + look[0] * 500.0, eye[1] + look[1] * 500.0, eye[2] + look[2] * 500.0] };
    let start = Instant::now();
    let mut hit = 0;
    if let Some(s) = g.survival.as_mut() {
        for _n in 0..2000 {
            if s.find_probe(&g.world, &aim) {
                hit += 1;
            }
        }
    }
    let find = start.elapsed().as_secs_f64() * 1000.0 / 2000.0;
    let mut b = Batch::new();
    let start = Instant::now();
    for _n in 0..200 {
        b = Batch::new();
        survival(&g).props(g.ox, g.oy, &mut b);
    }
    let draw = start.elapsed().as_secs_f64() * 1000.0 / 200.0;
    println!("      finding what E would act on {:.4} ms, drawing things and bodies {:.4} ms ({} vertices), {} things in {} houses open", find, draw, b.positions.len(), all, specs.len());
    c.line(found && hit == 2000, "a thing before the player is what E would act on, frame after frame");
    c.line(find < 0.1, "finding it takes under 0.1 ms");
}

pub fn run(c: &mut Check) {
    dropped(c);
    lies(c);
    underfoot(c);
    start(c);
    fronts_work(c);
    from_the_window(c);
    clothes_from_the_window(c, true);
    clothes_from_the_window(c, false);
    a_part_from_the_window(c);
    emptied_then_shut(c);
    if let Some(case) = house(c) {
        order(c, &case);
    }
    stops(c);
    census(c);
    wardrobes(c);
    costs(c);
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
