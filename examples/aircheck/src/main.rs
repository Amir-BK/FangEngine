// aircheck - the An-2 in the world, headless: the real game (worldlib::game::Game) is driven with synthetic input records on the real airfield
// of a seed, as the hosts drive it. For each of the first seeds it checks that
//   * the plane parked for 60 s does not move or crash (once in the game's own loop, once with the flight model stepping over the world's ground),
//   * the scripted take-off (FANG_AUTOPILOT=takeoff) boards, taxis onto the runway, keeps within the strip's half width of the centre line until it
//     lifts off, lifts off before the end of the strip, and does not crash in the 90 s of flight after lift-off,
//   * a plane that is flown into a building or a tree crashes with the reason "obstacle", and F puts a fresh one back.
// Every number is printed as an integer or a fixed-point text built by hand (no float formatting), so the text is the same from every build;
// tools/check-air.sh compares them. Exit status 1 if anything fails.

use fang::host::{Input, KEY_F, KEY_G, KEY_RESTART};
use fang::math::{Vec3, PI};
use flightlib::model::{Controls, Crash};
use worldgen::airfield::{HALF_LEN, HALF_WID};
use worldgen::airfield::Airfield;
use worldgen::hash::Seed;
use worldgen::relief;
use worldgen::terrain::{Cache, Ctx};
use worldlib::flight::{Flight, WorldGround, GU};
use worldlib::game::Game;

const DT: f32 = 1.0 / 60.0;
const SEEDS: usize = 6;
const FLIGHT_SECONDS: f32 = 90.0;

struct Report {
    fails: u32,
}

// a fixed-point decimal text of v with d digits
fn fx(v: f32, d: u32) -> String {
    let mut scale = 1.0f32;
    for _ in 0..d {
        scale = scale * 10.0;
    }
    let neg = v < 0.0;
    let a = if neg { -v } else { v };
    let n = (a * scale + 0.5) as u64;
    let s = scale as u64;
    let ip = n / s;
    let fp = n % s;
    let mut out = String::new();
    if neg && n != 0 {
        out.push('-');
    }
    out.push_str(&ip.to_string());
    if d > 0 {
        out.push('.');
        let f = fp.to_string();
        for _ in f.len()..(d as usize) {
            out.push('0');
        }
        out.push_str(&f);
    }
    out
}

impl Report {
    fn check(&mut self, id: &str, ok: bool, what: &str, detail: &str) {
        if !ok {
            self.fails += 1;
        }
        println!("{} {} {}: {}", if ok { "PASS" } else { "FAIL" }, id, what, detail);
    }
}

fn fl(g: &Game) -> &Flight {
    match &g.flight {
        Some(f) => f,
        None => {
            println!("FAIL the game has no flight (airfields off?)");
            std::process::exit(2);
        }
    }
}

fn fl_mut(g: &mut Game) -> &mut Flight {
    match g.flight.as_mut() {
        Some(f) => f,
        None => {
            println!("FAIL the game has no flight (airfields off?)");
            std::process::exit(2);
        }
    }
}

fn home(f: &Flight) -> Airfield {
    match f.home {
        Some(a) => a,
        None => {
            println!("FAIL the plane has no home airfield");
            std::process::exit(2);
        }
    }
}

fn input(keys: u64) -> Input {
    Input { keys: keys, dt: DT, buttons: 0, dx: 0, dy: 0, wheel: 0 }
}

// `aircheck relief` runs everything with the mountain layer on (worldgen::relief); no argument: the world as it was.
fn relief_on() -> bool {
    let args: Vec<String> = std::env::args().collect();
    for i in 1..args.len() {
        if args[i] == "relief" {
            return true;
        }
    }
    false
}

// A small game (the ring of chunks as small as it goes), at the start of seed `k` (Enter k times).
fn new_game(k: usize) -> Game {
    let mut g = Game::with_options(4, true, true, relief_on());
    g.world.radius = 2;
    for _i in 0..k {
        g.update(&input(KEY_RESTART));
        g.update(&input(0));
    }
    g
}

