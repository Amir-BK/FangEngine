// tourscript - prints the ground tour's input script (tour.json), steering worldlib's Game as worldvk runs it: car, drive, house, out.
// usage: tourscript [WIDTH] > tour.json   (replay at frame width WIDTH, default 1920: mouse turns depend on it; --dt 60 --warm 900)
// env: FANG_RELIEF=1 FANG_VK_FAR=1 FANG_VK_TREES=1 FANG_VK_LOOK=1 FANG_CARS=1 FANG_HOUSES=1 FANG_VK_VIEW=24 FANG_VK_START=1616175,-279557,300,268,-5

use fang::host::{Input, KEY_C, KEY_F, KEY_LEFT, KEY_RIGHT, KEY_THRUST, KEY_UP};
use fang::math::{atan2, cos, sin, Vec3};
use worldgen::roads::ROAD_HW;
use worldgen::terrain::{Cache, Ctx};
use worldlib::cardrive::{step_tuned, world_point, CarState, Tune, MAX_SPEED};
use worldlib::carmodel::{WHEEL_X, WHEEL_Y};
use worldlib::cars::tune_of;
use worldlib::character::{wrap_angle, BODY_RADIUS};
use worldlib::game::{Game, MOUSE_SENS};
use worldlib::obstacle::Obstacle;
use worldlib::parkedcars::{parked_cars, Parked};

// FANG_VK_START of the replay: on the pavement behind the parked car, facing it. The game is set up from here as worldvk sets it up, so
// the same input gives the same run (the argument "trace" adds worldvk's FANG_VK_POSE lines to stderr, to compare the two).
const START: (f64, f64, f64, f64, f64) = (1616175.0, -279557.0, 300.0, 268.0, -5.0);
const WARMUP: u64 = 900; // steps of 1 ms before the recording, as the recorder makes them
const MOST: usize = 2100; // frames: 35 s at 60 a second
const KERB_FRAMES: usize = 100; // from getting in: by then the car is off the kerb
const PI64: f64 = 3.141592653589793;

// The roads of the grid town (world units): half the asphalt's width, and the lanes of the route.
const ASPHALT: f64 = ROAD_HW;
const LANE: f64 = 60.0; // the car's middle, right of the road's centre line
const CAR_X: f64 = 1616045.0; // about where the car stands
const ROAD_Y: f64 = -279360.0; // the street the car is parked on, driven westwards
const ROAD_X: f64 = 1614720.0; // the street turned into, driven southwards
const TURN_R: f64 = 150.0;

const CRUISE: f64 = 540.0; // units a second (58 km/h)
const PULL_OUT: f64 = 170.0; // until the car is off the kerb: the first units, driven slowly and steered tightly
const TURN_SPEED: f64 = 190.0;
const BRAKING: f64 = 220.0; // the deceleration planned for; coasting does 300
const STOP_Y: f64 = -278478.0; // the car's middle at rest: the driver gets out abreast of the front door

// The house (front to the east): the front wall's outside, and the front door's middle.
const FRONT_X: f64 = 1614406.0;
const DOOR_Y: f64 = -278451.0;

const TURN_MOST: f32 = 1.9; // radians a second: the camera turns no faster on foot
const TURN_ACCEL: f32 = 6.0; // radians a second a second

struct Run {
    g: Game,
    script: Vec<(u64, i32)>,
    trace: bool,
    steps: u64,        // of the game, warm-up included
    rate: f32,         // the camera's turning rate on foot, radians a second
    turned: f32,       // the fastest it turned on foot, radians a second
    jump: (f64, usize), // the largest move of the camera in one frame on foot, and the frame
    off_road: u32,     // frames with a wheel off the asphalt
    off_first: usize,
    off_last: usize,
    boarded: usize, // the frame F took the car
    touched: u32,      // frames with the figure against something
    touch_first: usize,
    hidden: Vec<(usize, usize)>, // on foot, the runs of frames in which the figure is not drawn
    slide: (f32, usize),         // the largest gap between the figure's speed and its feet's, and the frame
    slid: u32,                   // frames with a gap of more than 20 units a second
    margin: (f64, usize),        // the least a wheel was inside the asphalt once off the kerb, and the frame
    roads: Vec<[i32; 4]>,
    scratch: Vec<Obstacle>,
}

