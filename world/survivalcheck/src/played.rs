// The boats as one plays them (part "boats"): every step through Game::update with keys. Walking to a boat, F, off the beach and out,
// into the sea and back aboard, to shore again; a life that ends in a boat; what is heard; the same run twice; the switch off.

use fang::host::{KEY_DOWN, KEY_F, KEY_LEFT, KEY_RESTART, KEY_RIGHT, KEY_UP};
use fang::math::{atan2, cos, sin};
use worldgen::island;
use worldlib::boatmodel::{hull, MOTOR, ROW};
use worldlib::boats::{self, hull_point, AT_COAST, AT_START, AT_VILLAGE};
use worldlib::character::BODY_RADIUS;
use worldlib::game::Game;
use worldlib::sounding::{self, Emitter};
use worldlib::survive_sounds::Once;
use worldlib::survive::Survival;

use crate::harness::{frame, input, survival, survival_mut, Check, DT};

const PI: f64 = 3.141592653589793;

fn game(sea: bool) -> Game {
    let mut g = Game::with_options(6, true, true, true);
    g.set_island(island::DEFAULT_RADIUS);
    if sea {
        g.set_sea(true);
    }
    g.set_roads(true); // as the scripts start it
    g.enable_survival();
    g
}

// A frame with nobody else about.
fn tick(g: &mut Game, keys: u64) {
    if let Some(s) = &mut g.survival {
        s.foes.list.clear();
    }
    frame(g, &input(keys, 0));
}

fn run(g: &mut Game, keys: u64, frames: i32) {
    for _i in 0..frames {
        tick(g, keys);
    }
}

// F, pressed once.
fn press(g: &mut Game) {
    tick(g, 0);
    tick(g, KEY_F);
    tick(g, 0);
}

fn far(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    ((ax - bx) * (ax - bx) + (ay - by) * (ay - by)).sqrt()
}

fn turn_to(want: f64, have: f64) -> f64 {
    let mut a = want - have;
    while a > PI {
        a -= 2.0 * PI;
    }
    while a < -PI {
        a += 2.0 * PI;
    }
    a
}

// The camera looks along (dx, dy), so that "up" goes there.
fn face(g: &mut Game, dx: f64, dy: f64) {
    g.boom.yaw = atan2(-(dx as f32), -(dy as f32));
}

// Where the driven boat is: x, y, heading, rate of turning.
fn at(g: &Game) -> (f64, f64, f64, f64) {
    match &g.boats {
        Some(b) => match &b.driven {
            Some(d) => (d.state.x, d.state.y, d.state.angle, d.state.rate),
            None => (0.0, 0.0, 0.0, 0.0),
        },
        None => (0.0, 0.0, 0.0, 0.0),
    }
}

fn speed(g: &Game) -> f64 {
    match &g.boats {
        Some(b) => match &b.driven {
            Some(d) => d.state.speed(),
            None => 0.0,
        },
        None => 0.0,
    }
}

fn kind_name(kind: u8) -> &'static str {
    if kind == MOTOR {
        "motor boat"
    } else {
        "rowing boat"
    }
}

// The berthed boat of a kind on the sea's shore nearest the start: (x, y, angle).
fn shore_boat(g: &mut Game, kind: u8) -> Option<(f64, f64, f64)> {
    let start = g.start_place();
    tick(g, 0);
    let mut fleet = boats::Boats::new();
    fleet.set_start(start);
    fleet.settle_all(&mut g.world);
    let mut best = 1.0e30;
    let mut found = None;
    let all = fleet.berthed();
    for i in 0..all.len() {
        let what = fleet.berths[all[i].0].what;
        let b = all[i].1;
        if b.kind != kind || (what != AT_COAST && what != AT_VILLAGE && what != AT_START) {
            continue;
        }
        let d = far(b.x, b.y, start.0, start.1);
        if d < best {
            best = d;
            found = Some((b.x, b.y, b.angle));
        }
    }
    found
}

// Holds a course towards (tx, ty) until the boat is within `near` of it, or has stopped on something. True: it got there.
fn steer_to(g: &mut Game, tx: f64, ty: f64, near: f64, limit: i32) -> bool {
    for _i in 0..limit {
        let p = at(g);
        if far(p.0, p.1, tx, ty) < near {
            return true;
        }
        let turn = turn_to(worldgen::organic_rng::js_atan2(ty - p.1, tx - p.0), p.2);
        let mut keys = KEY_UP;
        if turn - p.3 * 0.5 < -0.06 {
            keys |= KEY_LEFT;
        }
        if turn - p.3 * 0.5 > 0.06 {
            keys |= KEY_RIGHT;
        }
        tick(g, keys);
    }
    false
}

