// game - what the world example does each frame apart from drawing: reads the input (character mode with the boom camera, or
// free-fly), moves the figure and the camera, streams the chunk ring, and works out where the camera is. Also the HUD, drawn
// onto any framebuffer at any scale. The two binaries differ only in how they draw the chunks and the figure.
//   character mode                                          free-fly mode
//   up / down     run forward / back (camera relative)      up / down  forward / back
//   left / right  turn the camera around the figure         left / right  turn
//   A / D, Q / E  strafe left / right                       A / D  sideways, shift (thrust)  rise
//   shift         walk (slow)                               X (brake)  descend
//   space (fire)  sprint                                    space (fire)  go fast
//   X (brake)     hold: close-up camera
//   C switches between the two modes, - and + change the view distance, enter (restart) starts the next seed.
//   The mouse (protocol v2; nothing changes while it does not move): character mode, dx turns the camera around the figure (the figure
//   runs where the camera looks, as before) and dy tilts it up and down; free-fly, dx and dy look around (yaw, pitch) and the wheel changes
//   the speed of flight. Sensitivity is `mouse_sens` radians per pixel of the frame; moving the mouse up looks up.
//   O starts the onslaught mode (onslaught.rs: zombie hordes, an automatic weapon, many instanced figures); O again ends it.
//   G puts the figure and the camera on the apron of the nearest airfield (worldgen::airfield).
//   FANG_RELIEF=1 in the binaries puts mountains in the world (worldgen::relief; off by default, and then nothing changes).
//   Buildings, trunks and rocks stop the figure and the zombies, which slide along them (collide.rs).
//   The An-2 (flight.rs): one stands on the apron of the airfield nearest the spawn; G arrives beside it. F within 6 m boards it, F again
//   leaves it (on the ground, below 5 km/h); after a crash F or G puts a fresh plane back. Off the ground, F held for half a second jumps out
//   (skydive.rs): the mouse looks, W head down or diving under the canopy, S spread out or the brakes, A / D aside or turning, space opens
//   the parachute. Aboard (the figure is hidden, C does nothing):
//   up / down or W / S elevator (down pulls)   left / right or A / D aileron   Q / E  rudder (on the ground the whole pedal, with the inside wheel braked)
//   throttle up: shift, page up, mouse wheel up   throttle down: ctrl, page down, mouse wheel down, X (flying has the wheel while aboard, free-fly speed otherwise)
//   space  wheel brakes (the parking brake is on when boarding; the first throttle-up key or a tap of space lets it go; the lever's first 30 percent ask for a taxi speed)
//   R flaps (0, 1/2, full)   V camera (chase, cockpit, fly-by)   B assist on / off   the mouse moves a virtual stick.
//   FANG_HOUSES=1 (both binaries; off by default, and then nothing changes) builds the houses near the camera with rooms one can walk
//   into (housewalk.rs, interior.rs): doors, windows, stairs, and a boom camera that stays inside them.
//   FANG_CARS=1 (both binaries; off by default, and then nothing changes) parks cars at the kerbs of the towns (cars.rs). F near one
//   gets in (the plane keeps F when it is nearer): up / down or W / S drive and brake (then reverse), left / right or A / D steer,
//   space handbrake, the mouse looks around, F gets out once slow. C and G do nothing in a car.
//   FANG_AUTOPILOT=takeoff|circuit (both binaries) boards, taxis, takes off and flies by itself; FANG_FLIGHT_CAM=chase|cockpit|flyby.
//   FANG_TRAFFIC=n (both binaries; off by default) puts n other aeroplanes in the sky (traffic.rs).

use fang::camera::Camera;
use fang::color::Color;
use fang::font;
use fang::frame::Framebuffer;
use fang::host::{Input, BUTTON_LEFT, BUTTON_RIGHT, KEY_PERIOD};
use fang::math::{atan2, cos, sin, tan, Quat, Vec3};
use flightlib::model::CameraKind;
use survival::bag::Cell;
use survival::mode::{self, Mode};
use worldgen::airfield::Airfield;
use worldgen::biome::{biome_at, biome_name, DESERT, SWAMP};
use worldgen::edits::Edits;
use worldgen::roads::{hub, town_at};

pub use crate::cam::{Cam, MOUSE_SENS};
pub use crate::seeds::{seed_name, SEEDS};
use crate::boatmodel::{hull, FERRY, MOTOR};
use crate::bikes::{self, Bikes};
use crate::boats::{self, hull_point, Boat, Boats};
use crate::cardrive::KMH_PER_SPEED;
use crate::cars::{Cars, EXIT_SPEED};
use crate::editor::Editor;
use crate::markers::Markers;
use crate::pointer::Pointer;
use crate::character::{wrap_angle, Boom, Character, BODY_RADIUS, GAIT_NAMES, SWIM_DEPTH, SWIM_IN};
use crate::flight::{self, Flight, PlaneView, GU};
use crate::housewalk::STEP_UP;
use crate::skydive::{self, Dive, Diving, Landed, Pull};
use crate::skypose;
use crate::ladders;
use crate::led::Led;
use crate::mob::Mob;
use crate::obstacle::Obstacle;
use crate::onslaught::{self, Onslaught};
use crate::skies::Skies;
use crate::survive::{Gait, Survival};
use crate::royale::Royale;
use crate::stage::Stage;
use crate::testmap::Yard;
use crate::survive_rounds;
use crate::survive_sights;
use crate::traffic::{PlayerAt, Traffic, TrafficView};
use crate::world::{self, World};

const CHEST: f64 = 42.0; // above the feet, game units; with the camera nearer to it than this the figure is not drawn (look.frag)
const SQUEEZED: f64 = 52.0;
const EYE: f64 = 60.0; // game units

pub const FOG: Color = Color { r: 223, g: 233, b: 255 };
pub const SKY_TOP: Color = Color { r: 120, g: 168, b: 226 };
// Mouse look: radians per pixel of a 640-pixel-wide frame (a host with another width scales it), the limit of the free-fly pitch, and
// the factor one wheel notch changes the flight speed by (the speed stays within FLY_MUL_MIN and FLY_MUL_MAX times the base).
const AGAIN_LOADED: u16 = 12; // of its 24 rounds are in the pistol
const AGAIN_NIGHT: f64 = 19.7; // the same, for who died by night
const AGAIN_HOUR: f64 = 19.0; // of the clock when a life after a death begins, if it would begin earlier in the day
const FLY_PITCH_LIMIT: f32 = 1.4;
const FLY_NOTCH: f64 = 1.25;
const FLY_MUL_MIN: f64 = 0.1;
const FLY_MUL_MAX: f64 = 30.0;
const AIMING_HUSH: f32 = 0.65; // of one's own breath in the cold is not drawn while one aims

// Where a seed starts: seed 0 at the spawn, the others at the first town in a desert or swamp (else any town) near the origin.
fn start_point(idx: usize, name: &str, relief: bool, island: u32) -> (f64, f64) {
    if idx == 0 || idx >= SEEDS.len() {
        return (0.0, 0.0);
    }
    let mut seed = worldgen::hash::Seed::new(name);
    seed.relief = relief;
    seed.island = island;
    let mut any_x = 0.0;
    let mut any_y = 0.0;
    let mut have_any = false;
    for ring in 1..4 {
        for ty in -ring..(ring + 1) {
            for tx in -ring..(ring + 1) {
                let t = town_at(&seed, tx, ty);
                if !t.ok {
                    continue;
                }
                let px = (t.cx as f64) * 960.0;
                let py = (t.cy as f64) * 960.0;
                let b = biome_at(&seed, px, py);
                if b == DESERT || b == SWAMP {
                    return (px, py);
                }
                if !have_any {
                    have_any = true;
                    any_x = px;
                    any_y = py;
                }
            }
        }
    }
    if have_any {
        return (any_x, any_y);
    }
    let h = hub(&seed, 1, 0);
    ((h.0 as f64) * 960.0, (h.1 as f64) * 960.0)
}

fn begin_seed(world: &mut World, cam: &mut Cam, ch: &mut Character, boom: &mut Boom, idx: usize) {
    let name = SEEDS[idx];
    world.set_seed(name, idx);
    let p = start_point(idx, name, world.relief, world.island);
    cam.x = p.0;
    cam.y = p.1;
    cam.yaw = 0.0;
    cam.pitch = -0.25;
    let ccx = (cam.x / 1000.0).floor() as i32;
    let ccy = (cam.y / 1000.0).floor() as i32;
    world.stream(ccx, ccy, 3, 0);
    cam.alt = world.surface(cam.x, cam.y).max(world.water(cam.x, cam.y)) + 1400.0;
    ch.place(cam.x, cam.y, 0.0);
    ch.ground(world);
    *boom = Boom::new(0.0);
}

pub struct Game {
    pub world: World,
    pub cam: Cam,
    pub ch: Character,
    pub boom: Boom,
    pub char_mode: bool,
    pub onslaught: Onslaught,
    pub mode: Mode, // how survival is played: set it before enable_survival; every life has it
    pub ballistics: Option<bool>, // whether its rounds fly, whatever the mode says (set_ballistics)
    pub survival: Option<Survival>, // the survival game (survive.rs); present with FANG_SURVIVAL=1 (enable_survival)
    pub sights_on: bool, // a tap of the right button looks down the gun's sights (survive_sights.rs; FANG_SIGHTS)
    pub npcs_on: bool, // people who are not players (docs/design/npcs.md; FANG_NPCS): set before enable_survival
    pub arms_on: bool, // lying down, guns that wander, the newer weapons and what is fitted to them (docs/design/arms.md; FANG_ARMS): set it before enable_survival
    pub stage: Option<Stage>, // a scene that is played (stage.rs)
    pub led: Option<Led>, // a server decides where the figure is (shared.rs); present in a world shared with others (enable_shared)
    pub mob: Option<Mob>, // ... and the server's zombies there, to be drawn and heard (mob.rs)
    pub flight: Option<Flight>, // the aeroplane (flight.rs); present when the world has airfields
    pub newcomers: bool,        // the first life is spared a little (the game itself; checks have it off)
    pub life: u32,              // how many times the player has died in the survival game
    pub dive: Option<Diving>,   // out of an aircraft and not yet down (skydive.rs)
    pub landed: Option<(Landed, f32)>, // how the last dive ended, and how long ago, seconds
    pub chute_hue: u8,                 // the colours of the parachute (chute.rs)
    pub dive_at_start: Option<f64>,    // FANG_DIVE: metres up, in the first frame
    pub(crate) prev_fire: bool,            // space in the last frame: the parachute is opened by a press
    pub cars: Option<Cars>,     // the cars (cars.rs); present with FANG_CARS=1 (enable_cars)
    pub boats: Option<Boats>,   // the boats (boats.rs); present while the deep sea is on (set_sea)
    pub bikes: Option<Bikes>,   // the bicycles (bikes.rs); present after enable_bikes, and in a shared world
    thrown: f64,                // the speed one came off a bicycle at, for survival's step
    boats_for: (usize, u32, bool), // the seed, island and relief whose start the boats were told
    pub yard: Option<Yard>,        // the test map's (testmap.rs): what there is lies there, and every life begins there
    pub rush: Option<crate::rush::Rush>, // a run of Onslaught (rush.rs)
    pub airlift: Option<crate::airlift::Airlift>, // and one of Airlift (airlift.rs)
    pub squad: Option<crate::squad::Squad>, // and a mission of Squad (squad.rs)
    pub swarm: Option<crate::swarm::Swarm>, // the dead as one sees them from the air (Airlift),
    pub noises: Vec<crate::swarm::Noise>, // and what they hear in this frame
    pub royale: Option<Royale>,    // battle royale (royale.rs): each life is a round
    pub traffic: Option<Traffic>, // the other aeroplanes (traffic.rs); None unless set_traffic asked for some
    pub skies: Option<Skies>,     // the weather (skies.rs); None unless a host asks for it (begin_weather)
    pub editor: Editor,           // the edit file as the console changes it (editor.rs)
    island_choice: Option<u32>,   // explicit host choice for island radius (None lets enable_survival default it on)
    pub markers: Markers,         // the places marked on the map (markers.rs)
    pub pointer: Pointer,         // edit mode: aim and click (pointer.rs); off until F2
    pub alt_cap: f64, // the free-fly camera goes no higher than this, game units
    pub host_streams: bool, // the host builds the chunks beyond the 3 x 3 itself (a timed loop, world.build_next); update() builds none
    pub(crate) obs_scratch: Vec<Obstacle>,
    pub seconds: f64, // the game's own time since the start, for what moves by itself (the water)
    pub mouse_sens: f32, // radians per pixel of mouse motion (the host sets it for its frame size)
    fly_pitch: f32,      // the mouse's pitch of the free-fly camera on top of the automatic one (0 until the mouse moves)
    fly_mul: f64,        // the wheel's factor on the free-fly speed (1 until the wheel moves)
    pub(crate) snap: bool, // put the boom camera straight behind the figure (first frame, mode switch, new seed)
    rubbled: bool, // it comes down with a house that fell from under it
    prev_restart: bool,
    prev_gear: bool,
    prev_board: bool,
    prev_camera: bool,
    prev_more: bool,
    prev_less: bool,
    prev_period: bool,
    sprint_fov: f32, // smoothed FOV boost when sprinting or freefalling (lively only)
    // results of the last update
    pub ccx: i32, // the chunk the camera is in
    pub ccy: i32,
    pub ox: f64, // the origin of the renderer's coordinates, game units (the corner of the camera chunk)
    pub oy: f64,
    pub ground: f64,
    pub speed_now: f32,
    pub reach: f32,         // view distance in fang units: the fog ends a little short of it, the far plane a little beyond
    pub cam_pos: Vec3,      // the camera in the renderer's coordinates
    pub cam_orient: Quat,
}

impl Game {
    pub fn new() -> Game {
        Game::with_options(world::R_MAX, true, true, false)
    }

    // A game whose world holds views up to `rmax` chunks, with airfields and collision on or off, and the mountain layer on (off by default).
    pub fn with_options(rmax: i32, airfield: bool, collide: bool, relief: bool) -> Game {
        let mut world = World::with_max(SEEDS[0], rmax);
        world.set_airfield(airfield);
        world.set_relief(relief);
        world.collide = collide;
        let mut cam = Cam { x: 0.0, y: 0.0, alt: 0.0, yaw: 0.0, pitch: -0.25 };
        let mut ch = Character::new();
        let mut boom = Boom::new(0.0);
        begin_seed(&mut world, &mut cam, &mut ch, &mut boom, 0);
        let mut flight = None;
        if airfield {
            let mut f = Flight::new();
            f.begin(cam.x, cam.y);
            flight = Some(f);
        }
        Game {
            world: world,
            cam: cam,
            ch: ch,
            boom: boom,
            char_mode: true,
            onslaught: Onslaught::new(),
            mode: mode::ARCADE,
            ballistics: None,
            survival: None,
            sights_on: false,
            npcs_on: false,
            arms_on: false,
            led: None,
            mob: None,
            flight: flight,
            cars: None,
            life: 0,
            dive: None,
            landed: None,
            chute_hue: 0,
            dive_at_start: None,
            prev_fire: false,
            stage: None,
            newcomers: false,
            boats: None,
            bikes: None,
            thrown: 0.0,
            boats_for: (usize::MAX, 0, false),
            yard: None,
            royale: None,
            rush: None,
            airlift: None,
            squad: None,
            swarm: None,
            noises: Vec::new(),
            traffic: None,
            skies: None,
            editor: Editor::new(),
            island_choice: None,
            markers: Markers::new(),
            pointer: Pointer::new(),
            alt_cap: 14000.0,
            host_streams: false,
            obs_scratch: Vec::new(),
            seconds: 0.0,
            mouse_sens: MOUSE_SENS,
            fly_pitch: 0.0,
            fly_mul: 1.0,
            snap: true,
            rubbled: false,
            prev_restart: false,
            prev_gear: false,
            prev_board: false,
            prev_camera: false,
            prev_more: false,
            prev_less: false,
            prev_period: false,
            sprint_fov: 0.0,
            ccx: 0,
            ccy: 0,
            ox: 0.0,
            oy: 0.0,
            ground: 0.0,
            speed_now: 0.0,
            reach: (world::R_DEFAULT * 10) as f32,
            cam_pos: Vec3::ZERO,
            cam_orient: Quat::IDENTITY,
        }
    }

    // Walk-in houses (FANG_HOUSES=1 in the binaries). Every chunk is dropped; the ones round the camera are made again at once, and
    // nothing else moves.
    pub fn enable_houses(&mut self) {
        self.world.set_houses(true);
        let ccx = (self.cam.x / 1000.0).floor() as i32;
        let ccy = (self.cam.y / 1000.0).floor() as i32;
        self.world.stream(ccx, ccy, 3, 0);
    }

