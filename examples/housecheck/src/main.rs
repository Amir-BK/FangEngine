// housecheck - checks worldgen's house planner (examples/worldgen/src/house*.rs, docs/design/houses.md part 1).
//   housecheck golden   prints the whole JavaScript-shaped plan (before conversion) of every case and seed, as tools/golden/houses.mjs
//                       prints it from ZombieGame's original floorplan.js; the two texts must be identical.
//   housecheck          checks the converted HousePlan of the same seeds plus 1000 more: one PASS or FAIL line per property,
//                       then ALL PASS (or the count of failures); exit status 1 on any failure.
use std::fmt::Write as FmtWrite;
use worldgen::houseplanner::plan_seed;
use worldgen::houserooms::{type_name, KIND_FRONT, Plan};
use worldgen::housewalls::{plan_template, piece_type_name, Piece};

const CASES: [(i32, i32, &str); 3] = [(2, 2, "bungalow"), (3, 2, "bungalow"), (3, 2, "family")];
const SEEDS: u32 = 200;

fn pts(list: &Vec<(i32, i32)>) -> String {
    if list.len() == 0 {
        return String::from("-");
    }
    let mut parts: Vec<String> = Vec::new();
    for &(x, y) in list.iter() {
        parts.push(format!("{},{}", x, y));
    }
    parts.join(";")
}

fn names(grid: &Vec<Vec<i32>>) -> String {
    let mut rows: Vec<String> = Vec::new();
    for row in grid.iter() {
        let mut cells: Vec<String> = Vec::new();
        for &v in row.iter() {
            cells.push(if v < 0 { String::from(".") } else { v.to_string() });
        }
        rows.push(cells.join(" "));
    }
    rows.join(" / ")
}

fn dump_floor(out: &mut String, label: &str, p: &Plan) {
    let restarts = if p.restarts < 0 { String::from("-") } else { p.restarts.to_string() };
    writeln!(out, "{} mw {} mh {} cw {} ch {} floor {} fallback {} restarts {}", label, p.mw, p.mh, p.cw, p.ch, p.floor, if p.fallback { 1 } else { 0 }, restarts).unwrap();
    for row in p.modules.iter() {
        let names_row: Vec<&str> = row.iter().map(|t| type_name(*t)).collect();
        writeln!(out, "  modules {}", names_row.join(" ")).unwrap();
    }
    writeln!(out, "  rooms {}", p.rooms.len()).unwrap();
    for r in p.rooms.iter() {
        writeln!(
            out,
            "  room {} {} half {} modules {} units {}",
            r.id,
            type_name(r.typ),
            if r.half { 1 } else { 0 },
            pts(&r.modules),
            pts(&r.units)
        )
        .unwrap();
    }
    writeln!(out, "  roomOf {}", names(&p.room_of)).unwrap();
    writeln!(out, "  fineOf {}", names(&p.fine_of)).unwrap();
    writeln!(out, "  doors {}", p.doors.len()).unwrap();
    for d in p.doors.iter() {
        let kind = if d.kind == KIND_FRONT { "front" } else { "inner" };
        let b = if d.kind == KIND_FRONT || d.b < 0 { String::from(".") } else { d.b.to_string() };
        writeln!(out, "  door {} {} {} {} {} {} {}", kind, d.a, b, d.cell_x, d.cell_y, d.rotation, d.w).unwrap();
    }
    let template = plan_template(p);
    writeln!(out, "  template {} {} pieces {}", template.cw, template.ch, template.pieces.len()).unwrap();
    for q in template.pieces.iter() {
        writeln!(out, "  piece {} {} {} {} {}", piece_type_name(q.typ), q.cell_x, q.cell_y, q.rotation, piece_line(q)).unwrap();
    }
}

