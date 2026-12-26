// seascene - made-up boats of a shared world, for pictures while looking (FANG_SHORE=NAME, a headless run; tools/sea-shots.sh takes them all).
// As skyscene.rs has the aircraft: what a server would have told is put into the convoy and the records before every step of the game, and the
// camera is put where the picture is taken from after it; everything else is the game's own.
//
//   rowing   another's rowing boat with two, 6 m off
//   motor    another's motor boat with four under way
//   ferry    a ferry under way with a helmsman and five at the rail
//   shore    a rowing boat that lies and a motor boat that goes by, seen from the land
//   oars     one's own rowing boat, at the oars, with a passenger
//   helm     one's own motor boat at speed, its wake behind
//   bench    a passenger's look in a motor boat (FANG_SHORE_PLACE: the place, 1 to 3)
//   rail     a passenger at a ferry's rail (FANG_SHORE_PLACE: 1 to 7)
//   fence    no boat: one's own car goes through a fence in a town, and the server says so 100 ms later (it prints the frame of the hit)

use fang::host::Input;
use fang::math::{atan2, Quat, Vec3};
use worldlib::boatmodel::{FERRY, MOTOR, ROW};
use worldlib::boats::{self, STROKE_SECONDS};
use worldlib::cardrive::{self, world_point, CarState, Way};
use worldlib::convoy::Rolling;
use worldlib::felled::Thing;
use worldlib::fleet::{self, Home, Ride, Stand, BOAT, CAR, ROLLS, STANDS};
use worldlib::game::Game;
use worldlib::ride::{self, Car};
use worldlib::walker::{self, Press};

use crate::online::{Online, Wishes};

const ME: u16 = 1;
const TAU64: f64 = 6.283185307179586;
const SETS_OFF: u32 = 500; // the frame in which the car of `fence` does, when the view is there
const PICTURE: f64 = 10.0; // seconds: where the moving ones are when the picture is taken (FRAMES=600)

pub struct Scene {
    name: String,
    place: u8,
    ready: bool,
    at: (f64, f64),   // open water off the ferry's landing,
    out: (f64, f64),  // the way out to sea there
    eye: [f64; 3],
    look: [f64; 3],
    free: bool, // the camera is the scene's, not the game's
    frame: u32,
    drive: Option<Ride>, // the car of `fence`,
    down: Vec<(u32, Thing)>, // and what it has broken, with the frame in which the server says so
}

impl Scene {
    pub fn from_env() -> Option<Scene> {
        let name = match std::env::var("FANG_SHORE") {
            Ok(v) => v.trim().to_string(),
            Err(_) => return None,
        };
        let place = match std::env::var("FANG_SHORE_PLACE") {
            Ok(v) => v.trim().parse::<u8>().unwrap_or(1),
            Err(_) => 1,
        };
        Some(Scene { name: name, place: place, ready: false, at: (0.0, 0.0), out: (1.0, 0.0), eye: [0.0; 3], look: [0.0; 3], free: true, frame: 0, drive: None, down: Vec::new() })
    }

    pub fn online(&self) -> Online {
        let mut o = Online::new(&mut Wishes::new(), 0);
        o.pretend(ME, "Me");
        for k in 0..8 {
            o.pretend(2 + k, ["Ann", "Bob", "Cat", "Dan", "Eve", "Fay", "Gus", "Hal"][k as usize]);
        }
        o
    }

    // A point by the open water: game units out to sea, to the right of that, and above the water.
    fn point(&self, game: &Game, out: f64, right: f64, up: f64) -> [f64; 3] {
        let (dx, dy) = self.out;
        let (x, y) = (self.at.0 + dx * out - dy * right, self.at.1 + dy * out + dx * right);
        [x, y, game.world.water(self.at.0, self.at.1) + up]
    }

    fn angle(&self, turned: f64) -> f64 {
        self.out.1.atan2(self.out.0) + turned
    }

    fn begin(&mut self, game: &mut Game) {
        game.enable_shared();
        game.world.reset_fleet();
        game.world.set_fleet(true);
        let berth = boats::survey(&game.world, (0.0, 0.0)).into_iter().find(|b| b.what == boats::AT_FERRY);
        if let Some(b) = berth {
            let s = b.spots[0];
            self.out = (-s.ix, -s.iy);
            self.at = (b.x + self.out.0 * 1200.0, b.y + self.out.1 * 1200.0);
        }
        game.world.stream((self.at.0 / 1000.0).floor() as i32, (self.at.1 / 1000.0).floor() as i32, 3, 0);
        if self.name == "fence" {
            self.drive = by_a_fence(game).map(|(x, y, angle)| Ride::Car(Car::at(&game.world, x, y, angle, 1).ride()));
        }
        let (eye, look) = match self.name.as_str() {
            "rowing" => (self.point(game, -190.0, 90.0, 110.0), self.point(game, 0.0, 0.0, 30.0)),
            "motor" => (self.point(game, -270.0, 160.0, 150.0), self.point(game, 0.0, 0.0, 30.0)),
            "ferry" => (self.point(game, -620.0, 420.0, 300.0), self.point(game, 0.0, 0.0, 80.0)),
            "shore" => (self.point(game, -1900.0, 300.0, 260.0), self.point(game, -700.0, 0.0, 0.0)),
            _ => ([0.0; 3], [0.0; 3]),
        };
        self.eye = eye;
        self.look = look;
        self.free = eye != [0.0; 3];
        game.char_mode = !self.free;
        self.ready = true;
    }