// The compass heading (degrees, 0 north, clockwise) of a direction in game axes (x east, y south).
fn heading_deg(dx: f64, dy: f64) -> f32 {
    let mut h = fang::math::atan2(dx as f32, -(dy as f32)) * 180.0 / PI;
    if h < 0.0 {
        h += 360.0;
    }
    h
}

fn dist2(a: Vec3, b: Vec3) -> f32 {
    let d = a - b;
    (d.x * d.x + d.z * d.z).sqrt()
}

// ---------------------------------------------------------------- the plane parked
fn check_parked(r: &mut Report, k: usize) {
    let mut g = new_game(k);
    g.update(&input(KEY_G));
    g.update(&input(0));
    let placed = fl(&g).placed;
    let info = match fl(&g).home {
        Some(a) => format!("airfield centre ({}, {}) m, runway heading {} deg, apron at the {} end, parked heading {} deg", fx((a.cx / GU) as f32, 0), fx((a.cy / GU) as f32, 0), fx(heading_deg(a.dx, a.dy), 0), if a.end > 0.0 { "B" } else { "A" }, fx(heading_deg(a.park_dir().0, a.park_dir().1), 0)),
        None => String::new(),
    };
    r.check(&format!("p{}", k), placed, "the plane stands on the apron after G", &info);
    if !placed {
        return;
    }
    let p0 = fl(&g).plane.pos;
    for _i in 0..3600 {
        g.update(&input(0));
    }
    let f = fl(&g);
    let moved = dist2(f.plane.pos, p0);
    r.check(&format!("p{}a", k), moved < 0.01 && !f.plane.crashed() && !f.aboard, "parked 60 s in the game loop", &format!("moved {} m", fx(moved, 3)));
    // the same with the flight model stepping: wheels on the world's ground, brakes on
    let af = home(f);
    let mut plane = f.plane;
    let mut near = Some(af);
    let _ = &mut near;
    let ground = WorldGround::new(&g.world, near);
    let mut c = Controls::new();
    c.brakes = 1.0;
    let start = plane.pos;
    let mut max_speed = 0.0f32;
    for _i in 0..3600 {
        plane.step(DT, &c, &ground);
        let s = plane.vel.length();
        if s > max_speed {
            max_speed = s;
        }
    }
    let drift = dist2(plane.pos, start);
    let sink = (plane.pos.y - start.y).abs();
    r.check(
        &format!("p{}b", k),
        drift < 0.5 && sink < 0.05 && !plane.crashed() && max_speed < 0.2,
        "parked 60 s, flight model over the world's ground",
        &format!("moved {} m, height change {} m, top speed {} m/s", fx(drift, 3), fx(sink, 3), fx(max_speed, 3)),
    );
}

