// skyscene - made-up aircraft and jumpers of a shared world, for pictures and counts while no server lets anybody fly (FANG_SKY=NAME, a
// headless run; tools/sky-shots.sh takes them all). What a server would have told is put into the convoy and the records before every step
// of the game, and the camera is put where the picture is taken from after it; everything else is the game's own.
//
//   field    the two aircraft of the home airfield on their spots
//   pilot    one's own An-2 in the air, as one at the stick sees it
//   by300    another's An-2 going by, 300 m off
//   far      one 2.5 km off
//   heli     another's helicopter, 40 m off
//   divers   two under their canopies and one in free fall
//   wreck    an An-2 that lies on its nose
//   cabin    a passenger's look out of the cabin (FANG_SKY_PLACE: the place, 1 to 7)
//   ride     the same passenger's outside camera
//   helicabin  the same in a helicopter (1 to 3)
//   free     the passenger of an aircraft whose first place is empty
//   fall     one's own fall under the canopy
//   crew     two sitting in a helicopter on the ground, seen from near
//   full     an An-2 on the ground with all eight aboard, seen from near
//   animals  what lives in the wild, with a man beside it (FANG_ANIMALS=METRES,DEGREES,WHAT,AHEAD: how far off, how far they turn, animals())
//   crowd    16 divers with open canopies and 4 aircraft, counted (the line `skyscene: counts`)

use fang::batch::Batch;
use fang::host::Input;
use fang::math::{atan2, Quat, Vec3};
use worldlib::convoy::{Falling, Rolling};
use worldlib::fleet::{Home, Ride, Stand, ROLLS, STANDS, WRECK};
use worldlib::fleetair::{HELICOPTER, PLANE};
use worldlib::flight::{self, GU};
use worldlib::flightshown::Fall;
use worldlib::game::Game;
use worldlib::people::{self, Outfit};
use worldlib::ride::{self, Aircraft, DiveRide, Flown};
use worldlib::skydive::Dive;
use worldlib::walker;
use worldlib::wildlife::{Animal, DEER, FOX, RABBIT};

use crate::online::{Online, Wishes};

const QUARTER: f64 = 1.5707963267948966;
const ME: u16 = 1;

pub struct Scene {
    name: String,
    place: u8, // the passenger's
    ready: bool,
    at: (f64, f64),     // the middle between the two spots of the home airfield,
    along: (f64, f64),  // the way those that stand there face,
    ground: f64,        // and the height there
    eye: [f64; 3],      // where the picture is taken from (game units) and what it looks at
    look: [f64; 3],
    free: bool, // the camera is the scene's, not the game's
    frame: u32,
    stick: Option<Flown>,
    falls: Option<DiveRide>,
}

// FANG_ANIMALS, or from six metres off, side on, standing, 30 m ahead of the aircraft's spots.
fn animals_asked() -> [f64; 4] {
    let mut a = [6.0, 0.0, 0.0, 30.0];
    if let Ok(v) = std::env::var("FANG_ANIMALS") {
        for (i, w) in v.split(',').take(4).enumerate() {
            a[i] = w.trim().parse::<f64>().unwrap_or(a[i]);
        }
    }
    a
}

