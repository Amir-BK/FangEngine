// aircheck - the An-2 in the world, headless: the real game (worldlib::game::Game) is driven with synthetic input records on the real airfield
// of a seed, as the hosts drive it. For each of the first seeds it checks that
//   * the plane parked for 60 s does not move or crash (once in the game's own loop, once with the flight model stepping over the world's ground),
//   * the scripted take-off (FANG_AUTOPILOT=takeoff) boards, taxis onto the runway, keeps within the strip's half width of the centre line until it
//     lifts off, lifts off before the end of the strip, and does not crash in the 90 s of flight after lift-off,
//   * a plane that is flown into a building, the control tower or a tree crashes with the reason "obstacle", and F puts a fresh one back,
//   * (k lines) the player at the keyboard: F boards on the apron, a quarter of the lever lets the parking brake go and taxis steadily, Space stops it,
//     the rudder keys pivot it through 360 degrees either way in a small circle and turn it 90 degrees onto the runway (the heading hold keeps the new
//     heading), full pedal at 40 km/h neither strikes a wing tip nor loops it, and Shift alone rolls it down the strip and off.
//   `aircheck relief session X Y KEYS` is a tool, not a check: it plays a key list (T Shift, Q, E, S Space, U up, D down, X, C Ctrl, R flaps; 0 nothing; ":" seconds) from the
//   airfield nearest game point (X, Y) and prints where the plane is (runway frame) twice a second, for writing the scripts of the taxi pictures.
//   `aircheck roads` runs what a compound's fence (worldgen::airbase) could get in the way of, on the first three seeds as islands with their own
//   roads (FANG_ISLAND=1 FANG_ROADS=1): the apron, the plane parked, the taxi, the take-off both ways along the strip and the circuit.
// Every number is printed as an integer or a fixed-point text built by hand (no float formatting), so the text is the same from every build;
// tools/check-air.sh compares them. Exit status 1 if anything fails. It also checks that the richer look's ground normals and colours agree
// across chunk borders. Jumping out, the parachute and the aircraft left alone are dive.rs; `aircheck dive` runs those alone.

mod dive;

use fang::host::{Input, KEY_B, KEY_CTRL, KEY_UP, KEY_E, KEY_F, KEY_FIRE, KEY_G, KEY_Q, KEY_RESTART, KEY_THRUST};
use fang::math::{Vec3, PI};
use fang::batch::Batch;
use flightlib::model::{Controls, Crash, Plane};
use worldgen::airfield::{HALF_LEN, HALF_WID};
use worldgen::airfield::Airfield;
use worldgen::civic::LODGE;
use worldgen::hash::Seed;
use worldgen::colour::Look;
use worldgen::relief;
use worldgen::roads::{town_at, OMT_F};
use worldgen::terrain::{Cache, Ctx};
use worldlib::flight::{self, Flight, WorldGround, GU};
use worldlib::chunk;
use worldlib::game::Game;
use worldlib::gfx::Pal;

const DT: f32 = 1.0 / 60.0;
const SEEDS: usize = 6;
const KEY_SEEDS: usize = 3; // the sessions by key run on this many seeds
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
// `aircheck relief forest`: among the tall branching trees of the richer look (worldlib's grove.rs) as well.
fn relief_on() -> bool {
    said("relief")
}

fn said(word: &str) -> bool {
    let args: Vec<String> = std::env::args().collect();
    for i in 1..args.len() {
        if args[i] == word {
            return true;
        }
    }
    false
}

// A small game (the ring of chunks as small as it goes), at the start of seed `k` (Enter k times).
fn new_game(k: usize) -> Game {
    let mut g = Game::with_options(4, true, true, relief_on() || said("roads"));
    g.world.radius = 2;
    if said("forest") {
        g.world.set_rich(true);
        g.world.set_forest(true);
    }
    for _i in 0..k {
        g.update(&input(KEY_RESTART));
        g.update(&input(0));
    }
    if said("roads") {
        g.set_island(worldgen::island::DEFAULT_RADIUS);
        g.set_roads(true);
        to_field(&mut g);
    }
    g
}