// ---------------------------------------------------------------- the scripted take-off
fn check_takeoff(r: &mut Report, k: usize) {
    let mut g = new_game(k);
    g.set_autopilot("takeoff");
    let mut roll_start: Option<Vec3> = None;
    let mut roll_t = 0.0f32;
    let mut lift: Option<(Vec3, f32, f32)> = None; // position, indicated speed, time
    let mut max_err = 0.0f32; // metres from the centre line during the roll
    let mut max_err_air = 0.0f32;
    let mut lift_u = 0.0f32;
    let mut lift_time = 0.0f32;
    let mut crash_name = "";
    let mut crashed_at = -1.0f32;
    let mut t = 0.0f32;
    let mut taxi_t = 0.0f32;
    let mut min_agl = 1.0e9f32;
    let mut end_agl = 0.0f32;
    let mut end_ias = 0.0f32;
    let mut aboard = false;
    let mut af = None;
    let limit = 200.0 + FLIGHT_SECONDS;
    while t < limit {
        g.update(&input(0));
        t += DT;
        let f = fl(&g);
        if !f.aboard {
            continue;
        }
        aboard = true;
        if af.is_none() {
            af = f.home;
        }
        let a = home(f);
        let rd = f.plane.readouts();
        let (u, v) = a.local((f.plane.pos.x as f64) * GU, (f.plane.pos.z as f64) * GU);
        let err = ((v / GU) as f32).abs();
        if f.plane.crashed() {
            crash_name = f.plane.crash_reason().name();
            crashed_at = t;
            break;
        }
        if f.auto.phase == 0 {
            taxi_t = t;
        }
        if f.auto.phase == 1 && roll_start.is_none() {
            roll_start = Some(f.plane.pos);
            roll_t = t;
        }
        if f.auto.phase == 1 && lift.is_none() {
            if err > max_err {
                max_err = err;
            }
            if !rd.on_ground && rd.altitude_agl > 0.3 {
                lift = Some((f.plane.pos, rd.ias_kmh, t));
                lift_time = t;
                lift_u = (u / GU) as f32;
            }
        }
        if lift.is_some() {
            if err > max_err_air {
                max_err_air = err;
            }
            if rd.altitude_agl < min_agl {
                min_agl = rd.altitude_agl;
            }
            end_agl = rd.altitude_agl;
            end_ias = rd.ias_kmh;
            if t - lift_time >= FLIGHT_SECONDS {
                break;
            }
        }
    }
    let id = format!("t{}", k);
    r.check(&format!("{}a", id), aboard, "the first frame boards", "");
    if !aboard {
        return;
    }
    r.check(&format!("{}b", id), roll_start.is_some(), "taxis onto the runway and lines up", &format!("{} s", fx(taxi_t, 1)));
    if roll_start.is_none() {
        return;
    }
    let half_wid = (HALF_WID / GU) as f32;
    let half_len = (HALF_LEN / GU) as f32;
    let rs = match roll_start {
        Some(p) => p,
        None => return,
    };
    match lift {
        Some((pos, ias, lt)) => {
            let roll = dist2(pos, rs);
            r.check(&format!("{}c", id), max_err < half_wid, "within the strip's half width of the centre line until lift-off", &format!("largest error {} m (half width {} m)", fx(max_err, 2), fx(half_wid, 1)));
            r.check(&format!("{}d", id), lift_u.abs() < half_len, "lifts off before the end of the strip", &format!("roll {} m in {} s, lift-off at {} km/h, {} m along the strip from its centre (half length {} m)", fx(roll, 0), fx(lt - roll_t, 1), fx(ias, 0), fx(lift_u, 0), fx(half_len, 0)));
            let ok = crashed_at < 0.0 && min_agl > 0.0;
            r.check(&format!("{}e", id), ok, "no crash for 90 s after lift-off", &format!("{}, lowest above ground {} m, at the end {} m at {} km/h", if crashed_at < 0.0 { "no crash" } else { crash_name }, fx(min_agl, 1), fx(end_agl, 0), fx(end_ias, 0)));
            let _ = max_err_air;
        }
        None => {
            r.check(&format!("{}c", id), false, "lifts off", &format!("no lift-off, crash: {} at {} s, largest centre-line error {} m", crash_name, fx(crashed_at, 1), fx(max_err, 2)));
        }
    }
}

// ---------------------------------------------------------------- the scripted circuit
// Takes off, flies the left-hand circuit and lands on the same strip; it has to touch down and stop on the strip without a crash.
fn check_circuit(r: &mut Report, k: usize) {
    let mut g = new_game(k);
    g.set_autopilot("circuit");
    circuit_run(r, g, &format!("r{}", k));
}

// `aircheck relief film X Y`: the scripted circuit as FANG_VK_START=X,Y,... with FANG_AUTOPILOT=circuit starts it (seed 0, "dead-signal"): the camera is put at
// (X, Y) and the plane of the nearest airfield is boarded.
fn check_film(r: &mut Report, x: f64, y: f64) {
    let mut g = new_game(0);
    g.put_camera(x, y, 4000.0, 0.0, -5.0);
    g.set_autopilot("circuit");
    circuit_run(r, g, "film");
}

