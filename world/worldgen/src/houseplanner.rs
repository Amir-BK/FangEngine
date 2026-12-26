// houseplanner - a whole house plan: ports planHouseSteps (floorplan.js) for the bungalow and family archetypes, the stair the game
// places after it (organic-town.js: planStairs with makeRng(seed, id, 'stairs'), here with makeRng(seed, 'house', 'stairs')), and
// turns the result into houseplan::HousePlan (rooms as rectangles, walls as long runs, openings, the stair with its direction).
//
// The seed rule of house_plan: the plan is made from seed s; a plan that falls back to one room, or a family house whose stair
// does not fit, is tried again with seed s + 1, and so on: at most 16 tries in all (seeds s .. s + 15, wrapping). The golden text
// (housecheck golden, tools/golden/houses.mjs) shows the raw seed's plan, fallback and no-stair cases included.
// std only, no closures.

use crate::houseplan::{FORM_STRAIGHT, HousePlan, Floor, Room as OutRoom, Wall, Opening, Stair, ROOM_HALL, ROOM_LIVING, ROOM_KITCHEN, ROOM_BEDROOM, ROOM_BATHROOM, OPEN_FRONT, OPEN_BACK, OPEN_INNER, OPEN_WINDOW};
use crate::houserooms::{Plan, Room, LIVING, KITCHEN, BEDROOM, HALL, KIND_FRONT, KIND_INNER, UNIT, Ctx};
use crate::housestairs::plan_stairs;
use crate::housewalls::{plan_template, Piece};
use crate::housewfc::{HouseRng, house_modules};
use crate::organic_rng::make_rng;

pub const MAX_TRIES: u32 = 16;

// planHouseSteps(mw, mh, rng, { archetype }) for a bungalow (floors 1) or a family house (floors 2, and ours of 3). mh is 2 (the depth).
pub fn plan_house(mw: i32, mh: i32, floors: i32, rng: &mut HouseRng) -> Plan {
    let max_attempt = if floors > 1 { 80 } else { 24 };
    for attempt in 0..=max_attempt {
        let modules = match house_modules(floors, mw, mh, rng) {
            Some(m) => m,
            None => continue,
        };
        let side = if rng.next() < 0.5 { 0 } else { 1 };
        let range = 2 * (if mw >= 3 { mh } else { mw }) - 3;
        let bay = 1 + (rng.next() * (range as f64)).floor() as i32;
        let ctx = Ctx { family: floors > 1, floors, floor: 0, side, bay, max_baths: 2 };
        let ground = match crate::houserooms::build_house_floor(&modules, rng, &ctx) {
            Some(p) => p,
            None => continue,
        };
        if !crate::houserooms::room_parts_have_doors(&ground) {
            continue;
        }
        let mut upper: Vec<Plan> = Vec::new();
        for _level in 1..floors {
            let mut up: Option<Plan> = None;
            let mut tries = 0;
            while tries < 4 && !(up.is_some() && crate::houserooms::room_parts_have_doors(up.as_ref().unwrap())) {
                up = crate::houserooms::plan_upper_floor(&ground, rng, &ctx);
                tries += 1;
            }
            match up {
                Some(u) => {
                    if crate::houserooms::room_parts_have_doors(&u) {
                        upper.push(u);
                    } else {
                        break;
                    }
                }
                None => break,
            }
        }
        if upper.len() as i32 != floors - 1 {
            continue;
        }
        let mut all: Vec<Plan> = Vec::new();
        all.push(ground);
        for u in upper.into_iter() {
            all.push(u);
        }
        crate::houserooms::reserve_hall_flight(&mut all);
        let mut plan = all.remove(0);
        plan.upper = all;
        plan.floors = floors;
        plan.restarts = attempt;
        if floors > 1 {
            let g = plan_template(&plan).pieces;
            let mut constant = HouseRng::fixed();
            if plan_stairs(&plan, &g, &mut constant).is_none() {
                continue;
            }
        }
        return plan;
    }
    fallback_plan(mw, mh)
}