impl Run {
    fn dt_of(n: usize) -> f32 {
        let ms: u8 = if n % 3 == 2 { 16 } else { 17 };
        (ms as f32) * 0.001
    }

    fn step(&mut self, keys: u64, dt: f32, dx: i32) {
        let i = Input { keys: keys, dt: dt, buttons: 0, dx: dx, dy: 0, wheel: 0 };
        self.g.update(&i);
        self.g.update_horde(&i);
        self.steps += 1;
        if self.trace {
            let g = &self.g;
            let p = g.cam_pos;
            let f = g.cam_orient.rotate(Vec3::new(0.0, 0.0, -1.0));
            let r = g.cam_orient.rotate(Vec3::new(1.0, 0.0, 0.0));
            let u = g.cam_orient.rotate(Vec3::new(0.0, 1.0, 0.0));
            eprintln!("worldvk: pose {} {} {} {} {} {} {} {} {} {} {} {} {}", self.steps, g.ox * 0.01 + (p.x as f64), p.y, g.oy * 0.01 + (p.z as f64), f.x, f.y, f.z, r.x, r.y, r.z, u.x, u.y, u.z);
        }
    }

    // One recorded frame, and what is checked of it.
    fn frame(&mut self, keys: u64, dx: i32) {
        let dt = Run::dt_of(self.script.len());
        let before = (self.g.cam.x, self.g.cam.y, self.g.cam.alt, self.g.cam.yaw);
        let on_foot = self.g.char_mode && !self.g.driving();
        self.step(keys, dt, dx);
        self.script.push((keys, dx));
        let n = self.script.len();
        if self.g.driving() {
            if let Some(c) = &self.g.cars {
                if let Some(d) = c.driven {
                    let mut off = false;
                    for k in 0..4 {
                        let lx = if k < 2 { WHEEL_X } else { -WHEEL_X };
                        let ly = if k % 2 == 0 { -WHEEL_Y } else { WHEEL_Y };
                        let p = world_point(&d.state, lx, ly);
                        let inside = self.inside(p.0, p.1);
                        if inside < 0.0 {
                            off = true;
                        }
                        if self.boarded > 0 && n > self.boarded + KERB_FRAMES && inside < self.margin.0 {
                            self.margin = (inside, n);
                        }
                    }
                    if off {
                        self.off_road += 1;
                        if self.off_first == 0 {
                            self.off_first = n;
                        }
                        self.off_last = n;
                    }
                }
            }
        } else if on_foot && self.g.char_mode && n > 2 {
            let turned = wrap_angle(self.g.cam.yaw - before.3).abs() / dt;
            if turned > self.turned {
                self.turned = turned;
            }
            let dx = self.g.cam.x - before.0;
            let dy = self.g.cam.y - before.1;
            let dz = self.g.cam.alt - before.2;
            let j = (dx * dx + dy * dy + dz * dz).sqrt();
            if j > self.jump.0 {
                self.jump = (j, n);
            }
            if !self.g.character_visible() {
                match self.hidden.last_mut() {
                    Some(h) if h.1 + 1 == n => h.1 = n,
                    _ => self.hidden.push((n, n)),
                }
            }
            let gap = (self.g.ch.speed - self.g.ch.foot_speed()).abs();
            if gap > self.slide.0 {
                self.slide = (gap, n);
            }
            if gap > 20.0 {
                self.slid += 1;
            }
            let mut x = self.g.ch.x;
            let mut y = self.g.ch.y;
            if self.g.world.collide_circle(&mut x, &mut y, BODY_RADIUS + 0.5, self.g.ch.z, &mut self.scratch) {
                self.touched += 1;
                if self.touch_first == 0 {
                    self.touch_first = n;
                }
            }
        }
        if n > MOST + 600 {
            eprintln!("tourscript: far over the budget, stuck at {},{}", self.g.ch.x, self.g.ch.y);
            std::process::exit(1);
        }
    }

