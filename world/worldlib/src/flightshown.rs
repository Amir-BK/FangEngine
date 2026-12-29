// flightshown - the aircraft and the jumpers of a shared world, for the picture, the dials, the ear and the cameras (docs/design/vehicles.md,
// "Aircraft, jumps and parachutes"). Nothing moves here: led.rs has one's own after each input, convoy.rs has the others', and World::fleet_in
// what stands. flight.rs and skydive.rs draw and sound as in the game for one.

use fang::batch::Batch;
use fang::host::{Input, KEY_V};
use fang::math::{Quat, Vec3, PI};
use flightlib::geom::PILOT_EYE;
use flightlib::model::{CameraKind, Plane};

use crate::boats::{Grasp, Pose, Seated};
use crate::character::{wrap_angle, Character};
use crate::chute::{self, Canopy};
use crate::convoy::{Convoy, Falling, Rolling};
use crate::fleet::{Home, Stand, STANDS, WRECK};
use crate::fleetair::{self, Parked, HELICOPTER, PLANE};
use crate::flight::{self, Flight, PlaneView, GU};
use crate::game::Game;
use crate::housewalk::STEP_UP;
use crate::obstacle::Obstacle;
use crate::ride::{DiveRide, Flown};
use crate::rigdata;
use crate::skydive::{self, Diving, Landed};
use crate::skypose;
use crate::world::World;

const TURN: f32 = 2.0 * PI;
const ROW: f32 = 1.1; // metres from one row of seats to the one behind
const CABIN_EYE: f32 = 0.48; // metres over the An-2's centre of gravity: its cabin windows, and the eyes of one who sits behind the cockpit
const UNDER_CANOPY: f32 = 0.95; // metres from the pilot's eye down to the seat the figures are drawn on: a hat stays under the An-2's glass roof
const AT_WINDOW: f32 = 1.6; // metres beside the middle of either: outside its window, far enough that the hull leaves most of the view free
const LOW: f64 = 6.0; // metres over the floor at which one who is told of no longer has come down
const CANOPY_NEAR: f64 = 80.0; // metres: farther off a canopy has less to it
const SEEN_INSIDE: f64 = 90.0; // metres: farther off nothing is made out through an aircraft's windows
const SEED_AGAIN: f64 = 2000.0; // game units the eye moves before the seed's parked aircraft are looked up again

// The engine of each at full, turns a minute (as Flown's and Rolling's "how fast it turns" has it).
pub fn full_rpm(rotor: bool) -> f32 {
    if rotor { 327.0 } else { 2200.0 }
}

// How far the propeller or the rotor turns in a second, radians, as the flight model turns it.
pub fn spin(rpm: f32, rotor: bool) -> f32 {
    rpm * TURN / 60.0 * if rotor { 1.0 } else { 0.5 }
}

// One's own aircraft, at the stick: after the last input and one step earlier, how far the picture is from the one to the other, and what is
// left to ease away of a correction (game units, and the heading in radians).
pub struct Stick {
    pub id: u32,
    pub before: Flown,
    pub now: Flown,
    pub part: f64,
    pub off: [f64; 4],
}

// One's own fall, in the same way.
pub struct Fall {
    pub before: DiveRide,
    pub now: DiveRide,
    pub part: f64,
    pub off: [f64; 3],
}

impl Flight {
    // Does one look out of the cockpit?
    pub fn from_within(&self) -> bool {
        self.cam_kind == CameraKind::Cockpit
    }