    // One record as a server would have told it, with who sits in it.
    fn record(&self, game: &mut Game, id: u32, kind: u8, how: u8, at: [f64; 3], angle: f64, seats: &[u16]) {
        let home = Home { kind: BOAT, cx: 9000, cy: 9000, n: id as u16 };
        let stand = Stand { home: home, how: how, x: at[0].to_bits(), y: at[1].to_bits(), angle: angle.to_bits(), style: kind, look: 0, paint: (id % 4) as u8, z: 0, pitch: 0, roll: 0 };
        game.world.fleet_put(id, &stand);
        if let Some(led) = game.led.as_mut() {
            led.convoy.stands(id, &stand, seats);
        }
    }

    fn stroke(&self) -> f64 {
        ((self.frame as f64) / 60.0 * TAU64 / STROKE_SECONDS) % TAU64
    }

    // One under way, as the convoy would have it now: `speed` game units a second along `angle`, at `at` when the picture is taken.
    fn rolls(&self, game: &mut Game, id: u32, kind: u8, at: [f64; 3], angle: f64, speed: f64, wheel: f64, seats: &[u16]) {
        let gone = ((self.frame as f64) / 60.0 - PICTURE) * speed;
        let at = [at[0] + angle.cos() * gone, at[1] + angle.sin() * gone, at[2]];
        self.record(game, id, kind, ROLLS, at, angle, seats);
        let s = self.stroke();
        let stroke = if kind == ROW { if s > TAU64 / 2.0 { s - TAU64 } else { s } } else { 0.0 };
        if let Some(led) = game.led.as_mut() {
            led.convoy.rolling.push(Rolling { id: id, kind: BOAT, looks: [kind, 0, (id % 4) as u8], x: at[0], y: at[1], z: at[2], angle: angle, pitch: stroke, roll: TAU64 / 4.0, steer: wheel, speed: speed, slows: false, seats: seats.to_vec() });
        }
    }

    // One's own car, straight ahead: two frames a step.
    fn drives(&mut self, game: &mut Game) {
        let mut ride = match self.drive {
            Some(r) => r,
            None => return,
        };
        let mut way = Way::new(None);
        if self.frame > SETS_OFF && self.frame % 2 == 0 {
            let press = Press { ahead: 255, aside: 128, held: 0, yaw: 0, pitch: 0 };
            fleet::step_on(&mut game.world, &mut ride, Some(&press), &mut way, &mut Vec::new());
            self.drive = Some(ride);
        }
        let r = match ride {
            Ride::Car(r) => r,
            _ => return,
        };
        let home = Home { kind: CAR, cx: 9000, cy: 9000, n: 1 };
        let stand = Stand { home: home, how: ROLLS, x: r.x, y: r.y, angle: r.angle, style: 1, look: 0, paint: 2, z: 0, pitch: 0, roll: 0 };
        game.world.fleet_put(1, &stand);
        let Game { world, ch, led, .. } = game;
        if let Some(led) = led.as_mut() {
            led.convoy.stands(1, &stand, &[ME, 0, 0, 0]);
            led.convoy.seated(1, 0);
            led.placed = true;
            led.ride = Some(ride);
            if !way.broke.is_empty() {
                eprintln!("skyscene: through {} in frame {}", way.broke.len(), self.frame);
                led.splinters.went_through(world, &way.broke, &ride);
            }
            for o in way.broke.iter() {
                self.down.push((self.frame + 6, Thing::of(o)));
            }
            for (_, t) in self.down.iter().filter(|d| d.0 == self.frame) {
                led.broke(world, ch, 1, t);
            }
        }
    }

    // One's own, in `place`: at the oars or the wheel as led.rs has a ride, else as the convoy has it.
    fn own(&self, game: &mut Game, kind: u8, speed: f64, place: u8, others: &[u16]) {
        let t = (self.frame as f64) / 60.0;
        let angle = self.angle(1.2);
        let gone = (t - PICTURE) * speed;
        let at = self.point(game, 200.0, 0.0, 0.0);
        let at = [at[0] + angle.cos() * gone, at[1] + angle.sin() * gone, at[2]];
        let mut seats = [0u16; 8];
        for (k, who) in others.iter().enumerate() {
            seats[k] = *who;
        }
        seats[place as usize] = ME;
        if place == 0 {
            let mut boat = ride::Boat::at(at[0], at[1], angle, kind);
            boat.state.vx = angle.cos() * speed;
            boat.state.vy = angle.sin() * speed;
            boat.state.engine = 1.0;
            boat.state.stroke = self.stroke();
            self.record(game, 1, kind, ROLLS, at, angle, &seats);
            if let Some(led) = game.led.as_mut() {
                led.ride = Some(Ride::Boat(boat.ride()));
            }
        } else {
            self.rolls(game, 1, kind, [at[0] - angle.cos() * gone, at[1] - angle.sin() * gone, at[2]], angle, speed, 0.0, &seats);
        }
        if let Some(led) = game.led.as_mut() {
            led.convoy.seated(1, place);
            led.placed = true;
        }
    }