impl Scene {
    // The scene "animals": WHAT 0 a hind and a stag stand, 1 they graze, 2 they walk, 3 they run, 4 to 7 the same of a fox and a rabbit; a fraction
    // is how far through a stride. 8 and 9 a deer, 10 and 11 a fox, 12 and 13 a rabbit in eight moments of a stride, slow and at full speed.
    pub fn animals(&self, game: &Game, out: &mut Vec<Animal>) {
        out.clear();
        if self.name != "animals" || !self.ready {
            return;
        }
        let [_, turned, what, ahead] = animals_asked();
        let (what, part) = (what.floor() as i32, what - what.floor());
        let moments = what >= 8;
        for k in 0..(if moments { 8 } else { 2 }) {
            let small = what >= 4 && what != 8 && what != 9;
            let kind = if moments { [DEER, FOX, RABBIT][((what - 8) / 2 % 3) as usize] } else if what < 4 { DEER } else if k == 0 { FOX } else { RABBIT };
            let does = if moments { 2 + (what & 1) } else { what & 3 };
            // (the moments in two rows, the first four behind)
            let wide = if kind == DEER { 2.4 } else if kind == FOX { 1.15 } else { 0.6 };
            let (on, right) = if moments { (if k < 4 { wide } else { 0.0 }, ((k & 3) as f64 - 1.5) * wide) } else if small { (0.0, [-0.75, 0.25][k]) } else { (0.0, [-1.9, 0.35][k]) };
            let at = self.point(ahead + on, right, 0.0);
            let mut a = Animal::new(kind, at[0], at[1], game.world.footing(at[0], at[1]), 7);
            a.yaw = (self.angle(-QUARTER) + turned * QUARTER / 90.0) as f32;
            a.stag = k == 1 && !moments;
            a.idle = 0.4;
            a.graze = if does == 1 { 1.0 } else { 0.0 };
            a.speed = if does == 2 { [33.0, 22.0, 26.0][kind as usize] } else if does == 3 { [219.0, 149.0, 172.0][kind as usize] } else { 0.0 };
            a.alarm = if does == 3 { 1.0 } else { 0.0 };
            a.stride = (if moments { k as f64 / 8.0 } else { part + 0.35 * k as f64 }) as f32 * 6.2831855;
            out.push(a);
        }
    }

    // What FANG_SKY names, or nothing.
    pub fn from_env() -> Option<Scene> {
        let name = match std::env::var("FANG_SKY") {
            Ok(v) => v.trim().to_string(),
            Err(_) => return None,
        };
        let place = match std::env::var("FANG_SKY_PLACE") {
            Ok(v) => v.trim().parse::<u8>().unwrap_or(1),
            Err(_) => 1,
        };
        Some(Scene { name: name, place: place, ready: false, at: (0.0, 0.0), along: (1.0, 0.0), ground: 0.0, eye: [0.0; 3], look: [0.0; 3], free: true, frame: 0, stick: None, falls: None })
    }

    // The company that draws the others' figures and names: with no server behind it.
    pub fn online(&self) -> Online {
        let mut o = Online::new(&mut Wishes::new(), 0);
        o.pretend(ME, "Me");
        for k in 0..16 {
            o.pretend(2 + k, ["Ann", "Bob", "Cat", "Dan", "Eve", "Fay", "Gus", "Hal", "Ida", "Jon", "Kim", "Lou", "Mia", "Ned", "Oda", "Pim"][k as usize]);
        }
        o
    }

    // A point beside the middle of the two spots: metres the way they face and to the right of it, and above the ground there.
    fn point(&self, ahead: f64, right: f64, up: f64) -> [f64; 3] {
        let (dx, dy) = self.along;
        [self.at.0 + (dx * ahead - dy * right) * GU, self.at.1 + (dy * ahead + dx * right) * GU, self.ground + up * GU]
    }

    fn angle(&self, turned: f64) -> f64 {
        self.along.1.atan2(self.along.0) + turned
    }