// Walks towards (tx, ty) until F would take a boat.
fn walk_to_boat(g: &mut Game, tx: f64, ty: f64, limit: i32) -> bool {
    for _i in 0..limit {
        if g.boat_prompt().is_some() {
            return true;
        }
        let (dx, dy) = (tx - g.ch.x, ty - g.ch.y);
        face(g, dx, dy);
        tick(g, KEY_UP);
    }
    false
}

// Is the figure inside the hull of a boat lying at (x, y) heading `angle`?
fn inside_hull(g: &Game, kind: u8, x: f64, y: f64, angle: f64) -> bool {
    let h = hull(kind);
    let (c, s) = (cos(angle as f32) as f64, sin(angle as f32) as f64);
    let lx = (g.ch.x - x) * c + (g.ch.y - y) * s;
    let ly = -(g.ch.x - x) * s + (g.ch.y - y) * c;
    lx > h.stern as f64 + 4.0 && lx < h.bow as f64 * 0.7 && ly.abs() < h.half as f64 * 0.7
}

fn trip(c: &mut Check, kind: u8) {
    let mut g = game(true);
    let name = kind_name(kind);
    let b = match shore_boat(&mut g, kind) {
        Some(b) => b,
        None => {
            c.line(false, &format!("a {} on the shore", name));
            return;
        }
    };
    // inland of the bow, a walk away
    let from = hull_point(b.0, b.1, b.2, hull(kind).bow as f64 + 160.0, 0.0);
    let went = g.teleport(from.0, from.1, 0.0);
    run(&mut g, 0, 90);
    let started = far(g.ch.x, g.ch.y, b.0, b.1);
    let reached = walk_to_boat(&mut g, b.0, b.1, 600);
    let prompt = if kind == MOTOR { "DRIVE BOAT" } else { "ROW" };
    c.line(went && reached && g.boat_prompt() == Some(prompt), &format!("{}: a walk of {:.0} to it, and the prompt is F {}", name, started - far(g.ch.x, g.ch.y, b.0, b.1), prompt));
    press(&mut g);
    let in_it = g.boating() && g.character_visible() && !g.ch.swimming && g.boat_prompt().is_none() && g.car_in_reach().is_none() && !g.plane_in_reach();
    c.line(in_it, &format!("{}: F gets in, the figure seen in it", name));
    // astern off the beach, round, and out to sea
    let inland = worldgen::organic_rng::js_atan2(at(&g).1 - from.1, at(&g).0 - from.0);
    let mut frames = 0;
    while frames < 3000 && g.world.water_over(at(&g).0, at(&g).1) < 70.0 {
        tick(&mut g, KEY_DOWN);
        frames += 1;
    }
    let off = far(at(&g).0, at(&g).1, b.0, b.1);
    c.line(off > 30.0 && g.world.water_over(at(&g).0, at(&g).1) >= 70.0, &format!("{}: astern off the beach, {:.0} out in {:.0} s", name, off, frames as f64 * DT as f64));
    let p = at(&g);
    let sea = (p.0 + cos(inland as f32) as f64 * 1200.0, p.1 + sin(inland as f32) as f64 * 1200.0);
    let out = steer_to(&mut g, sea.0, sea.1, 250.0, 4000);
    run(&mut g, 0, 600);
    let deep = g.world.water_over(at(&g).0, at(&g).1);
    c.line(out && deep > 60.0 && speed(&g) < boats::EXIT_SPEED, &format!("{}: driven out over {:.0} of water, and let come to rest", name, deep));
    let s = survival(&g);
    c.line(!s.player.on_foot && !s.player.in_reach, &format!("{}: no foe can bite one afloat out of their depth", name));
    press(&mut g);
    let lies = at_left(&g);
    c.line(!g.boating() && g.ch.swimming && g.world.water_over(g.ch.x, g.ch.y) > 45.0, &format!("{}: F at sea, and one swims {:.0} from the boat's middle", name, far(g.ch.x, g.ch.y, lies.0, lies.1)));
    // away from it and back, never through it
    let (ax, ay) = (g.ch.x - lies.0, g.ch.y - lies.1);
    let n = (ax * ax + ay * ay).sqrt().max(1.0);
    face(&mut g, ax / n, ay / n);
    let mut through = false;
    for _i in 0..240 {
        tick(&mut g, KEY_UP);
        through = through || inside_hull(&g, kind, lies.0, lies.1, lies.2);
    }
    let gone = far(g.ch.x, g.ch.y, lies.0, lies.1);
    // from the other side, straight at its middle: it is in the way
    let mut back = false;
    for _i in 0..900 {
        if g.boat_prompt().is_some() {
            back = true;
            break;
        }
        let (dx, dy) = (lies.0 - g.ch.x, lies.1 - g.ch.y);
        face(&mut g, dx, dy);
        tick(&mut g, KEY_UP);
    }
    c.line(gone > 120.0 && back && g.ch.swimming, &format!("{}: swum {:.0} off and back, F in reach in the water", name, gone));
    for _i in 0..240 {
        let (dx, dy) = (lies.0 - g.ch.x, lies.1 - g.ch.y);
        face(&mut g, dx, dy);
        tick(&mut g, KEY_UP);
        through = through || inside_hull(&g, kind, lies.0, lies.1, lies.2);
    }
    c.line(!through, &format!("{}: a swimmer pushing at it stays out of the hull", name));
    press(&mut g);
    c.line(g.boating() && !g.ch.swimming, &format!("{}: F from the water, and one is back aboard", name));
    // home, and up the beach the way it lay: from the sea side, bow first
    let (ax, ay) = (cos(b.2 as f32) as f64, sin(b.2 as f32) as f64);
    let home = steer_to(&mut g, b.0 - ax * 500.0, b.1 - ay * 500.0, 120.0, 9000);
    let shore = (b.0 + ax * 250.0, b.1 + ay * 250.0);
    steer_to(&mut g, shore.0, shore.1, 40.0, 1500);
    // ahead until the shore stops her: no way on, and a little further would put her on the ground
    run(&mut g, KEY_UP, 900);
    let stopped = speed(&g) < 8.0 && on_the_ground_ahead(&g, kind);
    let s = survival(&g);
    c.line(home && stopped && s.player.in_reach, &format!("{}: driven back up to where the shore stops her, where foes can get at one", name));
    press(&mut g);
    let deep = g.world.water_over(g.ch.x, g.ch.y);
    c.line(!g.boating() && !g.ch.swimming && deep <= 40.0, &format!("{}: F, and one stands with {:.0} of water at the feet", name, deep.max(0.0)));
    for _i in 0..600 {
        if g.world.water_over(g.ch.x, g.ch.y) <= 0.0 {
            break;
        }
        face(&mut g, ax, ay);
        tick(&mut g, KEY_UP);
    }
    c.line(!g.ch.swimming && g.world.water_over(g.ch.x, g.ch.y) <= 0.0, &format!("{}: and walks up on to dry land", name));
}