// the box and the flags of a piece, as the golden text writes them
fn piece_line(q: &Piece) -> String {
    let mut flags = String::from(if q.outer {
        "outer"
    } else if q.inner {
        "inner"
    } else {
        "-"
    });
    if q.stub {
        flags.push_str(" stub");
    }
    if q.window {
        flags.push_str(&format!(" window room={} len={} floor={} locked={}", q.room, q.len, q.floor, if q.locked { 1 } else { 0 }));
    }
    format!("box {} {} {} {} {}", q.bx[0], q.bx[1], q.bx[2], q.bx[3], flags)
}

fn golden() -> String {
    let mut out = String::new();
    for &(mw, mh, arch) in CASES.iter() {
        let floors = if arch == "family" { 2 } else { 1 };
        for seed in 0..SEEDS {
            let p = plan_seed(seed, mw, floors);
            let plan = &p.plan;
            writeln!(
                out,
                "plan {} {} {} seed {} fallback {} floors {} upper {}",
                mw,
                mh,
                arch,
                seed,
                if plan.fallback { 1 } else { 0 },
                plan.floors,
                plan.upper.len()
            )
            .unwrap();
            dump_floor(&mut out, "ground", plan);
            for (k, u) in plan.upper.iter().enumerate() {
                dump_floor(&mut out, &format!("upper {}", k + 1), u);
            }
            match p.stair {
                None => writeln!(out, "stair none").unwrap(),
                Some(s) => writeln!(out, "stair {} {} {} {} lo {} {} hi {} {}", s.i, s.j, s.w, s.h, s.lo.0, s.lo.1, s.hi.0, s.hi.1).unwrap(),
            }
        }
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "golden" {
        print!("{}", golden());
        return;
    }
    if args.len() > 1 && args[1] == "time" {
        timing();
        return;
    }
    std::process::exit(properties());
}

// How long house_plan takes: the mean and the worst of seeds 0..1199, for each kind of house.
fn timing() {
    for &(mw, storeys) in [(2, 1), (3, 1), (3, 2), (3, 3)].iter() {
        let mut sum = 0.0f64;
        let mut worst = 0.0f64;
        for seed in 0..1200u32 {
            let t = std::time::Instant::now();
            let hp = house_plan(seed, mw, storeys);
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            sum += ms;
            if ms > worst && hp.floors.len() > 0 {
                worst = ms;
            }
        }
        println!("{} modules, {} storeys: mean {:.2} ms, worst {:.2} ms", mw, storeys, sum / 1200.0, worst);
    }
}

// ---- the properties of the converted plan (housecheck without arguments) ----

use worldgen::houseplan::{Floor, HousePlan, OPEN_FRONT, OPEN_INNER, OPEN_WINDOW};
use worldgen::houseplanner::house_plan;

const PROPS: [&str; 8] = [
    "reach: every room reached from the front door (and from the stair top, upstairs)",
    "cover: the rooms tile each floor without overlap",
    "openings: each opening lies in one wall with half a cell left at both ends",
    "front: exactly one front door, on the front row (ch)",
    "stair: its rectangle is inside one room and clear of doors",
    "windows: only in outer walls",
    "stairs: one up from every floor but the last, each flight right above the one below",
    "seed: the same seed gives the same plan",
];

// The room index of every cell of a floor (-1 where no rectangle covers it).
fn cell_rooms(f: &Floor, cw: i32, ch: i32) -> Vec<i32> {
    let mut grid: Vec<i32> = vec![-1; (cw * ch) as usize];
    for (r, room) in f.rooms.iter().enumerate() {
        for rect in room.rects.iter() {
            for j in (rect[1] as i32)..(rect[3] as i32) {
                for i in (rect[0] as i32)..(rect[2] as i32) {
                    if i >= 0 && j >= 0 && i < cw && j < ch {
                        grid[(j * cw + i) as usize] = r as i32;
                    }
                }
            }
        }
    }
    grid
}

// The rooms reached from `start` through the inner doors of the floor.
fn reached(f: &Floor, start: i32, n: usize) -> Vec<bool> {
    let mut seen: Vec<bool> = vec![false; n];
    if start < 0 || (start as usize) >= n {
        return seen;
    }
    seen[start as usize] = true;
    let mut grow = true;
    while grow {
        grow = false;
        for o in f.openings.iter() {
            if o.kind != OPEN_INNER || o.a < 0 || o.b < 0 {
                continue;
            }
            let (a, b) = (o.a as usize, o.b as usize);
            if seen[a] != seen[b] {
                seen[a] = true;
                seen[b] = true;
                grow = true;
            }
        }
    }
    seen
}

// The wall that holds an opening, if one does (the same line, and the opening inside it with half a cell to spare).
fn wall_of<'a>(f: &'a Floor, o: &worldgen::houseplan::Opening) -> Option<&'a worldgen::houseplan::Wall> {
    for w in f.walls.iter() {
        if w.along_i == o.along_i && w.at == o.at && w.from + 0.5 <= o.from && o.to + 0.5 <= w.to {
            return Some(w);
        }
    }
    None
}