    // Once a frame in a shared world, after the inputs: what one is in, at the stick or in another place (as the others see it), or neither.
    pub fn show(&mut self, world: &mut World, stick: Option<&Stick>, seat: Option<(&Rolling, u8)>, input: &Input, mouse_scale: f32) {
        let rising = input.keys & !self.shown_keys;
        self.shown_keys = input.keys;
        let boarded = !self.aboard;
        self.at_stick = stick.is_some();
        self.aboard = stick.is_some() || seat.is_some();
        self.placed = self.aboard;
        let mut eyes = None; // where a passenger's are, in the aircraft's space
        let (mut p, rotor, origin) = if let Some(s) = stick {
            let body = s.now.body();
            let was = s.before.body();
            let mut p = body.plane;
            let t = s.part.max(0.0).min(1.0) as f32;
            // (the step before may have had another origin)
            let by = Vec3::new((was.origin.0 - body.origin.0) as f32, 0.0, (was.origin.1 - body.origin.1) as f32);
            let off = Vec3::new((s.off[0] / GU) as f32, (s.off[2] / GU) as f32, (s.off[1] / GU) as f32);
            p.pos = (was.plane.pos + by).lerp(body.plane.pos, t) + off;
            // (the angle of the nose in the x, y plane grows against a turn about the up axis)
            p.att = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), -(s.off[3] as f32)).mul(was.plane.att.nlerp(body.plane.att, t));
            self.player = body.player;
            self.ctl.assist = body.assist;
            self.ctl.flaps = body.flaps;
            (p, body.rotor, body.origin)
        } else if let Some((r, place)) = seat {
            let rotor = r.kind == HELICOPTER;
            let origin = flight::origin_at(r.x, r.y).0;
            let p = told_plane(world, r, origin, 0.0);
            let row = (place / 2) as f32;
            let left = fleetair::on_the_left(r.kind, place);
            // In front he looks out as from the stick, from his side. Behind, from outside the window at his side: the cabins have no
            // inside to look at, and from within them one would see through everything.
            let side = if left { -1.0 } else { 1.0 };
            let front = place < 2;
            eyes = Some(if rotor {
                Vec3::new(side * if front { 0.4 } else { AT_WINDOW }, 0.48, -1.12 + ROW * row)
            } else {
                Vec3::new(side * if front { -PILOT_EYE.x } else { AT_WINDOW }, an2_eye(place), PILOT_EYE.z + ROW * row)
            });
            (p, rotor, origin)
        } else {
            return;
        };
        if boarded {
            self.look_ahead();
        } else {
            self.plane.shift((self.origin.0 - origin.0) as f32, (self.origin.1 - origin.1) as f32);
        }
        // the propeller goes on from where it was drawn: no step of the server has it
        let id = stick.map(|s| s.id).or(seat.map(|s| s.0.id)).unwrap_or(0);
        let from = if boarded { self.turned(id) } else { self.plane.prop_angle };
        self.sky.own = id;
        p.prop_angle = (from + spin(p.rpm, rotor) * input.dt) % TURN;
        if boarded || rotor != self.rotor {
            self.plane = p;
            self.plane.snap_cameras();
        }
        self.plane.show(&p, input.dt);
        self.rotor = rotor;
        self.origin = origin;
        self.settled = false;
        self.frame = self.frame.wrapping_add(1);
        if rising & KEY_V != 0 {
            self.cam_kind = match self.cam_kind {
                CameraKind::Chase => CameraKind::Cockpit,
                CameraKind::Cockpit => CameraKind::FlyBy,
                CameraKind::FlyBy => CameraKind::Chase,
            };
        }
        self.aim(input, mouse_scale, eyes);
    }
}

// How high the eyes are of one at `place` of the An-2: the two in front sit up in the cockpit.
fn an2_eye(place: u8) -> f32 {
    if place < 2 { PILOT_EYE.y } else { CABIN_EYE }
}

// A flight model that is only drawn: at (x, y, z) in game units, its origin `origin`, the nose at `angle` in the x, y plane, `prop` how far
// the propeller or rotor has turned.
fn placed_plane(kind: u8, origin: (f64, f64), at: [f64; 3], angle: f64, pitch: f32, roll: f32, prop: f32) -> Plane {
    let heading = (angle + 0.5 * PI as f64) as f32;
    let mut p = fleetair::picture(kind, heading, pitch, roll);
    (p.rpm, p.power, p.throttle) = (0.0, 0.0, 0.0); // (its engine is off unless what is told says otherwise)
    p.pos = Vec3::new((at[0] / GU - origin.0) as f32, (at[2] / GU) as f32, (at[1] / GU - origin.1) as f32);
    p.prop_angle = prop;
    p.set_attitude(heading, pitch, roll); // (which holds the drawn place and the propeller too)
    p
}