    // An edit file's changes (FANG_EDITS=FILE in the binaries, editfile.rs). Every chunk is dropped; the ones round the camera are made
    // again at once, and nothing else moves.
    pub fn set_edits(&mut self, edits: Edits) {
        self.world.set_edits(edits);
        let ccx = (self.cam.x / 1000.0).floor() as i32;
        let ccy = (self.cam.y / 1000.0).floor() as i32;
        self.world.stream(ccx, ccy, 3, 0);
    }

    // The eye and the direction the picture is drawn with, in game units (x east, y south, height): update()'s, whoever's camera it was
    // (free flight, the boom, a car's, the plane's, over the shoulder); before the first frame, and after a teleport until
    // the next one, the camera as it was put.
    pub fn view(&self) -> ([f64; 3], [f64; 3]) {
        let (eye, q) = if self.seconds == 0.0 || self.snap {
            let qy = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), self.cam.yaw);
            let qx = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), self.cam.pitch);
            ([self.cam.x, self.cam.y, self.cam.alt], qy.mul(qx).normalized())
        } else {
            let p = self.cam_pos;
            ([self.ox + (p.x as f64) * 100.0, self.oy + (p.z as f64) * 100.0, (p.y as f64) * 100.0], self.cam_orient)
        };
        let f = q.rotate(Vec3::new(0.0, 0.0, -1.0));
        (eye, [f.x as f64, f.z as f64, f.y as f64])
    }

    // The picture of this frame is taken from `at` (game units, height), facing a compass heading in degrees and tilted by `pitch`, whoever's camera it
    // was: for pictures. The next update() puts it back.
    pub fn see_from(&mut self, at: [f64; 3], heading: f64, pitch: f64) {
        self.cam_pos = Vec3::new(((at[0] - self.ox) * 0.01) as f32, (at[2] * 0.01) as f32, ((at[1] - self.oy) * 0.01) as f32);
        let qy = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), (-heading * 0.017453292519943295) as f32);
        let qx = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), (pitch * 0.017453292519943295) as f32);
        self.cam_orient = qy.mul(qx).normalized();
    }

    // Puts cars in the world (FANG_CARS=1 in the binaries).
    pub fn enable_cars(&mut self) {
        self.cars = Some(Cars::new());
    }

    // Puts bicycles in the world (the binaries do where there are cars).
    pub fn enable_bikes(&mut self) {
        if self.led.is_none() {
            self.bikes = Some(Bikes::new());
        }
    }

    // Is the player on a bicycle?
    pub fn riding(&self) -> bool {
        self.bikes.as_ref().map_or(false, |b| b.riding())
    }

    // The bicycle F would take: one within reach of the figure, unless a car, a boat or the plane is as near or nearer.
    pub fn bike_in_reach(&self) -> Option<(f64, usize, usize)> {
        let bikes = self.bikes.as_ref()?;
        if self.led.is_some() {
            return None; // (the server says what there is: shared.rs)
        }
        if !self.char_mode || self.aboard() || self.driving() || self.boating() || self.riding() || self.aloft_or_carried() || self.ch.swimming || self.aloft() || bikes.down > 0.0 {
            return None;
        }
        let bike = bikes.in_reach(&self.world, [self.ch.x, self.ch.y, self.ch.z])?;
        if let Some(car) = self.cars.as_ref().and_then(|c| c.in_reach(&self.world, [self.ch.x, self.ch.y, self.ch.z])) {
            if car.0 <= bike.0 {
                return None;
            }
        }
        if self.boat_near().map_or(false, |b| b.0 <= bike.0) {
            return None;
        }
        if self.plane_in_reach() {
            if let Some(f) = &self.flight {
                if f.axis_distance(self.ch.x, self.ch.y) - 1.7 * GU <= bike.0 {
                    return None;
                }
            }
        }
        Some(bike)
    }

    // F on a bicycle: off it, once it is at walking speed; it is left standing there.
    fn leave_bike(&mut self) {
        let mut out: Option<(f64, f64, f32)> = None;
        if let Some(b) = self.bikes.as_mut() {
            let slow = b.ridden.map_or(false, |r| r.state.speed.abs() < bikes::GET_OFF);
            if slow {
                let p = b.beside(&self.world, self.flight.as_ref());
                out = Some((p.0, p.1, b.cam_yaw));
                b.abandon(&mut self.world, false);
            }
        }
        if let Some((x, y, yaw)) = out {
            self.put_figure(x, y, yaw);
        }
    }

    // The player is off at once: the bicycle stays where it is, lying if it was fallen from.
    fn abandon_bike(&mut self, lies: bool) {
        let mut out: Option<(f64, f64, f32)> = None;
        if let Some(b) = self.bikes.as_mut() {
            if b.riding() {
                let p = b.beside(&self.world, self.flight.as_ref());
                out = Some((p.0, p.1, b.cam_yaw));
                b.abandon(&mut self.world, lies);
            }
        }
        if let Some((x, y, yaw)) = out {
            self.put_figure(x, y, yaw);
        }
    }

    // The console's `bike`: one stands beside the player. False: there is no room for it.
    pub fn spawn_bike(&mut self) -> bool {
        if self.dive.is_some() {
            return false;
        }
        let (x, y, yaw) = self.at();
        let angle = atan2(-(cos(yaw)), -(sin(yaw))) as f64;
        self.world.stream((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, 1, 0);
        let mut near: Vec<Obstacle> = Vec::new();
        for ring in 0..6 {
            for k in 0..12 {
                // to the side first
                let a = angle + 1.5707963267948966 + 6.283185307179586 * (k as f64) / 12.0;
                let r = 36.0 + 20.0 * (ring as f64);
                let (px, py) = (x + r * (cos(a as f32) as f64), y + r * (sin(a as f32) as f64));
                self.world.obstacles_near(px, py, 80.0, &mut near);
                let z = self.world.footing(px, py);
                if self.world.water_over(px, py) > bikes::HAND || near.iter().any(|o| !o.rooftop && o.blocks_at(z + 6.0) && bikes::overlaps(o, px, py, angle)) {
                    continue;
                }
                if let Some(b) = self.bikes.as_mut() {
                    b.leave_at(&mut self.world, px, py, angle, false, 0, (ring % 6) as u8);
                    return true;
                }
                return false;
            }
        }
        false
    }

    // Starts the onslaught horde mode immediately (for console/launchers).
    pub fn start_onslaught(&mut self) {
        if !self.onslaught.on {
            self.onslaught.start(&self.world, self.ch.x, self.ch.y);
        }
    }

    // Spawns a vehicle of the given style/look/paint at or near the player and puts the player behind the wheel.
    pub fn spawn_vehicle(&mut self, style: u8, look: u8, paint: u8) -> bool {
        if self.cars.is_none() {
            self.enable_cars();
        }
        let (x, y, yaw) = self.at();
        let angle = fang::math::atan2(-(cos(yaw)), -(sin(yaw))) as f64;
        self.get_out();
        self.world.stream((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, 2, 0);
        let mut scratch: Vec<crate::obstacle::Obstacle> = Vec::new();
        let mut found: Option<(f64, f64)> = None;
        for ring in 0..16 {
            let n = if ring == 0 { 1 } else { 8 + 2 * ring };
            for k in 0..n {
                let a = 6.283185307179586 * (k as f64) / (n as f64);
                let px = x + 60.0 * (ring as f64) * (cos(a as f32) as f64);
                let py = y + 60.0 * (ring as f64) * (sin(a as f32) as f64);
                let s = crate::cardrive::CarState::at(px, py, angle);
                if !crate::cardrive::blocked(&s, &self.world, self.flight.as_ref(), &mut scratch) {
                    found = Some((px, py));
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        let (px, py) = match found {
            Some(p) => p,
            None => return false,
        };
        let world = &self.world;
        if let Some(c) = self.cars.as_mut() {
            c.put_driven_look(world, px, py, angle, style, look, paint);
        }
        self.char_mode = true;
        self.ch.place(px, py, yaw);
        self.ch.ground(&self.world);
        self.snap = true;
        true
    }

    // Island mode: 0 turns it off; non-zero clamps to [MIN_RADIUS, MAX_RADIUS] game units.
    pub fn set_island(&mut self, radius: u32) {
        let r = if radius == 0 { 0 } else { radius.max(worldgen::island::MIN_RADIUS).min(worldgen::island::MAX_RADIUS) };
        self.island_choice = Some(r);
        if self.world.island != r {
            self.world.set_island(r);
            let ccx = (self.cam.x / 1000.0).floor() as i32;
            let ccy = (self.cam.y / 1000.0).floor() as i32;
            self.world.stream(ccx, ccy, 3, 0);
            if self.char_mode {
                self.ch.ground(&self.world);
            }
        }
    }

    // FANG_RIVERS=1: the rivers of the island (World::set_rivers). Call it once the world's island, mountains and town layout are chosen.
    pub fn set_rivers(&mut self, on: bool) {
        self.world.set_rivers(on);
        let ccx = (self.cam.x / 1000.0).floor() as i32;
        let ccy = (self.cam.y / 1000.0).floor() as i32;
        self.world.stream(ccx, ccy, 3, 0);
        if self.char_mode {
            self.ch.ground(&self.world);
        }
    }

    // FANG_SEA=1: a deep sea to swim and sail in (docs/design/water.md). Call it before set_rivers or set_roads, which stream the chunks again.
    pub fn set_sea(&mut self, on: bool) {
        if !on {
            self.abandon_boat();
            self.boats = None;
            self.world.rafts.clear();
        } else if self.boats.is_none() {
            self.boats = Some(Boats::new());
            self.boats_for = (usize::MAX, 0, false);
        }
        self.world.set_sea(on);
        let ccx = (self.cam.x / 1000.0).floor() as i32;
        let ccy = (self.cam.y / 1000.0).floor() as i32;
        self.world.stream(ccx, ccy, 3, 0);
        if self.char_mode {
            self.ch.ground(&self.world);
        }
    }

    // FANG_ROADS=1: the roads of the island (World::set_roads), with its rivers. In place of `set_rivers`, and as late.
    pub fn set_roads(&mut self, on: bool) {
        self.world.set_roads(on);
        let ccx = (self.cam.x / 1000.0).floor() as i32;
        let ccy = (self.cam.y / 1000.0).floor() as i32;
        self.world.stream(ccx, ccy, 3, 0);
        if self.char_mode {
            self.ch.ground(&self.world);
        }
    }

    // FANG_SURVIVAL=1: the survival game, with houses one can walk into, cars, and island mode on by default. The player is put on foot where the camera is.
    // Call it last, after the other switches.
    pub fn enable_survival(&mut self) {
        let mut island_changed = false;
        if self.island_choice.is_none() && self.world.island == 0 {
            self.world.set_island(worldgen::island::DEFAULT_RADIUS);
            island_changed = true;
        }
        if !self.world.houses || !self.world.doors.worked || !self.world.seed.civic {
            self.world.seed.civic = true;
            // doors work here (doors.rs)
            self.world.doors.worked = true;
            self.world.doors.full = survival::door::HP;
            self.enable_houses();
        } else if island_changed {
            let ccx = (self.cam.x / 1000.0).floor() as i32;
            let ccy = (self.cam.y / 1000.0).floor() as i32;
            self.world.stream(ccx, ccy, 3, 0);
            if self.char_mode {
                self.ch.ground(&self.world);
            }
        }
        if self.cars.is_none() {
            self.enable_cars();
        }
        if !self.char_mode {
            let (x, y, yaw) = (self.cam.x, self.cam.y, self.cam.yaw);
            self.teleport(x, y, yaw);
        }
        self.new_life();
    }

    // Survival from the beginning, where the figure stands.
    pub(crate) fn new_life(&mut self) {
        self.world.renew();
        if self.survival.as_ref().map(|s| s.dead).unwrap_or(false) {
            self.life += 1;
        }
        // (a round's loot is of its seed, so that the next one's is another also after a win)
        let of = self.royale.as_ref().map_or(self.life, |r| r.seed());
        let mut s = Survival::again(&self.world, of);
        s.newcomer = self.life == 0 && self.newcomers && self.royale.is_none();
        s.set_mode(self.mode);
        s.ballistics = self.ballistics.unwrap_or(self.mode.ballistics);
        s.arms = self.arms_on;
        s.npcs.on = self.npcs_on;
        if let Some(old) = &self.survival {
            s.npcs.skills = old.npcs.skills; // (as they have been tuned)
            s.npcs.watch = old.npcs.watch;
            s.clock = old.clock_at_start;
            s.clock_at_start = old.clock_at_start;
            s.director.on = old.director.on;
            // what lies about a base stays there (keep.rs); a round starts clean
            for g in old.loot.ground.iter() {
                if self.royale.is_none() && self.world.is_kept(g.x, g.y) {
                    let _ = s.loot.lay(g.x, g.y, g.z, g.stack, g.cargo.clone());
                }
            }
            // and a burnt-out pump by one stays burnt out
            for h in old.blasts.hulls.iter() {
                if self.royale.is_none() && self.world.is_kept(h.x, h.y) {
                    s.blasts.hulls.push(*h);
                }
            }
            // and so does what was crafted to stand in the world, wherever that is (in this world, not one before it), with what is in it
            if self.royale.is_none() && old.fort.born == Some(self.world.wiped) {
                for p in old.craft.props.iter() {
                    let id = s.craft.put_prop(*p);
                    s.camp.carry(&old.camp, p, id);
                }
                for b in old.craft.blueprints.iter() {
                    s.craft.put_blueprint(*b);
                }
                // and what is broken of a house of one's own can be mended still
                s.mend_again(&self.world.blocks, &old.raise.lost);
            }
            if old.dead && self.mode.mercy {
                // who has died once knows the start: something to fight with, and the dark is close
                s.bag.add(survival::item::PISTOL, 1);
                s.bag.add(survival::item::AMMO_9, 24 - AGAIN_LOADED);
                s.fight.loaded[survival::weapon::PISTOL as usize] = AGAIN_LOADED;
                s.bag.add(survival::item::BAT, 1);
                s.bag.add(survival::item::BANDAGE, 2);
                // (the bandages under the rounds, so that the pistol, 3x2, has room beside them when it is put away)
                let legs = survival::bag::INSIDE + survival::bag::LEGS;
                let _ = s.bag.drag(Cell::new(legs, 1, 0), Cell::new(legs, 0, 1), false, 2, &mut s.hand_from);
                s.bag.add(survival::item::FIRE_BOTTLE, 1);
                let again = if old.clock.is_night() { AGAIN_NIGHT } else { AGAIN_HOUR };
                if s.clock.hour < again && s.clock.hour > survival::night::NIGHT_UNTIL {
                    s.clock.hour = again;
                }
            }
        }
        if self.yard.is_some() {
            s.foes.nobody = true;
            s.loot.started = true; // the things to begin with lie there anyway
        }
        s.start(&self.world, self.ch.x, self.ch.y, self.ch.z, self.ch.yaw);
        let worn = crate::clothes::worn(&s.bag.list, &self.ch.chosen);
        self.ch.wear(worn);
        self.survival = Some(s);
        self.ch.motion.survival = true;
    }

    // Rounds that fly, on or off, or as the mode has it (None): for the life that goes on too.
    pub fn set_ballistics(&mut self, on: Option<bool>) {
        self.ballistics = on;
        if let Some(s) = self.survival.as_mut() {
            s.ballistics = on.unwrap_or(s.mode.ballistics);
        }
    }

    // Whether houses are made fast with blueprints: for the life that goes on too. What stands stays.
    pub fn set_blueprint_build(&mut self, on: bool) {
        let on = on && !self.mode.round;
        self.mode.blueprint_build = on;
        if let Some(s) = self.survival.as_mut() {
            s.mode.blueprint_build = on;
        }
    }

    // The console's `fly` in survival: free-fly and back (C is sneak there).
    pub fn toggle_fly(&mut self) {
        if self.aboard() || self.driving() || self.boating() || self.riding() || self.dive.is_some() {
            return;
        }
        self.char_mode = !self.char_mode;
        self.snap = true;
        self.fly_pitch = 0.0;
        if !self.char_mode {
            self.cam.alt = self.cam.alt.max(0.0);
        }
    }

    // Enter after death: a new life at the seed's start.
    fn restart_survival(&mut self) {
        self.ch.next_look();
        if self.airlift.is_some() {
            self.airlift_again();
            return;
        }
        let (x, y) = self.start_place();
        self.abandon_car();
        if self.rush.is_some() {
            if let Some(c) = self.cars.as_mut() {
                c.start_over();
            }
            self.start_rush();
            return;
        }
        // the next round (royale.rs): its own town, and it puts the player there itself
        if let Some(r) = self.royale.as_mut() {
            r.number = r.number.wrapping_add(1);
            if let Some(c) = self.cars.as_mut() {
                c.start_over();
            }
            if let Some(b) = self.bikes.as_mut() {
                b.start_over();
            }
            if let Some(b) = self.boats.as_mut() {
                b.start_over();
            }
            self.royale_island();
            self.new_life();
            self.lay_royale();
            return;
        }
        if let Some(c) = self.cars.as_mut() {
            c.start_over();
        }
        if let Some(b) = self.bikes.as_mut() {
            b.start_over();
        }
        self.teleport(x, y, self.yard.map_or(0.0, |y| y.yaw));
        self.new_life();
        if self.yard.is_some() {
            if let Some(b) = self.boats.as_mut() {
                b.start_over();
            }
            self.lay_test_map();
        }
    }

    // Is the player in a car?
    pub fn driving(&self) -> bool {
        match &self.cars {
            Some(c) => c.driving(),
            None => false,
        }
    }

    // Before the nearest wardrobe of the open houses round here, looking at it. False: there is none.
    pub fn teleport_wardrobe(&mut self) -> bool {
        let mut near = 1.0e12;
        let mut place = None;
        let ccx = (self.ch.x / 1000.0).floor() as i32;
        let ccy = (self.ch.y / 1000.0).floor() as i32;
        for cy in (ccy - 1)..(ccy + 2) {
            for cx in (ccx - 1)..(ccx + 2) {
                let slot = match self.world.get(cx, cy) {
                    Some(i) => i,
                    None => continue,
                };
                for h in self.world.slots[slot].open.iter() {
                    let at = match crate::housewalk::find_plan(&self.world.plans, &h.spec) {
                        Some(p) if self.world.plans[p].ready() => p,
                        _ => continue,
                    };
                    for p in self.world.plans[at].pieces.iter() {
                        if p.kind != worldgen::furnish::WARDROBE || p.state == worldgen::furnish::REMOVED || p.floor >= h.storeys {
                            continue;
                        }
                        let f = worldgen::furnish::front_of(p.turn);
                        let (x, y) = crate::housewalk::to_world(&h.spec, h.a0 + p.x + f.0 * 40.0, h.f0 + p.y + f.1 * 40.0);
                        let (wx, wy) = crate::housewalk::to_world(&h.spec, h.a0 + p.x, h.f0 + p.y);
                        let d = (x - self.ch.x) * (x - self.ch.x) + (y - self.ch.y) * (y - self.ch.y);
                        if d < near {
                            near = d;
                            place = Some((x, y, h.floor_z(p.floor), atan2((x - wx) as f32, (y - wy) as f32)));
                        }
                    }
                }
            }
        }
        let (x, y, z, yaw) = match place {
            Some(p) => p,
            None => return false,
        };
        self.ch.place(x, y, yaw);
        self.ch.z = z;
        self.boom = Boom::new(yaw);
        self.snap = true;
        true
    }

    // Is the figure on a ladder, or on the roof or the loft one leads to, from where nothing down there is boarded?
    fn aloft(&self) -> bool {
        self.ch.climbing || self.world.a_ladder(self.ch.x, self.ch.y, self.ch.z, true).is_some()
    }

    // The car F would take: one within reach of the figure, unless the plane is in reach and nearer.
    pub fn car_in_reach(&self) -> Option<(f64, usize, usize)> {
        let cars = match &self.cars {
            Some(c) => c,
            None => return None,
        };
        if self.led.is_some() {
            return None; // (as bike_in_reach)
        }
        if !self.char_mode || self.aboard() || cars.driving() || self.boating() || self.riding() || self.ch.swimming || self.aloft() || self.aloft_or_carried() {
            return None;
        }
        let car = match cars.in_reach(&self.world, [self.ch.x, self.ch.y, self.ch.z]) {
            Some(c) => c,
            None => return None,
        };
        if let Some(b) = self.boat_near() {
            if b.0 < car.0 {
                return None;
            }
        }
        if self.plane_in_reach() {
            if let Some(f) = &self.flight {
                if f.axis_distance(self.ch.x, self.ch.y) - 1.7 * GU <= car.0 {
                    return None;
                }
            }
        }
        Some(car)
    }

    // What the screen says beside a standing car.
    pub fn car_prompt(&self) -> Option<&'static str> {
        let (_d, group, k) = self.car_in_reach()?;
        let c = self.cars.as_ref()?.condition_of(group, k);
        Some(if c.shell() { "BURNT OUT" } else if c.dead >= 0.0 { "ON FIRE" } else { "F DRIVE" })
    }

    // Is the player in a boat?
    pub fn boating(&self) -> bool {
        match &self.boats {
            Some(b) => b.driving(),
            None => false,
        }
    }

    // The nearest boat within reach of the figure, wading and swimming too.
    fn boat_near(&self) -> Option<(f64, usize)> {
        if self.led.is_some() || !self.char_mode || self.aboard() || self.driving() || self.riding() || self.aloft() || self.aloft_or_carried() {
            return None;
        }
        match &self.boats {
            Some(b) => {
                if b.driving() {
                    None
                } else {
                    b.in_reach(self.ch.x, self.ch.y)
                }
            }
            None => None,
        }
    }

    // The boat F would take: one within reach, unless a car or the plane is as near or nearer.
    pub fn boat_in_reach(&self) -> Option<(f64, usize)> {
        let boat = match self.boat_near() {
            Some(b) => b,
            None => return None,
        };
        if self.ch.swimming {
            return Some(boat);
        }
        if let Some(c) = &self.cars {
            if let Some(car) = c.in_reach(&self.world, [self.ch.x, self.ch.y, self.ch.z]) {
                if car.0 <= boat.0 {
                    return None;
                }
            }
        }
        if self.plane_in_reach() {
            if let Some(f) = &self.flight {
                if f.axis_distance(self.ch.x, self.ch.y) - 1.7 * GU <= boat.0 {
                    return None;
                }
            }
        }
        Some(boat)
    }

    // The wake on the water, for a renderer that draws one (fangvk's Gpu::look_wake): its line in renderer units from the camera chunk's origin,
    // the oldest point first (x, z, the age and how strong, 0 to 1), behind the boat the player is in or the player who swims. Returns
    // half the beam of what leaves it.
    pub fn wake_line(&self, out: &mut Vec<[f32; 4]>) -> f32 {
        if let Some(s) = self.stage.as_ref().filter(|s| s.filming()) {
            return s.wake_line(self, out);
        }
        if self.boating() {
            return match &self.boats {
                Some(b) => b.wake_line(self.ox, self.oy, out),
                None => 0.0,
            };
        }
        if !self.char_mode || !self.ch.swimming {
            return 0.0;
        }
        let (fx, fy) = (-sin(self.ch.yaw), -cos(self.ch.yaw));
        let (x, z) = (((self.ch.x - self.ox) * 0.01) as f32, ((self.ch.y - self.oy) * 0.01) as f32);
        let pace = (self.ch.speed / 85.0).max(0.0).min(1.0);
        let strong = 0.35 + 0.45 * pace;
        for (along, age) in [(-0.25 - 0.9 * pace, 0.55), (-0.12, 0.05), (0.18, 0.0)] {
            out.push([x + fx * along, z + fy * along, age, strong]);
        }
        0.11
    }

    // F in a boat: once it is slow, the figure on the nearest dry or shallow ground within reach, else in the water beside it.
    fn leave_boat(&mut self) {
        // (in a shared world it is the server that says one is out of a boat, and no boat is left or laid here)
        if self.led.is_some() {
            return;
        }
        let mut out: Option<(f64, f64, f32)> = None;
        if let Some(b) = self.boats.as_mut() {
            out = b.leave(&mut self.world);
        }
        if let Some((x, y, yaw)) = out {
            self.put_figure(x, y, yaw);
        }
    }

    // The figure out of a boat, standing or swimming at (x, y), the boom camera behind it.
    pub(crate) fn put_figure(&mut self, x: f64, y: f64, yaw: f32) {
        self.world.stream((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, 1, 0);
        self.ch.place(x, y, yaw);
        // on to the ferry's deck one steps from the wheel, not from the water under it
        if let Some(z) = self.world.raft_surface(x, y, 1.0e9) {
            self.ch.z = z;
        }
        self.ch.ground(&self.world);
        self.boom = Boom::new(yaw);
        self.cam.x = x;
        self.cam.y = y;
        self.snap = true;
    }

    // As abandon_car: the player is out at once, the boat stays where it is.
    fn abandon_boat(&mut self) {
        if !self.boating() || self.led.is_some() {
            return;
        }
        if let Some(b) = self.boats.as_mut() {
            b.abandon(&mut self.world);
        }
        let (x, y, yaw) = (self.ch.x, self.ch.y, self.cam.yaw);
        self.put_figure(x, y, yaw);
    }

    // F in a car: the figure beside it, the boom camera behind, once the car is slow and there is room.
    fn leave_car(&mut self) {
        let mut out: Option<(f64, f64, f32)> = None;
        if let Some(c) = self.cars.as_mut() {
            out = c.leave(&mut self.world, self.flight.as_ref());
        }
        if let Some((x, y, yaw)) = out {
            self.ch.place(x, y, yaw);
            self.ch.ground(&self.world);
            self.boom = Boom::new(yaw);
            self.cam.x = x;
            self.cam.y = y;
            self.snap = true;
        }
    }

    // The world is about to change under the car (another seed or town layout): the player is out, the car stays behind.
    fn abandon_car(&mut self) {
        self.abandon_boat(); // whatever takes one out of a car takes one out of a boat
        self.abandon_bike(false); // (and off a bicycle)
        if let Some(c) = self.cars.as_mut() {
            if c.driving() {
                c.abandon(&mut self.world);
                self.snap = true;
            }
        }
    }

    // For a session recorded while towns were a choice, right after `new`: the grid towns it began with.
    pub fn start_grid_towns(&mut self) {
        self.world.set_organic(false);
        self.begin_again();
    }

    // And for one that chose the organic towns of that time, smaller than today's: where it did.
    pub fn start_small_towns(&mut self) {
        self.world.set_small_towns();
        self.begin_again();
    }

    fn begin_again(&mut self) {
        let idx = self.world.seed_idx;
        begin_seed(&mut self.world, &mut self.cam, &mut self.ch, &mut self.boom, idx);
        self.snap = true;
    }

    // G: the figure and the camera to the apron of the nearest airfield, beside the plane that stands there, facing it (nothing if there
    // is no airfield).
    pub fn go_to_airfield(&mut self) {
        let (px, py) = if self.char_mode { (self.ch.x, self.ch.y) } else { (self.cam.x, self.cam.y) };
        let af = match self.world.airfield_near(px, py) {
            Some(a) => a,
            None => return,
        };
        self.arrive_at(af, false);
    }

    // Where the player is (the figure, the car or the plane they are in, or the free-fly camera) and the heading of the view.
    pub fn at(&self) -> (f64, f64, f32) {
        if self.char_mode || self.aboard() || self.driving() || self.boating() || self.riding() {
            (self.ch.x, self.ch.y, self.cam.yaw)
        } else {
            (self.cam.x, self.cam.y, self.cam.yaw)
        }
    }

    // The boats are told where this world's player starts, if they do not know it.
    pub(crate) fn tell_boats(&mut self) {
        let of = (self.world.seed_idx, self.world.island, self.world.relief);
        if self.boats.is_some() && of != self.boats_for {
            self.boats_for = of;
            let start = self.start_place();
            if let Some(b) = self.boats.as_mut() {
                b.set_start(start);
            }
        }
    }

    // Where this seed starts.
    pub fn start_place(&self) -> (f64, f64) {
        if let Some(y) = &self.yard {
            return (y.x, y.y);
        }
        start_point(self.world.seed_idx, seed_name(self.world.seed_idx), self.world.relief, self.world.island)
    }

    // The towns around the player, nearest first: the distance and the middle of each, game units.
    pub fn towns_near(&self) -> Vec<(f64, f64, f64)> {
        let p = self.at();
        let region = 40.0 * 960.0; // roads.rs: a region of the lattice has one town at most
        let rx = (p.0 / region + 0.5).floor() as i32;
        let ry = (p.1 / region + 0.5).floor() as i32;
        let mut out: Vec<(f64, f64, f64)> = Vec::new();
        for ty in (ry - 3)..(ry + 4) {
            for tx in (rx - 3)..(rx + 4) {
                let t = town_at(&self.world.seed, tx, ty);
                if !t.ok {
                    continue;
                }
                let x = (t.cx as f64) * 960.0;
                let y = (t.cy as f64) * 960.0;
                let d = ((x - p.0) * (x - p.0) + (y - p.1) * (y - p.1)).sqrt();
                let mut k = out.len();
                while k > 0 && out[k - 1].0 > d {
                    k -= 1;
                }
                out.insert(k, (d, x, y));
            }
        }
        out
    }

    // The player is out of whatever they are in: the car stays where it is, and so does a plane that stands; one in the air goes back to
    // its parking spot.
    fn get_out(&mut self) {
        if let Some(s) = self.survival.as_mut() {
            s.moved_away();
        }
        self.dive = None;
        self.landed = None;
        if let Some(r) = self.survival.as_mut().and_then(|s| s.round.as_mut()) {
            r.aboard = false;
        }
        self.abandon_car();
        if !self.aboard() {
            return;
        }
        let mut home: Option<Airfield> = None;
        if let Some(f) = self.flight.as_mut() {
            if f.can_leave() {
                f.leave();
                return;
            }
            home = f.home;
        }
        if let Some(af) = home {
            self.arrive_at(af, true);
        } else if let Some(f) = self.flight.as_mut() {
            f.begin(self.ch.x, self.ch.y);
        }
    }

    // Puts the figure at a place of the world, or the nearest to it where it can stand (within 45 m), on foot. False, and nothing has
    // happened, if there is none.
    pub fn teleport(&mut self, x: f64, y: f64, yaw: f32) -> bool {
        if self.led.is_some() {
            return false;
        }
        self.world.stream((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, 2, 0);
        let mut spot: Option<(f64, f64)> = None;
        for ring in 0..31 {
            let n = if ring == 0 { 1 } else { 8 + 2 * ring };
            for k in 0..n {
                let a = 6.283185307179586 * (k as f64) / (n as f64);
                let px = x + 50.0 * (ring as f64) * (cos(a as f32) as f64);
                let py = y + 50.0 * (ring as f64) * (sin(a as f32) as f64);
                if self.can_stand(px, py) || (ring == 0 && self.can_swim(px, py)) {
                    spot = Some((px, py));
                    break;
                }
            }
            if spot.is_some() {
                break;
            }
        }
        let (px, py) = match spot {
            Some(p) => p,
            None => {
                // the ground where the player still is comes back
                self.world.stream(self.ccx, self.ccy, 1, 0);
                return false;
            }
        };
        self.get_out();
        self.world.stream((px / 1000.0).floor() as i32, (py / 1000.0).floor() as i32, 2, 0);
        self.char_mode = true;
        self.ch.place(px, py, yaw);
        self.ch.ground(&self.world);
        self.boom = Boom::new(yaw);
        self.cam.x = px;
        self.cam.y = py;
        self.cam.yaw = yaw;
        self.cam.pitch = -0.25;
        self.cam.alt = self.ch.z + 100.0;
        self.snap = true;
        self.fly_pitch = 0.0;
        true
    }

    // The console's `heli` and `plane`: both aircraft new on the nearest airfield, the figure beside the one asked for.
    pub fn select_aircraft(&mut self, rotor: bool) -> bool {
        let p = self.at();
        let af = match self.world.airfield_near(p.0, p.1) {
            Some(a) => a,
            None => return false,
        };
        self.get_out();
        if let Some(f) = self.flight.as_mut() {
            f.set_auto(flight::AUTO_OFF);
            if f.rotor != rotor {
                f.swap();
            }
            f.placed = false; // so that the other one is put back too
        } else {
            return false;
        }
        self.char_mode = true;
        self.arrive_at(af, true);
        true
    }

    pub fn in_helicopter(&self) -> bool {
        match &self.flight {
            Some(f) => f.aboard && f.rotor,
            None => false,
        }
    }

    // To the nearest airfield, beside the plane (key G goes there on foot only, and the plane may be at another one). False if there is none.
    pub fn teleport_airfield(&mut self) -> bool {
        let p = self.at();
        let af = match self.world.airfield_near(p.0, p.1) {
            Some(a) => a,
            None => return false,
        };
        self.get_out();
        self.char_mode = true;
        // the world has one plane: it comes along to another airfield, and a wreck is replaced
        let mut fresh = true;
        if let Some(f) = &self.flight {
            if let Some(h) = f.home {
                fresh = !f.placed || f.crashed() || h.cx != af.cx || h.cy != af.cy;
            }
        }
        self.arrive_at(af, fresh);
        true
    }

    // Into the bunker, under its lamp `n` (bunker::lamps), looking at the lamp of the ladder; at that one, along the room.
    pub fn teleport_bunker(&mut self, n: usize) -> bool {
        let (d, lamps) = (self.world.deep, crate::bunker::lamps());
        let d = match d {
            Some(d) if n < lamps.len() => d,
            _ => return false,
        };
        let start = d.before();
        if !self.teleport(start.0, start.1, start.2) {
            return false;
        }
        let (p, entry) = (d.lamp(&lamps[n]), d.lamp(&lamps[0]));
        let yaw = if n == 0 { start.2 } else { atan2((p[0] - entry[0]) as f32, (p[1] - entry[1]) as f32) };
        self.ch.place(p[0], p[1], yaw);
        self.ch.z = p[2] - crate::bunker::LAMP_UP + 6.0;
        self.boom = Boom::new(yaw);
        true
    }

    // Beside the nearest parked car, here or in the nearest town, so that F gets in. False: there is none (or no cars at all).
    pub fn teleport_car(&mut self) -> bool {
        if self.cars.is_none() {
            return false;
        }
        let p = self.at();
        let mut door = Cars::nearest_door(&mut self.world, p.0, p.1, 6);
        if door.is_none() {
            let towns = self.towns_near();
            if !towns.is_empty() {
                door = Cars::nearest_door(&mut self.world, towns[0].1, towns[0].2, 8);
            }
        }
        match door {
            Some(d) => self.teleport(d.0, d.1, d.2),
            None => false,
        }
    }

    // Beside the nearest boat that lies at a shore, looking at it.
    pub fn teleport_boat(&mut self) -> bool {
        let p = self.at();
        let places = match &mut self.boats {
            Some(b) => b.bows(&mut self.world, p.0, p.1),
            None => return false,
        };
        places.iter().any(|b| self.teleport(b.0, b.1, b.2))
    }

    // In the water beside the nearest ferry whose place is known, looking at her, where F gets aboard.
    pub fn teleport_ferry(&mut self) -> bool {
        let p = self.at();
        let mut best: Option<(f64, Boat)> = None;
        for b in self.boats.as_ref().map(|b| b.lying()).unwrap_or(Vec::new()) {
            let d = (b.x - p.0) * (b.x - p.0) + (b.y - p.1) * (b.y - p.1);
            if b.kind == FERRY && best.map_or(true, |o| d < o.0) {
                best = Some((d, b));
            }
        }
        let b = match best {
            Some(b) => b.1,
            None => return false,
        };
        // (can_swim asks the ground that is loaded)
        self.world.stream((b.x / 1000.0).floor() as i32, (b.y / 1000.0).floor() as i32, 2, 0);
        let off = hull(FERRY).half as f64 + 40.0;
        for side in [1.0, -1.0] {
            let (x, y) = hull_point(b.x, b.y, b.angle, 0.0, side * off);
            if self.can_swim(x, y) && self.teleport(x, y, atan2((x - b.x) as f32, (y - b.y) as f32)) {
                return true;
            }
        }
        // the ground where the player still is comes back
        self.world.stream(self.ccx, self.ccy, 1, 0);
        false
    }

    // With the sea on: is there open water deep enough to swim in at a place? teleport() goes there if that is where it was asked to.
    pub fn can_swim(&mut self, x: f64, y: f64) -> bool {
        if !self.world.sea || self.world.water_over(x, y) <= SWIM_IN {
            return false;
        }
        let z = self.world.water(x, y) - SWIM_DEPTH;
        let mut px = x;
        let mut py = y;
        !self.world.collide_solid(&mut px, &mut py, BODY_RADIUS, z, &mut self.obs_scratch)
    }

    // Is there dry ground at a place, with nothing on it within a step? (The chunks around it have to exist.)
    pub fn can_stand(&mut self, x: f64, y: f64) -> bool {
        let z = self.world.footing(x, y);
        if z < self.world.water(x, y) {
            return false;
        }
        let mut px = x;
        let mut py = y;
        if self.world.collide_circle(&mut px, &mut py, BODY_RADIUS + 20.0, z, &mut self.obs_scratch) {
            return false;
        }
        match &self.flight {
            Some(f) => !f.push_walker(&mut px, &mut py, BODY_RADIUS + 20.0),
            None => true,
        }
    }

    // Starts on foot beside the plane of the nearest airfield (worldvk's FANG_VK_AT_PLANE): what G does, as the figure, so that F boards.
    pub fn start_at_plane(&mut self) {
        self.go_to_airfield();
        self.char_mode = true;
        self.snap = true;
    }

    // Puts the free-fly camera at a point of the world, `alt` game units up, facing a compass heading in degrees (0 north, 90 east) with the
    // free-fly height limit raised to `alt` if that is higher (FANG_VK_START in worldvk: to look at a place without flying there). The
    // figure stands below it. `pitch` is the angle of the view above the horizon in degrees.
    pub fn put_camera(&mut self, x: f64, y: f64, alt: f64, heading: f64, pitch: f64) {
        let ccx = (x / 1000.0).floor() as i32;
        let ccy = (y / 1000.0).floor() as i32;
        self.world.stream(ccx, ccy, 3, 0);
        self.dive = None;
        self.landed = None;
        let yaw = (-heading * 0.017453292519943295) as f32;
        self.ch.place(x, y, yaw);
        self.ch.ground(&self.world);
        self.boom = Boom::new(yaw);
        self.cam.x = x;
        self.cam.y = y;
        self.cam.yaw = yaw;
        let ground = self.world.surface(x, y).max(self.world.water(x, y));
        let above = ((alt - ground) / 4000.0).max(0.0).min(1.0);
        let level = (pitch * 0.017453292519943295) as f32;
        self.cam.alt = alt;
        self.alt_cap = self.alt_cap.max(alt);
        self.char_mode = false;
        self.snap = true;
        self.fly_pitch = level + 0.06 + 0.5 * (above as f32); // what makes the automatic pitch come to `level`
        self.cam.pitch = level;
        if let Some(f) = self.flight.as_mut() {
            f.begin(x, y);
        }
    }

    // The figure and the camera beside the plane's parking spot of an airfield; with `fresh` a new plane is put on the spot first (after a
    // crash). The plane is placed here if this is its airfield and it has not been placed yet.
    pub(crate) fn arrive_at(&mut self, af: Airfield, fresh: bool) {
        let p = af.park_pos();
        let mut rotor = false;
        let ccx = (p.0 / 1000.0).floor() as i32;
        let ccy = (p.1 / 1000.0).floor() as i32;
        self.world.stream(ccx, ccy, 2, 0);
        if let Some(f) = self.flight.as_mut() {
            if fresh {
                f.park_fresh(&self.world, &af);
            } else {
                f.try_place(&mut self.world);
                f.choose_parked(&af);
            }
            rotor = f.rotor;
        }
        let (ax, ay, yaw) = Flight::arrival_at(&af, rotor);
        self.ch.place(ax, ay, yaw);
        self.ch.ground(&self.world);
        self.boom = Boom::new(yaw);
        self.cam.x = ax;
        self.cam.y = ay;
        self.cam.yaw = yaw;
        self.cam.pitch = -0.25;
        self.cam.alt = af.alt + 400.0;
        self.snap = true;
        self.fly_pitch = 0.0;
    }

    // Is the player in the plane?
    pub fn aboard(&self) -> bool {
        match &self.flight {
            Some(f) => f.aboard,
            None => false,
        }
    }

    // The camera's field of view, radians: Camera::new()'s own but down a gun's sights, and wider on a bicycle that goes fast.
    pub fn fov(&self) -> f32 {
        if let Some((s, l)) = self.stage.as_ref().and_then(|s| s.lens.map(|l| (s, l))) {
            return l.fov_y(s.aspect);
        }
        let still = match &self.survival {
            Some(s) => s.sights.fov(self.boom.sights),
            None => Camera::new().fov_y,
        };
        still * self.bikes.as_ref().map_or(1.0, |b| b.wider()) + if self.boom.sights <= 0.0 { self.sprint_fov } else { 0.0 }
    }

    // How many times nearer things look than to the bare eye: 1, and more through a scope.
    pub fn nearer(&self) -> f64 {
        (tan(Camera::new().fov_y * 0.5) / tan(self.fov() * 0.5)).max(1.0) as f64
    }

    // How much slower the view turns for being narrower (1 but down sights).
    fn zoomed(&self) -> f32 {
        if self.boom.sights <= 0.0 {
            return 1.0;
        }
        tan(self.fov() * 0.5) / tan(Camera::new().fov_y * 0.5)
    }

    // The figure is drawn unless it is in the plane or a car, or the camera is in it (indoors, or flying freely where it was left).
    pub fn character_visible(&self) -> bool {
        if self.squad.is_some() || self.stage.as_ref().map_or(false, |s| !s.played()) {
            return false;
        }
        if self.aboard() || self.driving() || !self.placed() || self.carried().is_some() {
            return false;
        }
        if self.boating() || self.riding() {
            return true; // one sits in it, or on it
        }
        if self.char_mode {
            return !self.boom.close && !self.survival.as_ref().map(|s| s.hide.is_some()).unwrap_or(false);
        }
        let dx = self.cam.x - self.ch.x;
        let dy = self.cam.y - self.ch.y;
        let up = self.cam.alt - self.world.base(self.ch.x, self.ch.y).0;
        dx * dx + dy * dy > 30.0 * 30.0 || up < -10.0 || up > 110.0
    }

    // Is a plane within reach of the figure's F?
    pub fn plane_in_reach(&self) -> bool {
        match &self.flight {
            Some(f) => self.char_mode && !self.aloft_or_carried() && !self.ch.swimming && !self.boating() && !self.riding() && !self.aloft() && f.in_reach(self.ch.x, self.ch.y),
            None => false,
        }
    }

    // The An-2 and the helicopter as the renderers draw them this frame (those that are there to be seen). Call after update().
    pub fn plane_views(&self) -> Vec<PlaneView> {
        let mut out: Vec<PlaneView> = Vec::new();
        if let Some(f) = &self.flight {
            let cam = (self.cam.x, self.cam.y, self.cam.alt);
            if let Some(v) = f.view(&self.world, self.ox, self.oy, cam, self.reach) {
                out.push(v);
            }
            if let Some(v) = f.view_other(&self.world, self.ox, self.oy, cam, self.reach) {
                out.push(v);
            }
            f.other_views(self.ox, self.oy, cam, self.standing_reach(), &mut out);
        }
        self.carrier_view(&mut out);
        out
    }

    // FANG_AUTOPILOT: "takeoff" or "circuit" (anything else: off). The first frame goes to the airfield, boards and flies by itself.
    pub fn set_autopilot(&mut self, mode: &str) {
        let m = if mode == "takeoff" {
            flight::AUTO_TAKEOFF
        } else if mode == "circuit" {
            flight::AUTO_CIRCUIT
        } else {
            flight::AUTO_OFF
        };
        if let Some(f) = self.flight.as_mut() {
            f.set_auto(m);
        }
    }

    // FANG_TRAFFIC: n other aeroplanes in the sky (0: none).
    pub fn set_traffic(&mut self, n: usize) {
        self.traffic = if n > 0 { Some(Traffic::new(n)) } else { None };
    }

    // The other aeroplanes to draw this frame, out to `range` game units from the camera. Call after update().
    pub fn traffic_views(&self, range: f64) -> Vec<TrafficView> {
        match &self.traffic {
            Some(t) => t.views(self.ox, self.oy, (self.cam.x, self.cam.y, self.cam.alt), self.cam_orient.rotate(Vec3::new(0.0, 0.0, -1.0)), range),
            None => Vec::new(),
        }
    }

    // The other aeroplanes' step: after the player's plane has moved and the camera is placed.
    fn update_traffic(&mut self, dt: f32) {
        let mut home = None;
        let mut player = PlayerAt { x: self.ch.x / GU, y: self.ch.y / GU, aboard: false };
        if let Some(f) = &self.flight {
            home = f.home;
            player.aboard = f.aboard;
        }
        if let Some(t) = self.traffic.as_mut() {
            t.update(&mut self.world, home, player, dt);
        }
    }

    // FANG_FLIGHT_CAM: "chase", "cockpit" or "flyby".
    pub fn set_flight_camera(&mut self, name: &str) {
        if let Some(f) = self.flight.as_mut() {
            f.cam_kind = if name == "cockpit" {
                CameraKind::Cockpit
            } else if name == "flyby" {
                CameraKind::FlyBy
            } else {
                CameraKind::Chase
            };
        }
    }

    // G: the airfield (aboard it does nothing; after a crash it puts a fresh plane on the spot).
    fn press_gear(&mut self) {
        if self.driving() || self.boating() || self.riding() || self.dive.is_some() {
            return;
        }
        if self.aboard() {
            if self.crashed_aboard() {
                self.reset_plane();
            }
            return;
        }
        self.go_to_airfield();
    }

    fn crashed_aboard(&self) -> bool {
        match &self.flight {
            Some(f) => f.aboard && f.plane.crashed(),
            None => false,
        }
    }

    // A fresh plane on the parking spot of its airfield, the figure beside it.
    fn reset_plane(&mut self) {
        let home = match &self.flight {
            Some(f) => f.home,
            None => None,
        };
        if let Some(af) = home {
            self.arrive_at(af, true);
        }
    }

    // F: board a plane within reach; aboard, leave it (on the ground, nearly stopped) or, after a crash, start with a fresh one.
    fn press_board(&mut self) {
        if self.led.is_some() {
            self.press_ride(); // (the server is asked: shared.rs)
            return;
        }
        if self.aloft_or_carried() {
            return;
        }
        if self.aboard() {
            if self.crashed_aboard() {
                self.reset_plane();
                return;
            }
            let mut out: Option<(f64, f64, f32)> = None;
            if let Some(f) = self.flight.as_mut() {
                if f.can_leave() {
                    out = Some(f.leave());
                }
            }
            if let Some((x, y, yaw)) = out {
                self.world.stream((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, 1, 0);
                self.ch.place(x, y, yaw);
                self.ch.ground(&self.world);
                self.boom = Boom::new(yaw);
                self.cam.x = x;
                self.cam.y = y;
                self.snap = true;
            }
            return;
        }
        if self.driving() {
            self.leave_car();
            return;
        }
        if self.riding() {
            self.leave_bike();
            return;
        }
        if self.boating() {
            self.leave_boat();
            return;
        }
        if self.survival.as_ref().map(|s| s.tucked()).unwrap_or(false) {
            return;
        }
        if self.bikes.as_ref().map_or(false, |b| b.down > 0.0) {
            return; // came off a bicycle and is not on their feet yet
        }
        if let Some((_d, group, k)) = self.bike_in_reach() {
            if let Some(b) = self.bikes.as_mut() {
                b.board(&mut self.world, group, k, self.boom.yaw, (self.cam.x, self.cam.y, self.cam.alt));
            }
            return;
        }
        if let Some((_d, i)) = self.boat_in_reach() {
            if let Some(b) = self.boats.as_mut() {
                b.board(&mut self.world, i, self.boom.yaw, (self.cam.x, self.cam.y, self.cam.alt));
            }
            return;
        }
        if let Some((_d, group, k)) = self.car_in_reach() {
            if let Some(c) = self.cars.as_mut() {
                c.board(&mut self.world, group, k, self.boom.yaw, (self.cam.x, self.cam.y, self.cam.alt));
            }
            return;
        }
        if self.plane_in_reach() {
            if let Some(f) = self.flight.as_mut() {
                if f.other_nearer(self.ch.x, self.ch.y) {
                    f.swap();
                }
                f.board();
            }
        }
    }

    // Out in the air: the figure at a place (game units, the feet) with a speed (m/s east, south and up), facing `yaw`, and the camera
    // behind it. This is what jumping out of an aircraft does; checks call it too.
    pub fn start_dive(&mut self, at: [f64; 3], vel: [f64; 3], yaw: f32) {
        if let Some(r) = self.survival.as_mut().and_then(|s| s.round.as_mut()) {
            r.aboard = false;
        }
        self.world.stream((at[0] / 1000.0).floor() as i32, (at[1] / 1000.0).floor() as i32, 1, 0);
        self.ch.place(at[0], at[1], yaw);
        self.ch.z = at[2];
        self.ch.swimming = false;
        self.char_mode = true;
        self.boom = Boom::new(yaw);
        self.cam.x = at[0];
        self.cam.y = at[1];
        self.snap = true;
        self.landed = None;
        self.chute_hue = skypose::hue_of(at);
        self.dive = Some(Diving::new(Dive::new(at[0], at[1], at[2], vel, yaw)));
    }

    // FANG_DIVE=n and the console's `jump n`: out in the air n metres over where one stands (or the camera is), with no speed. Says
    // whether it could: not aboard, not at the wheel, and not below 10 m.
    pub fn jump_from(&mut self, metres: f64) -> bool {
        if metres < 10.0 || self.aboard() || self.driving() || self.boating() || self.riding() || self.dive.is_some() {
            return false;
        }
        let (x, y, yaw) = self.at();
        self.world.stream((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, 3, 0);
        let ground = self.world.footing(x, y).max(self.world.water(x, y));
        self.start_dive([x, y, ground + metres.min(4000.0) * GU], [0.0; 3], yaw);
        true
    }

    // One frame of a dive: the mouse looks, the keys pull, the figure falls and the boom camera follows it. Returns the speed over the
    // ground, game units a second.
    fn dive_frame(&mut self, input: &Input) -> f32 {
        let dt = input.dt;
        let mut d = match self.dive {
            Some(d) => d,
            None => return 0.0,
        };
        let (dx, dy) = (input.mouse_dx(), input.mouse_dy());
        if dx != 0 || dy != 0 {
            let (dyaw, dtilt) = (-(dx as f32) * self.mouse_sens, (dy as f32) * self.mouse_sens);
            if input.alt() {
                self.boom.free_look(dyaw, dtilt);
            } else {
                self.boom.look(dyaw, dtilt);
            }
        }
        if !input.alt() {
            self.boom.free_return(dt);
        }
        let way = |a: bool, b: bool| -> i8 { (if a { 1 } else { 0 }) - (if b { 1 } else { 0 }) };
        let pull = Pull {
            ahead: way(input.up(), input.down()),
            aside: way(input.right() || input.key_d() || input.strafe_right(), input.left() || input.key_a() || input.strafe_left()),
            yaw: self.boom.yaw,
            pitch: -self.boom.tilt,
            open: input.fire() && !self.prev_fire,
            // it opens by itself where the mode has mercy, and outside survival
            // (and in a round, which is not to be over before it has begun)
            auto: self.survival.is_none() || self.mode.mercy || self.mode.round,
        };
        self.world.stream((d.now.x / 1000.0).floor() as i32, (d.now.y / 1000.0).floor() as i32, 1, 0);
        let yaw = d.now.yaw;
        let end = d.advance(&self.world, &pull, dt);
        if d.now.state != skydive::FALLS {
            // the camera turns with the canopy
            self.boom.yaw = wrap_angle(self.boom.yaw + wrap_angle(d.now.yaw - yaw));
        }
        let (at, facing) = d.shown();
        self.ch.x = at[0];
        self.ch.y = at[1];
        self.ch.z = at[2];
        self.ch.yaw = facing;
        self.ch.speed = 0.0;
        let speed = (d.now.speed_ahead() * GU) as f32;
        match end {
            Some(l) => self.touch_down(l),
            None => {
                self.ch.falling = Some(self.falling(&d));
                self.dive = Some(d);
            }
        }
        self.boom.air_to = self.dive_camera();
        self.ch.animate(dt);
        let v = self.boom.update(&self.world, &self.ch, 0.0, false, dt, self.snap, &mut self.obs_scratch);
        self.cam.x = v.x;
        self.cam.y = v.y;
        self.cam.alt = v.alt;
        self.cam.yaw = v.yaw;
        self.cam.pitch = v.pitch;
        speed
    }

    // Down: the ordinary figure stands (or swims) where the dive ended, and in survival a hard landing hurts as a fall does.
    fn touch_down(&mut self, l: Landed) {
        self.dive = None;
        self.landed = Some((l, 0.0));
        self.world.stream((l.x / 1000.0).floor() as i32, (l.y / 1000.0).floor() as i32, 1, 0);
        self.ch.place(l.x, l.y, l.yaw);
        self.ch.z = l.z;
        self.ch.road = self.world.base(l.x, l.y).1;
        // a closed house's roof is no floor to who walks: one is perched on it until one walks off
        self.ch.perched = l.on == skydive::ROOF && self.world.stand(l.x, l.y, l.z) < l.z - STEP_UP;
        self.ch.ground(&self.world);
        self.boom.air_to = 0.0;
        if l.speed > 3.5 {
            // the knees give, and come up again (motion.rs, where the figure is lively)
            self.ch.motion.stumble(((l.speed - 3.5) * 0.08) as f32);
        }
        const HARMLESS: f64 = 5.5; // m/s
        if l.speed > HARMLESS {
            if let Some(s) = self.survival.as_mut() {
                // as a fall from the height that gives that speed (survive_build.rs, `land`)
                s.fell(l.speed * l.speed / (2.0 * 9.81) * GU);
            }
        }
    }

    // The first frame of a scripted flight: to the airfield, into the plane.
    fn auto_start(&mut self) {
        let go = match &self.flight {
            Some(f) => f.auto.mode != flight::AUTO_OFF && !f.auto.started,
            None => false,
        };
        if !go {
            return;
        }
        if let Some(f) = self.flight.as_mut() {
            f.auto.started = true;
        }
        self.go_to_airfield();
        if let Some(f) = self.flight.as_mut() {
            if f.placed {
                if f.rotor {
                    f.swap(); // the scripted pilot flies the An-2
                }
                if let Some(af) = f.home {
                    f.auto_setup(&af);
                    f.board();
                }
            }
        }
    }

    // One frame of input: moves the figure and the camera, streams chunks, and sets the camera pose and the view distance.
    pub fn update(&mut self, input: &Input) {
        let left = self.stage_before(input);
        let left = if self.rush.is_some() { self.rush_keys(&left) } else { left };
        let left = if self.airlift.is_some() { self.airlift_keys(&left) } else { left };
        let left = if self.squad.is_some() { self.squad_keys(&left) } else { left };
        self.update_own(&left);
        self.stage_after();
        self.squad_after();
        self.stage_says();
    }

    fn update_own(&mut self, input: &Input) {
        let dt = input.dt;
        let dtd = dt as f64;
        self.seconds += dtd;
        self.world.logs_step(dtd);
        self.world.ruins_step(dtd);
        while let Some(s) = self.world.crack_over() {
            let (x, y, _heading) = self.at();
            self.world.raze(&s, (x, y));
        }
        // on a house that is on its way down the floor goes from under one: one falls onto what is left of it
        let falling = self.world.ruins.any() && self.world.ruins.list.iter().any(|r| !r.lies() && r.over(self.ch.x, self.ch.y, 10.0));
        self.rubbled = falling || (self.rubbled && self.ch.drop > 0.0);
        let survival = self.survival.is_some() || self.led.is_some(); // no other worlds, aeroplanes and flying cameras there
        let mut again = false; // Enter after death, in survival
        if let Some(s) = &self.survival {
            // (and after a round that was won: royale.rs)
            again = (s.dead || self.airlift.as_ref().map_or(false, |a| a.over) || s.round.as_ref().map_or(false, |r| r.won())) && input.restart() && !self.prev_restart;
        }
        if again {
            self.restart_survival();
        }
        if input.restart() && !self.prev_restart && !survival {
            let next = (self.world.seed_idx + 1) % SEEDS.len();
            self.abandon_car();
            begin_seed(&mut self.world, &mut self.cam, &mut self.ch, &mut self.boom, next);
            self.dive = None;
            self.landed = None;
            self.snap = true;
            self.onslaught.stop(); // the zombies belong to the old world
            // aboard, the plane is left behind first: the new seed has its own plane, at its own airfield
            if let Some(f) = self.flight.as_mut() {
                f.begin(self.cam.x, self.cam.y);
            }
            if let Some(t) = self.traffic.as_mut() {
                t.reset();
            }
        }
        self.prev_restart = input.restart();
        if let Some(f) = self.flight.as_mut() {
            if !f.placed {
                f.try_place(&mut self.world);
            }
        }
        self.auto_start();
        if input.key_g() && !self.prev_gear && !survival {
            self.press_gear();
        }
        self.prev_gear = input.key_g();
        let dead = match &self.survival {
            Some(s) => s.dead,
            None => false,
        };
        if let Some(high) = self.dive_at_start.take() {
            self.jump_from(high);
        }
        let pressed_board = input.key_f() && !self.prev_board;
        if pressed_board && !dead {
            self.press_board();
        }
        self.prev_board = input.key_f();
        // F held in the air: out of the door
        if self.aboard() && self.led.is_none() && !dead {
            let out = match self.flight.as_mut() {
                Some(f) => f.hold_jump(input.key_f(), pressed_board, dt),
                None => None,
            };
            if let Some(l) = out {
                self.start_dive(l.at, l.vel, l.yaw);
                self.prev_fire = input.fire();
            }
        }
        if let Some(l) = self.landed.as_mut() {
            l.1 += dt;
        }
        let mut flying = self.aboard();
        let mut driving = self.driving();
        let mut boating = self.boating();
        let mut riding = self.riding();
        if flying || driving || boating || self.dive.is_some() {
            // put into something else by the console: nobody gets up later from a fall before it
            if let Some(b) = self.bikes.as_mut() {
                b.down = 0.0;
            }
        }
        if !boating && self.ch.seated() && self.led.is_none() {
            // another world (another island, rivers or town layout) took the boat away from under him
            let (x, y, yaw) = (self.ch.x, self.ch.y, self.cam.yaw);
            self.put_figure(x, y, yaw);
        }
        if input.camera() && !self.prev_camera && !flying && !driving && !boating && !riding && !survival && self.dive.is_none() {
            self.char_mode = !self.char_mode;
            self.snap = true;
            self.fly_pitch = 0.0;
            if !self.char_mode {
                // free-fly starts where the boom camera was; the figure stays where it stands
                self.cam.alt = self.cam.alt.max(0.0);
            }
        }
        let sneak_key = input.camera() && !self.prev_camera;
        self.prev_camera = input.camera();
        // view distance: [ and ] change how many chunks are streamed and drawn, and the fog and far plane with them
        if input.more() && !self.prev_more && self.world.radius < self.world.rmax {
            self.world.radius += 1;
        }
        if input.less() && !self.prev_less && self.world.radius > world::R_MIN {
            self.world.radius -= 1;
        }
        self.prev_more = input.more();
        self.prev_less = input.less();
        self.reach = (self.world.radius * 10) as f32;

        // the dead neither drive nor fly on
        let mut hands = *input;
        if dead {
            hands.keys = 0;
            hands.buttons = 0;
        }
        let mut ground = 0.0;
        let speed_now: f32;
        let mouse_dx = input.mouse_dx();
        let mouse_dy = input.mouse_dy();
        if self.led.is_some() {
            // (before all the others: in a shared world the server's step has every frame, also aboard)
            speed_now = self.walk_shared(input, sneak_key);
            // (one may have got in or out in this frame: the camera below is for what is so now)
            flying = self.aboard();
            driving = self.driving();
            riding = self.riding();
            boating = self.boating();
            ground = self.ch.z;
        } else if self.carried().is_some() {
            speed_now = self.carried_frame(&hands, pressed_board || hands.fire() && !self.prev_fire);
            ground = self.ch.z;
        } else if flying {
            // the plane flies, the figure goes with it, and the camera is the plane's
            if let Some(f) = self.flight.as_mut() {
                f.step_aboard(&mut self.world, &hands, self.mouse_sens / MOUSE_SENS);
                let (px, py, pz) = f.pos_game();
                self.ch.x = px;
                self.ch.y = py;
                self.ch.z = pz;
                self.ch.speed = 0.0;
                let (ex, ey, ez) = f.eye_game();
                self.cam.x = ex;
                self.cam.y = ey;
                self.cam.alt = ez;
                speed_now = (((f.plane.vel.x * f.plane.vel.x + f.plane.vel.z * f.plane.vel.z) as f64).sqrt() * GU) as f32;
            } else {
                speed_now = 0.0;
            }
        } else if driving {
            // the car drives, the figure goes with it, and the camera is the car's (finished after the streaming)
            let offline_snow = if self.led.is_none() { self.skies.as_ref().map_or(0.0, |k| k.cover) } else { 0.0 };
            if let Some(c) = self.cars.as_mut() {
                c.snow = offline_snow;
                c.step(&mut self.world, self.flight.as_ref(), &hands, self.mouse_sens);
            }
            let mut speed = 0.0;
            if let Some(c) = &self.cars {
                if let Some(d) = c.driven {
                    self.ch.x = d.state.x;
                    self.ch.y = d.state.y;
                    self.ch.z = d.z;
                    speed = d.state.speed;
                }
            }
            self.ch.speed = 0.0;
            self.cam.x = self.ch.x;
            self.cam.y = self.ch.y;
            speed_now = speed.abs() as f32;
            ground = self.ch.z;
        } else if boating {
            // the boat goes, the figure sits in it, and the camera is the boat's (finished after the streaming)
            let dead_hands = dead;
            let mut speed = 0.0;
            if let Some(b) = self.boats.as_mut() {
                b.step(&mut self.world, &hands, self.mouse_sens, self.seconds);
                if let Some(d) = &b.driven {
                    self.ch.x = d.state.x;
                    self.ch.y = d.state.y;
                    self.ch.z = boats::level_at(&self.world, d.kind, d.state.x, d.state.y, d.state.angle);
                    self.ch.yaw = atan2(-(cos(d.state.angle as f32)), -(sin(d.state.angle as f32)));
                    speed = d.state.speed();
                }
                if let Some(s) = b.seated(dead_hands) {
                    self.ch.sit(s, dt);
                }
            }
            self.cam.x = self.ch.x;
            self.cam.y = self.ch.y;
            speed_now = speed as f32;
            ground = self.ch.z;
        } else if riding {
            // the bicycle goes by its fixed steps, the figure rides it, and the camera follows (finished after the streaming)
            let breath = self.survival.as_ref().map_or(true, |s| s.needs.can_sprint());
            let mut keys = hands;
            if self.survival.as_ref().map_or(false, |s| s.ui_open()) {
                keys.keys = 0; // (the arrows are the window's: it rolls)
            }
            let mut fell = 0.0;
            if let Some(b) = self.bikes.as_mut() {
                b.ride(&mut self.world, self.flight.as_ref(), &keys, breath);
                b.chase(&hands, self.mouse_sens);
                fell = b.fell();
                if let Some(p) = b.pedals() {
                    self.ch.ride(p, dt);
                }
            }
            self.cam.x = self.ch.x;
            self.cam.y = self.ch.y;
            speed_now = self.bikes.as_ref().and_then(|b| b.ridden).map_or(0.0, |r| r.state.speed.abs()) as f32;
            ground = self.ch.z;
            if fell > 0.0 {
                // off it, on one's feet a moment later
                self.thrown = fell;
                if let Some(b) = self.bikes.as_mut() {
                    b.spill();
                }
            }
            if fell > 0.0 || dead {
                self.abandon_bike(true);
                if fell > 0.0 && !dead {
                    self.ch.rising = Some(0.0); // seen going down (bikepose.rs); placing the figure cleared it
                }
            }
        } else if self.dive.is_some() {
            speed_now = self.dive_frame(&hands);
            ground = self.ch.z;
        } else if self.char_mode {
            // what the keys do on foot: survival changes some of them
            let mut gait = match &self.survival {
                Some(s) => s.gait(input),
                None => Gait::plain(input),
            };
            // one who came off a bicycle gets up first
            if let Some(b) = self.bikes.as_mut() {
                if b.down > 0.0 {
                    b.down -= dt;
                    gait.halt = true;
                    gait.sneak = true;
                    gait.face_camera = false;
                }
                // how far the getting up has come, for the picture alone
                self.ch.rising = if b.down > 0.0 && !dead { Some(1.0 - b.down / bikes::DOWN) } else { None };
            }
            // Freelook: not while survival aims or strikes. Its shots follow the camera (survive.rs, `aim`), so the camera is
            // back behind the figure at once then.
            let sighted = self.survival.as_ref().map(|s| s.sights.up).unwrap_or(false);
            let armed = self.survival.is_some() && (input.buttons & (BUTTON_LEFT | BUTTON_RIGHT) != 0 || sighted);
            if armed {
                self.boom.free_yaw = 0.0;
                self.boom.free_tilt = 0.0;
            }
            let free = input.alt() && !armed;
            // the mouse turns and tilts the camera first, so that this frame's run direction follows it (dx right = turn right)
            if (mouse_dx != 0 || mouse_dy != 0) && gait.look {
                let sens = self.mouse_sens * self.zoomed();
                let (dyaw, dtilt) = (-(mouse_dx as f32) * sens, (mouse_dy as f32) * sens);
                if free {
                    self.boom.free_look(dyaw, dtilt);
                } else {
                    self.boom.look(dyaw, dtilt);
                }
            }
            if !free {
                self.boom.free_return(dt);
            }
            // controls: the move direction is relative to the camera; going sideways or back the figure keeps facing where it looks
            let mut fwd = 0.0f32;
            if input.up() {
                fwd += 1.0;
            }
            if input.down() {
                fwd -= 1.0;
            }
            let mut strafe = 0.0f32;
            if (input.strafe_right() && gait.strafe_keys) || input.key_d() {
                strafe += 1.0;
            }
            if (input.strafe_left() && gait.strafe_keys) || input.key_a() {
                strafe -= 1.0;
            }
            let mut turn = 0.0f32;
            if input.left() && !input.key_a() {
                turn += 1.0;
            }
            if input.right() && !input.key_d() {
                turn -= 1.0;
            }
            // the camera's forward and right in the world's (x, y) plane
            let fx = -sin(self.boom.yaw);
            let fy = -cos(self.boom.yaw);
            let rx = cos(self.boom.yaw);
            let ry = -sin(self.boom.yaw);
            let mut dx = fx * fwd + rx * strafe;
            let mut dy = fy * fwd + ry * strafe;
            let len = (dx * dx + dy * dy).sqrt();
            if self.ch.rising.is_some() {
                fwd = 0.0; // (nor up a ladder)
            }
            let mut dir = None;
            if len > 0.001 {
                dx /= len;
                dy /= len;
                dir = Some((dx, dy));
            }
            // (in Onslaught it faces whom the gun goes for)
            let faced = self.survival.as_ref().and_then(|s| s.rush_yaw());
            let mut face = if faced.is_some() { faced } else if strafe != 0.0 || fwd < 0.0 || gait.face_camera { Some(self.boom.yaw) } else { None };
            // the ground under the figure has to exist before it moves on
            let hx = (self.ch.x / 1000.0).floor() as i32;
            let hy = (self.ch.y / 1000.0).floor() as i32;
            self.world.stream(hx, hy, 1, 0);
            let ox = self.ch.x;
            let oy = self.ch.y;
            // standing in a house that has no rooms yet (walk-in houses): held until they are built
            let hidden = self.survival.as_ref().and_then(|s| s.hide);
            let held = self.world.shut_in(self.ch.x, self.ch.y, self.ch.z) || hidden.is_some();
            if held {
                self.ch.speed = 0.0;
                dir = None;
            }
            if gait.halt {
                dir = None;
                face = None;
            }
            if dead {
                self.ch.let_go();
            }
            let space_pressed = input.fire() && !self.prev_fire;
            let can_space = self.survival.is_some()
                && !gait.halt
                && !held
                && !dead
                && !self.ch.climbing
                && !self.ch.swimming
                && self.ch.rising.is_none()
                && self.ch.prone <= 0.0
                && !self.pointer.console
                && !self.survival.as_ref().map_or(false, |s| s.lying || s.hide.is_some() || s.leap.is_some() || s.building.on || s.ui_open());
            if space_pressed && can_space {
                let win_leap = self.survival.as_ref().and_then(|s| s.leap_at);
                if let Some(l) = win_leap {
                    if let Some(s) = self.survival.as_mut() {
                        s.launch_window_leap(&mut self.ch, l);
                    }
                } else {
                    self.ch.queue_jump();
                }
            }
            self.ch.vault.prompt = None;
            if can_space
                && !self.ch.airborne()
                && !self.ch.vaulting()
                && self.ch.drop == 0.0
                && self.survival.as_ref().map_or(false, |s| s.leap_at.is_none())
            {
                self.ch.vault.prompt = crate::vault::find_vault(&self.world, &self.ch, &mut self.obs_scratch);
            }
            let mut obstacle_vaulting = self.ch.vaulting() && !self.ch.vault.window_driven;
            if !obstacle_vaulting
                && can_space
                && !self.ch.airborne()
                && !self.ch.vaulting()
                && self.ch.drop == 0.0
                && self.ch.consume_jump_buf(dt)
            {
                let v = self.ch.vault.prompt.or_else(|| crate::vault::find_vault(&self.world, &self.ch, &mut self.obs_scratch));
                if let Some(vt) = v {
                    self.ch.start_vault(vt);
                    obstacle_vaulting = true;
                    if let Some(s) = self.survival.as_mut() {
                        s.needs.spend(crate::vault::VAULT_STAMINA);
                        s.sneaking = false;
                        s.sights.up = false;
                        s.foes.noise(self.ch.x, self.ch.y, self.ch.z, 220.0);
                    }
                } else {
                    self.ch.start_jump(gait.sprint, dir);
                    if let Some(s) = self.survival.as_mut() {
                        s.needs.spend(crate::vault::JUMP_STAMINA);
                        s.sneaking = false;
                        s.sights.up = false;
                    }
                }
            } else if !obstacle_vaulting
                && can_space
                && self.ch.airborne()
                && self.ch.vault.air_t < 0.38
                && (space_pressed || self.ch.vault.jump_buf > 0.0)
            {
                if let Some(vt) = crate::vault::find_vault(&self.world, &self.ch, &mut self.obs_scratch) {
                    self.ch.start_vault(vt);
                    obstacle_vaulting = true;
                    self.ch.vault.jump_buf = 0.0;
                    if let Some(s) = self.survival.as_mut() {
                        s.needs.spend(crate::vault::VAULT_STAMINA);
                        s.sneaking = false;
                        s.sights.up = false;
                        s.foes.noise(self.ch.x, self.ch.y, self.ch.z, 220.0);
                    }
                }
            }
            // a step on a ladder is one in place of all that follows (ladders.rs)
            let climbed = !obstacle_vaulting && !self.ch.airborne() && self.world.collide && !held && self.ch.climb(&self.world, dt, fwd, dir, gait.sprint);
            if self.ch.climbing {
                if let Some(h) = &self.ch.rungs {
                    self.boom.yaw = ladders::keep_off(self.boom.yaw, h, dt);
                }
            }
            if dead || self.ch.climbing || self.ch.swimming {
                self.ch.clear_jump_vault();
            }
            let turned = self.ch.yaw;
            if obstacle_vaulting {
                if let Some(land_s) = self.ch.step_vault(dt, &self.world) {
                    if self.ch.lively() {
                        self.boom.land_dip(land_s * 0.65);
                    }
                }
            } else if !climbed && self.ch.airborne() && !self.ch.vaulting() {
                self.ch.step_air(dt, dir, face);
            } else if !climbed && self.ch.prone > 0.0 {
                let look = if gait.face_camera { Some(self.boom.yaw) } else { None };
                self.ch.crawl(dt, dir, look, fwd < 0.0);
            } else if !climbed {
                self.ch.log_pace = self.world.logs.pace(&self.world, self.ch.x, self.ch.y, self.ch.z) as f32 * self.rush.as_ref().map_or(1.0, |r| r.kit.pace() as f32);
                self.ch.step(dt, dir, face, gait.walk, gait.sprint);
            }
            if gait.face_camera && dir.is_none() && !climbed && !obstacle_vaulting && !self.ch.airborne() && self.ch.prone <= 0.0 {
                // standing still and aiming: the figure turns on the spot
                self.ch.turn_to(faced.unwrap_or(self.boom.yaw), dt);
            }
            if self.world.collide && !held && !climbed && !obstacle_vaulting {
                let air_hit = self.ch.collide(ox, oy, &self.world, &mut self.obs_scratch);
                if air_hit && self.ch.airborne() {
                    let dx = self.ch.vault.vx * (dt as f64);
                    let dy = self.ch.vault.vy * (dt as f64);
                    let dist2 = dx * dx + dy * dy;
                    if dist2 > 1.0e-9 {
                        let prog = (((self.ch.x - ox) * dx + (self.ch.y - oy) * dy) / dist2).max(0.0).min(1.0);
                        let damp = 0.25 + 0.75 * prog;
                        self.ch.vault.vx *= damp;
                        self.ch.vault.vy *= damp;
                    }
                }
                self.ch.lie_clear(ox, oy, turned, &self.world, &mut self.obs_scratch);
                if let Some(f) = &self.flight {
                    f.push_walker(&mut self.ch.x, &mut self.ch.y, BODY_RADIUS);
                }
            }
            if !held && !climbed && !obstacle_vaulting {
                self.ch.keep_swimming(ox, oy, &self.world, dt);
                self.ch.drift_water(&self.world, dt, &mut self.obs_scratch);
            }
            let nx = (self.ch.x / 1000.0).floor() as i32;
            let ny = (self.ch.y / 1000.0).floor() as i32;
            self.world.stream(nx, ny, 1, 0);
            if !held && !climbed && !obstacle_vaulting {
                if self.ch.airborne() && !self.ch.vaulting() {
                    if let Some(fall_h) = self.ch.step_jump_vertical(dt, &self.world, &mut self.obs_scratch) {
                        if self.ch.lively() && !self.ch.swimming {
                            self.boom.land_dip((0.28 + (fall_h as f32) / 130.0).min(1.0));
                            if fall_h > 40.0 {
                                self.ch.motion.stumble((fall_h as f32 / 160.0).min(0.32));
                            }
                        }
                        if let Some(s) = self.survival.as_mut() {
                            s.fell(fall_h);
                        }
                    }
                } else {
                    let was = self.ch.z;
                    let perched = self.ch.perched;
                    self.ch.ground(&self.world);
                    // (out of a window one jumps by survive_window.rs)
                    if self.survival.as_ref().map(|s| s.leap.is_some()).unwrap_or(false) {
                        self.ch.drop = 0.0;
                    } else if self.ch.drop > 0.0 || perched || self.rubbled || self.world.may_fall(ox, oy, was) {
                        let high = self.ch.come_down(was, dt);
                        if high > 18.0 && self.ch.lively() {
                            let s = ((high as f32) / 140.0).min(1.0);
                            self.ch.motion.stumble((high as f32 / 160.0).min(0.32));
                            self.boom.land_dip(s);
                        }
                        // (with a house that comes down under one it is the house that hurts: survive_collapse.rs)
                        if let Some(s) = self.survival.as_mut().filter(|_s| !self.rubbled) {
                            s.fell(high);
                        }
                    }
                }
            }
            if self.ch.lively() {
                if let Some(s) = &self.survival {
                    self.ch.motion.health = (s.needs.health / 100.0).max(0.0).min(1.0) as f32;
                    // (one who aims over the shoulder has less of it before what he aims at)
                    self.ch.motion.hush = (s.steady.breath as f32).max(if self.boom.shoulder { AIMING_HUSH * self.boom.zoom } else { 0.0 });
                }
                if let Some(k) = &self.skies {
                    let blow = (k.blow as f32) * 8.0;
                    self.ch.set_wind(cos(k.wind.dir as f32) * blow, sin(k.wind.dir as f32) * blow);
                }
                self.ch.motion.look_pitch = -self.boom.tilt;
                let target_fov = if self.dive.is_some() { 0.085 } else if self.ch.speed > 235.0 { 0.055 } else { 0.0 };
                let fov_rate = if target_fov > self.sprint_fov { 5.5 } else { 12.0 };
                self.sprint_fov += (target_fov - self.sprint_fov) * (fov_rate * dt).min(1.0);
                if target_fov == 0.0 && self.sprint_fov < 0.001 {
                    self.sprint_fov = 0.0;
                }
            } else {
                self.sprint_fov = 0.0;
            }
            let period_now = input.keys & KEY_PERIOD != 0;
            if period_now && !self.prev_period && !self.pointer.console && !self.survival.as_ref().map_or(false, |s| s.ui_open()) {
                self.boom.swap_shoulder();
            }
            self.prev_period = period_now;
            self.ch.limp = dead && self.ch.swimming;
            let lean = if climbed || held || obstacle_vaulting || self.ch.airborne() || self.ch.swimming || self.ch.prone > 0.0 { 0.0 } else { gait.lean };
            self.ch.lean_out(&self.world, lean, self.boom.yaw, dt, &mut self.obs_scratch);
            self.ch.set_sneaking(gait.sneak);
            self.ch.animate(dt);
            self.ch.float(&self.world, self.seconds, dt);
            self.ch.settle(&self.world, dt); // feet to the ground (motion.rs; only when the figure is lively)
            speed_now = self.ch.speed;
            self.boom.raise = gait.sights;
            let turn = turn * self.zoomed();
            let v = self.boom.update(&self.world, &self.ch, turn, gait.inspect, dt, self.snap, &mut self.obs_scratch);
            self.cam.x = v.x;
            self.cam.y = v.y;
            self.cam.alt = v.alt;
            self.cam.yaw = v.yaw;
            self.cam.pitch = v.pitch;
            if let Some(h) = hidden {
                // through the slats of the wardrobe
                let (x, y, alt, yaw) = h.eye(self.boom.yaw);
                self.boom.yaw = yaw;
                self.cam.x = x;
                self.cam.y = y;
                self.cam.alt = alt;
                self.cam.yaw = yaw;
                self.cam.pitch = -0.04;
            }
            if let Some(s) = self.survival.as_mut() {
                let mut dz = self.cam.alt - self.ch.z - CHEST;
                if self.ch.prone > 0.0 {
                    dz = self.cam.alt - self.ch.lowered(self.ch.z + CHEST, crate::lying::CHEST_UP);
                }
                let (dx, dy) = (self.cam.x - self.ch.x, self.cam.y - self.ch.y);
                // (out of doors too: with one's back to a house the bat hung in the air there)
                s.fight.unseen = self.boom.sights < survive_sights::SWAP && self.squad.is_none() && (s.player.indoors || self.world.is_rich()) && dx * dx + dy * dy + dz * dz < SQUEEZED * SQUEEZED;
            }
            ground = self.ch.z;
        } else {
            // the figure stands still while the camera flies
            self.ch.set_sneaking(false);
            if !self.ch.climbing {
                self.ch.step(dt, None, None, false, false);
            }
            self.ch.animate(dt);
            self.ch.float(&self.world, self.seconds, dt);
            if mouse_dx != 0 {
                self.cam.yaw -= (mouse_dx as f32) * self.mouse_sens;
            }
            if mouse_dy != 0 {
                // up looks up; the pitch is the automatic one plus the mouse's offset, which the automatic one eases towards
                let d = -(mouse_dy as f32) * self.mouse_sens;
                let fp = (self.fly_pitch + d).max(-FLY_PITCH_LIMIT).min(FLY_PITCH_LIMIT);
                self.cam.pitch = (self.cam.pitch + (fp - self.fly_pitch)).max(-1.5).min(1.5);
                self.fly_pitch = fp;
            }
            let wheel = input.wheel();
            if wheel > 0 {
                for _i in 0..wheel.min(40) {
                    self.fly_mul = (self.fly_mul * FLY_NOTCH).min(FLY_MUL_MAX);
                }
            } else if wheel < 0 {
                for _i in 0..(-wheel).min(40) {
                    self.fly_mul = (self.fly_mul / FLY_NOTCH).max(FLY_MUL_MIN);
                }
            }
            if input.left() && !input.key_a() {
                self.cam.yaw += 1.5 * dt;
            }
            if input.right() && !input.key_d() {
                self.cam.yaw -= 1.5 * dt;
            }
            let fast = input.fire();
            let speed = (if fast { 2600.0 } else { 520.0 }) * self.fly_mul;
            let fx = -(sin(self.cam.yaw) as f64);
            let fy = -(cos(self.cam.yaw) as f64);
            let mut move_s = 0.0;
            if input.up() {
                move_s += speed;
            }
            if input.down() {
                move_s -= speed * 0.6;
            }
            self.cam.x += fx * move_s * dtd;
            self.cam.y += fy * move_s * dtd;
            speed_now = move_s as f32;
            let mut side = 0.0;
            if input.key_d() {
                side += speed * 0.6;
            }
            if input.key_a() {
                side -= speed * 0.6;
            }
            if side != 0.0 {
                self.cam.x += -fy * side * dtd;
                self.cam.y += fx * side * dtd;
            }
            let climb = if fast { 1500.0 } else { 450.0 };
            if input.thrust() {
                self.cam.alt += climb * dtd;
            }
            if input.brake() {
                self.cam.alt -= climb * dtd;
            }
        }
        self.snap = false;
        self.prev_fire = input.fire();
        // the parachute is on the back while one dives (aboard the figure is not drawn), and a canopy left lying goes with the place
        self.ch.set_rig(self.dive.is_some());
        if self.dive.is_none() {
            self.boom.air_to = if self.rush.is_some() { crate::rush::BACK } else { 0.0 };
        }
        // what was jumped out of flies on, and a new one comes in the end
        let (px, py, _yaw) = self.at();
        if let Some(f) = self.flight.as_mut() {
            f.step_alone(&mut self.world, dt, px, py);
        }
        // and what was left somewhere goes back to its place
        if let Some(c) = self.cars.as_mut() {
            c.smash = self.survival.is_some(); // (whether somebody drives or not: standing ones are shot at too)
            c.go_home(&mut self.world, dt, px, py);
        }
        if let Some(b) = self.bikes.as_mut() {
            b.go_home(&mut self.world, dt, px, py);
        }
        if let Some(b) = self.boats.as_mut() {
            b.go_home(&mut self.world, dt, px, py);
        }

        // streaming: the chunk ring around the camera (one new chunk per frame)
        let mut ccx = (self.cam.x / 1000.0).floor() as i32;
        let mut ccy = (self.cam.y / 1000.0).floor() as i32;
        if !self.world.prefetch_lakes(ccx, ccy) {
            self.world.prefetch_organic(ccx, ccy);
        }
        self.world.prefetch_house(ccx, ccy);
        if self.host_streams {
            self.world.stream(ccx, ccy, 1, 0);
        } else {
            self.world.stream(ccx, ccy, 1, if self.world.radius > world::R_DEFAULT { 3 } else { 1 });
        }
        if self.world.airfield && !self.host_streams {
            self.world.prefetch_airfields(ccx, ccy);
        }

        if flying {
            // the plane's camera, kept above the ground and water and out of buildings (the chunks around it exist now)
            if let Some(f) = self.flight.as_mut() {
                let mut c = (self.cam.x, self.cam.y, self.cam.alt);
                f.finish_camera(&self.world, &mut c);
                self.cam.x = c.0;
                self.cam.y = c.1;
                self.cam.alt = c.2;
                self.cam.pitch = f.cam_pitch;
                self.cam.yaw = f.cam_yaw;
            }
            ccx = (self.cam.x / 1000.0).floor() as i32;
            ccy = (self.cam.y / 1000.0).floor() as i32;
            self.world.stream(ccx, ccy, 1, 0);
        }
        if driving {
            if let Some(c) = self.cars.as_mut() {
                let p = c.camera(&self.world);
                self.cam.x = p.0;
                self.cam.y = p.1;
                self.cam.alt = p.2;
                self.cam.pitch = c.cam_pitch;
                self.cam.yaw = c.cam_yaw;
            }
            ccx = (self.cam.x / 1000.0).floor() as i32;
            ccy = (self.cam.y / 1000.0).floor() as i32;
            self.world.stream(ccx, ccy, 1, 0);
        }
        if boating {
            if let Some(b) = self.boats.as_mut() {
                let p = b.camera(&self.world);
                self.cam.x = p.0;
                self.cam.y = p.1;
                self.cam.alt = p.2;
                self.cam.pitch = b.cam_pitch;
                self.cam.yaw = b.cam_yaw;
            }
            ccx = (self.cam.x / 1000.0).floor() as i32;
            ccy = (self.cam.y / 1000.0).floor() as i32;
            self.world.stream(ccx, ccy, 1, 0);
        }
        if riding {
            if let Some(b) = self.bikes.as_mut() {
                if b.riding() {
                    let p = b.camera(&self.world);
                    self.cam.x = p.0;
                    self.cam.y = p.1;
                    self.cam.alt = p.2;
                    self.cam.pitch = b.cam_pitch;
                    self.cam.yaw = b.cam_yaw;
                }
            }
            ccx = (self.cam.x / 1000.0).floor() as i32;
            ccy = (self.cam.y / 1000.0).floor() as i32;
            self.world.stream(ccx, ccy, 1, 0);
        }
        // the boats: those of the berths near the camera (one berth a frame), and their place in the collision
        self.tell_boats();
        if let Some(b) = self.boats.as_mut() {
            b.stream(&mut self.world, ccx, ccy);
        }
        // the parked cars of the chunks near the camera (a few chunks a frame), and their place in the collision
        if let Some(c) = self.cars.as_mut() {
            c.stream(&mut self.world, ccx, ccy);
        }
        // and the bicycles, and the bell of the one ridden
        let free = !self.pointer.console && !self.survival.as_ref().map_or(false, |s| s.ui_open() || s.dead);
        if let Some(b) = self.bikes.as_mut() {
            b.stream(&mut self.world, ccx, ccy);
            b.bell(input.buttons & BUTTON_LEFT != 0, free, input.dt);
            b.hurry(input.dt);
        }
        if let Some(led) = &self.led {
            let reach = self.standing_reach();
            if let Some(f) = self.flight.as_mut() {
                f.others(&mut self.world, &led.convoy, (self.cam.x, self.cam.y), reach, input.dt);
            }
            if let Some(c) = self.cars.as_mut() {
                c.others(&self.world, &led.convoy, input.dt);
            }
            if let Some(b) = self.bikes.as_mut() {
                b.others(&self.world, &led.convoy, input.dt);
            }
            if let Some(b) = self.boats.as_mut() {
                b.others(&self.world, &led.convoy, input.dt, self.seconds);
            }
        } else if let Some(stage) = &self.stage {
            let reach = self.standing_reach();
            if let Some(f) = self.flight.as_mut() {
                f.others(&mut self.world, &stage.convoy, (self.cam.x, self.cam.y), reach, input.dt);
            }
            if let Some(c) = self.cars.as_mut() {
                c.others(&self.world, &stage.convoy, input.dt);
            }
            if let Some(b) = self.bikes.as_mut() {
                b.others(&self.world, &stage.convoy, input.dt);
            }
            if let Some(b) = self.boats.as_mut() {
                b.others(&self.world, &stage.convoy, input.dt, self.seconds);
            }
        }
        if !self.char_mode {
            // stay above the ground (the mesh itself, a little ahead too) and above the water
            let fx = -(sin(self.cam.yaw) as f64);
            let fy = -(cos(self.cam.yaw) as f64);
            let mut g = self.world.surface(self.cam.x, self.cam.y);
            let ahead = self.world.surface(self.cam.x + fx * 90.0, self.cam.y + fy * 90.0);
            if ahead > g {
                g = ahead;
            }
            let water = self.world.water(self.cam.x, self.cam.y);
            if g < water {
                g = water;
            }
            ground = g;
            let floor_alt = ground + EYE;
            if self.cam.alt < floor_alt && !self.world.under(self.cam.x, self.cam.y, self.cam.alt) {
                self.cam.alt = floor_alt;
            }
            if self.cam.alt > self.alt_cap {
                self.cam.alt = self.alt_cap;
            }
            // look down more the higher we are
            let mut above = (self.cam.alt - ground) / 4000.0;
            if above > 1.0 {
                above = 1.0;
            }
            let target = -0.06 - 0.5 * (above as f32) + self.fly_pitch;
            self.cam.pitch += (target - self.cam.pitch) * (3.0 * dt).min(1.0);
        }

        // camera, rebased to its chunk (positions in fang units are exact within a chunk)
        let ox = (ccx as f64) * 1000.0;
        let oy = (ccy as f64) * 1000.0;
        self.cam_pos = Vec3::new(((self.cam.x - ox) * 0.01) as f32, (self.cam.alt * 0.01) as f32, ((self.cam.y - oy) * 0.01) as f32);
        let qy = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), self.cam.yaw);
        let qx = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), self.cam.pitch);
        self.cam_orient = qy.mul(qx).normalized();
        if flying {
            if let Some(f) = &self.flight {
                self.cam_orient = f.look;
            }
        }
        if let Some(s) = &self.survival {
            let (mut up, mut round) = s.fight.jolt();
            if let Some(c) = &self.cars {
                let shaken = c.jolt();
                up += shaken.0;
                round += shaken.1;
            }
            if up != 0.0 || round != 0.0 {
                let knock = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), up).mul(Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), round));
                self.cam_orient = self.cam_orient.mul(knock).normalized();
            }
        }
        self.ccx = ccx;
        self.ccy = ccy;
        self.ox = ox;
        self.oy = oy;
        self.ground = ground;
        self.speed_now = speed_now;
        self.update_traffic(dt);
        self.update_skies(dtd);
        self.sling();
    }

    // The world's own weather from now on. A round of battle royale begins somewhere in it: the first minutes of every world are dry.
    pub fn begin_weather(&mut self) {
        self.skies = Some(Skies::at(&self.world.seed, self.royale.as_ref().map_or(0.0, |r| r.weather_from())));
    }

    // The weather moves on. In survival rain hides and drowns out the player.
    fn update_skies(&mut self, dt: f64) {
        if let Some(k) = self.skies.as_mut() {
            if k.of_another(&self.world.seed) {
                let held = k.held;
                *k = Skies::at(&self.world.seed, self.royale.as_ref().map_or(0.0, |r| r.weather_from()));
                k.held = held;
            }
            if let Some(at) = self.led.as_ref().and_then(|l| l.server_time) {
                k.keep_to(at);
            }
            k.step(dt, self.cam.x, self.cam.y);
        }
        if let Some(s) = self.survival.as_mut() {
            s.senses = match &self.skies {
                Some(k) => k.senses(),
                None => (1.0, 1.0),
            };
            s.rain = self.skies.as_ref().map_or(0.0, |k| k.rain);
            s.wind = match &self.skies {
                Some(k) => survive_rounds::wind_of(k.wind.dir, k.blow),
                None => [0.0, 0.0],
            };
        }
    }

    // The onslaught mode's simulation for this frame (O starts and ends a run): call after update(). A separate call so that
    // a host can time it on its own.
    pub fn update_horde(&mut self, input: &Input) {
        if self.led.is_some() {
            return;
        }
        self.airlift_step();
        self.squad_step();
        if let Some(w) = self.swarm.as_mut() {
            w.step(&self.world, (input.dt as f64).min(0.1), [self.cam.x, self.cam.y, self.cam.alt], &self.noises);
        }
        let mut own = self.rush_input(input);
        if self.squad.is_some() {
            // (the keys are the squad's, squadview.rs: nobody stands there who could use them)
            own.keys = 0;
            own.buttons = 0;
            own.wheel = 0;
        }
        let input = &own;
        self.rush_before();
        // in survival its step goes here instead: there is no onslaught but that of rush.rs, on top of it
        if let Some(s) = self.survival.as_mut() {
            s.diving = self.dive.is_some() || s.round.as_ref().map_or(false, |r| r.aboard);
            s.sights.allowed = self.sights_on;
            s.arms = self.arms_on;
            s.sights.blocked = self.pointer.console || self.bikes.as_ref().map_or(false, |b| b.riding()); // the console or the map is open, or one rides
            s.ride = self.bikes.as_ref().and_then(|b| b.riding_now());
            s.bell = self.bikes.as_ref().map_or(false, |b| b.bell_now());
            s.thrown = self.thrown;
            self.thrown = 0.0;
            s.step(input, &mut self.world, self.cars.as_ref(), self.boats.as_ref(), self.flight.as_ref(), &self.onslaught, &mut self.ch, &mut self.boom, &self.cam);
            // an aircraft that has struck something goes on through it, and goes up (in the next step)
            if let Some(f) = self.flight.as_mut() {
                f.goes_on = true;
                s.plough_step(&mut self.world, f, (input.dt as f64).min(0.1));
            }
            if let Some((at, aboard)) = self.flight.as_mut().and_then(|f| f.wreck_to_blow()) {
                let by = if aboard { crate::survive_npcs::PLAYER } else { 0 };
                s.light(survival::blast::CRASH, survival::item::GAS_BOTTLE, at, [0.0, 0.0, 0.0], 0.0, by);
            }
            // a car that has run into zombies is that much slower (the step only reads the cars)
            if let Some(c) = self.cars.as_mut() {
                // what it ran into has been seen to; and the car learns what is crafted, for its next step
                c.struck.clear();
                c.met.clear();
                c.dies.clear();
                c.hurt = 0.0;
                c.harm_driven(s.foes.car_cost);
                s.foes.car_cost = 0.0;
                for k in 0..s.breaking.shot.len() {
                    let (x, y, damage, mine) = s.breaking.shot[k];
                    if c.harm_at(&mut self.world, x, y, damage / survival::crash::SHOT) && mine {
                        s.tell(survival::breaking::CAR, c.whole_at(x, y).unwrap_or(0.0), false);
                    }
                }
                s.breaking.shot.clear();
                for k in 0..s.breaking.beaten.len() {
                    let (o, part, way) = s.breaking.beaten[k];
                    if let Some(left) = c.beat(&mut self.world, o.x, o.y, part) {
                        s.tell(survival::breaking::CAR, left, false);
                        if left <= 0.0 {
                            let _ = s.things_give(&mut self.world, &[(o, survival::breaking::CAR, 1.0)].to_vec(), way);
                        }
                    }
                }
                s.breaking.beaten.clear();
                // and what has gone up near one; then those that have burned long enough go up themselves
                for k in 0..s.blasts.cars.len() {
                    let (x, y, part, by) = s.blasts.cars[k];
                    c.blast_at(&mut self.world, x, y, part, by);
                }
                s.blasts.cars.clear();
                c.blast_driven(s.blasts.seat.0, s.blasts.seat.1);
                s.blasts.seat = (0.0, 0);
                s.tanks_go_up(&mut self.world, c);
                s.car_crafted(&mut c.crafted);
                if let Some(d) = c.driven.as_mut() {
                    d.state.speed *= s.foes.car_drag;
                }
                for k in 0..s.breaking.scrapped.len() {
                    let (x, y) = s.breaking.scrapped[k];
                    c.scrap(&mut self.world, x, y);
                }
                s.breaking.scrapped.clear();
            } else {
                // (where there are no cars nobody takes what is meant for them)
                s.breaking.shot.clear();
                s.breaking.scrapped.clear();
                s.blasts.cars.clear();
                s.blasts.seat = (0.0, 0);
            }
            self.rush_after();
            return;
        }
        // aboard and high above the ground, the zombies cannot get at the player
        self.onslaught.safe = match &self.flight {
            Some(f) => f.aboard && f.plane.readouts().altitude_agl > 3.0,
            None => false,
        } || self.dive.is_some();
        // aboard, ch.z is the aeroplane's middle: blows go for the ground under it ('safe' already says when it is too high)
        self.onslaught.lift = 0.0;
        if self.aboard() {
            self.onslaught.lift = self.ch.z - self.world.footing(self.ch.x, self.ch.y);
        }
        self.onslaught.update(input.dt, input.key_o(), &self.world, self.ch.x, self.ch.y, self.ch.z);
    }

    // What F would do to a boat here: "ROW" or "DRIVE BOAT".
    pub fn boat_prompt(&self) -> Option<&'static str> {
        let i = match self.boat_in_reach() {
            Some(b) => b.1,
            None => return None,
        };
        match &self.boats {
            Some(b) => Some(if b.kind_of(i) == FERRY { "TAKE THE WHEEL" } else if b.kind_of(i) == MOTOR { "DRIVE BOAT" } else { "ROW" }),
            None => None,
        }
    }

    // Draws the HUD onto `fb` with every size multiplied by `scale` (1 is the 640 x 360 layout). `tris` is the number of
    // triangles the renderer drew.
    pub fn draw_hud(&self, fb: &mut Framebuffer, scale: i32, tris: i32) {
        let mut items: Vec<HudText> = Vec::new();
        self.hud_items(fb.width, fb.height, scale, tris, &mut items);
        for it in items.iter() {
            font::draw_text(fb, it.x, it.y, it.scale, it.color, &it.text);
        }
    }

    // The HUD as a list of texts to draw, in drawing order (a shadow comes before the text over it): the one description that
    // every renderer draws from. `width` and `height` are the frame's size in pixels.
    pub fn hud_items(&self, width: i32, height: i32, scale: i32, tris: i32, out: &mut Vec<HudText>) {
        let s = scale;
        out.push(HudText { x: 9 * s, y: 9 * s, scale: 2 * s, color: shadow(), text: "FANG WORLD".to_string() });
        out.push(HudText { x: 8 * s, y: 8 * s, scale: 2 * s, color: Color::WHITE, text: "FANG WORLD".to_string() });
        let ch = &self.ch;
        let cam = &self.cam;
        let world = &self.world;
        let mut x = push_label(out, 8 * s, 28 * s, s, "SEED");
        x = push_label(out, x, 28 * s, s, seed_name(world.seed_idx));
        let (bx, by) = if self.char_mode { (ch.x, ch.y) } else { (cam.x, cam.y) };
        let b = biome_at(&world.seed, bx, by);
        push_label(out, x, 28 * s, s, biome_name(b));
        let aboard = self.aboard();
        let driving = self.driving();
        let boating = self.boating();
        let riding = self.riding();
        let diving = self.dive.is_some();
        let mut x2 = push_label(out, 8 * s, 40 * s, s, if aboard { "AIRCRAFT" } else if diving { "PARACHUTIST" } else if riding { "BICYCLE" } else if driving { "CAR" } else if boating { "BOAT" } else if self.char_mode { "CHARACTER" } else { "FREE-FLY" });
        x2 = push_label(out, x2, 40 * s, s, "X");
        x2 = push_value(out, x2, 40 * s, s, clamp_i32(if self.char_mode { ch.x } else { cam.x }));
        x2 = push_label(out, x2, 40 * s, s, "Y");
        x2 = push_value(out, x2, 40 * s, s, clamp_i32(if self.char_mode { ch.y } else { cam.y }));
        if aboard {
            // the instruments are in the rows at the bottom
        } else if driving || boating || riding {
            // the speed is in the rows at the bottom
        } else if self.char_mode {
            x2 = push_label(out, x2, 40 * s, s, "PACE");
            push_label(out, x2, 40 * s, s, GAIT_NAMES[ch.gait]);
        } else {
            x2 = push_label(out, x2, 40 * s, s, "ALT");
            push_value(out, x2, 40 * s, s, clamp_i32(cam.alt - self.ground));
        }
        let mut x3 = push_label(out, 8 * s, 52 * s, s, "CHUNK");
        x3 = push_value(out, x3, 52 * s, s, self.ccx);
        x3 = push_value(out, x3, 52 * s, s, self.ccy);
        x3 = push_label(out, x3 + 6 * s, 52 * s, s, "LOADED");
        x3 = push_value(out, x3, 52 * s, s, world.live as i32);
        x3 = push_label(out, x3 + 6 * s, 52 * s, s, "VIEW");
        push_value(out, x3, 52 * s, s, world.radius);
        let mut x4 = push_label(out, 8 * s, 64 * s, s, "TRIS");
        x4 = push_value(out, x4, 64 * s, s, tris);
        x4 = push_label(out, x4 + 6 * s, 64 * s, s, "SPEED");
        x4 = push_value(out, x4, 64 * s, s, clamp_i32(self.speed_now as f64));
        if self.char_mode && !aboard && !driving && !boating && !riding {
            x4 = push_label(out, x4 + 6 * s, 64 * s, s, "SLIDE");
            push_value(out, x4, 64 * s, s, clamp_i32((ch.speed - ch.foot_speed()).abs() as f64));
        }
        if let Some(sv) = &self.survival {
            // the state over the keys
            let lines = sv.report_lines(((width - 16 * s) / (6 * s)).max(1) as usize);
            for i in 0..lines.len() {
                push_label(out, 8 * s, height - 36 * s - 10 * s * ((lines.len() - 1 - i) as i32), s, &lines[i]);
            }
            if !aboard && !driving && !boating && !riding && !diving {
                push_label(out, 8 * s, height - 12 * s, s, "WASD MOVE  SHIFT SPRINT  LEFT ATTACK  C SNEAK  E USE  1-9 HOTBAR  I BAG");
                if sv.dead {
                    push_label(out, 8 * s, height - 24 * s, s, "YOU DIED  ENTER TO START AGAIN");
                } else if let Some(p) = sv.use_prompt() {
                    push_label(out, 8 * s, height - 24 * s, s, &format!("E {}", p));
                } else if let Some(word) = self.boat_prompt() {
                    push_label(out, 8 * s, height - 24 * s, s, &format!("F {}", word));
                } else if ch.swimming && sv.needs.stamina <= 0.0 {
                    push_label(out, 8 * s, height - 24 * s, s, "TOO TIRED TO SWIM FAST - GET ASHORE");
                } else if self.bike_in_reach().is_some() {
                    push_label(out, 8 * s, height - 24 * s, s, "F RIDE");
                } else if let Some(word) = self.car_prompt() {
                    push_label(out, 8 * s, height - 24 * s, s, word);
                } else if self.plane_in_reach() {
                    push_label(out, 8 * s, height - 24 * s, s, "F BOARD");
                }
                return;
            }
        }
        if self.in_helicopter() {
            push_label(out, 8 * s, height - 12 * s, s, "W/S A/D CYCLIC  Q/E PEDALS  SHIFT/CTRL CLIMB, SINK (STAYS SET)  B AUTO-HOVER  V VIEW  F EXIT");
        } else if aboard {
            push_label(out, 8 * s, height - 12 * s, s, "W/S PITCH  A/D ROLL  Q/E RUDDER  SHIFT/CTRL THROTTLE  SPACE BRAKES  R FLAPS  V VIEW  B ASSIST  F EXIT");
        } else if boating {
            push_label(out, 8 * s, height - 12 * s, s, "W/S AHEAD AND ASTERN  A/D STEER  MOUSE LOOK  F GET OUT");
        } else if riding {
            push_label(out, 8 * s, height - 12 * s, s, "W PEDAL  S BRAKE AND WALK BACK  A/D STEER  SHIFT PEDAL HARD  CLICK BELL  MOUSE LOOK  F GET OFF");
        } else if driving {
            push_label(out, 8 * s, height - 12 * s, s, "W/S DRIVE AND BRAKE  A/D STEER  SPACE HANDBRAKE  MOUSE LOOK  F GET OUT");
        } else if diving {
            push_label(out, 8 * s, height - 12 * s, s, "W/S HEAD DOWN, SPREAD; DIVE, BRAKE  A/D ASIDE, TURN  SPACE PARACHUTE  MOUSE LOOK");
        } else if self.char_mode {
            push_label(out, 8 * s, height - 12 * s, s, "UP/DOWN RUN  LEFT/RIGHT TURN  Q/E STRAFE  SHIFT WALK  SPACE SPRINT  X ZOOM  C FLY  -/+ VIEW  ENTER SEED");
        } else {
            push_label(out, 8 * s, height - 12 * s, s, "ARROWS MOVE  SHIFT UP  X DOWN  SPACE FAST  C CHARACTER  -/+ VIEW  ENTER SEED");
        }
        if aboard {
            if let Some(f) = &self.flight {
                flight_hud(f, width, height, s, out);
            }
            if self.led.is_some() {
                let mut x6 = 8 * s;
                for (key, words) in self.ride_prompts() {
                    x6 = push_label(out, x6, height - 60 * s, s, &format!("{} {}", key, words.to_uppercase()));
                }
            }
        } else if driving || boating || riding {
            let kmh = round_i32(speed_kmh(self.speed_now));
            let mut x5 = push_label(out, 8 * s, height - 24 * s, s, "KM/H");
            x5 = push_value(out, x5, height - 24 * s, s, kmh);
            if self.led.is_some() {
                for (key, words) in self.ride_prompts() {
                    x5 = push_label(out, x5, height - 24 * s, s, &format!("{} {}", key, words.to_uppercase()));
                }
            } else if (self.speed_now as f64) < if riding { bikes::GET_OFF } else if boating { boats::EXIT_SPEED } else { EXIT_SPEED } {
                push_label(out, x5, height - 24 * s, s, if riding { "F GET OFF" } else { "F GET OUT" });
            }
        } else if let Some(d) = &self.dive {
            let mut x5 = push_label(out, 8 * s, height - 24 * s, s, "AGL");
            x5 = push_value(out, x5, height - 24 * s, s, clamp_i32(d.now.height(world)));
            x5 = push_label(out, x5, height - 24 * s, s, "DOWN M/S");
            x5 = push_value(out, x5, height - 24 * s, s, round_i32(d.now.speed_down() as f32));
            if d.now.state == skydive::FALLS {
                push_label(out, x5, height - 24 * s, s, "SPACE OPENS THE PARACHUTE");
            }
        } else if let Some(word) = self.boat_prompt() {
            push_label(out, 8 * s, height - 24 * s, s, &format!("F {}", word));
        } else if let Some((key, words)) = self.ride_prompts().first() {
            push_label(out, 8 * s, height - 24 * s, s, &format!("{} {}", key, words.to_uppercase()));
        } else if self.bike_in_reach().is_some() {
            push_label(out, 8 * s, height - 24 * s, s, "F RIDE");
        } else if let Some(word) = self.car_prompt() {
            if world.airfield {
                push_label(out, 8 * s, height - 24 * s, s, &format!("G AIRFIELD  {}", word));
            } else {
                push_label(out, 8 * s, height - 24 * s, s, word);
            }
        } else if world.airfield {
            push_label(out, 8 * s, height - 24 * s, s, if self.plane_in_reach() { "G AIRFIELD  F BOARD" } else { "G AIRFIELD" });
        }
        if self.onslaught.on {
            self.onslaught_hud(width, height, s, out);
        }
    }

    // The onslaught rows of the HUD (two rows under the others, and a banner when the run is lost or won).
    fn onslaught_hud(&self, width: i32, height: i32, s: i32, out: &mut Vec<HudText>) {
        let o = &self.onslaught;
        let (mm, ss) = o.clock();
        let clock = format!("{}{}:{}{}", mm / 10, mm % 10, ss / 10, ss % 10);
        let y1 = 88 * s;
        let y2 = 100 * s;
        let mut x = push_label(out, 8 * s, y1, s, "ONSLAUGHT");
        x = push_label(out, x, y1, s, &clock);
        x = push_label(out, x, y1, s, "HP");
        x = push_value(out, x, y1, s, o.hp as i32);
        x = push_label(out, x, y1, s, "LV");
        x = push_value(out, x, y1, s, o.level);
        x = push_label(out, x, y1, s, o.weapon_label());
        x = push_label(out, x, y1, s, "KILLS");
        x = push_value(out, x, y1, s, o.kills);
        x = push_label(out, x, y1, s, "ALIVE");
        push_value(out, x, y1, s, o.alive() as i32);
        let mut x2 = push_label(out, 8 * s, y2, s, "POSES");
        x2 = push_value(out, x2, y2, s, o.poses_used);
        x2 = push_label(out, x2, y2, s, "INSTANCES");
        x2 = push_label(out, x2, y2, s, &format!("{}/{}", o.drawn, o.culled));
        push_label(out, x2, y2, s, "O ENDS");
        if o.state == onslaught::STATE_OVERRUN {
            let w = font::text_width("OVERRUN", 5 * s);
            push_big(out, (width - w) / 2, height / 2 - 40 * s, 5 * s, Color::rgb(255, 70, 60), "OVERRUN");
        } else if o.time >= onslaught::SURVIVE_TIME && o.time < onslaught::SURVIVE_TIME + 10.0 {
            let w = font::text_width("YOU SURVIVED", 4 * s);
            push_big(out, (width - w) / 2, height / 2 - 40 * s, 4 * s, Color::rgb(150, 255, 150), "YOU SURVIVED");
        }
    }
}