    // How far a point is inside the asphalt of the lattice's roads (a strip along each segment, reaching as far past its ends as it
    // is wide); below 0: off it.
    fn inside(&self, x: f64, y: f64) -> f64 {
        let mut best = -1.0e9f64;
        for s in self.roads.iter() {
            let ax = (s[0] as f64) * 960.0;
            let ay = (s[1] as f64) * 960.0;
            let bx = (s[2] as f64) * 960.0;
            let by = (s[3] as f64) * 960.0;
            let across = (x - (ax.min(bx) - ASPHALT)).min(ax.max(bx) + ASPHALT - x);
            let along = (y - (ay.min(by) - ASPHALT)).min(ay.max(by) + ASPHALT - y);
            best = best.max(across.min(along));
        }
        best
    }

    // The mouse for this frame that turns the camera towards the heading `want`: eased in and out, never faster than `most`.
    fn aim(&mut self, want: f32, most: f32) -> i32 {
        let dt = Run::dt_of(self.script.len());
        let e = wrap_angle(want - self.g.boom.yaw);
        let brake = (2.0 * TURN_ACCEL * 0.6 * e.abs()).sqrt();
        let mut to = brake.min(most).min(e.abs() * 6.0);
        if e < 0.0 {
            to = -to;
        }
        if e.abs() < 0.008 {
            to = 0.0;
        }
        let step = TURN_ACCEL * dt;
        self.rate += (to - self.rate).max(-step).min(step);
        (-self.rate * dt / self.g.mouse_sens).round() as i32
    }

    fn yaw_to(&self, x: f64, y: f64) -> f32 {
        atan2(-(x - self.g.ch.x) as f32, -(y - self.g.ch.y) as f32)
    }

    // Stands for n frames with the camera turning towards `want`.
    fn look(&mut self, want: f32, n: u32, most: f32) {
        for _i in 0..n {
            let dx = self.aim(want, most);
            self.frame(0, dx);
        }
    }

    // Walks (or runs) along the points, aiming a little ahead on the way so that the corners are rounded.
    fn go(&mut self, pts: &[(f64, f64)], walk: bool, ahead: f64, near: f64) {
        let mut from = (self.g.ch.x, self.g.ch.y);
        let mut k = 0;
        let mut since = 0;
        while k < pts.len() {
            let to = pts[k];
            let sx = to.0 - from.0;
            let sy = to.1 - from.1;
            let len = (sx * sx + sy * sy).sqrt().max(1.0);
            let t = ((self.g.ch.x - from.0) * sx + (self.g.ch.y - from.1) * sy) / len;
            let dx = to.0 - self.g.ch.x;
            let dy = to.1 - self.g.ch.y;
            let d = (dx * dx + dy * dy).sqrt();
            let last = k + 1 == pts.len();
            if d < if last { near } else { 6.0 } || (!last && t > len - ahead * 0.5) || (last && t > len) {
                from = to;
                k += 1;
                since = 0;
                continue;
            }
            // the point `ahead` further along the way, running on into the next leg
            let mut u = t.max(0.0) + ahead;
            let mut aim = (from.0 + sx * u / len, from.1 + sy * u / len);
            if u > len {
                aim = to;
                if !last {
                    u -= len;
                    let nx = pts[k + 1].0 - to.0;
                    let ny = pts[k + 1].1 - to.1;
                    let l = (nx * nx + ny * ny).sqrt().max(1.0);
                    let v = u.min(l);
                    aim = (to.0 + nx * v / l, to.1 + ny * v / l);
                }
            }
            let want = self.yaw_to(aim.0, aim.1);
            let mdx = self.aim(want, TURN_MOST);
            let off = wrap_angle(want - self.g.boom.yaw).abs();
            let mut keys = 0;
            if off < 0.9 {
                keys = KEY_UP;
                if walk {
                    keys |= KEY_THRUST;
                }
            }
            self.frame(keys, mdx);
            since += 1;
            if since > 600 {
                eprintln!("tourscript: stuck at {},{} on the way to {},{}", self.g.ch.x, self.g.ch.y, to.0, to.1);
                std::process::exit(1);
            }
        }
    }