// Another's flight model as far as it is told (convoy.rs), for the picture: where it is, how it is turned, how fast it goes along its nose
// and how fast its engine turns.
pub fn told_plane(world: &World, r: &Rolling, origin: (f64, f64), prop: f32) -> Plane {
    let rotor = r.kind == HELICOPTER;
    let mut p = placed_plane(r.kind, origin, [r.x, r.y, r.z], r.angle, r.pitch as f32, r.roll as f32, prop);
    let go = (r.speed / GU) as f32;
    p.vel = Vec3::new(r.angle.cos() as f32 * go, 0.0, r.angle.sin() as f32 * go);
    p.rpm = r.steer as f32 * full_rpm(rotor);
    p.running = r.steer > 0.0;
    p.power = r.steer as f32; // (the lever is not told: how fast the engine turns says how hard it works)
    if world.has((r.x / 1000.0).floor() as i32, (r.y / 1000.0).floor() as i32) {
        let (ap, _) = p.inner();
        p.set_inner(ap, (world.footing(r.x, r.y) / GU) as f32);
    }
    // (a helicopter is made with its weight on the skids: what flies has none there, and may be jumped from)
    if p.readouts().altitude_agl > 0.5 {
        p.wheel_load = [0.0; 3];
    }
    p
}

// One of the aircraft of a shared world that is not one's own, as it is drawn: in the air, standing, or a wreck.
#[derive(Clone, Copy)]
pub struct Other {
    pub id: u32, // its record; 0: one of the seed's that has none
    pub rotor: bool,
    pub flies: bool, // in use, told of out to fleetair::TOLD_FROM; the others are seen as far as one's own parked one is
    pub plane: Plane,
    pub origin: (f64, f64),
}

pub struct Sky {
    pub list: Vec<Other>, // nearest first, made anew by `others`
    own: u32, // the record of the aircraft one is or was last in: its propeller or rotor goes on from where `Flight::plane` has it
    seed: Vec<Parked>,    // the seed's on the airfields round `seed_at`
    seed_at: Option<(f64, f64, f64)>,
    rest: [Option<(f32, f32, f32)>; 2], // how one of each kind ([An-2, helicopter]) stands on level ground: height, pitch, roll
    divers: Vec<Falling>,           // the others in the air a frame ago
    lying: Vec<(Landed, f32, u8)>,  // the canopies of those who have come down: where, since when (seconds), and whose colours
}

// A record's wreck: it lies as it came down (fleet::Stand).
fn wreck(s: &Stand) -> (Plane, (f64, f64)) {
    let (x, y, angle) = (f64::from_bits(s.x), f64::from_bits(s.y), f64::from_bits(s.angle));
    let turn = |v: u16| -> f32 { (v as i16) as f32 * (TURN / 65536.0) };
    let z = (s.z as f64 - 2147483648.0) / 256.0;
    let origin = flight::origin_at(x, y).0;
    (placed_plane(s.home.kind, origin, [x, y, z], angle, turn(s.pitch), turn(s.roll), 0.0), origin)
}

// Is an aircraft of a shared world that stands or lies at (x, y) one that other_views draws?
pub(crate) fn is_near(game: &Game, x: f64, y: f64) -> bool {
    let reach = game.standing_reach();
    game.flight.as_ref().map_or(false, |f| {
        f.sky.list.iter().any(|o| {
            let q = o.plane.drawn_pos();
            let at = ((o.origin.0 + q.x as f64) * GU, (o.origin.1 + q.z as f64) * GU, q.y as f64 * GU);
            let (dx, dy, dz) = (at.0 - game.cam.x, at.1 - game.cam.y, at.2 - game.cam.alt);
            !o.flies && (at.0 - x).abs() < GU && (at.1 - y).abs() < GU && dx * dx + dy * dy + dz * dz <= reach * reach
        })
    })
}

impl Sky {
    pub fn new() -> Sky {
        Sky { list: Vec::new(), own: 0, seed: Vec::new(), seed_at: None, rest: [None; 2], divers: Vec::new(), lying: Vec::new() }
    }

    // One that stands there, as the game for one has it on its spot.
    fn standing(&mut self, world: &World, kind: u8, x: f64, y: f64, angle: f64) -> (Plane, (f64, f64)) {
        self.stands_on(kind, x, y, angle, world.footing(x, y))
    }