// One piece of HUD text: where, how big (a pixel of the 5x7 font is `scale` pixels), what colour.
pub struct HudText {
    pub x: i32,
    pub y: i32,
    pub scale: i32,
    pub color: Color,
    pub text: String,
}

// A text in the value colour over a shadow. Returns the x where the next item goes.
fn push_value_text(out: &mut Vec<HudText>, x: i32, y: i32, scale: i32, text: &str) -> i32 {
    out.push(HudText { x: x + scale, y: y + scale, scale: scale, color: shadow(), text: text.to_string() });
    out.push(HudText { x: x, y: y, scale: scale, color: Color::rgb(255, 244, 200), text: text.to_string() });
    x + font::text_width(text, scale) + 6 * scale
}

// A car's speed (game units a second) in km/h.
pub fn speed_kmh(v: f32) -> f32 {
    v * (KMH_PER_SPEED as f32)
}

fn round_i32(v: f32) -> i32 {
    if v < 0.0 {
        -((-v + 0.5) as i32)
    } else {
        (v + 0.5) as i32
    }
}

// The instruments while aboard (two rows above the legend), the stall warning and the crash banner.
fn flight_hud(f: &Flight, width: i32, height: i32, s: i32, out: &mut Vec<HudText>) {
    let rd = f.plane.readouts();
    let y1 = height - 36 * s;
    let y2 = height - 24 * s;
    if f.airborne() {
        let x = push_label(out, 8 * s, height - 48 * s, s, "HOLD F TO JUMP");
        if f.jump_progress() > 0.0 {
            push_value(out, x, height - 48 * s, s, round_i32(f.jump_progress() * 100.0));
        }
    }
    let mut x = push_label(out, 8 * s, y1, s, "IAS");
    x = push_value(out, x, y1, s, round_i32(rd.ias_kmh));
    x = push_label(out, x, y1, s, "ALT");
    x = push_value(out, x, y1, s, round_i32(rd.altitude_msl));
    x = push_label(out, x, y1, s, "AGL");
    x = push_value(out, x, y1, s, round_i32(rd.altitude_agl.max(0.0)));
    x = push_label(out, x, y1, s, "VS");
    let vs = if rd.vertical_speed > 0.05 { format!("+{}", flight::tenths(rd.vertical_speed)) } else { flight::tenths(rd.vertical_speed) };
    x = push_value_text(out, x, y1, s, &vs);
    x = push_label(out, x, y1, s, "HDG");
    x = push_value(out, x, y1, s, round_i32(rd.heading_deg) % 360);
    x = push_label(out, x, y1, s, "G");
    push_value_text(out, x, y1, s, &flight::tenths(rd.g_load));
    if f.rotor && !f.plane.crashed() {
        let mut x2 = push_label(out, 8 * s, y2, s, "COL");
        if let Some(h) = f.plane.heli {
            x2 = push_value(out, x2, y2, s, round_i32(h.collective * 100.0));
            x2 = push_label(out, x2, y2, s, "TRQ");
            x2 = push_value(out, x2, y2, s, round_i32(h.torque * 100.0));
            x2 = push_label(out, x2, y2, s, "RPM");
            x2 = push_value(out, x2, y2, s, round_i32(rd.rpm));
            if h.auto_hover {
                x2 = push_label(out, x2, y2, s, "AUTO-HOVER");
            }
            if h.ige > 0.35 && !rd.on_ground {
                x2 = push_label(out, x2, y2, s, "IGE");
            }
            if h.etl > 0.6 {
                x2 = push_label(out, x2, y2, s, "ETL");
            }
            if h.vrs > 0.25 {
                out.push(HudText { x: x2 + s, y: y2 + s, scale: s, color: shadow(), text: "VRS".to_string() });
                out.push(HudText { x: x2, y: y2, scale: s, color: Color::rgb(255, 70, 60), text: "VRS".to_string() });
                x2 += font::text_width("VRS", s) + 6 * s;
            }
            if !f.plane.running {
                x2 = push_label(out, x2, y2, s, "SHIFT TO START");
            } else if rd.rpm < flightlib::helicopter::MIN_FLY_RPM {
                x2 = push_label(out, x2, y2, s, "STARTING");
            } else if rd.on_ground {
                x2 = push_label(out, x2, y2, s, "SHIFT TO LIFT");
            }
        } else {
            x2 = push_label(out, x2, y2, s, "RPM");
            x2 = push_value(out, x2, y2, s, round_i32(rd.rpm));
        }
        let cam = match f.cam_kind {
            CameraKind::Chase => "CHASE",
            CameraKind::Cockpit => "COCKPIT",
            CameraKind::FlyBy => "FLY-BY",
        };
        push_label(out, x2, y2, s, cam);
        return;
    }
    let mut x2 = push_label(out, 8 * s, y2, s, "THR");
    // the lever the player has set (the engine behind it follows, and on the ground at taxi power it is governed)
    let lever = if f.auto.mode != flight::AUTO_OFF { rd.throttle } else { f.player.lever };
    x2 = push_value(out, x2, y2, s, round_i32(lever * 100.0));
    x2 = push_label(out, x2, y2, s, "RPM");
    x2 = push_value(out, x2, y2, s, round_i32(rd.rpm));
    x2 = push_label(out, x2, y2, s, "FLAPS");
    x2 = push_value(out, x2, y2, s, round_i32(rd.flaps * 100.0));
    if f.ctl.assist {
        x2 = push_label(out, x2, y2, s, "ASSIST");
    }
    if f.player.parking {
        x2 = push_label(out, x2, y2, s, "PARK BRAKE");
    } else if f.player.braking {
        x2 = push_label(out, x2, y2, s, "BRAKES");
    }
    let cam = match f.cam_kind {
        CameraKind::Chase => "CHASE",
        CameraKind::Cockpit => "COCKPIT",
        CameraKind::FlyBy => "FLY-BY",
    };
    push_label(out, x2, y2, s, cam);
    if rd.stall_warning && (f.frame / 8) % 2 == 0 && !f.plane.crashed() {
        let w = font::text_width("STALL", 3 * s);
        push_big(out, (width - w) / 2, height / 2 + 30 * s, 3 * s, Color::rgb(255, 80, 60), "STALL");
    }
    if f.player.parking && !f.plane.crashed() {
        // why the plane does not move
        let text = "PARKING BRAKE - THROTTLE UP OR TAP SPACE";
        let w = font::text_width(text, 2 * s);
        push_big(out, (width - w) / 2, height / 2 + 30 * s, 2 * s, Color::rgb(255, 200, 60), text);
    }
    if f.plane.crashed() {
        let text = format!("CRASHED: {} - F TO RESET", f.plane.crash_reason().name());
        let w = font::text_width(&text, 2 * s);
        push_big(out, (width - w) / 2, height / 2 - 40 * s, 2 * s, Color::rgb(255, 70, 60), &text);
    }
}