// With roads an island has only a few airfields, so G may find none from where the camera is: it goes over the first with a compound.
fn to_field(g: &mut Game) {
    if !said("roads") {
        return;
    }
    for i in 0..g.world.cache.air.fixed.len() {
        let a = g.world.cache.air.fixed[i];
        if a.fenced {
            g.put_camera(a.cx, a.cy, a.alt + 500.0, 0.0, -5.0);
            return;
        }
    }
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

// The plane's position in metres of the world (`plane.pos` is relative to the flight's own origin, which may move between two frames).
fn world_pos(f: &Flight) -> Vec3 {
    Vec3::new((f.origin.0 + f.plane.pos.x as f64) as f32, f.plane.pos.y, (f.origin.1 + f.plane.pos.z as f64) as f32)
}

// ---------------------------------------------------------------- the helicopter beside the An-2
// The other aircraft's place in metres of the world.
fn other_pos(f: &Flight) -> Vec3 {
    Vec3::new((f.other.origin.0 + f.other.plane.pos.x as f64) as f32, f.other.plane.pos.y, (f.other.origin.1 + f.other.plane.pos.z as f64) as f32)
}

// The figure goes beside the cabin of the aircraft parked at `p` (metres of the world) and presses F.
fn board_at(g: &mut Game, p: Vec3) {
    g.ch.place(p.x as f64 * GU + 2.0 * GU, p.z as f64 * GU, 0.0);
    g.update(&input(0));
    g.update(&input(KEY_F));
    g.update(&input(0));
}

fn check_apron(r: &mut Report, k: usize) {
    let mut g = new_game(k);
    g.start_at_plane();
    g.update(&input(0));
    let af = home(fl(&g));
    let (an2, heli) = (world_pos(fl(&g)), other_pos(fl(&g)));
    let spot = flight::spot(&af, true);
    // nothing stands within the rotor's reach (5.3 m) and a little more
    let (mut x, mut y) = spot;
    let mut near = Vec::new();
    let z = g.world.footing(x, y);
    let hit = g.world.collide_circle(&mut x, &mut y, 7.0 * GU, z, &mut near);
    let ok = fl(&g).placed && !fl(&g).rotor && fl(&g).other.rotor && !hit && af.footprint_distance(spot.0, spot.1) == 0.0 && g.plane_views().len() == 2;
    r.check(&format!("h{}a", k), ok, "an An-2 and a helicopter stand on the apron, both in the picture", &format!("{} m apart, room round the rotor {}", fx(dist2(an2, heli), 1), !hit));
    // F beside the helicopter takes it, and the An-2 stays; up, down, out, and F beside the An-2 takes that
    board_at(&mut g, heli);
    let took = g.in_helicopter() && dist2(other_pos(fl(&g)), an2) < 0.01;
    for _i in 0..720 {
        g.update(&input(KEY_THRUST));
    }
    let alt = fl(&g).plane.readouts().altitude_agl;
    g.update(&input(KEY_B));
    for _i in 0..1500 {
        g.update(&input(KEY_CTRL));
        if fl(&g).can_leave() {
            break;
        }
    }
    g.update(&input(KEY_F));
    let left = world_pos(fl(&g));
    let out = !g.aboard() && g.plane_in_reach();
    board_at(&mut g, an2);
    let back = g.aboard() && !g.in_helicopter() && dist2(other_pos(fl(&g)), left) < 0.01;
    r.check(&format!("h{}b", k), took && alt > 10.0 && out && back, "F takes the one it is pressed beside, the other stays where it was left", &format!("helicopter {}, {} m up, out {}, An-2 {}", took, fx(alt, 0), out, back));
    // running into the one that stands there is a crash, and the fresh one does not stand in it
    let f = fl_mut(&mut g);
    let (px, py, _pz) = f.pos_game();
    let nose = f.plane.att.rotate(Vec3::new(0.0, 0.0, -1.0));
    let ahead = f.plane.pos + nose * 12.0;
    f.other.origin = f.origin;
    f.other.plane.pos = Vec3::new(ahead.x, f.other.plane.pos.y, ahead.z);
    f.plane.vel = nose * 8.0;
    for _i in 0..240 {
        g.update(&input(KEY_THRUST));
    }
    let crashed = fl(&g).plane.crashed() && fl(&g).plane.crash_reason().name() == Crash::Obstacle.name();
    let (qx, qy, _qz) = fl(&g).pos_game();
    g.update(&input(KEY_F));
    g.update(&input(0));
    let f = fl(&g);
    let apart = dist2(world_pos(f), other_pos(f));
    r.check(&format!("h{}c", k), crashed && !f.plane.crashed() && !f.aboard && apart > 20.0, "running into it is a crash, and F puts both back clear of each other", &format!("after {} m, then {} m apart", fx(((((qx - px) * (qx - px) + (qy - py) * (qy - py)).sqrt()) / GU) as f32, 1), fx(apart, 1)));
    // a new seed while aboard the helicopter starts with both again
    let heli = if f.rotor { world_pos(f) } else { other_pos(f) };
    board_at(&mut g, heli);
    let was = g.in_helicopter();
    g.update(&input(KEY_RESTART));
    g.update(&input(0));
    to_field(&mut g);
    g.start_at_plane();
    g.update(&input(0));
    let f = fl(&g);
    let apart = dist2(world_pos(f), other_pos(f));
    r.check(&format!("h{}d", k), was && f.placed && !f.aboard && !f.rotor && f.other.rotor && (apart - dist2(an2, heli)).abs() < 2.0, "the next seed has both on its own airfield", &format!("{} m apart", fx(apart, 1)));
    // the An-2's way to the runway is clear of the helicopter: its half span is 9.1 m, the rotor's radius 5.3 m
    let mut g = new_game(k);
    g.set_autopilot("takeoff");
    let mut least = 1.0e9f32;
    for _i in 0..6000 {
        g.update(&input(0));
        let f = fl(&g);
        least = least.min(dist2(world_pos(f), other_pos(f)));
        if f.auto.phase > 1 {
            break;
        }
    }
    r.check(&format!("h{}e", k), fl(&g).auto.phase > 1 && !fl(&g).plane.crashed() && least > 14.4, "the An-2 taxies out clear of the helicopter", &format!("never nearer than {} m, middle to middle", fx(least, 1)));
}

// ---------------------------------------------------------------- the plane parked
fn check_helicopter(r: &mut Report) {
    let mut g = new_game(0);
    let found = g.select_aircraft(true);
    g.update(&input(0));
    g.update(&input(KEY_F));
    r.check("heli", found && g.in_helicopter(), "F boards the helicopter", "");
    for _i in 0..120 {
        g.update(&input(0));
    }
    let stood = fl(&g).plane.rpm;
    for _i in 0..120 {
        g.update(&input(KEY_THRUST));
    }
    let slow = fl(&g).plane.rpm;
    r.check("heli", stood == 0.0 && slow > 10.0 && slow < 200.0, "its rotor stands until Shift, and takes its time then", &format!("rpm {}, 2 s of Shift later {}", fx(stood, 0), fx(slow, 0)));
    for _i in 0..600 {
        g.update(&input(KEY_THRUST));
    }
    let alt = fl(&g).plane.readouts().altitude_agl;
    let rpm_up = fl(&g).plane.rpm;
    // a tap of F mid-air must not exit
    g.update(&input(KEY_F));
    g.update(&input(0));
    // (holding it jumps: dive.rs)
    r.check("heli", alt > 10.0 && g.in_helicopter() && rpm_up > 315.0, "vertical lift, and a tap in the air does not leave", &format!("agl {} m, rpm {}", fx(alt, 1), fx(rpm_up, 0)));
    // manual ARMA 2 flight: cyclic forward + right pedal
    for _i in 0..48 {
        g.update(&input(KEY_E | KEY_UP));
    }
    let q = fl(&g).plane;
    r.check("heli", q.vel.length() > 1.5 && q.omega.y < -0.35, "manual cyclic moves and pedals turn", &format!("vel {} m/s, wy {}", fx(q.vel.length(), 2), fx(q.omega.y, 2)));
    // releasing keys in manual mode retains forward momentum (no arcade brake)
    for _i in 0..90 {
        g.update(&input(0));
    }
    let coast = fl(&g).plane.vel.length();
    r.check("heli", coast > 1.5, "manual release keeps forward momentum", &format!("vel {} m/s", fx(coast, 2)));
    // toggle auto-hover ON with B and let it stabilize into a hover
    g.update(&input(KEY_B));
    for _i in 0..360 {
        g.update(&input(0));
    }
    let hvel = (fl(&g).plane.vel.x * fl(&g).plane.vel.x + fl(&g).plane.vel.z * fl(&g).plane.vel.z).sqrt();
    r.check("heli", hvel < 0.35 && g.in_helicopter(), "auto-hover (B) arrests flight into hover", &format!("hvel {} m/s", fx(hvel, 2)));
    // B again switches it off: the stick tips it forward, it keeps its way when the stick is let go, which hover would stop, and it climbs
    // on as before hover. Then on once more, for the landing.
    let (on, still) = (fl(&g).plane.heli.map_or(false, |h| h.auto_hover), fl(&g).plane.vel.y);
    g.update(&input(KEY_B));
    for _i in 0..60 {
        g.update(&input(KEY_UP));
    }
    for _i in 0..180 {
        g.update(&input(0));
    }
    let off = fl(&g).plane.heli.map_or(false, |h| !h.auto_hover);
    let v = fl(&g).plane.vel;
    let way = (v.x * v.x + v.z * v.z).sqrt();
    r.check("heli", on && off && way > 3.0, "B again switches auto-hover off, and it flies on by hand", &format!("on {}, off {}, {} m/s", on, off, fx(way, 2)));
    r.check("heli", still.abs() < 0.3 && v.y > 1.0, "and climbs on as before hover", &format!("{} m/s in hover, then {}", fx(still, 2), fx(v.y, 2)));
    g.update(&input(KEY_B));
    for _i in 0..480 {
        g.update(&input(0));
    }
    for _i in 0..1800 {
        g.update(&input(KEY_CTRL));
        if fl(&g).can_leave() {
            break;
        }
    }
    let lrd = fl(&g).plane.readouts();
    r.check("heli", fl(&g).can_leave(), "lands on skids without a runway roll", &format!("agl {} m, gs {} km/h, on_ground {}, crashed {} ({})", fx(lrd.altitude_agl, 1), fx(lrd.ground_speed_kmh, 1), lrd.on_ground, fl(&g).plane.crashed(), fl(&g).plane.crash_reason().name()));
    g.update(&input(KEY_F));
    r.check("heli", !g.aboard() && g.plane_in_reach(), "leaves beside the cabin", "");
    // the rotor turns on, is drawn and heard, and one who gets in again meanwhile finds it so; it goes on when the other one is boarded
    let drawn = |g: &Game| -> f32 { g.plane_views().iter().filter(|v| v.rotor.is_some()).map(|v| v.rpm).fold(0.0, f32::max) };
    let turn = |g: &Game| -> f32 { g.plane_views().iter().filter_map(|v| v.rotor).fold(0.0, f32::max) };
    let left = drawn(&g);
    let at = turn(&g);
    for _i in 0..60 {
        g.update(&input(0));
    }
    let (later, on) = (drawn(&g), turn(&g));
    let heard = dive::engines(&g);
    g.update(&input(KEY_F));
    let again = fl(&g).plane.rpm;
    let aboard = g.in_helicopter();
    g.update(&input(0));
    g.update(&input(KEY_F));
    let ok = left > 280.0 && later > 200.0 && later < left - 20.0 && on != at && heard.len() == 1 && aboard && (again - later).abs() < 3.0 && !g.aboard();
    r.check("heli", ok, "its rotor winds down behind one, whoever gets in and out", &format!("rpm {}, {} a second later, {} with F; {} engine heard", fx(left, 0), fx(later, 0), fx(again, 0), heard.len()));
    let an2 = other_pos(fl(&g));
    board_at(&mut g, an2);
    let taken = g.aboard() && !g.in_helicopter();
    let other = fl(&g).other.plane.rpm;
    for _i in 0..60 {
        g.update(&input(0));
    }
    let slower = fl(&g).other.plane.rpm;
    for _i in 0..1200 {
        g.update(&input(0));
    }
    let ok = taken && other > 100.0 && slower > 0.0 && slower < other && fl(&g).other.plane.rpm == 0.0 && dive::engines(&g).len() == 0;
    r.check("heli", ok, "also when the An-2 is the one in use, until it stands", &format!("rpm {}, then {}, then {}", fx(other, 0), fx(slower, 0), fx(fl(&g).other.plane.rpm, 0)));
    g.update(&input(KEY_F));
    g.update(&input(0));
    let switched = g.select_aircraft(false);
    r.check("heli", switched && !fl(&g).rotor && g.plane_in_reach(), "switches back to the An-2", "");
}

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
    let p0 = world_pos(fl(&g));
    for _i in 0..3600 {
        g.update(&input(0));
    }
    let f = fl(&g);
    let moved = dist2(world_pos(f), p0);
    r.check(&format!("p{}a", k), moved < 0.01 && !f.plane.crashed() && !f.aboard, "parked 60 s in the game loop", &format!("moved {} m", fx(moved, 3)));
    // the same with the flight model stepping: wheels on the world's ground, brakes on
    let af = home(f);
    let mut plane = f.plane;
    let mut near = Some(af);
    let _ = &mut near;
    let ground = WorldGround::new(&g.world, near, f.origin);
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
        let (gx, gy, _gz) = f.pos_game();
        let (u, v) = a.local(gx, gy);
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
            roll_start = Some(world_pos(f));
            roll_t = t;
        }
        if f.auto.phase == 1 && lift.is_none() {
            if err > max_err {
                max_err = err;
            }
            if !rd.on_ground && rd.altitude_agl > 0.3 {
                lift = Some((world_pos(f), rd.ias_kmh, t));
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

// rb (roads): the take-off the other way: from near the far end, Shift alone, it lifts off and passes over the fence past the near end.
fn check_back(r: &mut Report, k: usize) {
    let mut g = aboard_facing(k, -270.0, -1.0);
    let af = home(fl(&g));
    let mut lifted = false;
    let mut over = -1000.0f32; // metres above the fence's top, where it passes over it
    let mut t = 0.0f32;
    let beyond = (HALF_LEN + af.fence_out[0].max(af.fence_out[1]) + 100.0) as f64;
    while t < 60.0 && !fl(&g).plane.crashed() && over == -1000.0 {
        g.update(&input(KEY_THRUST));
        t += DT;
        let f = fl(&g);
        let rd = f.plane.readouts();
        lifted = lifted || (!rd.on_ground && rd.altitude_agl > 0.3);
        let (gx, gy, _gz) = f.pos_game();
        let (u, _v) = af.local(gx, gy);
        if u * (af.end as f64) > beyond {
            over = world_pos(f).y - ((af.alt + worldgen::airbase::FENCE_H) / GU) as f32;
        }
    }
    let f = fl(&g);
    let crash = if f.plane.crashed() { f.plane.crash_reason().name() } else { "no crash" };
    r.check(&format!("rb{}", k), af.fenced && lifted && !f.plane.crashed() && over > -1000.0, "the take-off the other way along the strip clears the fence", &format!("{}, {} m above the fence's top past the end, after {} s", crash, fx(over, 1), fx(t, 1)));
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
            let (gx, gy, _gz) = f.pos_game();
            let (u, v) = home(f).local(gx, gy);
            println!("     {} crashes at {} m along the strip from its centre, {} m across, {} m up", id, fx((u / GU) as f32, 0), fx((v / GU) as f32, 0), fx(rd.altitude_agl, 0));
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
            let (gx, gy, _gz) = f.pos_game();
            let (u, v) = a.local(gx, gy);
            touch = Some((t, (u / GU) as f32, (v / GU) as f32, rd.ias_kmh));
        }
        if touch.is_some() && rd.ias_kmh < 1.0 {
            let a = home(f);
            let (gx, gy, _gz) = f.pos_game();
            let (u, _v) = a.local(gx, gy);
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
        let (px, pz) = f.rebase_at(hc.0 - (tx as f64) * 60.0 * GU, hc.1 - (tz as f64) * 60.0 * GU);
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
    let (gx, gy, _gz) = f.pos_game();
    let off = (((gx - af.park_pos().0) / GU) as f32, ((gy - af.park_pos().1) / GU) as f32);
    r.check("c0b", f.placed && !f.plane.crashed() && !f.aboard, "F after a crash puts a fresh plane on the apron", &format!("{} m from the parking spot", fx((off.0 * off.0 + off.1 * off.1).sqrt(), 2)));
}

// A helicopter that is flown into the hangar from the side, above the ground, crashes and drops; one that is stopped over a roof
// comes down on the roof.
fn check_wreck(r: &mut Report) {
    for over in 0..2 {
        let mut g = new_game(0);
        g.select_aircraft(true);
        g.update(&input(0));
        let af = home(fl(&g));
        let hg = af.hangar();
        let hc = af.world(hg[0], hg[1]);
        let ground = (g.world.footing(hc.0, hc.1) / GU) as f32;
        let mut roof = 0.0f64;
        let mut obs = Vec::new();
        g.world.obstacles_near(hc.0, hc.1, 10.0, &mut obs);
        for k in 0..obs.len() {
            if obs[k].is_box() {
                roof = roof.max((obs[k].top + obs[k].rise) / GU);
            }
        }
        {
            let f = fl_mut(&mut g);
            let d = af.park_dir();
            let (tx, tz) = (-(d.0 as f32), -(d.1 as f32));
            let away = if over == 1 { 0.0 } else { 40.0 };
            let (px, pz) = f.rebase_at(hc.0 - (tx as f64) * away * GU, hc.1 - (tz as f64) * away * GU);
            f.plane.pos = Vec3::new(px, if over == 1 { roof as f32 + 12.0 } else { ground + 5.0 }, pz);
            f.plane.set_attitude(fang::math::atan2(tx, -tz), 0.0, 0.0);
            f.plane.running = true;
            f.plane.rpm = flightlib::helicopter::NOMINAL_RPM;
            f.plane.vel = Vec3::new(tx, 0.0, tz) * if over == 1 { 0.0 } else { 20.0 };
            f.board();
            f.placed = true;
            if over == 1 {
                f.plane.crash_into(Crash::Obstacle);
            }
        }
        let mut reason = "";
        let mut up = 0.0f32;
        let mut drop = 0.0f32;
        let mut last = 0.0f32;
        for _i in 0..900 {
            g.update(&input(0));
            let f = fl(&g);
            let (x, y, z) = f.pos_game();
            let low = ((z - g.world.footing(x, y)) / GU) as f32 - f.plane.wreck_height();
            if f.plane.crashed() {
                if reason == "" {
                    reason = f.plane.crash_reason().name();
                    up = low;
                    last = low;
                }
                drop = drop.max(last - low);
                last = low;
            }
        }
        let words = format!("{}: from {} m to {} m above the ground, at most {} m in a frame", reason, fx(up, 1), fx(last, 2), fx(drop, 2));
        if over == 1 {
            r.check("c2b", reason == Crash::Obstacle.name() && last > 2.0 && (last - (roof as f32 - ground)).abs() < 1.0, "a wreck over a roof lies on the roof", &words);
        } else {
            r.check("c2a", reason == Crash::Obstacle.name() && up > 1.0 && last.abs() < 0.1 && drop < 1.0, "a helicopter that hits a building in the air drops to the ground", &words);
        }
    }
}

// With the walk-in houses on the hangar and the tower have rooms and the hangar's door stands open: a plane still does not fly through.
fn check_open(r: &mut Report) {
    for k in 0..2 {
        let mut g = new_game(0);
        g.enable_houses();
        g.update(&input(KEY_G));
        g.update(&input(0));
        let af = home(fl(&g));
        let mut air: Vec<Airfield> = Vec::new();
        let seed = g.world.seed;
        let wc = &mut g.world.cache;
        wc.air.near(&seed, &mut wc.towns, &mut wc.lakes, af.cx - 11000.0, af.cy - 11000.0, af.cx + 11000.0, af.cy + 11000.0, &mut air);
        let h = af.hangar();
        let t = af.tower(&air).unwrap_or(h);
        let (c, high, code) = if k == 0 { (af.world(h[0], h[1]), 3.0, worldlib::sites::HANGAR) } else { (af.world(t[0], t[1]), 26.0, worldlib::sites::CONTROL) };
        for _i in 0..300 {
            g.update(&input(0));
        }
        let mut roomy = false;
        for i in 0..g.world.slots.len() {
            for n in 0..g.world.slots[i].open.len() {
                roomy = roomy || (g.world.slots[i].live && g.world.slots[i].open[n].spec.civic == code);
            }
        }
        {
            let f = fl_mut(&mut g);
            let d = af.park_dir();
            let (tx, tz) = (-(d.0 as f32), -(d.1 as f32));
            let (px, pz) = f.rebase_at(c.0 - (tx as f64) * 60.0 * GU, c.1 - (tz as f64) * 60.0 * GU);
            f.plane = flightlib::model::Plane::airborne(Vec3::new(px, (af.alt / GU) as f32 + high, pz), fang::math::atan2(tx, -tz), 40.0);
            f.board();
            f.placed = true;
        }
        let mut reason = "";
        let mut before = 0.0;
        for _i in 0..600 {
            g.update(&input(0));
            let f = fl(&g);
            if f.plane.crashed() {
                let (x, y, _z) = f.pos_game();
                let d = af.park_dir();
                before = ((x - c.0) * d.0 + (y - c.1) * d.1) / GU;
                reason = f.plane.crash_reason().name();
                break;
            }
        }
        let front = if k == 0 { 12.0 } else { 6.2 };
        r.check(if k == 0 { "c0h" } else { "c1h" }, roomy && reason == Crash::Obstacle.name() && before > front - 2.0, if k == 0 { "nor does it fly in at the open door of a hangar with rooms" } else { "nor into the cab of a tower with rooms" }, &format!("{}, {} m before its middle, rooms {}", reason, fx(before as f32, 1), roomy));
    }
}

// The control tower: a level flight at its cab, from the runway's side and from 25 m up, is a crash by an obstacle there.
fn check_tower(r: &mut Report) {
    let mut g = new_game(0);
    g.update(&input(KEY_G));
    g.update(&input(0));
    let af = home(fl(&g));
    let mut air: Vec<Airfield> = Vec::new();
    let seed = g.world.seed;
    let wc = &mut g.world.cache;
    wc.air.near(&seed, &mut wc.towns, &mut wc.lakes, af.cx - 11000.0, af.cy - 11000.0, af.cx + 11000.0, af.cy + 11000.0, &mut air);
    let t = match af.tower(&air) {
        Some(t) => t,
        None => {
            r.check("c1", false, "the airfield has a control tower", "no place for it");
            return;
        }
    };
    let c = af.world(t[0], t[1]);
    {
        let f = fl_mut(&mut g);
        let d = af.park_dir();
        let tx = -(d.0 as f32);
        let tz = -(d.1 as f32);
        let heading = fang::math::atan2(tx, -tz);
        let (px, pz) = f.rebase_at(c.0 - (tx as f64) * 60.0 * GU, c.1 - (tz as f64) * 60.0 * GU);
        f.plane = flightlib::model::Plane::airborne(Vec3::new(px, (af.alt / GU) as f32 + 25.0, pz), heading, 40.0);
        f.board();
        f.placed = true;
    }
    let mut reason = "";
    let mut far = 0.0f32;
    let mut up = 0.0f32;
    for _i in 0..600 {
        g.update(&input(0));
        let f = fl(&g);
        if f.plane.crashed() {
            let (x, y, z) = f.pos_game();
            let dx = (x - c.0) as f32;
            let dy = (y - c.1) as f32;
            reason = f.plane.crash_reason().name();
            far = (dx * dx + dy * dy).sqrt() / (GU as f32);
            up = ((z - af.alt) / GU) as f32;
            break;
        }
    }
    // the wreck does not stay up there
    let mut resting = 0.0f32;
    for _i in 0..600 {
        g.update(&input(0));
        let f = fl(&g);
        let (x, y, z) = f.pos_game();
        resting = ((z - g.world.footing(x, y)) / GU) as f32 - f.plane.wreck_height();
    }
    r.check("c1b", resting.abs() < 0.1, "and the wreck comes down to the ground", &format!("its lowest point is {} m above the ground", fx(resting, 2)));
    r.check("c1", reason == Crash::Obstacle.name() && far < 20.0 && up > 10.0, "flying into the control tower is a crash by an obstacle", &format!("{} {} m from its middle, {} m above the apron", reason, fx(far, 1), fx(up, 1)));
}

fn ground_at(seed: &Seed, cache: &mut Cache, x: f64, y: f64) -> f64 {
    Ctx::new(seed, cache, (x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32).ground(x, y)
}

// `aircheck roads`: the ski lodge and the dead cable car behind it (worldlib's lodge.rs, skilift.rs). A level flight from the side at the
// lodge's upper storey, at a tower and at the cabin that hangs is a crash by an obstacle there; one over the lodge's roof is none.
fn check_mountain(r: &mut Report) {
    let mut g = new_game(0);
    g.world.seed.civic = true;
    let seed = g.world.seed;
    g.world.cache.ready_isle(&seed);
    let (lot, lift) = match g.world.cache.laid(&seed).map(|net| (net.lots.iter().find(|l| l.civic == LODGE).copied(), net.lift.clone())) {
        Some((Some(l), Some(k))) => (l, k),
        _ => return r.check("m0", false, "the island has a ski lodge with a cable car", ""),
    };
    let hung = worldlib::skilift::hung(&lift);
    let tower = lift.stands[lift.span];
    let marks = [("m1", "the ski lodge", [lot.x, lot.y, lot.alt + 160.0], true), ("m2", "a tower of the cable car", [tower.x, tower.y, tower.z + 420.0], true), ("m3", "the hanging cabin", [hung[0], hung[1], hung[2] + 40.0], true), ("m4", "the air over the lodge", [lot.x, lot.y, lot.alt + 900.0], false)];
    for (id, what, c, hit) in marks {
        // across the line, from the side where the ground is lower: the other one may be higher than the cabin
        let mut side = 1.0;
        let (ax, ay) = (lift.uy * 45.0 * GU, -lift.ux * 45.0 * GU);
        if ground_at(&seed, &mut g.world.cache, c[0] - ax, c[1] - ay) > ground_at(&seed, &mut g.world.cache, c[0] + ax, c[1] + ay) {
            side = -1.0;
        }
        let (tx, tz) = ((lift.uy * side) as f32, -((lift.ux * side) as f32));
        g.put_camera(c[0], c[1], c[2] + 300.0, 0.0, -5.0);
        for _i in 0..240 {
            g.update(&input(0));
        }
        {
            let f = fl_mut(&mut g);
            let (px, pz) = f.rebase_at(c[0] - (tx as f64) * 45.0 * GU, c[1] - (tz as f64) * 45.0 * GU);
            f.plane = flightlib::model::Plane::airborne(Vec3::new(px, (c[2] / GU) as f32, pz), fang::math::atan2(tx, -tz), 40.0);
            f.board();
            f.placed = true;
        }
        let mut reason = "";
        let mut far = 0.0f32;
        for _i in 0..120 {
            g.update(&input(0));
            let f = fl(&g);
            if f.plane.crashed() {
                let (x, y, _z) = f.pos_game();
                let (dx, dy) = ((x - c[0]) as f32, (y - c[1]) as f32);
                reason = f.plane.crash_reason().name();
                far = (dx * dx + dy * dy).sqrt() / (GU as f32);
                break;
            }
        }
        r.check(id, if hit { reason == Crash::Obstacle.name() && far < 22.0 } else { reason == "" }, &format!("flying into {} is {}", what, if hit { "a crash by an obstacle" } else { "none" }), &format!("{} {} m from its middle", reason, fx(far, 1)));
        // out of the wreck
        g.update(&input(KEY_F));
        g.update(&input(0));
    }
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

// ---------------------------------------------------------------- a person at the keyboard on the ground
// The keys of a person (Shift for power, Q and E for the pedals, Space for the brakes) through the real game, on the real airfield: the
// plane lined up on the runway (the apron has a hangar next to it, which a turn in the open should not have to avoid), or on the apron
// where the game puts it. Sessions are lists of (keys, seconds).

// A game with the player aboard on the runway of the home airfield, `along` metres from its centre in the take-off direction, facing it.
fn aboard_on_runway(k: usize, along: f32) -> Game {
    aboard_facing(k, along, 1.0)
}

// The same, facing the other way along the strip with `way` -1.
fn aboard_facing(k: usize, along: f32, way: f32) -> Game {
    let mut g = new_game(k);
    g.update(&input(KEY_G));
    g.update(&input(0));
    let af = home(fl(&g));
    let tx = way * (-af.end * af.dx) as f32;
    let tz = way * (-af.end * af.dy) as f32;
    let heading = fang::math::atan2(tx, -tz);
    let gx = af.cx + (tx as f64) * (along as f64) * GU;
    let gy = af.cy + (tz as f64) * (along as f64) * GU;
    // the ground there has to exist before the plane is put on it
    g.world.stream((gx / 1000.0).floor() as i32, (gy / 1000.0).floor() as i32, 1, 0);
    let ground = (g.world.footing(gx, gy) / GU) as f32;
    {
        let f = fl_mut(&mut g);
        let (cx, cz) = f.rebase_at(gx, gy);
        f.plane = Plane::parked(cx, cz, heading, ground);
        f.board();
        f.placed = true;
    }
    g
}

// A game with the player aboard on the apron, as F does it.
fn aboard_on_apron(k: usize) -> Game {
    let mut g = new_game(k);
    g.update(&input(KEY_G));
    g.update(&input(0));
    g.update(&input(KEY_F));
    g.update(&input(0));
    g
}

// What a session has done to the plane: heading change (right positive), the box its centre has been in, the speed, the bank.
struct Trk {
    turned: f32,
    last: f32,
    x_min: f32,
    x_max: f32,
    z_min: f32,
    z_max: f32,
    max_bank: f32,
    crashed: bool,
    t: f32,
}

impl Trk {
    fn new(g: &Game) -> Trk {
        let f = fl(g);
        let rd = f.plane.readouts();
        let p = world_pos(f);
        Trk { turned: 0.0, last: rd.heading_deg, x_min: p.x, x_max: p.x, z_min: p.z, z_max: p.z, max_bank: 0.0, crashed: false, t: 0.0 }
    }
    fn reset_box(&mut self, g: &Game) {
        let p = world_pos(fl(g));
        self.x_min = p.x;
        self.x_max = p.x;
        self.z_min = p.z;
        self.z_max = p.z;
        self.turned = 0.0;
    }
    fn feed(&mut self, g: &Game) {
        let f = fl(g);
        let rd = f.plane.readouts();
        let mut d = rd.heading_deg - self.last;
        if d > 180.0 {
            d -= 360.0;
        }
        if d < -180.0 {
            d += 360.0;
        }
        self.turned += d;
        self.last = rd.heading_deg;
        let p = world_pos(f);
        self.x_min = self.x_min.min(p.x);
        self.x_max = self.x_max.max(p.x);
        self.z_min = self.z_min.min(p.z);
        self.z_max = self.z_max.max(p.z);
        self.max_bank = self.max_bank.max(rd.bank_deg.abs());
        if f.plane.crashed() {
            self.crashed = true;
        }
        self.t += DT;
    }
    // the radius of the circle (about the middle of the box) the centre has stayed in
    fn circle(&self) -> f32 {
        0.5 * (self.x_max - self.x_min).max(self.z_max - self.z_min)
    }
}

fn hold_keys(g: &mut Game, tr: &mut Trk, keys: u64, secs: f32) {
    let n = (secs * 60.0 + 0.5) as i32;
    for _ in 0..n {
        g.update(&input(keys));
        tr.feed(g);
    }
}

fn speed_kmh(g: &Game) -> f32 {
    fl(g).plane.readouts().ground_speed_kmh
}

// kq1: on the apron after F: the parking brake holds; a touch of the throttle lets it go; at about 25 percent the plane taxis along steadily.
fn check_keys_taxi(r: &mut Report, k: usize) {
    let mut g = aboard_on_apron(k);
    r.check(&format!("k{}a", k), g.aboard(), "F boards the plane on the apron", "");
    if !g.aboard() {
        return;
    }
    let mut tr = Trk::new(&g);
    let p0 = world_pos(fl(&g));
    hold_keys(&mut g, &mut tr, 0, 3.0);
    let idle = dist2(world_pos(fl(&g)), p0);
    // Shift for 0.7 s (a quarter of the lever), then nothing (the engine takes 3.5 s to start)
    hold_keys(&mut g, &mut tr, KEY_THRUST, 0.7);
    hold_keys(&mut g, &mut tr, 0, 9.5);
    let rolled = dist2(world_pos(fl(&g)), p0);
    let mut lo = 1.0e9f32;
    let mut hi = 0.0f32;
    let mut sum = 0.0f32;
    for _ in 0..90 {
        hold_keys(&mut g, &mut tr, 0, DT);
        let v = speed_kmh(&g);
        lo = lo.min(v);
        hi = hi.max(v);
        sum += v;
        if tr.crashed {
            break;
        }
    }
    let mean = sum / 90.0;
    let ok = idle < 0.1 && rolled > 5.0 && mean > 10.0 && mean < 25.0 && hi - lo < 3.0 && !tr.crashed;
    r.check(&format!("k{}b", k), ok, "a quarter of the lever lets the parking brake go and gives a steady taxi", &format!("{} m in 3 s of nothing, {} m in the next 6.7 s, then {} km/h (between {} and {} km/h over 1.5 s), {}", fx(idle, 2), fx(rolled, 1), fx(mean, 1), fx(lo, 1), fx(hi, 1), if tr.crashed { fl(&g).plane.crash_reason().name() } else { "no crash" }));
    // the brake key stops it
    hold_keys(&mut g, &mut tr, KEY_FIRE, 4.0);
    let stopped = speed_kmh(&g);
    r.check(&format!("k{}c", k), stopped < 1.0 && !tr.crashed, "Space brakes the taxiing plane to a stop", &format!("{} km/h after 4 s, {}", fx(stopped, 1), if tr.crashed { fl(&g).plane.crash_reason().name() } else { "no crash" }));
}

// kp: from the runway at taxi power the pedal turns the plane through 360 degrees either way inside a small circle; the heading hold
// then keeps the heading it has.
fn check_keys_pivot(r: &mut Report, k: usize) {
    let mut ok = true;
    let mut text = String::new();
    for di in 0..2 {
        let key = if di == 0 { KEY_Q } else { KEY_E };
        let mut g = aboard_on_runway(k, 0.0);
        g.world.collide = false; // the circle goes out over the grass beside the strip, where somebody planted trees: the ground handling is what is checked
        let mut tr = Trk::new(&g);
        hold_keys(&mut g, &mut tr, KEY_THRUST, 0.625);
        hold_keys(&mut g, &mut tr, 0, 6.0);
        tr.reset_box(&g);
        let t0 = tr.t;
        let mut guard = 0;
        while tr.turned.abs() < 360.0 && guard < 60 * 60 && !tr.crashed {
            hold_keys(&mut g, &mut tr, key, DT);
            guard += 1;
        }
        let took = tr.t - t0;
        let rad = tr.circle();
        let v = speed_kmh(&g);
        if tr.turned.abs() < 360.0 || tr.crashed || rad > 25.0 || took > 40.0 {
            ok = false;
        }
        text.push_str(&format!("{}: {} deg in {} s inside a circle of {} m at {} km/h; ", if di == 0 { "left" } else { "right" }, fx(tr.turned.abs(), 0), fx(took, 1), fx(rad, 1), fx(v, 0)));
    }
    r.check(&format!("kp{}", k), ok, "from the runway the pedals pivot the plane through 360 degrees either way at taxi power", &text);
}

// kt: a 90 degree turn at taxi speed: the pedal is let go a little before, the plane settles on the new heading and keeps it.
fn check_keys_turn(r: &mut Report, k: usize) {
    let mut ok = true;
    let mut text = String::new();
    for di in 0..2 {
        let key = if di == 0 { KEY_Q } else { KEY_E };
        let mut g = aboard_on_runway(k, 0.0);
        g.world.collide = false; // the circle goes out over the grass beside the strip, where somebody planted trees: the ground handling is what is checked
        let mut tr = Trk::new(&g);
        hold_keys(&mut g, &mut tr, KEY_THRUST, 0.625);
        hold_keys(&mut g, &mut tr, 0, 8.0);
        let v0 = speed_kmh(&g);
        tr.turned = 0.0;
        let mut guard = 0;
        while tr.turned.abs() < 87.0 && guard < 60 * 20 && !tr.crashed {
            hold_keys(&mut g, &mut tr, key, DT);
            guard += 1;
        }
        let t_turn = (guard as f32) / 60.0;
        hold_keys(&mut g, &mut tr, 0, 6.0);
        let h6 = tr.turned;
        hold_keys(&mut g, &mut tr, 0, 12.0);
        let h18 = tr.turned;
        let swing = (h18 - h6).abs();
        if tr.crashed || h18.abs() < 83.0 || h18.abs() > 97.0 || swing > 1.5 || t_turn > 10.0 || v0 < 10.0 || v0 > 25.0 {
            ok = false;
        }
        text.push_str(&format!("{}: at {} km/h the pedal for {} s, {} deg 6 s after, {} deg 18 s after; ", if di == 0 { "left" } else { "right" }, fx(v0, 0), fx(t_turn, 1), fx(h6.abs(), 1), fx(h18.abs(), 1)));
    }
    r.check(&format!("kt{}", k), ok, "a 90 degree turn onto the runway at taxi speed, and the heading hold keeps the new heading", &text);
}

// kf: the pedal held to the stop from 40 km/h on: no crash, no tipping.
fn check_keys_full(r: &mut Report, k: usize) {
    let mut ok = true;
    let mut text = String::new();
    for di in 0..2 {
        let key = if di == 0 { KEY_Q } else { KEY_E };
        let mut g = aboard_on_runway(k, -200.0);
        let mut tr = Trk::new(&g);
        hold_keys(&mut g, &mut tr, KEY_THRUST, 1.25);
        let mut guard = 0;
        while speed_kmh(&g) < 40.0 && guard < 60 * 20 {
            hold_keys(&mut g, &mut tr, 0, DT);
            guard += 1;
        }
        let v0 = speed_kmh(&g);
        tr.turned = 0.0;
        tr.max_bank = 0.0;
        hold_keys(&mut g, &mut tr, key, 8.0);
        if tr.crashed || tr.max_bank > 12.0 || v0 < 39.0 {
            ok = false;
        }
        text.push_str(&format!("{}: from {} km/h, 8 s of pedal: {} deg turned, bank at most {}, {}; ", if di == 0 { "left" } else { "right" }, fx(v0, 0), fx(tr.turned.abs(), 0), fx(tr.max_bank, 1), if tr.crashed { fl(&g).plane.crash_reason().name() } else { "no crash" }));
    }
    r.check(&format!("kf{}", k), ok, "the pedal held to the stop from 40 km/h: no strike, no ground loop", &text);
}

// kr: a take-off roll with Shift and nothing else, the assist on (as it is after F): it stays on the strip's centre line until 100 km/h and lifts off.
fn check_keys_roll(r: &mut Report, k: usize) {
    let mut g = aboard_on_runway(k, -270.0);
    let af = home(fl(&g));
    let mut tr = Trk::new(&g);
    let mut max_v = 0.0f32;
    let mut max_hd = 0.0f32;
    let mut lift: Option<(f32, f32)> = None;
    let mut roll100 = 0.0f32;
    let h0 = fl(&g).plane.readouts().heading_deg;
    let p0 = world_pos(fl(&g));
    let mut guard = 0;
    while guard < 60 * 40 && !tr.crashed && lift.is_none() {
        hold_keys(&mut g, &mut tr, KEY_THRUST, DT);
        guard += 1;
        let f = fl(&g);
        let rd = f.plane.readouts();
        let (gx, gy, _gz) = f.pos_game();
        let (_u, v) = af.local(gx, gy);
        if rd.ground_speed_kmh < 100.0 {
            max_v = max_v.max(((v / GU) as f32).abs());
            let mut dh = rd.heading_deg - h0;
            if dh > 180.0 {
                dh -= 360.0;
            }
            if dh < -180.0 {
                dh += 360.0;
            }
            max_hd = max_hd.max(dh.abs());
            roll100 = dist2(world_pos(f), p0);
        }
        if !rd.on_ground && rd.altitude_agl > 0.3 {
            lift = Some((tr.t, dist2(world_pos(f), p0)));
        }
    }
    let half_wid = (HALF_WID / GU) as f32;
    let (lt, ld) = match lift {
        Some(x) => x,
        None => (0.0, 0.0),
    };
    let ok = lift.is_some() && !tr.crashed && max_v < 0.25 * half_wid && max_hd < 6.0;
    r.check(&format!("kr{}", k), ok, "a take-off roll with Shift alone keeps the centre line and lifts off", &format!("off the centre line by at most {} m and {} deg until 100 km/h (after {} m), airborne after {} s and {} m, {}", fx(max_v, 2), fx(max_hd, 1), fx(roll100, 0), fx(lt, 1), fx(ld, 0), if tr.crashed { fl(&g).plane.crash_reason().name() } else { "no crash" }));
}

// A key list as text, "T:0.7,0:5,Q:3" (seconds each; T Shift, Q, E, S Space, U up, D down, X, C Ctrl, R flaps, 0 nothing; several with +).
fn key_of(c: char) -> u64 {
    match c {
        'T' => KEY_THRUST,
        'Q' => KEY_Q,
        'E' => KEY_E,
        'S' => KEY_FIRE,
        'U' => fang::host::KEY_UP,
        'D' => fang::host::KEY_DOWN,
        'X' => fang::host::KEY_BRAKE,
        'C' => fang::host::KEY_CTRL,
        'R' => fang::host::KEY_R,
        _ => 0,
    }
}

// ---------------------------------------------------------------- the richer look: ground normals and colours across chunk borders
// Chunks are built as the richer look builds them, in blocks of 3 x 3 round airfields, towns (roads and houses), open country and, with the
// mountain layer, ranges, for three seeds, with grid and with organic towns. Every ground node on an east or south border has its own normal and
// colour in both chunks, and they must agree. Both sides compute them from the same heights rounded to f32, so no difference is expected: the
// normals are allowed 0.00001 per component (far less than one shade of light), the colours nothing.
struct Edges {
    borders: i32,
    nodes: i32,
    bad_normals: i32,
    bad_colours: i32,
    worst_normal: f32,
    worst_colour: i32,
}

fn edge_node(a: &Batch, b: &Batch, i: usize, j: usize, acc: &mut Edges) {
    let na = a.smooth_normals[i];
    let nb = b.smooth_normals[j];
    let dn = (na.x - nb.x).abs().max((na.y - nb.y).abs()).max((na.z - nb.z).abs());
    let ca = a.smooth_colors[i];
    let cb = b.smooth_colors[j];
    let dc = (ca.r as i32 - cb.r as i32).abs().max((ca.g as i32 - cb.g as i32).abs()).max((ca.b as i32 - cb.b as i32).abs());
    acc.nodes += 1;
    if dn > 0.00001 {
        acc.bad_normals += 1;
    }
    if dc > 0 {
        acc.bad_colours += 1;
    }
    acc.worst_normal = acc.worst_normal.max(dn);
    acc.worst_colour = acc.worst_colour.max(dc);
}

fn edge_block(seed: &Seed, cache: &mut Cache, look: &Look, pal: &Pal, cx: i32, cy: i32, acc: &mut Edges) {
    let mut block: Vec<Batch> = Vec::new();
    for j in 0..3 {
        for i in 0..3 {
            block.push(chunk::build(seed, cache, look, pal, cx - 1 + i, cy - 1 + j, true).land);
        }
    }
    for j in 0..3 {
        for i in 0..3 {
            let at = j * 3 + i;
            // the ground's 121 nodes are the first vertices, row by row
            if i < 2 {
                for k in 0..11 {
                    edge_node(&block[at], &block[at + 1], k * 11 + 10, k * 11, acc);
                }
                acc.borders += 1;
            }
            if j < 2 {
                for k in 0..11 {
                    edge_node(&block[at], &block[at + 3], 110 + k, k, acc);
                }
                acc.borders += 1;
            }
        }
    }
}

fn check_smooth_edges(r: &mut Report) {
    let look = Look::new();
    let mut pal = Pal::new();
    pal.rich = true;
    let names = ["dead-signal", "ashfall", "mirelands"];
    let mut acc = Edges { borders: 0, nodes: 0, bad_normals: 0, bad_colours: 0, worst_normal: 0.0, worst_colour: 0 };
    let mut airfields = 0;
    let mut towns = 0;
    for n in 0..names.len() {
        for o in 0..2 {
            let mut seed = Seed::new(names[n]);
            seed.relief = relief_on();
            seed.civic = true;
            let mut cache = Cache::new();
            cache.towns.organic = o == 1;
            cache.air.on = true;
            let mut spots: Vec<(i32, i32)> = Vec::new();
            // the first two airfields: the middle of the runway and one end of it
            let mut air: Vec<Airfield> = Vec::new();
            cache.air.near(&seed, &mut cache.towns, &mut cache.lakes, -60000.0, -60000.0, 60000.0, 60000.0, &mut air);
            for k in 0..air.len().min(2) {
                let a = air[k];
                spots.push(((a.cx / 1000.0).floor() as i32, (a.cy / 1000.0).floor() as i32));
                let c = a.world(HALF_LEN, 0.0);
                spots.push(((c.0 / 1000.0).floor() as i32, (c.1 / 1000.0).floor() as i32));
                airfields += 1;
            }
            // three towns: their middles
            let mut found = 0;
            for ry in -2..3 {
                for rx in -2..3 {
                    let t = town_at(&seed, rx, ry);
                    if t.ok && found < 3 {
                        spots.push((((t.cx as f64) * OMT_F / 1000.0).floor() as i32, ((t.cy as f64) * OMT_F / 1000.0).floor() as i32));
                        found += 1;
                        towns += 1;
                    }
                }
            }
            // open country
            spots.push((37, -53));
            spots.push((-71, 29));
            spots.push((113, 87));
            // the ranges of the mountain layer
            if seed.relief {
                let mut picked = 0;
                let mut j = -60;
                while j < 60 && picked < 3 {
                    let mut i = -60;
                    while i < 60 && picked < 3 {
                        if relief::height(&seed, ((i * 7) as f64) * 1000.0 + 500.0, ((j * 7) as f64) * 1000.0 + 500.0) > 1200.0 {
                            spots.push((i * 7, j * 7));
                            picked += 1;
                        }
                        i += 1;
                    }
                    j += 1;
                }
            }
            for k in 0..spots.len() {
                edge_block(&seed, &mut cache, &look, &pal, spots[k].0, spots[k].1, &mut acc);
            }
        }
    }
    r.check(
        "s2",
        acc.bad_normals == 0 && acc.nodes > 0,
        "the richer look's ground normals on a chunk border are the same in both chunks",
        &format!("{} borders ({} airfields, {} towns, open country), {} nodes, {} different, worst {}", acc.borders, airfields, towns, acc.nodes, acc.bad_normals, fx(acc.worst_normal, 5)),
    );
    r.check("s3", acc.bad_colours == 0 && acc.nodes > 0, "the richer look's ground colours on a chunk border are the same in both chunks", &format!("{} nodes different, worst {} of 255", acc.bad_colours, acc.worst_colour));
}

// `aircheck [relief] session X Y KEYS`: as FANG_VK_START=X,Y puts the camera there, G goes to the nearest airfield, F boards, then the keys, in
// 16 ms frames like the bridge's snapshot tool; prints where the plane is (runway frame) twice a second.
fn session(x: f64, y: f64, keys: &str) {
    let mut g = new_game(0);
    g.put_camera(x, y, 4000.0, 0.0, -5.0);
    for _ in 0..30 {
        g.update(&Input { keys: 0, dt: 0.016, buttons: 0, dx: 0, dy: 0, wheel: 0 });
    }
    g.update(&Input { keys: KEY_G, dt: 0.016, buttons: 0, dx: 0, dy: 0, wheel: 0 });
    g.update(&Input { keys: 0, dt: 0.016, buttons: 0, dx: 0, dy: 0, wheel: 0 });
    g.update(&Input { keys: fang::host::KEY_C, dt: 0.016, buttons: 0, dx: 0, dy: 0, wheel: 0 });
    g.update(&Input { keys: 0, dt: 0.016, buttons: 0, dx: 0, dy: 0, wheel: 0 });
    g.update(&Input { keys: KEY_F, dt: 0.016, buttons: 0, dx: 0, dy: 0, wheel: 0 });
    g.update(&Input { keys: 0, dt: 0.016, buttons: 0, dx: 0, dy: 0, wheel: 0 });
    let af = home(fl(&g));
    let ht = fang::math::atan2((-af.end * af.dx) as f32, -((-af.end * af.dy) as f32)) * 180.0 / PI;
    println!("aboard {} runway centre ({}, {}) m, take-off heading {} deg, apron end {}, side {}", g.aboard(), fx((af.cx / GU) as f32, 0), fx((af.cy / GU) as f32, 0), fx(ht, 0), af.end, af.side);
    let mut t = 0.0f32;
    let mut next = 0.0f32;
    for seg in keys.split(',') {
        let mut parts = seg.split(':');
        let ks = parts.next().unwrap_or("0");
        let secs = parts.next().unwrap_or("0").parse::<f32>().unwrap_or(0.0);
        let mut mask = 0u64;
        for c in ks.chars() {
            mask |= key_of(c);
        }
        let n = (secs / 0.016 + 0.5) as i32;
        for _ in 0..n {
            g.update(&Input { keys: mask, dt: 0.016, buttons: 0, dx: 0, dy: 0, wheel: 0 });
            t += 0.016;
            if t >= next {
                next += 0.5;
                let f = fl(&g);
                let rd = f.plane.readouts();
                let (gx, gy, _gz) = f.pos_game();
                let (u, v) = af.local(gx, gy);
                let mut dh = rd.heading_deg - ht;
                if dh > 180.0 {
                    dh -= 360.0;
                }
                if dh < -180.0 {
                    dh += 360.0;
                }
                println!("t {} [{}] u {} v {} dh {} gs {} agl {} thr {} {}", fx(t, 1), ks, fx((u / GU) as f32, 1), fx((v / GU) as f32, 1), fx(dh, 1), fx(rd.ground_speed_kmh, 0), fx(rd.altitude_agl, 1), fx(f.player.lever, 2), if f.plane.crashed() { f.plane.crash_reason().name() } else { "" });
            }
        }
    }
}

fn main() {
    worldlib::reuse::on(); // it makes the same islands over and over
    let mut r = Report { fails: 0 };
    let args: Vec<String> = std::env::args().collect();
    for i in 1..args.len() {
        if args[i] == "session" && i + 3 < args.len() {
            session(args[i + 1].parse::<f64>().unwrap_or(0.0), args[i + 2].parse::<f64>().unwrap_or(0.0), &args[i + 3]);
            return;
        }
    }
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
    if said("roads") {
        // `part K`: one of these seeds alone, or after the last the mountain (tools/check-air.sh runs them side by side)
        let mut only = KEY_SEEDS + 1;
        for i in 1..args.len() {
            if args[i] == "part" && i + 1 < args.len() {
                only = args[i + 1].parse().unwrap_or(only);
            }
        }
        for k in 0..KEY_SEEDS {
            if only <= KEY_SEEDS && only != k {
                continue;
            }
            let g = aboard_on_apron(k);
            r.check(&format!("rf{}", k), home(fl(&g)).fenced, "its airfield has a compound", "");
            check_apron(&mut r, k);
            check_parked(&mut r, k);
            check_takeoff(&mut r, k);
            check_back(&mut r, k);
            check_circuit(&mut r, k);
        }
        if only >= KEY_SEEDS {
            check_mountain(&mut r);
        }
        if r.fails == 0 {
            println!("ALL PASS");
        } else {
            println!("{} FAILED", r.fails);
            std::process::exit(1);
        }
        return;
    }
    if said("dive") {
        dive::run(&mut r);
        if r.fails == 0 {
            println!("ALL PASS");
            return;
        }
        println!("{} FAILED", r.fails);
        std::process::exit(1);
    }
    check_helicopter(&mut r);
    dive::run(&mut r);
    for k in 0..SEEDS {
        check_apron(&mut r, k);
    }
    if relief_on() {
        check_seams(&mut r);
    }
    check_smooth_edges(&mut r);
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
    check_wreck(&mut r);
    check_open(&mut r);
    check_tower(&mut r);
    for k in 0..KEY_SEEDS {
        check_keys_taxi(&mut r, k);
        check_keys_pivot(&mut r, k);
        check_keys_turn(&mut r, k);
        check_keys_full(&mut r, k);
        check_keys_roll(&mut r, k);
    }
    if r.fails == 0 {
        println!("ALL PASS");
    } else {
        println!("{} FAILED", r.fails);
        std::process::exit(1);
    }
}