    fn begin(&mut self, game: &mut Game) {
        game.enable_shared();
        game.world.reset_fleet();
        game.world.set_fleet(true);
        game.char_mode = false;
        if let Some(af) = game.world.airfield_near(game.cam.x, game.cam.y) {
            let (a, b) = (flight::spot(&af, false), flight::spot(&af, true));
            self.at = ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
            self.along = af.park_dir();
            game.world.stream((self.at.0 / 1000.0).floor() as i32, (self.at.1 / 1000.0).floor() as i32, 2, 0);
            self.ground = game.world.footing(self.at.0, self.at.1);
        }
        if self.name == "animals" {
            let p = self.point(animals_asked()[3], 0.0, 0.0);
            self.ground = game.world.footing(p[0], p[1]);
        }
        let (eye, look) = match self.name.as_str() {
            "pilot" | "cabin" | "ride" | "helicabin" | "free" | "fall" => ([0.0; 3], [0.0; 3]),
            "by300" => (self.point(0.0, 0.0, 2.0), self.point(300.0, 40.0, 50.0)),
            "far" => (self.point(0.0, 0.0, 30.0), self.point(2500.0, 0.0, 350.0)),
            "heli" => (self.point(-10.0, 0.0, 2.0), self.point(30.0, 0.0, 9.0)),
            "divers" => (self.point(-20.0, 0.0, 2.0), self.point(30.0, 0.0, 30.0)),
            "wreck" => (self.point(14.0, 14.0, 4.0), self.point(30.0, 0.0, 2.0)),
            "crew" => (self.point(31.0, -7.0, 2.0), self.point(30.0, 0.0, 1.6)),
            "full" => (self.point(30.0, -11.0, 3.5), self.point(30.0, 0.0, 2.0)),
            "animals" => {
                let [far, _, _, ahead] = animals_asked();
                // (small ones from lower down)
                let small = animals_asked()[2] >= 4.0 && (animals_asked()[2] < 8.0 || animals_asked()[2] >= 10.0);
                (self.point(ahead - far, 0.0, if small { 0.75 } else { 1.6 }), self.point(ahead, 0.0, if small { 0.25 } else { 0.85 }))
            }
            "crowd" => (self.point(-20.0, 0.0, 2.0), self.point(30.0, 0.0, 30.0)),
            _ => (self.point(24.0, 14.0, 6.0), self.point(-4.0, 0.0, 1.0)),
        };
        self.eye = eye;
        self.look = look;
        self.free = eye != [0.0; 3];
        if self.name == "pilot" {
            let p = self.point(0.0, 0.0, 0.0);
            let origin = ((p[0] / GU).floor(), (p[1] / GU).floor());
            let heading = (self.angle(0.0) + QUARTER) as f32;
            let start = Vec3::new((p[0] / GU - origin.0) as f32, (p[2] / GU) as f32 + 120.0, (p[1] / GU - origin.1) as f32);
            let mut plane = flightlib::model::Plane::new(start, heading);
            plane.set_inner(0.0, (p[2] / GU) as f32);
            self.stick = Some(Flown { air: Aircraft::boarded(false, plane, origin).ride(), alone: 0 });
        }
        if self.name == "fall" {
            // five seconds out of an aircraft 250 m up, the parachute opened at once
            let p = self.point(60.0, 0.0, 250.0);
            game.world.stream((p[0] / 1000.0).floor() as i32, (p[1] / 1000.0).floor() as i32, 2, 0);
            let mut r = DiveRide::of(&Dive::new(p[0], p[1], p[2], [0.0, 0.0, 0.0], 0.0));
            let mut landed = None;
            for k in 0..150 {
                let held = if k == 0 { ride::OPEN } else { 0 };
                let press = walker::Press { ahead: 128, aside: 128, held: held, yaw: 0, pitch: walker::turn_of(1.5707964) };
                ride::dive(&game.world, &mut r, &press, false, &mut landed);
            }
            self.falls = Some(r);
        }
        self.ready = true;
    }

    // One record as a server would have told it, with who sits in it.
    fn record(&self, game: &mut Game, id: u32, kind: u8, how: u8, at: [f64; 3], angle: f64, pitch: f32, roll: f32, seats: &[u16]) {
        // (a home of no chunk: the seed's own stay on their spots)
        let home = Home { kind: kind, cx: 9000, cy: 9000, n: id as u16 };
        let z = (at[2] * 256.0 + 2147483648.0) as u32;
        let stand = Stand { home: home, how: how, x: at[0].to_bits(), y: at[1].to_bits(), angle: angle.to_bits(), style: 0, look: 0, paint: 0, z: z, pitch: walker::turn_of(pitch), roll: walker::turn_of(roll) };
        game.world.fleet_put(id, &stand);
        if let Some(led) = game.led.as_mut() {
            led.convoy.stands(id, &stand, seats);
        }
    }