    // Before the game's step.
    pub fn before(&mut self, game: &mut Game) {
        if !self.ready {
            self.begin(game);
        }
        self.frame += 1;
        if let Some(led) = game.led.as_mut() {
            led.convoy.rolling.clear();
        }
        let across = self.angle(TAU64 / 4.0);
        match self.name.as_str() {
            "rowing" => self.rolls(game, 1, ROW, self.point(game, 0.0, 0.0, 0.0), across, 45.0, 0.0, &[2, 3]),
            "motor" => self.rolls(game, 1, MOTOR, self.point(game, 0.0, 0.0, 0.0), across, 250.0, 0.5, &[2, 3, 4, 5]),
            "ferry" => self.rolls(game, 1, FERRY, self.point(game, 0.0, 0.0, 0.0), across, 150.0, 0.0, &[2, 3, 4, 5, 6, 7]),
            "shore" => {
                self.record(game, 1, ROW, STANDS, self.point(game, -650.0, -450.0, 0.0), self.angle(2.4), &[]);
                self.rolls(game, 2, MOTOR, self.point(game, -500.0, 100.0, 0.0), across, 200.0, 0.0, &[2, 3]);
            }
            "oars" => self.own(game, ROW, 45.0, 0, &[0, 2]),
            "helm" => self.own(game, MOTOR, 280.0, 0, &[0, 2]),
            "bench" => self.own(game, MOTOR, 200.0, self.place.min(3).max(1), &[2, 3, 4, 5]),
            "fence" => self.drives(game),
            "rail" => self.own(game, FERRY, 120.0, self.place.min(7).max(1), &[2, 3, 4, 5, 6, 7, 8]),
            _ => {}
        }
        // (the chunks and what is told of come from round the figure: it is put where the picture is taken from)
        if self.free {
            game.ch.place(self.eye[0], self.eye[1], walker::turn_of(0.0) as f32);
        }
    }

    // After it: the camera where the picture is taken from.
    pub fn after(&mut self, game: &mut Game, online: &Online, _input: &Input) {
        if self.free {
            let d = [self.look[0] - self.eye[0], self.look[1] - self.eye[1], self.look[2] - self.eye[2]];
            game.cam.x = self.eye[0];
            game.cam.y = self.eye[1];
            game.cam.alt = self.eye[2];
            game.cam.yaw = atan2(-d[0] as f32, -d[1] as f32);
            game.cam.pitch = atan2(d[2] as f32, (d[0] * d[0] + d[1] * d[1]).sqrt() as f32);
            game.cam_pos = Vec3::new(((game.cam.x - game.ox) * 0.01) as f32, (game.cam.alt * 0.01) as f32, ((game.cam.y - game.oy) * 0.01) as f32);
            let turn = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), game.cam.yaw);
            game.cam_orient = turn.mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), game.cam.pitch)).normalized();
        }
        if self.frame == 60 {
            if let Some(line) = online.wheels_line(game) {
                eprintln!("skyscene: wheels {}", line);
            }
        }
    }
}

// A clear way of 600 units to a fence in a town near the landing: where it begins, and its heading.
fn by_a_fence(game: &mut Game) -> Option<(f64, f64, f64)> {
    let land = walker::landing(&game.world);
    let mut near = Vec::new();
    for t in worldgen::isleroads::towns_of(&game.world.seed).iter().take(12) {
        let c = [((t.cx as f64) * worldgen::roads::OMT_F / 1000.0).floor() as i32, ((t.cy as f64) * worldgen::roads::OMT_F / 1000.0).floor() as i32];
        if ((c[0] as f64) * 1000.0 - land.0).abs() > 400000.0 {
            continue;
        }
        game.world.settle(c[0], c[1], walker::NEAR);
        let list: Vec<_> = match game.world.get(c[0], c[1]) {
            Some(i) => game.world.slots[i].obs.iter().filter(|o| cardrive::breaks(o) && o.is_box() && o.hu > 30.0).copied().collect(),
            None => continue,
        };
        for o in list.iter() {
            for side in [1.0, -1.0] {
                // (square to it)
                let angle = (o.ux * side).atan2(-o.uy * side);
                let at = CarState::at(o.x, o.y, angle);
                let clear = (0..36).all(|k| {
                    let p = world_point(&at, -600.0 + 25.0 * k as f64, 0.0);
                    let car = CarState::at(p.0, p.1, angle);
                    (p.0 - o.x).hypot(p.1 - o.y) < 125.0 || !cardrive::blocked(&car, &game.world, None, &mut near)
                });
                if clear {
                    let p = world_point(&at, -600.0, 0.0);
                    return Some((p.0, p.1, angle));
                }
            }
        }
    }
    None
}