// Large text over a shadow (the banners).
fn push_big(out: &mut Vec<HudText>, x: i32, y: i32, scale: i32, color: Color, text: &str) {
    out.push(HudText { x: x + scale / 2, y: y + scale / 2, scale: scale, color: shadow(), text: text.to_string() });
    out.push(HudText { x: x, y: y, scale: scale, color: color, text: text.to_string() });
}

pub fn shadow() -> Color {
    Color::rgb(30, 40, 60)
}

fn clamp_i32(v: f64) -> i32 {
    if v > 999999999.0 {
        return 999999999;
    }
    if v < -999999999.0 {
        return -999999999;
    }
    v as i32
}

// A label: white text over a one-pixel shadow. Returns the x where the next item goes.
pub fn push_label(out: &mut Vec<HudText>, x: i32, y: i32, scale: i32, text: &str) -> i32 {
    out.push(HudText { x: x + scale, y: y + scale, scale: scale, color: shadow(), text: text.to_string() });
    out.push(HudText { x: x, y: y, scale: scale, color: Color::WHITE, text: text.to_string() });
    x + font::text_width(text, scale) + 6 * scale
}

// A number in the value colour over a shadow. Returns the x where the next item goes.
pub fn push_value(out: &mut Vec<HudText>, x: i32, y: i32, scale: i32, v: i32) -> i32 {
    let text = format!("{}", v);
    out.push(HudText { x: x + scale, y: y + scale, scale: scale, color: shadow(), text: text.clone() });
    let next = x + font::text_width(&text, scale) + 6 * scale;
    out.push(HudText { x: x, y: y, scale: scale, color: Color::rgb(255, 244, 200), text: text });
    next
}