    // One that flies or rolls, as the convoy would have it now.
    fn rolls(&self, game: &mut Game, id: u32, kind: u8, at: [f64; 3], angle: f64, pitch: f64, roll: f64, speed: f64, seats: &[u16]) {
        self.record(game, id, kind, ROLLS, at, angle, pitch as f32, roll as f32, seats);
        if let Some(led) = game.led.as_mut() {
            led.convoy.rolling.push(Rolling { id: id, kind: kind, looks: [0, 0, 0], x: at[0], y: at[1], z: at[2], angle: angle, pitch: pitch, roll: roll, steer: 0.8, speed: speed * GU, slows: false, seats: seats.to_vec() });
        }
    }

    fn diver(&self, game: &mut Game, who: u16, at: [f64; 3], open: f32, turn: f32, angle: f64) {
        // (a figure's yaw: it faces (-sin, -cos) on the ground plan)
        let yaw = (-angle.cos()).atan2(-angle.sin());
        if let Some(led) = game.led.as_mut() {
            let tip = if open > 0.5 { 0.0 } else { 0.35 };
            led.convoy.falling.push(Falling { who: who, x: at[0], y: at[1], z: at[2], yaw: yaw, tip: tip, turn: turn, open: open, brakes: 0.0 });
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
            led.convoy.falling.clear();
        }
        match self.name.as_str() {
            "by300" => self.rolls(game, 1, PLANE, self.point(300.0, 40.0, 50.0), self.angle(QUARTER), 0.03, 0.15, 45.0, &[2]),
            "far" => self.rolls(game, 1, PLANE, self.point(2500.0, 0.0, 350.0), self.angle(QUARTER), 0.0, 0.0, 45.0, &[2]),
            "heli" => self.rolls(game, 1, HELICOPTER, self.point(30.0, 0.0, 9.0), self.angle(QUARTER), -0.08, 0.1, 15.0, &[2, 3]),
            "divers" => {
                self.diver(game, 2, self.point(30.0, -9.0, 32.0), 1.0, 0.0, self.angle(QUARTER));
                self.diver(game, 3, self.point(55.0, 14.0, 45.0), 1.0, 0.8, self.angle(-QUARTER));
                self.diver(game, 4, self.point(6.0, 3.0, 14.0), 0.0, 0.0, self.angle(QUARTER));
            }
            "wreck" => self.record(game, 1, PLANE, WRECK, self.point(30.0, 0.0, 3.6), self.angle(QUARTER), -1.15, 0.1, &[]),
            "crew" => {
                let stood = worldlib::fleetair::stood(&game.world, HELICOPTER, self.point(30.0, 0.0, 0.0)[0], self.point(30.0, 0.0, 0.0)[1], self.angle(0.0));
                let at = stood.body().place();
                self.record(game, 1, HELICOPTER, STANDS, at, self.angle(0.0), 0.0, 0.0, &[2, 3]);
            }
            "full" => {
                let stood = worldlib::fleetair::stood(&game.world, PLANE, self.point(30.0, 0.0, 0.0)[0], self.point(30.0, 0.0, 0.0)[1], self.angle(0.0));
                let at = stood.body().place();
                self.record(game, 1, PLANE, STANDS, at, self.angle(0.0), 0.0, 0.0, &[2, 3, 4, 5, 6, 7, 8, 9]);
            }
            "cabin" | "ride" | "helicabin" | "free" => {
                let at = self.point(-150.0, 60.0, 90.0);
                let mut seats = [0u16; 8];
                seats[0] = if self.name == "free" { 0 } else { 2 };
                seats[(self.place & 7) as usize] = ME;
                let kind = if self.name == "helicabin" { HELICOPTER } else { PLANE };
                self.rolls(game, 1, kind, at, self.angle(0.0), 0.02, 0.0, 45.0, &seats);
                let outside = self.name == "ride";
                if let Some(led) = game.led.as_mut() {
                    led.convoy.seated(1, self.place);
                    led.placed = true;
                }
                if let Some(f) = game.flight.as_mut() {
                    f.cam_kind = if outside { flightlib::model::CameraKind::Chase } else { flightlib::model::CameraKind::Cockpit };
                }
            }
            "pilot" => {
                if let Some(now) = self.stick {
                    self.record(game, 1, PLANE, ROLLS, now.body().place(), self.angle(0.0), 0.0, 0.0, &[ME]);
                    if let Some(led) = game.led.as_mut() {
                        led.convoy.seated(1, 0);
                        led.ride = Some(Ride::Air(now));
                        led.placed = true;
                    }
                }
            }
            "crowd" => {
                for k in 0..16 {
                    let (row, col) = ((k / 4) as f64, (k % 4) as f64);
                    self.diver(game, 2 + k, self.point(20.0 + 14.0 * row, -21.0 + 14.0 * col, 22.0 + 7.0 * row), 1.0, 0.0, self.angle(QUARTER));
                }
                self.rolls(game, 1, PLANE, self.point(60.0, -30.0, 30.0), self.angle(QUARTER), 0.0, 0.0, 40.0, &[]);
                self.rolls(game, 2, HELICOPTER, self.point(40.0, 30.0, 20.0), self.angle(0.0), 0.0, 0.0, 10.0, &[]);
            }
            _ => {}
        }
        // (the chunks and what is told of come from round the figure: it is put where the picture is taken from)
        if self.free {
            game.ch.place(self.eye[0], self.eye[1], 0.0);
        }
    }