fn circuit_run(r: &mut Report, mut g: Game, id: &str) {
    let mut t = 0.0f32;
    let mut airborne = false;
    let mut landing_phase = false;
    let mut touch: Option<(f32, f32, f32, f32)> = None; // time, u, v (metres), indicated speed at touchdown
    let mut stop: Option<(f32, f32)> = None; // time, u
    let mut crash_name = "";
    let mut crashed_at = -1.0f32;
    let mut max_alt = 0.0f32;
    let mut min_ias = 1.0e9f32;
    while t < 600.0 {
        g.update(&input(0));
        t += DT;
        let f = fl(&g);
        if !f.aboard {
            continue;
        }
        let rd = f.plane.readouts();
        if f.plane.crashed() {
            crash_name = f.plane.crash_reason().name();
            crashed_at = t;
            break;
        }
        if !rd.on_ground && rd.altitude_agl > 5.0 {
            airborne = true;
        }
        if rd.altitude_agl > max_alt {
            max_alt = rd.altitude_agl;
        }
        if f.auto.phase >= 7 {
            landing_phase = true;
        }
        if landing_phase && airborne && rd.on_ground && touch.is_none() {
            let a = home(f);
            let (u, v) = a.local((f.plane.pos.x as f64) * GU, (f.plane.pos.z as f64) * GU);
            touch = Some((t, (u / GU) as f32, (v / GU) as f32, rd.ias_kmh));
        }
        if touch.is_some() && rd.ias_kmh < 1.0 {
            let a = home(f);
            let (u, _v) = a.local((f.plane.pos.x as f64) * GU, (f.plane.pos.z as f64) * GU);
            stop = Some((t, (u / GU) as f32));
            break;
        }
        if airborne && rd.altitude_agl > 5.0 && rd.ias_kmh < min_ias {
            min_ias = rd.ias_kmh;
        }
    }
    let half_wid = (HALF_WID / GU) as f32;
    let half_len = (HALF_LEN / GU) as f32;
    r.check(&format!("{}a", id), airborne && crashed_at < 0.0 || landing_phase, "takes off and flies the circuit without a crash", &format!("{}, highest {} m above the ground, slowest {} km/h", if crashed_at < 0.0 { "no crash" } else { crash_name }, fx(max_alt, 0), fx(min_ias, 0)));
    let (tt, tu, tv, tias) = match touch {
        Some(x) => x,
        None => {
            r.check(&format!("{}b", id), false, "touches down", &format!("no touchdown, crash: {} at {} s", crash_name, fx(crashed_at, 1)));
            return;
        }
    };
    let on_strip = tu.abs() < half_len && tv.abs() < half_wid;
    r.check(&format!("{}b", id), on_strip, "touches down on the strip", &format!("after {} s at {} m along it from its centre, {} m off the centre line, {} km/h (half length {} m, half width {} m)", fx(tt, 0), fx(tu, 0), fx(tv, 1), fx(tias, 0), fx(half_len, 0), fx(half_wid, 1)));
    match stop {
        Some((st, su)) => {
            r.check(&format!("{}c", id), su.abs() < half_len, "stops on the strip", &format!("rolled {} m in {} s, stopped {} m along it", fx(su - tu, 0), fx(st - tt, 1), fx(su, 0)));
        }
        None => {
            r.check(&format!("{}c", id), false, "stops on the strip", &format!("still moving at the end, crash: {}", if crashed_at < 0.0 { "none" } else { crash_name }));
        }
    }
}