    fn car(&self) -> CarState {
        if let Some(c) = &self.g.cars {
            if let Some(d) = c.driven {
                return d.state;
            }
        }
        eprintln!("tourscript: not in a car at frame {}", self.script.len());
        std::process::exit(1);
    }

    fn tune(&self) -> &'static Tune {
        if let Some(c) = &self.g.cars {
            if let Some(d) = c.driven {
                return tune_of(d.style);
            }
        }
        eprintln!("tourscript: not in a car at frame {}", self.script.len());
        std::process::exit(1);
    }

    fn mark(&self, what: &str) {
        eprintln!("tourscript: frame {} {} at {},{}", self.script.len(), what, self.g.ch.x.round() as i64, self.g.ch.y.round() as i64);
    }
}

// The line the car follows: westwards in its lane, a quarter circle to the left, southwards in its lane. `s` is the distance along it
// from the point abreast of the start.
struct Line {
    x0: f64,   // where s is 0
    bend: f64, // s where the quarter circle begins
}

impl Line {
    fn at(&self, s: f64) -> (f64, f64) {
        let y = ROAD_Y - LANE;
        let x = ROAD_X - LANE;
        let cx = x + TURN_R;
        let cy = y + TURN_R;
        let arc = TURN_R * PI64 * 0.5;
        if s < self.bend {
            return (self.x0 - s, y);
        }
        if s < self.bend + arc {
            let a = ((s - self.bend) / TURN_R) as f32;
            return (cx - TURN_R * (sin(a) as f64), cy - TURN_R * (cos(a) as f64));
        }
        (x, cy + (s - self.bend - arc))
    }

    // The nearest point's s, looking forwards from the last one.
    fn near(&self, last: f64, x: f64, y: f64) -> f64 {
        let mut best = 1.0e18;
        let mut at = last;
        for i in 0..80 {
            let s = last + (i as f64) * 2.0;
            let p = self.at(s);
            let d = (p.0 - x) * (p.0 - x) + (p.1 - y) * (p.1 - y);
            if d < best {
                best = d;
                at = s;
            }
        }
        at
    }
}

// Drives to the stop. The keys are on or off, so each frame the steering key whose wheel comes nearest the wanted one is held.
fn drive(r: &mut Run) {
    let tune = r.tune();
    let line = Line { x0: r.car().x, bend: r.car().x - (ROAD_X - LANE + TURN_R) };
    let arc = TURN_R * PI64 * 0.5;
    let end = line.bend + arc + (STOP_Y - (ROAD_Y - LANE + TURN_R));
    let mut s = 0.0;
    let mut frames = 0;
    loop {
        let car = r.car();
        s = line.near(s, car.x, car.y);
        let v = car.speed;
        let left = end - s;
        if (left < 4.0 || v * v / 600.0 >= left - 2.0) && left < 120.0 {
            break;
        }
        let mut want = CRUISE;
        if s < line.bend {
            want = want.min((TURN_SPEED * TURN_SPEED + 2.0 * BRAKING * (line.bend - s - 40.0).max(0.0)).sqrt());
        } else if s < line.bend + arc - 30.0 {
            want = TURN_SPEED;
        } else if s < line.bend + arc + 60.0 {
            want = TURN_SPEED;
        }
        if s < PULL_OUT {
            want = want.min(130.0);
        }
        want = want.min((2.0 * BRAKING * left.max(0.0)).sqrt().max(60.0));
        let throttle = if v < want { 1.0 } else { 0.0 };
        let dt = Run::dt_of(r.script.len());
        let ahead = if s < PULL_OUT { 55.0 } else { 50.0 + 0.2 * v };
        let t = line.at(s + ahead);
        let dx = t.0 - car.x;
        let dy = t.1 - car.y;
        let d = (dx * dx + dy * dy).sqrt().max(1.0);
        let alpha = wrap_angle(atan2(dy as f32, dx as f32) - car.angle as f32);
        let turn = (v / 200.0).min(1.0) * (1.0 - tune.fade * (v / MAX_SPEED).min(1.0));
        let mut wheel = 0.0;
        if turn > 0.05 {
            wheel = -(2.0 * v * (sin(alpha) as f64) / d) / (tune.turn * turn);
        }
        let mut steer = 0.0;
        let mut keys = 0;
        let mut best = (step_tuned(&car, tune, throttle, 0.0, dt as f64).steer - wheel).abs() - 0.01;
        for k in 0..2 {
            let st = if k == 0 { 1.0 } else { -1.0 };
            let e = (step_tuned(&car, tune, throttle, st, dt as f64).steer - wheel).abs();
            if e < best {
                best = e;
                steer = st;
            }
        }
        if steer > 0.0 {
            keys |= KEY_LEFT;
        } else if steer < 0.0 {
            keys |= KEY_RIGHT;
        }
        if throttle > 0.0 {
            keys |= KEY_UP;
        }
        r.frame(keys, 0);
        frames += 1;
        if frames > 1500 {
            eprintln!("tourscript: the drive does not end: {},{} speed {}", car.x, car.y, car.speed);
            std::process::exit(1);
        }
    }
    // roll to a stand
    while r.car().speed > 0.5 {
        r.frame(0, 0);
    }
}