    // The same on ground of a given height.
    fn stands_on(&mut self, kind: u8, x: f64, y: f64, angle: f64, ground: f64) -> (Plane, (f64, f64)) {
        let k = (kind == HELICOPTER) as usize;
        if self.rest[k].is_none() {
            // (settling one takes 240 steps of the flight model: once)
            let (p, _) = flight::stood_on((x, y), 0.0, k == 1, 0.0);
            let (roll, pitch, _) = p.bank_pitch_heading();
            self.rest[k] = Some((p.pos.y, pitch, roll));
        }
        let (high, pitch, roll) = match self.rest[k] {
            Some(r) => r,
            None => (0.0, 0.0, 0.0),
        };
        let origin = flight::origin_at(x, y).0;
        (placed_plane(kind, origin, [x, y, ground + high as f64 * GU], angle, pitch, roll, 0.0), origin)
    }

    // Who is no longer in the air and was low over something with a canopy has come down there: it lies as long as one's own does.
    fn lands(&mut self, world: &World, convoy: &Convoy, dt: f32) {
        for l in self.lying.iter_mut() {
            l.1 += dt;
        }
        self.lying.retain(|l| l.1 < chute::LIES);
        let mut near: Vec<Obstacle> = Vec::new();
        for d in self.divers.iter() {
            if d.open <= 0.05 || convoy.falling.iter().any(|f| f.who == d.who) || !world.has((d.x / 1000.0).floor() as i32, (d.y / 1000.0).floor() as i32) {
                continue;
            }
            let (z, on) = skydive::floor(world, d.x, d.y, d.z, &mut near);
            if d.z - z < LOW * GU {
                let l = Landed { x: d.x, y: d.y, z: z, yaw: d.yaw as f32, on: on, down: 0.0, ahead: 0.0, speed: 0.0, canopy: d.open };
                self.lying.push((l, 0.0, hue_for(d.who)));
            }
        }
        self.divers = convoy.falling.clone();
    }
}

impl Flight {
    // How far the propeller or the rotor of a record's aircraft was turned when it was drawn last; 0: it was not.
    fn turned(&self, id: u32) -> f32 {
        if id == 0 {
            return 0.0;
        }
        if let Some(o) = self.sky.list.iter().find(|o| o.id == id) {
            return o.plane.prop_angle;
        }
        if id == self.sky.own { self.plane.prop_angle } else { 0.0 }
    }

    // The aircraft of a shared world that are not one's own, as `others` has them.
    pub fn shown_others(&self) -> &[Other] {
        &self.sky.list
    }