// The cell a stair climbs to: the middle of its top row or column (up: 0 back, 1 +i, 2 front, 3 -i).
fn stair_top(rect: [f64; 4], up: u8) -> (i32, i32) {
    let i0 = rect[0] as i32;
    let j0 = rect[1] as i32;
    let i1 = rect[2] as i32;
    let j1 = rect[3] as i32;
    let mi = i0 + (i1 - i0) / 2;
    let mj = j0 + (j1 - j0) / 2;
    match up {
        0 => (mi, j0),
        1 => (i1 - 1, mj),
        2 => (mi, j1 - 1),
        _ => (i0, mj),
    }
}

// Every property of one plan: a list of (property index, detail) for each failure.
fn check_house(hp: &HousePlan, storeys: i32) -> Vec<(usize, String)> {
    let mut errs: Vec<(usize, String)> = Vec::new();
    let (cw, ch) = (hp.cw, hp.ch);
    let n_rooms_of = |f: &Floor| f.rooms.len();
    // 2 cover
    for (level, f) in hp.floors.iter().enumerate() {
        let mut area: i64 = 0;
        let mut bad = String::new();
        for (r, room) in f.rooms.iter().enumerate() {
            for rect in room.rects.iter() {
                let (i0, j0, i1, j1) = (rect[0] as i32, rect[1] as i32, rect[2] as i32, rect[3] as i32);
                if i0 < 0 || j0 < 0 || i1 > cw || j1 > ch || i0 >= i1 || j0 >= j1 {
                    bad = format!("floor {} room {} rect {:?} outside or empty", level, r, rect);
                }
                area += ((i1 - i0) * (j1 - j0)) as i64;
            }
        }
        for (r, room) in f.rooms.iter().enumerate() {
            for (q, other) in f.rooms.iter().enumerate() {
                if q <= r {
                    continue;
                }
                for a in room.rects.iter() {
                    for b in other.rects.iter() {
                        if a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3] {
                            bad = format!("floor {} rooms {} and {} overlap", level, r, q);
                        }
                    }
                }
            }
        }
        if area != (cw * ch) as i64 && bad.is_empty() {
            bad = format!("floor {} covers {} of {} cells", level, area, cw * ch);
        }
        if !bad.is_empty() {
            errs.push((1, bad));
        }
    }
    // 1 reach, 3 openings, 4 front, 5 stairs, 6 windows, 7 stair count
    let mut reach_bad: Option<String> = None;
    let mut open_bad: Option<String> = None;
    let mut win_bad: Option<String> = None;
    let mut stair_bad: Option<String> = None;
    let mut front_count = 0;
    let mut front_bad: Option<String> = None;
    for (level, f) in hp.floors.iter().enumerate() {
        let n = n_rooms_of(f);
        let grid = cell_rooms(f, cw, ch);
        for o in f.openings.iter() {
            if o.kind == OPEN_FRONT {
                front_count += 1;
                if level != 0 || !o.along_i || o.at != ch as f64 {
                    front_bad.get_or_insert(format!("front door on floor {} not on row ch", level));
                }
            }
            if wall_of(f, o).is_none() && open_bad.is_none() {
                open_bad = Some(format!("floor {} opening kind {} at {} from {} to {} has no wall", level, o.kind, o.at, o.from, o.to));
            }
            if o.kind == OPEN_WINDOW {
                let outer_at = if o.along_i { o.at == 0.0 || o.at == ch as f64 } else { o.at == 0.0 || o.at == cw as f64 };
                let w = wall_of(f, o);
                let outer_wall = match w {
                    Some(w) => w.outer,
                    None => false,
                };
                if !(outer_at && outer_wall) && win_bad.is_none() {
                    win_bad = Some(format!("floor {} window at {} is not in an outer wall", level, o.at));
                }
            }
        }
        // the front door's room, then every room reached by the doors
        if level == 0 {
            let mut start = -1;
            for o in f.openings.iter() {
                if o.kind == OPEN_FRONT {
                    start = o.a;
                }
            }
            let seen = reached(f, start, n);
            for (r, s) in seen.iter().enumerate() {
                if !s && reach_bad.is_none() {
                    reach_bad = Some(format!("floor 0 room {} not reached from the front door", r));
                }
            }
        }
        // a stair: all of its cells in one room, and no door through its rectangle
        for s in f.stairs.iter() {
            let (i0, j0, i1, j1) = (s.rect[0] as i32, s.rect[1] as i32, s.rect[2] as i32, s.rect[3] as i32);
            let mut room_id = -2;
            let mut one = true;
            for j in j0..j1 {
                for i in i0..i1 {
                    let r = grid[(j * cw + i) as usize];
                    if room_id == -2 {
                        room_id = r;
                    } else if r != room_id {
                        one = false;
                    }
                }
            }
            if !one || room_id < 0 {
                stair_bad.get_or_insert(format!("floor {} stair rect {:?} is not inside one room", level, s.rect));
            }
            for o in f.openings.iter() {
                if o.kind == OPEN_WINDOW {
                    continue;
                }
                let clear = if o.along_i {
                    !(o.at > (j0 as f64) && o.at < (j1 as f64) && o.from < (i1 as f64) && (i0 as f64) < o.to)
                } else {
                    !(o.at > (i0 as f64) && o.at < (i1 as f64) && o.from < (j1 as f64) && (j0 as f64) < o.to)
                };
                if !clear {
                    stair_bad.get_or_insert(format!("floor {} stair rect {:?} meets a door", level, s.rect));
                }
            }
            if level + 1 < storeys as usize {
                // the rooms of the floor above, from the room at the stair's top
                let (ti, tj) = stair_top(s.rect, s.up);
                if let Some(upper) = hp.floors.get(level + 1) {
                    let ug = cell_rooms(upper, cw, ch);
                    let start = ug[(tj * cw + ti) as usize];
                    let seen = reached(upper, start, upper.rooms.len());
                    for (r, ok) in seen.iter().enumerate() {
                        if !ok {
                            reach_bad.get_or_insert(format!("floor {} room {} not reached from the stair top", level + 1, r));
                        }
                    }
                }
            }
        }
    }
    if front_count != 1 {
        reach_bad.get_or_insert(format!("{} front doors", front_count));
    }
    if let Some(d) = reach_bad {
        errs.push((0, d));
    }
    if let Some(d) = open_bad {
        errs.push((2, d));
    }
    if let Some(d) = front_bad.or(front_count_detail(front_count)) {
        errs.push((3, d));
    }
    if let Some(d) = stair_bad {
        errs.push((4, d));
    }
    if let Some(d) = win_bad {
        errs.push((5, d));
    }
    // 7 stairs
    let mut stairs_ok = hp.floors.len() == storeys as usize;
    for (level, f) in hp.floors.iter().enumerate() {
        let want = if level + 1 < storeys as usize { 1 } else { 0 };
        stairs_ok = stairs_ok && f.stairs.len() == want;
        if stairs_ok && want == 1 {
            let (s, low) = (f.stairs[0], hp.floors[0].stairs[0]);
            stairs_ok = s.up == low.up && s.rect == low.rect;
        }
    }
    if !stairs_ok {
        errs.push((6, format!("{} floors, stairs {:?}", hp.floors.len(), hp.floors.iter().map(|f| f.stairs.len()).collect::<Vec<usize>>())));
    }
    errs
}