    // After it: the camera where the picture is taken from, and the counts.
    pub fn after(&mut self, game: &mut Game, online: &mut Online, input: &Input) {
        if self.name == "animals" {
            let [_, turned, _, ahead] = animals_asked();
            let angle = self.angle(-QUARTER) + turned * QUARTER / 90.0;
            let at = self.point(ahead, if animals_asked()[2] < 4.0 { 1.9 } else if animals_asked()[2] < 8.0 { 0.95 } else { 9.0 }, 0.0);
            let yaw = (-angle.cos()).atan2(-angle.sin()) as f32;
            let z = game.world.footing(at[0], at[1]);
            let seen = walker::Seen { x: walker::grid(at[0]), y: walker::grid(at[1]), z: walker::grid(z), yaw: walker::turn_of(yaw), speed: 0, aside: 0, state: 0 };
            let mut o = Outfit::default();
            o.pack = people::PACK_NONE;
            online.pretend_stand(self.frame / 2, input.dt, &[(2, "A man", o.to_bytes(), seen)]);
        }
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
        if self.name == "fall" {
            if let Some(ride) = self.falls {
                game.pretend_fall(Some(&Fall { before: ride, now: ride, part: 0.0, off: [0.0; 3] }), input);
                // (the step has set the view for the figure it had: again for the one that falls)
                game.cam_pos = Vec3::new(((game.cam.x - game.ox) * 0.01) as f32, (game.cam.alt * 0.01) as f32, ((game.cam.y - game.oy) * 0.01) as f32);
                let turn = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), game.cam.yaw);
                game.cam_orient = turn.mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), game.cam.pitch)).normalized();
            }
        }
        if self.frame == 60 {
            if let Some(line) = online.wheels_line(game) {
                eprintln!("skyscene: wheels {}", line);
            }
        }
        if self.name == "crowd" && self.frame == 60 {
            let mut b = Batch::new();
            game.parachute(&mut b);
            let mut aircraft = 0;
            let views = game.plane_views();
            if let Some(f) = &game.flight {
                for v in views.iter() {
                    for p in f.parts(v).iter() {
                        aircraft += p.mesh.indices.len();
                    }
                }
            }
            eprintln!("skyscene: counts canopy vertices {} figure vertices {} aircraft {} vertices {}", b.indices.len(), online.figure_vertices(), views.len(), aircraft);
        }
    }
}