    // Once a frame in a shared world: the aircraft that are not one's own. `cam`: the eye on the ground plan; `reach`: how far one that
    // stands is seen (game units).
    pub fn others(&mut self, world: &mut World, convoy: &Convoy, cam: (f64, f64), reach: f64, dt: f32) {
        let mine = match convoy.mine {
            Some(m) if self.aboard => m.id,
            _ => 0,
        };
        self.sky.lands(world, convoy, dt);
        let far = |x: f64, y: f64| -> f64 { (x - cam.0) * (x - cam.0) + (y - cam.1) * (y - cam.1) };
        let mut next: Vec<(f64, Other)> = Vec::new();
        for r in convoy.rolling.iter() {
            if !fleetair::is_aircraft(r.kind) || r.id == mine {
                continue;
            }
            let rotor = r.kind == HELICOPTER;
            // the propeller goes on from where it was
            let was = self.turned(r.id);
            let prop = (was + spin(r.steer as f32 * full_rpm(rotor), rotor) * dt) % TURN;
            let origin = flight::origin_at(r.x, r.y).0;
            next.push((far(r.x, r.y), Other { id: r.id, rotor: rotor, flies: true, plane: told_plane(world, r, origin, prop), origin: origin }));
        }
        let records: Vec<(u32, Stand)> = world.fleet_aircraft().map(|r| (r.0, r.1)).collect();
        for (id, s) in records {
            if (s.how != STANDS && s.how != WRECK) || id == mine || next.iter().any(|o| o.1.id == id) {
                continue;
            }
            let (x, y, angle) = (f64::from_bits(s.x), f64::from_bits(s.y), f64::from_bits(s.angle));
            if far(x, y) > reach * reach || !world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
                continue;
            }
            let (mut plane, origin) = if s.how == WRECK { wreck(&s) } else { self.sky.standing(world, s.home.kind, x, y, angle) };
            if s.how == STANDS {
                plane.turned_to(self.turned(id)); // (it has run down, and stays as it stopped)
            }
            next.push((far(x, y), Other { id: id, rotor: s.home.kind == HELICOPTER, flies: false, plane: plane, origin: origin }));
        }
        // the seed's on their spots: looked up again after the eye has moved some way
        let moved = self.shared && self.sky.seed_at.map_or(true, |a| far(a.0, a.1) > SEED_AGAIN * SEED_AGAIN || a.2 != reach);
        if moved {
            let r = reach + SEED_AGAIN;
            if fleetair::parked_over(world, cam.0 - r, cam.1 - r, cam.0 + r, cam.1 + r, &mut self.sky.seed) {
                self.sky.seed_at = Some((cam.0, cam.1, reach));
            }
        }
        for i in 0..self.sky.seed.len() {
            let p = self.sky.seed[i];
            let (cx, cy) = ((p.x / 1000.0).floor() as i32, (p.y / 1000.0).floor() as i32);
            if far(p.x, p.y) > reach * reach || !world.has(cx, cy) || world.fleet_takes(&Home { kind: p.kind, cx: cx, cy: cy, n: 0 }) {
                continue;
            }
            let (plane, origin) = self.sky.standing(world, p.kind, p.x, p.y, p.angle);
            next.push((far(p.x, p.y), Other { id: 0, rotor: p.kind == HELICOPTER, flies: false, plane: plane, origin: origin }));
        }
        next.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.sky.list = next.iter().map(|o| o.1).collect();
    }

    // One of the seed's or of a record that stands or lies where the chunks are not there, on ground of that height (afar.rs).
    pub(crate) fn seed_stands(&mut self, kind: u8, x: f64, y: f64, angle: f64, ground: f64) -> (Plane, (f64, f64)) {
        self.sky.stands_on(kind, x, y, angle, ground)
    }

    pub(crate) fn record_stands(&mut self, s: &Stand, ground: f64) -> (Plane, (f64, f64)) {
        if s.how == WRECK {
            return wreck(s);
        }
        self.sky.stands_on(s.home.kind, f64::from_bits(s.x), f64::from_bits(s.y), f64::from_bits(s.angle), ground)
    }

    // Those as the renderers draw them: `eye` the camera (x, y, height), `reach` as `others` had it.
    pub fn other_views(&self, ox: f64, oy: f64, eye: (f64, f64, f64), reach: f64, out: &mut Vec<PlaneView>) {
        for o in self.sky.list.iter() {
            let q = o.plane.drawn_pos();
            let at = ((o.origin.0 + q.x as f64) * GU, (o.origin.1 + q.z as f64) * GU, q.y as f64 * GU);
            let (dx, dy, dz) = (at.0 - eye.0, at.1 - eye.1, at.2 - eye.2);
            let d2 = dx * dx + dy * dy + dz * dz;
            let lim = if o.flies { fleetair::TOLD_FROM as f64 } else { reach };
            if d2 <= lim * lim {
                out.push(flight::picture_of(&o.plane, at, (ox, oy), d2, o.plane.rpm, true, o.rotor));
            }
        }
    }
}

// The colours of the canopy of a player of a shared world: by the number, so that everybody sees the same.
pub fn hue_for(who: u16) -> u8 {
    (who % chute::PAIRS as u16) as u8
}

// The figure of one who sits at `place` of the aircraft with record `id`, where that aircraft is drawn (one's own, or another's), and the
// aircraft's place. None: no such aircraft is drawn, or too far off to be looked into.
pub fn figure_aboard(game: &Game, id: u32, place: u8) -> Option<(Seated, [f64; 3])> {
    let (convoy, f) = match (game.convoy(), &game.flight) {
        (Some(c), Some(f)) => (c, f),
        _ => return None,
    };
    let own = if f.aboard && convoy.mine.map_or(false, |m| m.id == id) { Some((&f.plane, f.origin, f.rotor)) } else { None };
    let (plane, origin, rotor) = match own.or_else(|| f.sky.list.iter().find(|o| o.id == id).map(|o| (&o.plane, o.origin, o.rotor))) {
        Some(a) => a,
        None => return None,
    };
    let (seated, at) = seat_in(plane, origin, rotor, place);
    let (dx, dy) = (at[0] - game.cam.x, at[1] - game.cam.y);
    if dx * dx + dy * dy > (SEEN_INSIDE * GU) * (SEEN_INSIDE * GU) {
        return None;
    }
    Some((seated, at))
}