// The one-room plan of planHouseSteps when no attempt worked: every module is a living room, one door at the front.
fn fallback_plan(mw: i32, mh: i32) -> Plan {
    let mut modules: Vec<Vec<u8>> = Vec::new();
    for _ in 0..mh {
        modules.push(vec![LIVING; mw as usize]);
    }
    let mut units: Vec<(i32, i32)> = Vec::new();
    let mut mods: Vec<(i32, i32)> = Vec::new();
    for my in 0..mh {
        for mx in 0..mw {
            mods.push((mx, my));
            units.push((2 * mx, 2 * my));
            units.push((2 * mx + 1, 2 * my));
            units.push((2 * mx, 2 * my + 1));
            units.push((2 * mx + 1, 2 * my + 1));
        }
    }
    let rooms = vec![Room { id: 0, typ: LIVING, modules: mods, units, half: false }];
    let mut plan = crate::houserooms::skeleton(&modules, &rooms, 0);
    plan.doors = vec![crate::houserooms::front_door(mw, mh, 0)];
    plan.fallback = true;
    plan.floors = 1;
    plan.upper = Vec::new();
    plan.restarts = -1;
    plan
}

// The plan of a seed, with its stair (family houses only; the game plans the stair with its own generator).
pub struct Planned {
    pub plan: Plan,
    pub stair: Option<crate::housestairs::Stair>,
    pub seed: String,
}

pub fn plan_seed(seed: u32, mw: i32, floors: i32) -> Planned {
    let text = seed.to_string();
    let mut rng = HouseRng::new(make_rng(&text, &["house"]));
    let plan = plan_house(mw, 2, floors, &mut rng);
    let mut stair = None;
    if floors > 1 && !plan.fallback {
        let g = plan_template(&plan).pieces;
        let mut srng = HouseRng::new(make_rng(&text, &["house", "stairs"]));
        stair = plan_stairs(&plan, &g, &mut srng);
    }
    Planned { plan, stair, seed: text }
}

// house_plan(seed, modules_w, storeys): the plan of a house for a seed (see the header for the retry rule).
pub fn house_plan(seed: u32, modules_w: i32, storeys: i32) -> HousePlan {
    let mut last: Option<Planned> = None;
    for k in 0..MAX_TRIES {
        let s = seed.wrapping_add(k);
        let p = plan_seed(s, modules_w, storeys);
        let good = !p.plan.fallback && (storeys < 2 || p.stair.is_some());
        if good {
            return joined(convert(&p.plan, p.stair.as_ref()));
        }
        last = Some(p);
    }
    // every try failed: the last one, converted as it is (the checks report it)
    match last {
        Some(p) => joined(convert(&p.plan, p.stair.as_ref())),
        None => joined(convert(&fallback_plan(modules_w, 2), None)),
    }
}

// Walls end on whole cells while the walls they meet stand half a cell further: ends every inner wall on the line of the wall it meets, so
// that no slit is left between the two and none sticks out behind the other.
fn joined(mut plan: HousePlan) -> HousePlan {
    const NEAR: f64 = 0.6;
    for k in 0..plan.floors.len() {
        let was = plan.floors[k].walls.clone();
        for n in 0..was.len() {
            let w = was[n];
            if w.outer {
                continue;
            }
            for end in 0..2 {
                let e = if end == 0 { w.from } else { w.to };
                let mut best = NEAR;
                let mut line = e;
                for m in 0..was.len() {
                    let c = was[m];
                    let away = (c.at - e).abs();
                    if c.along_i != w.along_i && away < best && w.at > c.from - NEAR && w.at < c.to + NEAR {
                        best = away;
                        line = c.at;
                    }
                }
                if end == 0 {
                    plan.floors[k].walls[n].from = line;
                } else {
                    plan.floors[k].walls[n].to = line;
                }
            }
        }
    }
    plan
}