fn front_count_detail(n: i32) -> Option<String> {
    if n == 1 {
        None
    } else {
        Some(format!("{} front doors (want 1)", n))
    }
}

// The whole plan as text (for the same-seed property).
fn serialize(hp: &HousePlan) -> String {
    let mut s = format!("{}x{}\n", hp.cw, hp.ch);
    for f in hp.floors.iter() {
        for r in f.rooms.iter() {
            s.push_str(&format!("R{} {:?}\n", r.kind, r.rects));
        }
        for w in f.walls.iter() {
            s.push_str(&format!("W {} {} {} {} {}\n", w.along_i, w.outer, w.at, w.from, w.to));
        }
        for o in f.openings.iter() {
            s.push_str(&format!("O {} {} {} {} {} {} {}\n", o.kind, o.along_i, o.at, o.from, o.to, o.a, o.b));
        }
        for st in f.stairs.iter() {
            s.push_str(&format!("S {:?} {}\n", st.rect, st.up));
        }
        s.push_str("F\n");
    }
    s
}

// How many tries house_plan needs for a seed (the rule of houseplanner.rs: a fallback or a family house without its stair is retried).
fn tries_for(seed: u32, mw: i32, storeys: i32) -> u32 {
    for k in 0..16u32 {
        let p = plan_seed(seed.wrapping_add(k), mw, storeys);
        let good = !p.plan.fallback && (storeys < 2 || p.stair.is_some());
        if good {
            return k + 1;
        }
    }
    16
}