fn main() {
    let mut width = 1920;
    let mut trace = false;
    let args: Vec<String> = std::env::args().collect();
    for i in 1..args.len() {
        if args[i] == "trace" {
            trace = true;
        } else {
            width = args[i].parse().unwrap_or(width);
        }
    }

    // worldvk's new_game and run_offscreen, in their order
    let mut g = Game::with_options(48, true, true, true);
    g.world.set_detail(16);
    g.world.set_rich(true);
    g.ch.set_rich(true);
    g.onslaught.set_rich(true);
    g.onslaught.horde_cap = 3000;
    g.onslaught.lod_dist = 5.0;
    g.world.radius = 24.min(g.world.rmax);
    g.put_camera(START.0, START.1, START.2, START.3, START.4);
    g.enable_houses();
    g.enable_cars();
    g.mouse_sens = MOUSE_SENS * 640.0 / (width as f32);

    let mut cache = Cache::new();
    let ctx = Ctx::new(&g.world.seed, &mut cache, 1614, -279);
    let mut roads: Vec<[i32; 4]> = Vec::new();
    for k in 0..ctx.lat.nseg {
        roads.push(ctx.lat.seg[k]);
    }
    let mut r = Run { g: g, script: Vec::new(), trace: trace, steps: 0, rate: 0.0, turned: 0.0, jump: (0.0, 0), off_road: 0, off_first: 0, off_last: 0, boarded: 0, touched: 0, touch_first: 0, hidden: Vec::new(), slide: (0.0, 0), slid: 0, margin: (1.0e9, 0), roads: roads, scratch: Vec::new() };
    for _i in 0..WARMUP {
        r.step(0, 0.001, 0);
    }

    // C: from the free camera to the figure standing under it
    r.frame(KEY_C, 0);
    r.mark("on foot");
    r.look(r.g.boom.yaw, 8, TURN_MOST);

    // to the driver's door, and in
    let mut cache = Cache::new();
    let near = Ctx::new(&r.g.world.seed, &mut cache, 1616, -280);
    let mut parked: Vec<Parked> = Vec::new();
    parked_cars(&near, &mut parked);
    let mut door = (0.0, 0.0);
    for c in parked.iter() {
        if (c.x - CAR_X).abs() < 100.0 && (c.y - ROAD_Y).abs() < 200.0 {
            door = (c.x + 40.0, c.y - 65.0);
        }
    }
    if door.0 == 0.0 {
        eprintln!("tourscript: no car where one is expected");
        std::process::exit(1);
    }
    r.go(&[door], true, 30.0, 8.0);
    r.frame(0, 0);
    r.look(r.g.boom.yaw, 4, TURN_MOST);
    r.frame(KEY_F, 0);
    r.boarded = r.script.len();
    r.mark("in the car");
    if !r.g.driving() {
        eprintln!("tourscript: F did not take the car");
        std::process::exit(1);
    }
    for _i in 0..8 {
        r.frame(0, 0);
    }
    drive(&mut r);
    r.mark("stopped");
    for _i in 0..10 {
        r.frame(0, 0);
    }
    r.frame(KEY_F, 0);
    r.mark("out of the car");
    if r.g.driving() {
        eprintln!("tourscript: F did not leave the car");
        std::process::exit(1);
    }
    r.rate = 0.0;

    // to the door (running over the open ground), in, and two rooms
    r.go(&[(FRONT_X + 55.0, DOOR_Y)], false, 30.0, 12.0);
    r.mark("at the door");
    r.go(&[(FRONT_X + 22.0, DOOR_Y), (FRONT_X - 42.0, DOOR_Y)], true, 22.0, 8.0);
    r.mark("in the hall");
    r.go(&[(FRONT_X - 91.0, -278462.0), (FRONT_X - 103.0, -278482.0), (FRONT_X - 103.0, -278530.0)], true, 18.0, 8.0);
    r.mark("in the first room");
    // the sofa to the right, then round to the left as far as the kitchen door
    r.look(-0.55, 50, 1.3);
    r.look(1.55, 90, 1.3);
    r.go(&[(FRONT_X - 141.0, -278608.0), (FRONT_X - 179.0, -278620.0), (FRONT_X - 225.0, -278620.0)], true, 20.0, 8.0);
    r.mark("in the kitchen");
    // the counters and the fridge, then the table
    r.look(0.45, 60, 1.3);
    r.look(2.25, 75, 1.1);
    r.go(&[(FRONT_X - 179.0, -278620.0), (FRONT_X - 105.0, -278558.0), (FRONT_X - 103.0, -278474.0), (FRONT_X - 40.0, DOOR_Y)], true, 20.0, 10.0);
    // out, and down the path at a jog, so that the camera comes out of the door too
    r.go(&[(FRONT_X + 165.0, DOOR_Y)], false, 30.0, 8.0);
    r.mark("out again");
    let east = r.g.boom.yaw;
    r.look(east, 55, TURN_MOST);

    let mut out = String::from("[");
    let mut n = 0;
    while n < r.script.len() {
        let mut m = n + 1;
        while m < r.script.len() && r.script[m] == r.script[n] {
            m += 1;
        }
        if n > 0 {
            out.push(',');
        }
        out.push_str(&format!("[{},{},{},0,0,0]", m - n, r.script[n].0, r.script[n].1));
        n = m;
    }
    out.push(']');
    println!("{}", out);
    eprintln!("tourscript: {} frames ({} at most) for width {}", r.script.len(), MOST, width);
    eprintln!("tourscript: on foot: fastest turn {} deg/s, largest camera step {} at frame {}, {} frames against something (first {})", (r.turned * 57.29578).round() as i64, r.jump.0.round() as i64, r.jump.1, r.touched, r.touch_first);
    eprintln!("tourscript: in the car: {} frames with a wheel off the asphalt (frames {} to {})", r.off_road, r.off_first, r.off_last);
    eprintln!("tourscript: in the car: from frame {} the wheels are at least {:.1} units inside the asphalt (frame {})", r.boarded + KERB_FRAMES + 1, r.margin.0, r.margin.1);
    eprintln!("tourscript: on foot: feet and ground differ by {:.0} units a second at most (frame {}), by more than 20 in {} frames", r.slide.0, r.slide.1, r.slid);
    let mut hidden = String::new();
    for h in r.hidden.iter() {
        hidden.push_str(&format!(" {}-{}", h.0, h.1));
    }
    eprintln!("tourscript: on foot: the figure is not drawn in frames:{}", hidden);
    // the parked car stands half on the kerb, so the wheels may be off the asphalt while it pulls out, and only then
    let ok = r.script.len() <= MOST && r.off_last <= r.boarded + KERB_FRAMES && r.touched == 0 && r.turned <= 2.094;
    if !ok {
        eprintln!("tourscript: FAILED (over the budget, a wheel off the road, the figure against something or turning too fast)");
        std::process::exit(1);
    }
}