// The room kind of houseplan.rs for a planner room type.
fn out_kind(t: u8) -> u8 {
    if t == HALL {
        ROOM_HALL
    } else if t == LIVING {
        ROOM_LIVING
    } else if t == KITCHEN {
        ROOM_KITCHEN
    } else if t == BEDROOM {
        ROOM_BEDROOM
    } else {
        ROOM_BATHROOM
    }
}

// The rectangles of one room in units (greedy: a row run, extended down while whole rows match), scaled to cells.
fn room_rects(plan: &Plan, room: &Room) -> Vec<[f64; 4]> {
    let fw = plan.fw;
    let fh = plan.fh;
    let mut seen: Vec<bool> = vec![false; (fw * fh) as usize];
    let mut out: Vec<[f64; 4]> = Vec::new();
    for fy in 0..fh {
        for fx in 0..fw {
            if seen[(fy * fw + fx) as usize] || plan.fine_of[fy as usize][fx as usize] != room.id {
                continue;
            }
            let mut x1 = fx;
            while x1 + 1 < fw && plan.fine_of[fy as usize][(x1 + 1) as usize] == room.id && !seen[(fy * fw + x1 + 1) as usize] {
                x1 += 1;
            }
            let mut y1 = fy;
            let mut more = true;
            while more && y1 + 1 < fh {
                let mut all_row = true;
                for x in fx..=x1 {
                    if plan.fine_of[(y1 + 1) as usize][x as usize] != room.id || seen[((y1 + 1) * fw + x) as usize] {
                        all_row = false;
                    }
                }
                if all_row {
                    y1 += 1;
                } else {
                    more = false;
                }
            }
            for y in fy..=y1 {
                for x in fx..=x1 {
                    seen[(y * fw + x) as usize] = true;
                }
            }
            out.push([(fx * UNIT) as f64, (fy * UNIT) as f64, ((x1 + 1) * UNIT) as f64, ((y1 + 1) * UNIT) as f64]);
        }
    }
    out
}

// The wall of one line: maximal runs of unit boundaries that exist (rooms differ, or the outside). Outer sides are one wall each.
fn floor_walls(plan: &Plan) -> Vec<Wall> {
    let fw = plan.fw;
    let fh = plan.fh;
    let cw = plan.cw as f64;
    let ch = plan.ch as f64;
    let mut walls: Vec<Wall> = Vec::new();
    // outer sides: back, front (along i), left, right (along j)
    walls.push(Wall { along_i: true, outer: true, at: 0.0, from: 0.0, to: cw });
    walls.push(Wall { along_i: true, outer: true, at: ch, from: 0.0, to: cw });
    walls.push(Wall { along_i: false, outer: true, at: 0.0, from: 0.0, to: ch });
    walls.push(Wall { along_i: false, outer: true, at: cw, from: 0.0, to: ch });
    // inner horizontal lines: line fy between units (fx, fy-1) and (fx, fy)
    for fy in 1..fh {
        let mut start: i32 = -1;
        for fx in 0..=fw {
            let present = fx < fw && plan.fine_of[(fy - 1) as usize][fx as usize] != plan.fine_of[fy as usize][fx as usize];
            if present && start < 0 {
                start = fx;
            }
            if !present && start >= 0 {
                walls.push(Wall { along_i: true, outer: false, at: (fy * UNIT) as f64 + 0.5, from: (start * UNIT) as f64, to: (fx * UNIT) as f64 });
                start = -1;
            }
        }
    }
    // inner vertical lines: line fx between units (fx-1, fy) and (fx, fy)
    for fx in 1..fw {
        let mut start: i32 = -1;
        for fy in 0..=fh {
            let present = fy < fh && plan.fine_of[fy as usize][(fx - 1) as usize] != plan.fine_of[fy as usize][fx as usize];
            if present && start < 0 {
                start = fy;
            }
            if !present && start >= 0 {
                walls.push(Wall { along_i: false, outer: false, at: (fx * UNIT) as f64 + 0.5, from: (start * UNIT) as f64, to: (fy * UNIT) as f64 });
                start = -1;
            }
        }
    }
    walls
}