fn properties() -> i32 {
    let cases: [(i32, i32); 4] = [(2, 1), (3, 1), (3, 2), (3, 3)];
    let mut fails = [0u32; 8];
    let mut first: Vec<String> = vec![String::new(); 8];
    let mut plans = 0u32;
    let mut retried = 0u32;
    let mut most_tries = 0u32;
    for &(mw, storeys) in cases.iter() {
        for seed in 0..1200u32 {
            plans += 1;
            let tries = tries_for(seed, mw, storeys);
            if tries > 1 {
                retried += 1;
            }
            if tries > most_tries {
                most_tries = tries;
            }
            let hp = house_plan(seed, mw, storeys);
            let mut found: Vec<(usize, String)> = check_house(&hp, storeys);
            let again = house_plan(seed, mw, storeys);
            if serialize(&hp) != serialize(&again) {
                found.push((7, String::from("the two calls differ")));
            }
            for (p, detail) in found.into_iter() {
                if fails[p] == 0 {
                    first[p] = format!("mw {} storeys {} seed {}: {}", mw, storeys, seed, detail);
                }
                fails[p] += 1;
            }
        }
    }
    println!("info: {} plans; {} needed a retry (the most tries for one seed: {})", plans, retried, most_tries);
    let mut bad = 0;
    for p in 0..8 {
        if fails[p] == 0 {
            println!("PASS {} ({} plans)", PROPS[p], plans);
        } else {
            bad += 1;
            println!("FAIL {}: {} plans; first {}", PROPS[p], fails[p], first[p]);
        }
    }
    if bad == 0 {
        println!("ALL PASS");
        0
    } else {
        println!("{} PROPERTIES FAILED", bad);
        1
    }
}