// ---------------------------------------------------------------- a crash into something
fn check_crash(r: &mut Report) {
    let mut g = new_game(0);
    g.update(&input(KEY_G));
    g.update(&input(0));
    // fly the plane at the hangar: the first building of the airfield is its hangar, standing behind the plane's parking spot
    let af = home(fl(&g));
    let hg = af.hangar();
    let hc = af.world(hg[0], hg[1]);
    let mut best = 1.0e9f32;
    {
        let ground = (g.world.footing(hc.0, hc.1) / GU) as f32;
        let f = fl_mut(&mut g);
        // a plane in level flight 1 m above the apron, flying at the hangar's door from 60 m, 40 m/s
        let d = af.park_dir();
        let tx = -(d.0 as f32);
        let tz = -(d.1 as f32);
        let heading = fang::math::atan2(tx, -tz);
        let px = (hc.0 / GU) as f32 - tx * 60.0;
        let pz = (hc.1 / GU) as f32 - tz * 60.0;
        f.plane = flightlib::model::Plane::airborne(Vec3::new(px, ground + 5.0, pz), heading, 40.0);
        f.board();
        f.placed = true;
    }
    let mut reason = "";
    let mut crash_frame = -1;
    let mut crash_d = 0.0f32;
    let mut crash_h = 0.0f32;
    let ground_m = (g.world.footing(hc.0, hc.1) / GU) as f32;
    for i in 0..1200 {
        g.update(&input(0));
        let f = fl(&g);
        let (x, y, _z) = f.pos_game();
        let dx = (x - hc.0) as f32;
        let dy = (y - hc.1) as f32;
        let d = (dx * dx + dy * dy).sqrt() / (GU as f32);
        if d < best {
            best = d;
        }
        if f.plane.crashed() {
            reason = f.plane.crash_reason().name();
            crash_frame = i;
            crash_d = d;
            crash_h = (_z / GU) as f32 - ground_m;
            break;
        }
    }
    r.check("c0a", reason == Crash::Obstacle.name(), "flying into the hangar is a crash by an obstacle", &format!("{} after {} frames, {} m from the hangar's centre, {} m above the ground, closest {} m", reason, crash_frame, fx(crash_d, 1), fx(crash_h, 1), fx(best, 1)));
    // F puts a fresh plane back, the figure beside it
    g.update(&input(KEY_F));
    g.update(&input(0));
    let f = fl(&g);
    r.check("c0b", f.placed && !f.plane.crashed() && !f.aboard, "F after a crash puts a fresh plane on the apron", &format!("{} m from the parking spot", fx(dist2(f.plane.pos, Vec3::new((af.park_pos().0 / GU) as f32, f.plane.pos.y, (af.park_pos().1 / GU) as f32)), 2)));
}

// ---------------------------------------------------------------- the mountain layer: the borders between chunks
// `aircheck relief`: for 150 chunks inside the ranges, and 100 more on the steepest ground the layer has (a slope over 100% over 100 units
// somewhere in the chunk), with their east and south neighbours, the ground along the shared edge, every 10 units, computed from each of the two
// chunks' own contexts, is equal bit for bit.
struct Seams {
    borders: i32,
    samples: i32,
    bad: i32,
    highest: f64,
    steepest: f64,
}

fn seam_chunk(seed: &Seed, cache: &mut Cache, cx: i32, cy: i32, acc: &mut Seams) {
    let a = Ctx::new(seed, cache, cx, cy);
    let e = Ctx::new(seed, cache, cx + 1, cy);
    let s = Ctx::new(seed, cache, cx, cy + 1);
    let x = ((cx + 1) as f64) * 1000.0;
    let y = ((cy + 1) as f64) * 1000.0;
    for k in 0..101 {
        let t = (k as f64) * 10.0;
        let ga = a.ground(x, (cy as f64) * 1000.0 + t);
        let gb = e.ground(x, (cy as f64) * 1000.0 + t);
        let gc = a.ground((cx as f64) * 1000.0 + t, y);
        let gd = s.ground((cx as f64) * 1000.0 + t, y);
        acc.samples += 2;
        if ga.to_bits() != gb.to_bits() {
            acc.bad += 1;
        }
        if gc.to_bits() != gd.to_bits() {
            acc.bad += 1;
        }
        if ga > acc.highest {
            acc.highest = ga;
        }
        if gc > acc.highest {
            acc.highest = gc;
        }
    }
    acc.borders += 2;
}