// One's own figure at the stick, in the game for one. None: not aboard, it has crashed, or one looks out of his eyes.
pub fn figure_at_stick(game: &Game) -> Option<(Seated, [f64; 3])> {
    let f = game.flight.as_ref().filter(|f| f.aboard && !f.plane.crashed() && !f.from_within())?;
    Some(seat_in(&f.plane, f.origin, f.rotor, 0))
}

// Who sits at `place` of an aircraft, and where the aircraft is.
fn seat_in(plane: &Plane, origin: (f64, f64), rotor: bool, place: u8) -> (Seated, [f64; 3]) {
    let q = plane.drawn_pos();
    let at = [(origin.0 + q.x as f64) * GU, (origin.1 + q.z as f64) * GU, q.y as f64 * GU];
    // the seat, metres ahead of the centre of gravity, above it and to the right (two and two)
    let row = (place / 2) as f32;
    let (ahead, up, side) = if rotor { (1.12 - ROW * row, -0.27, 0.4) } else { (-PILOT_EYE.z - ROW * row, an2_eye(place) - if place < 2 { UNDER_CANOPY } else { 0.75 }, -PILOT_EYE.x) };
    let side = if fleetair::on_the_left(if rotor { HELICOPTER } else { PLANE }, place) { -side } else { side };
    let in_space = |ahead: f32, up: f32, side: f32| Vec3::new(ahead, up, side) * ((GU / 100.0) as f32);
    let reach = if place == 0 { 0.4 } else { 0.25 }; // the pilot's hands are out to the stick, another's in his lap
    let hand = |way: f32| in_space(ahead + reach, up + 0.2, side + 0.15 * way);
    let (bank, pitch, heading) = plane.bank_pitch_heading();
    let angle = (heading - 0.5 * PI) as f64;
    let clip = if place == 0 { rigdata::CLIP_DRIVE } else { rigdata::CLIP_SIT };
    let seated = Seated { clip: clip, x: at[0], y: at[1], angle: angle, pose: Pose { z: at[2], pitch: pitch as f64, roll: bank as f64 }, seat: in_space(ahead, up, side), floor: ((up - 0.45) as f64 * GU / 100.0) as f32, aft: false, left: hand(-1.0), right: hand(1.0), hold: Grasp::Lap, lean: -0.1 };
    (seated, at)
}

// The figure of another who has jumped, once a frame in place of all else that moves it: where he is, tipped and turning as far as is
// told, and his legs brought under him as he comes down. `time`: the world's, for what flutters.
pub fn pose_diver(world: &World, ch: &mut Character, d: &Falling, time: f32, dt: f32) {
    if ch.seated() || ch.riding() {
        ch.place(d.x, d.y, d.yaw as f32);
    }
    ch.set_rig(true);
    (ch.x, ch.y, ch.z) = (d.x, d.y, d.z);
    ch.yaw = d.yaw as f32;
    ch.speed = 0.0;
    let mut near: Vec<Obstacle> = Vec::new();
    let high = if d.open > 0.0 && world.has((d.x / 1000.0).floor() as i32, (d.y / 1000.0).floor() as i32) { ((d.z - skydive::floor(world, d.x, d.y, d.z, &mut near).0) / GU) as f32 } else { 100.0 };
    let low = ((5.0 - high) / 3.5).max(0.0).min(1.0);
    let legs = low * low * (3.0 - 2.0 * low) * chute::hang(d.open);
    ch.falling = Some(skypose::Falling { tip: d.tip, open: d.open, brakes: d.brakes, turn: d.turn, legs: legs, buffet: 1.0 - 0.85 * d.open, time: time });
    ch.animate(dt);
}

// He is down, or out of the air some other way: an ordinary figure again.
pub fn diver_down(ch: &mut Character, x: f64, y: f64, yaw: f32) {
    ch.place(x, y, yaw);
    ch.set_rig(false);
}