// Would the driven boat be on the ground a little further on?
fn on_the_ground_ahead(g: &Game, kind: u8) -> bool {
    let p = at(g);
    let (ax, ay) = (cos(p.2 as f32) as f64, sin(p.2 as f32) as f64);
    boats::grounding(&g.world, kind, p.0 + ax * 12.0, p.1 + ay * 12.0, p.2) > 0.0
}

fn at_left(g: &Game) -> (f64, f64, f64) {
    if let Some(b) = &g.boats {
        if let Some(l) = b.left_at {
            let all = b.lying();
            for i in 0..all.len() {
                if all[i].x == l.0 && all[i].y == l.1 {
                    return (l.0, l.1, all[i].angle);
                }
            }
        }
    }
    (0.0, 0.0, 0.0)
}

// Into a boat by the shortest way: beside it, F.
fn aboard(g: &mut Game, kind: u8) -> bool {
    let b = match shore_boat(g, kind) {
        Some(b) => b,
        None => return false,
    };
    let from = hull_point(b.0, b.1, b.2, hull(kind).bow as f64 + BODY_RADIUS + 20.0, 0.0);
    g.teleport(from.0, from.1, 0.0);
    run(g, 0, 90);
    walk_to_boat(g, b.0, b.1, 200);
    press(g);
    g.boating()
}

fn loud(g: &Game) -> f64 {
    let s: &Survival = survival(g);
    s.player.loud
}

fn noise(c: &mut Check) {
    let mut g = game(true);
    let ashore = {
        tick(&mut g, 0);
        loud(&g)
    };
    let rowing = aboard(&mut g, ROW);
    run(&mut g, KEY_DOWN, 120);
    let oars = loud(&g);
    run(&mut g, 0, 60);
    let resting = loud(&g);
    let motoring = aboard(&mut g, MOTOR);
    run(&mut g, 0, 120);
    let idle = loud(&g);
    run(&mut g, KEY_DOWN, 180);
    let astern = loud(&g);
    c.line(rowing && motoring && ashore == 0.0 && oars > 25.0 && oars < 60.0 && resting == 0.0 && idle > 100.0 && astern > 600.0, &format!("heard: ashore {:.0}, rowing {:.0}, resting {:.0}, the motor idling {:.0}, going {:.0}", ashore, oars, resting, idle, astern));
}