// The line of an opening or window: a row of cells (along i) or a column; the outer rows and columns are on 0, cw or ch.
fn line_of(along_i: bool, index: i32, cw: i32, ch: i32) -> f64 {
    if along_i {
        if index == 0 {
            0.0
        } else if index == ch - 1 {
            ch as f64
        } else {
            index as f64 + 0.5
        }
    } else if index == 0 {
        0.0
    } else if index == cw - 1 {
        cw as f64
    } else {
        index as f64 + 0.5
    }
}

// One floor of the output: rooms, walls, openings (doors and windows of the template) and the stair up from it.
fn convert_floor(plan: &Plan, pieces: &Vec<Piece>, stair: Option<&crate::housestairs::Stair>) -> Floor {
    let mut rooms: Vec<OutRoom> = Vec::new();
    for room in plan.rooms.iter() {
        rooms.push(OutRoom { kind: out_kind(room.typ), rects: room_rects(plan, room) });
    }
    let walls = floor_walls(plan);
    let mut openings: Vec<Opening> = Vec::new();
    for d in plan.doors.iter() {
        let along_i = d.rotation == 0;
        let cell = if along_i { d.cell_y } else { d.cell_x };
        let line = line_of(along_i, cell, plan.cw, plan.ch);
        let from = if along_i { d.cell_x } else { d.cell_y } as f64;
        let kind = if d.kind == KIND_FRONT {
            OPEN_FRONT
        } else if d.kind == KIND_INNER {
            OPEN_INNER
        } else {
            OPEN_BACK
        };
        openings.push(Opening { kind, along_i, at: line, from, to: from + d.w as f64, a: d.a, b: if d.kind == KIND_FRONT { -1 } else { d.b } });
    }
    for p in pieces.iter() {
        if !p.window {
            continue;
        }
        let along_i = p.rotation == 0;
        let cell = if along_i { p.cell_y } else { p.cell_x };
        let line = line_of(along_i, cell, plan.cw, plan.ch);
        let from = if along_i { p.cell_x } else { p.cell_y } as f64;
        openings.push(Opening { kind: OPEN_WINDOW, along_i, at: line, from, to: from + p.len as f64, a: p.room, b: -1 });
    }
    let mut stairs: Vec<Stair> = Vec::new();
    if let Some(s) = stair {
        let (lo, hi) = (s.lo, s.hi);
        let dx = hi.0 - lo.0;
        let dy = hi.1 - lo.1;
        let up = if dy.abs() >= dx.abs() {
            if dy < 0 {
                0
            } else {
                2
            }
        } else if dx > 0 {
            1
        } else {
            3
        };
        stairs.push(Stair {
            rect: [s.i as f64, s.j as f64, (s.i + s.w) as f64, (s.j + s.h) as f64],
            up,
            form: FORM_STRAIGHT,
        });
    }
    Floor { rooms, walls, openings, stairs }
}

// The whole house, floor by floor. The one stair of the plan goes up from every floor but the last, each flight above the one below.
pub fn convert(plan: &Plan, stair: Option<&crate::housestairs::Stair>) -> HousePlan {
    let ground_pieces = plan_template(plan).pieces;
    let mut floors: Vec<Floor> = Vec::new();
    floors.push(convert_floor(plan, &ground_pieces, stair));
    for k in 0..plan.upper.len() {
        let u = &plan.upper[k];
        let up_pieces = plan_template(u).pieces;
        floors.push(convert_floor(u, &up_pieces, if k + 1 < plan.upper.len() { stair } else { None }));
    }
    HousePlan { cw: plan.cw, ch: plan.ch, floors }
}