impl Game {
    // The canopies of a shared world that are not one's own, into `b`: over the others who fall, and lying where they came down.
    pub(crate) fn other_canopies(&self, b: &mut Batch) {
        let (convoy, f) = match (self.convoy(), &self.flight) {
            (Some(c), Some(f)) => (c, f),
            _ => return,
        };
        for d in convoy.falling.iter() {
            if d.open <= 0.0 {
                continue;
            }
            let (dx, dy) = (d.x - self.cam.x, d.y - self.cam.y);
            let far = dx * dx + dy * dy > (CANOPY_NEAR * GU) * (CANOPY_NEAR * GU);
            let c = Canopy { at: [d.x, d.y, d.z], yaw: d.yaw as f32, open: d.open, tip: d.tip, brakes: d.brakes, turn: d.turn, hue: hue_for(d.who), time: self.seconds as f32 + d.who as f32 * 0.7 };
            chute::canopy(&c, self.ox, self.oy, far, b);
        }
        for l in f.sky.lying.iter() {
            self.lies(&l.0, l.1, l.2, b);
        }
    }

    // One's own fall and its end as led.rs would show them, for the checks and pictures of a client with no server.
    pub fn pretend_fall(&mut self, fall: Option<&Fall>, input: &Input) {
        self.look_in_air(input);
        self.show_fall(fall, input);
    }

    pub fn pretend_landing(&mut self, l: &Landed) {
        self.show_landing(l);
    }

    // How far one of a shared world's aircraft that stands is seen (game units): as far as the game for one sees its own.
    pub(crate) fn standing_reach(&self) -> f64 {
        (self.reach as f64) * 100.0 + 800.0
    }

    // The mouse in the air: it turns the camera, which says where one turns to (flightkeys.rs), and with Alt only looks round.
    pub(crate) fn look_in_air(&mut self, input: &Input) {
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
            self.boom.free_return(input.dt);
        }
    }

    // Once a frame in a shared world: one's own fall, or none. The figure, the boom camera and the view's turn are as for one.
    pub(crate) fn show_fall(&mut self, fall: Option<&Fall>, input: &Input) {
        let f = match fall {
            Some(f) => f,
            None => {
                self.dive = None;
                return;
            }
        };
        let dt = input.dt;
        let jumped = self.dive.is_none();
        let moved = |r: &DiveRide| {
            let mut d = r.dive();
            d.x += f.off[0];
            d.y += f.off[1];
            d.z += f.off[2];
            d
        };
        let d = Diving::shown_between(moved(&f.before), moved(&f.now), f.part, self.dive.as_ref(), dt);
        self.world.stream((d.now.x / 1000.0).floor() as i32, (d.now.y / 1000.0).floor() as i32, 1, 0);
        let (at, facing) = d.shown();
        if d.now.state != skydive::FALLS && !jumped {
            // (the camera turns with the canopy)
            self.boom.yaw = wrap_angle(self.boom.yaw + wrap_angle(facing - self.ch.yaw));
        }
        self.ch.x = at[0];
        self.ch.y = at[1];
        self.ch.z = at[2];
        self.ch.yaw = facing;
        self.ch.speed = 0.0;
        self.ch.falling = Some(self.falling(&d));
        self.dive = Some(d);
        self.ch.set_rig(true);
        self.boom.air_to = self.dive_camera();
        self.ch.animate(dt);
        let v = self.boom.update(&self.world, &self.ch, 0.0, false, dt, self.snap, &mut self.obs_scratch);
        self.cam.x = v.x;
        self.cam.y = v.y;
        self.cam.alt = v.alt;
        self.cam.yaw = v.yaw;
        self.cam.pitch = v.pitch;
    }

    // One is down: the figure stands (or will swim) there, the canopy lies, and the knees give. What a hard landing costs is the server's.
    pub(crate) fn show_landing(&mut self, l: &Landed) {
        self.dive = None;
        self.landed = Some((*l, 0.0));
        self.world.stream((l.x / 1000.0).floor() as i32, (l.y / 1000.0).floor() as i32, 1, 0);
        self.ch.falling = None;
        self.ch.place(l.x, l.y, l.yaw);
        self.ch.z = l.z;
        self.ch.road = self.world.base(l.x, l.y).1;
        self.ch.perched = l.on == skydive::ROOF && self.world.stand(l.x, l.y, l.z) < l.z - STEP_UP;
        self.ch.ground(&self.world);
        self.boom.air_to = 0.0;
        if l.speed > 3.5 {
            self.ch.motion.stumble(((l.speed - 3.5) * 0.08) as f32);
        }
    }
}