// What is to be heard: the outboard while one is in the motor boat, a stroke of the oars each time one begins.
fn sounded(c: &mut Check) {
    let mut g = game(true);
    let mut once = Once::new();
    let mut out: Vec<Emitter> = Vec::new();
    let (mut oars, mut engines, mut strokes) = (0, 0, 0);
    let mut last = 0;
    for kind in 0..2 {
        aboard(&mut g, if kind == 0 { ROW } else { MOTOR });
        for _i in 0..600 {
            tick(&mut g, KEY_DOWN);
            sounding::sounds(&g, &mut once, DT, &mut out);
            for r in once.rings.iter() {
                if r.patch == "oar" && r.key > last {
                    last = r.key;
                    oars += 1;
                }
            }
            for e in out.iter() {
                if kind == 1 && e.preset == "outboard" {
                    engines += 1;
                }
            }
        }
        if kind == 0 {
            strokes = match &g.boats {
                Some(b) => match &b.driven {
                    Some(d) => d.state.strokes as i32,
                    None => 0,
                },
                None => 0,
            };
        }
    }
    c.line(oars > 3 && oars == strokes && engines == 600, &format!("sounds: {} strokes of the oars heard of {}, the outboard in {} frames of 600", oars, strokes, engines));
}

fn endings(c: &mut Check) {
    // dead in a boat, then Enter
    let mut g = game(true);
    let ok = aboard(&mut g, MOTOR);
    run(&mut g, KEY_DOWN, 120);
    survival_mut(&mut g).needs.health = 0.0;
    run(&mut g, KEY_UP, 30);
    let dead = survival(&g).dead && g.boating() && !g.boat_prompt().is_some();
    press(&mut g);
    let held = g.boating();
    tick(&mut g, KEY_RESTART);
    tick(&mut g, 0);
    c.line(ok && dead && held && !g.boating() && !survival(&g).dead && !g.ch.swimming, "dead in a boat one stays in it; Enter starts a new life ashore");
    // teleport
    let mut ok = aboard(&mut g, ROW);
    let start = g.start_place();
    ok = ok && g.teleport(start.0, start.1, 0.0);
    tick(&mut g, 0);
    c.line(ok && !g.boating(), "a teleport takes one out of the boat");
    // another island under one's seat
    let ok = aboard(&mut g, ROW);
    g.set_island(island::DEFAULT_RADIUS / 2);
    run(&mut g, 0, 30);
    c.line(ok && !g.boating() && !g.ch.seated(), "the world changed under a boat: on foot, not left sitting");
    g.set_island(island::DEFAULT_RADIUS);
    // the switch off while in one
    let ok = aboard(&mut g, ROW);
    g.set_sea(false);
    run(&mut g, KEY_UP, 30);
    c.line(ok && !g.boating() && g.boats.is_none() && g.boat_prompt().is_none(), "the sea switched off under a boat: on foot, and no boats");
}

fn scripted() -> [u64; worldlib::fingerprint::PARTS] {
    let mut g = game(true);
    aboard(&mut g, MOTOR);
    run(&mut g, KEY_DOWN, 240);
    run(&mut g, KEY_UP | KEY_LEFT, 120);
    run(&mut g, 0, 300);
    press(&mut g);
    run(&mut g, KEY_UP, 60);
    g.fingerprint()
}

fn switch_off(c: &mut Check) {
    // where a boat lies with the sea on, F does nothing with it off
    let mut on = game(true);
    let b = match shore_boat(&mut on, ROW) {
        Some(b) => b,
        None => return,
    };
    let mut g = game(false);
    let from = hull_point(b.0, b.1, b.2, hull(ROW).bow as f64 + 40.0, 0.0);
    g.teleport(from.0, from.1, 0.0);
    run(&mut g, 0, 60);
    let before = (g.ch.x, g.ch.y);
    press(&mut g);
    c.line(g.boats.is_none() && !g.boating() && g.boat_prompt().is_none() && far(g.ch.x, g.ch.y, before.0, before.1) < 1.0, "switch off: no boats, and F finds none");
}

pub fn run_all(c: &mut Check) {
    trip(c, MOTOR);
    trip(c, ROW);
    noise(c);
    sounded(c);
    endings(c);
    let a = scripted();
    worldlib::reuse::off(); // the second game works its island out by itself: the same comes of it
    let b = scripted();
    worldlib::reuse::on();
    let mut same = true;
    for i in 0..a.len() {
        same = same && a[i] == b[i];
    }
    c.line(same, "the same keys twice, the same fingerprint");
    switch_off(c);
}