// The steepest slope of the layer over the nodes of a chunk (100-unit steps).
fn chunk_steepness(seed: &Seed, cx: i32, cy: i32) -> f64 {
    let mut worst: f64 = 0.0;
    for j in 0..10 {
        for i in 0..10 {
            let x = ((cx * 10 + i) as f64) * 100.0;
            let y = ((cy * 10 + j) as f64) * 100.0;
            let h = relief::height(seed, x, y);
            let dx = (relief::height(seed, x + 100.0, y) - h).abs();
            let dy = (relief::height(seed, x, y + 100.0) - h).abs();
            worst = worst.max(dx).max(dy);
        }
    }
    worst / 100.0
}

fn check_seams(r: &mut Report) {
    let mut seed = Seed::new("dead-signal");
    seed.relief = true;
    let mut cache = Cache::new();
    let mut acc = Seams { borders: 0, samples: 0, bad: 0, highest: 0.0, steepest: 0.0 };
    let mut picked = 0;
    let mut j = -400;
    while j < 400 && picked < 150 {
        let mut i = -400;
        while i < 400 && picked < 150 {
            let h = relief::height(&seed, ((i * 7) as f64) * 1000.0 + 500.0, ((j * 7) as f64) * 1000.0 + 500.0);
            if h > 1200.0 {
                picked += 1;
                seam_chunk(&seed, &mut cache, i * 7, j * 7, &mut acc);
            }
            i += 1;
        }
        j += 1;
    }
    // the steepest ground: chunks (on a grid of 3 chunks, in the ranges) whose steepest node step is over 100% of the spacing, the steepest first
    // found by a pass that keeps the 100 worst
    let mut steep: Vec<[f64; 3]> = Vec::new();
    let mut j = -700;
    while j < 700 {
        let mut i = -700;
        while i < 700 {
            let h = relief::height(&seed, ((i * 3) as f64) * 1000.0 + 500.0, ((j * 3) as f64) * 1000.0 + 500.0);
            if h > 600.0 {
                let st = chunk_steepness(&seed, i * 3, j * 3);
                if st > 1.0 {
                    steep.push([(i * 3) as f64, (j * 3) as f64, st]);
                }
            }
            i += 1;
        }
        j += 1;
    }
    steep.sort_by(|a, b| b[2].partial_cmp(&a[2]).unwrap());
    let nsteep = steep.len().min(100);
    for k in 0..nsteep {
        if steep[k][2] > acc.steepest {
            acc.steepest = steep[k][2];
        }
        seam_chunk(&seed, &mut cache, steep[k][0] as i32, steep[k][1] as i32, &mut acc);
    }
    r.check(
        "s1",
        acc.bad == 0 && acc.borders >= 200 && nsteep >= 20,
        "heights along the shared edge of neighbouring chunks agree bit for bit",
        &format!("{} borders in the ranges (100 of the chunks on the steepest ground, up to {}% over 100 units), {} samples, {} different, highest ground sampled {} m", acc.borders, fx((acc.steepest * 100.0) as f32, 0), acc.samples, acc.bad, fx((acc.highest / GU) as f32, 0)),
    );
}

fn main() {
    let mut r = Report { fails: 0 };
    let args: Vec<String> = std::env::args().collect();
    for i in 1..args.len() {
        if args[i] == "film" && i + 2 < args.len() {
            let x = args[i + 1].parse::<f64>().unwrap_or(0.0);
            let y = args[i + 2].parse::<f64>().unwrap_or(0.0);
            check_film(&mut r, x, y);
            if r.fails == 0 {
                println!("ALL PASS");
                return;
            }
            println!("{} FAILED", r.fails);
            std::process::exit(1);
        }
    }
    if relief_on() {
        check_seams(&mut r);
    }
    for k in 0..SEEDS {
        check_parked(&mut r, k);
    }
    for k in 0..SEEDS {
        check_takeoff(&mut r, k);
    }
    for k in 0..SEEDS {
        check_circuit(&mut r, k);
    }
    check_crash(&mut r);
    if r.fails == 0 {
        println!("ALL PASS");
    } else {
        println!("{} FAILED", r.fails);
        std::process::exit(1);
    }
}
