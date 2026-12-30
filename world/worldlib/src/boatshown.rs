// boatshown - the boats of a shared world, for the picture, the ear and the camera (docs/design/vehicles.md, "Boats and the ferry"): the
// keeper that Boats has there (`enable_shared`). Nothing moves a boat here: led.rs has one's own after each input, convoy.rs has the others',
// and World::fleet_in what lies. How high a boat floats, her swell, trim and lean are worked out from the water here, by the same functions as
// in the game for one (boats.rs), and no rule reads them.

use fang::host::Input;
use fang::math::Vec3;
use worldgen::organic_rng::{js_cos, js_sin};

use crate::angles::wrap64;
use crate::bikes;
use crate::boatmodel::{self, hull, at_rest, Moving, FERRY, ROW};
use crate::boats::{self, Boat, BoatState, BoatView, Boats, Driven, Grasp, Pose, Seated};
use crate::cars::Cars;
use crate::convoy::{Convoy, Rolling};
use crate::fleet::{Standing, BOAT, STANDS};
use crate::fleetboat;
use crate::rigdata;
use crate::world::World;

const FILL_PER_FRAME: usize = 4; // chunks asked for their boats in a frame
const TURN_MOST: f64 = 1.0; // radians a second: more than any boat turns, so a jump in what is told does not lean one over
const QUARTER: f64 = 1.5707963267948966;
const PI64: f64 = 3.141592653589793;
const TAU64: f64 = 6.283185307179586;
const FAR_BOAT: f64 = 9000.0; // game units (270 m): the far mesh beyond

// What one sits in, as it is to be drawn now.
#[derive(Clone, Copy)]
pub struct Own {
    pub id: u32,
    pub kind: u8,
    pub paint: u8,
    pub state: BoatState,
    pub counted: bool, // the strokes are the ride's (at the wheel); else they are counted here as the oars come round
}

// Another's boat that is in use.
pub struct Other {
    pub id: u32,
    pub d: Driven,
}

// A chunk whose boats that lie have been asked for.
struct Chunk {
    cx: i32,
    cy: i32,
    mark: u64,
    records: Vec<(u32, Boat)>,  // those that a record names,
    slots: Vec<usize>,          // and where the seed's are in Boats::standing
}

pub struct Sea {
    chunks: Vec<Chunk>,
    version: u32,
    pub others: Vec<Other>,
    ids: Vec<u32>, // of Boats::left, in the same order
    own: u32,      // the record of the boat that is shown as one's own (0: none)
    strokes: u32,  // of one's own, counted here
}

impl Sea {
    pub fn new() -> Sea {
        Sea { chunks: Vec::new(), version: 0, others: Vec::new(), ids: Vec::new(), own: 0, strokes: 0 }
    }
}

// A boat as it is drawn somewhere: where, how she lies and what moves on her.
#[derive(Clone, Copy)]
pub struct Afloat {
    pub id: u32,
    pub kind: u8,
    pub paint: u8,
    pub x: f64,
    pub y: f64,
    pub angle: f64,
    pub pose: Pose,
    pub moving: Moving,
    pub moves: bool, // she is in use (rolls), or is one's own
}

// Where somebody aboard is: on a seat, or standing at the ferry's rail.
#[derive(Clone, Copy)]
pub enum Aboard {
    Sits(Seated),
    Stands([f64; 3], f32),
}

// What a report says of a boat (fleetboat::told) as her state: the nose is the oars' place in the stroke, the lean how hard the engine works.
pub fn state_told(v: &Rolling) -> BoatState {
    let (stroke, engine) = fleetboat::parts(v.pitch as f32, v.roll as f32);
    let mut s = BoatState::at(v.x, v.y, v.angle);
    s.vx = v.speed * js_cos(v.angle);
    s.vy = v.speed * js_sin(v.angle);
    s.wheel = v.steer;
    s.engine = engine;
    s.stroke = stroke as f64;
    s
}

fn afloat(id: u32, d: &Driven) -> Afloat {
    Afloat { id: id, kind: d.kind, paint: d.paint, x: d.state.x, y: d.state.y, angle: d.state.angle, pose: d.pose, moving: Boats::moving(d), moves: true }
}

// A point of a boat's space (game units ahead, up and to starboard) in the world.
fn point_on(a: &Afloat, ahead: f64, up: f64, side: f64) -> [f64; 3] {
    let m = boats::model_matrix(a.x, a.y, a.angle, &a.pose, a.x, a.y);
    let p = m.transform_point(Vec3::new((ahead * 0.01) as f32, (up * 0.01) as f32, (side * 0.01) as f32));
    [a.x + p.x as f64 * 100.0, a.y + p.z as f64 * 100.0, p.y as f64 * 100.0]
}

// Where the one in `place` of a boat is. The first is at the oars or the wheel, as the one in the game for one; a passenger sits where
// fleetboat::place_of says, hands in the lap; the ferry's stand at her rail.
pub fn aboard(a: &Afloat, place: u8) -> Aboard {
    if place == 0 {
        let mut s = boats::seated_in(a.kind, &a.moving, false);
        s.x = a.x;
        s.y = a.y;
        s.angle = a.angle;
        s.pose = a.pose;
        return Aboard::Sits(s);
    }
    let (at, turn, stands) = fleetboat::place_of(a.kind, place);
    if stands {
        let p = point_on(a, at[0], at[2], at[1]);
        return Aboard::Stands(p, bikes::yaw_of(a.angle + turn));
    }
    let (x, y, z) = (at[0] as f32, at[2] as f32, at[1] as f32);
    let hand = |side: f32| Vec3::new((x + 9.0) * 0.01, (y + 3.0) * 0.01, (z + 6.0 * side) * 0.01);
    Aboard::Sits(Seated { clip: rigdata::CLIP_SIT, x: a.x, y: a.y, angle: a.angle, pose: a.pose, seat: Vec3::new(x * 0.01, y * 0.01, z * 0.01), floor: hull(a.kind).floor * 0.01, aft: turn > QUARTER, left: hand(-1.0), right: hand(1.0), hold: Grasp::Lap, lean: 0.05 })
}

impl Boats {
    // Once a frame in a shared world: the boat one sits in is there, or (None) one sits in none. It moves nothing; the wake follows and
    // the chase camera does, as when the boat is one's own in the game for one. `eye`: the camera as it is and its heading, which the chase camera
    // eases from when one has got in. `t` is Game::seconds.
    pub fn show(&mut self, world: &World, v: Option<&Own>, eye: (f64, f64, f64, f32), input: &Input, mouse_sens: f32, t: f64) {
        let v = match v {
            Some(v) => v,
            None => {
                if self.driven.is_some() {
                    self.driven = None;
                    self.wake.clear();
                }
                if let Some(sea) = self.shared.as_mut() {
                    sea.own = 0;
                    sea.strokes = 0;
                }
                return;
            }
        };
        let new = self.driven.is_none() || self.shared.as_ref().map_or(true, |s| s.own != v.id);
        let dt = input.dt as f64;
        if new {
            let b = Boat { kind: v.kind, paint: v.paint, x: v.state.x, y: v.state.y, angle: v.state.angle, pose: boats::resting(world, v.kind, v.state.x, v.state.y, v.state.angle) };
            self.begin(&b);
            self.off = [eye.0 - b.x, eye.1 - b.y, eye.2 - (b.pose.z + boats::cam_up(b.kind))];
            self.follow_yaw = eye.3;
            self.cam_yaw = eye.3;
            self.cam_pitch = boats::CAM_PITCH;
            if let Some(sea) = self.shared.as_mut() {
                sea.own = v.id;
                sea.strokes = v.state.strokes;
            }
        }
        let mut d = match self.driven {
            Some(d) => d,
            None => return,
        };
        let mut state = v.state;
        if !v.counted {
            // (a passenger is not told the strokes: one more each time the oars come round)
            if let Some(sea) = self.shared.as_mut() {
                if !new && state.engine != 0.0 && state.stroke < d.state.stroke - PI64 {
                    sea.strokes = sea.strokes.wrapping_add(1);
                }
                state.strokes = sea.strokes;
            }
            if !new && dt > 0.0 {
                let turned = (wrap64(state.angle - d.state.angle) / dt).max(-TURN_MOST).min(TURN_MOST);
                state.rate = d.state.rate + (turned - d.state.rate) * (8.0 * dt).min(1.0);
            }
        }
        d.kind = v.kind;
        d.paint = v.paint;
        d.state = state;
        d.aground = boats::grounding(world, d.kind, state.x, state.y, state.angle) > 0.0;
        self.pose(world, &mut d, dt, t);
        self.follow_wake(&d, dt);
        self.driven = Some(d);
        self.chase(&d, input, mouse_sens);
    }

    // Once a frame in a shared world: the others' boats that are in use. What a report does not say of them (how they float, the turn of
    // the propeller, how fast they turn) is kept from the frame before.
    pub fn others(&mut self, world: &World, convoy: &Convoy, dt: f32, t: f64) {
        let mut sea = match self.shared.take() {
            Some(s) => s,
            None => return,
        };
        let dt = dt as f64;
        let mut next: Vec<Other> = Vec::new();
        for v in convoy.rolling.iter() {
            if v.kind != BOAT || v.id == sea.own || (v.looks[0] as usize) >= boatmodel::KINDS || (v.looks[2] as usize) >= boatmodel::PAINTS {
                continue;
            }
            let mut state = state_told(v);
            let old = sea.others.iter().find(|o| o.id == v.id);
            let mut d = match old {
                Some(o) => o.d,
                None => Driven { state: state, kind: v.looks[0], paint: v.looks[2], pose: boats::resting(world, v.looks[0], v.x, v.y, v.angle), spin: 0.0, aground: false, heave: [0.0; 3], trim: 0.0, lean: 0.0 },
            };
            if old.is_some() && dt > 0.0 {
                let turned = (wrap64(state.angle - d.state.angle) / dt).max(-TURN_MOST).min(TURN_MOST);
                state.rate = d.state.rate + (turned - d.state.rate) * (8.0 * dt).min(1.0);
                state.strokes = d.state.strokes;
                if state.engine != 0.0 && state.stroke < d.state.stroke - PI64 {
                    state.strokes = state.strokes.wrapping_add(1);
                }
            }
            d.kind = v.looks[0];
            d.paint = v.looks[2];
            d.state = state;
            d.aground = boats::grounding(world, d.kind, state.x, state.y, state.angle) > 0.0;
            // (a boat that is new here is where the water has her at once)
            self.pose(world, &mut d, if old.is_some() { dt } else { 1.0 }, t);
            next.push(Other { id: v.id, d: d });
        }
        sea.others = next;
        self.shared = Some(sea);
    }

    // The boats that lie near (ccx, ccy), as the records and the seed have them: a few chunks are asked a frame, and at once those whose
    // records have changed. The seed's are still meshes like the berths' of the game for one, a record's rides the swell.
    pub(crate) fn lie(&mut self, world: &mut World, ccx: i32, ccy: i32, rad: i32) {
        let mut sea = match self.shared.take() {
            Some(s) => s,
            None => return,
        };
        let mut i = 0;
        while i < sea.chunks.len() {
            let c = &sea.chunks[i];
            if (c.cx - ccx).abs() > rad || (c.cy - ccy).abs() > rad || !Cars::ready(world, c.cx, c.cy) {
                for &k in c.slots.iter() {
                    self.standing[k].taken = true;
                }
                sea.chunks.swap_remove(i);
                continue;
            }
            i += 1;
        }
        if world.fleet_version() != sea.version {
            sea.version = world.fleet_version();
            for i in 0..sea.chunks.len() {
                if world.fleet_mark(sea.chunks[i].cx, sea.chunks[i].cy) != sea.chunks[i].mark {
                    self.ask(&mut sea.chunks[i], world);
                }
            }
        }
        let mut asked = 0;
        for ring in 0..(rad + 1) {
            for dy in -ring..(ring + 1) {
                for dx in -ring..(ring + 1) {
                    let (cx, cy) = (ccx + dx, ccy + dy);
                    if asked >= FILL_PER_FRAME || (dx.abs() != ring && dy.abs() != ring) || !Cars::ready(world, cx, cy) || sea.chunks.iter().any(|c| c.cx == cx && c.cy == cy) {
                        continue;
                    }
                    let mut c = Chunk { cx: cx, cy: cy, mark: 0, records: Vec::new(), slots: Vec::new() };
                    self.ask(&mut c, world);
                    sea.chunks.push(c);
                    asked += 1;
                }
            }
        }
        self.left.clear();
        sea.ids.clear();
        for c in sea.chunks.iter() {
            for r in c.records.iter() {
                if r.0 != sea.own {
                    self.left.push(r.1);
                    sea.ids.push(r.0);
                }
            }
        }
        self.shared = Some(sea);
    }

    fn ask(&mut self, c: &mut Chunk, world: &mut World) {
        for &k in c.slots.iter() {
            self.standing[k].taken = true;
        }
        c.slots.clear();
        c.records.clear();
        let mut there: Vec<Standing> = Vec::new();
        world.fleet_in(c.cx, c.cy, &mut there);
        c.mark = world.fleet_mark(c.cx, c.cy);
        for s in there.iter() {
            let t = &s.stand;
            if t.home.kind != BOAT || t.how != STANDS || (t.style as usize) >= boatmodel::KINDS || (t.paint as usize) >= boatmodel::PAINTS {
                continue;
            }
            let b = fleetboat::lying(world, t.style, t.paint, f64::from_bits(t.x), f64::from_bits(t.y), f64::from_bits(t.angle));
            if s.id != 0 {
                c.records.push((s.id, b));
                continue;
            }
            // (into a place that another has left, so that the others keep theirs: the graphics card knows them by it)
            let free = self.standing.iter().position(|s| s.taken);
            self.launch(b, 0);
            let k = match free {
                Some(k) => {
                    self.standing.swap_remove(k);
                    k
                }
                None => self.standing.len() - 1,
            };
            c.slots.push(k);
        }
    }

    // Every boat of a shared world that is drawn as it moves or rides the swell: the records' that lie, the others' in use, and one's own.
    // (The seed's that lie are still meshes: `group`.)
    pub fn shown(&self, world: &World, t: f64) -> Vec<Afloat> {
        let mut out: Vec<Afloat> = Vec::new();
        let sea = match &self.shared {
            Some(s) => s,
            None => return out,
        };
        for (i, b) in self.left.iter().enumerate() {
            let taken = sea.ids.get(i).map_or(false, |id| sea.others.iter().any(|o| o.id == *id) || (sea.own != 0 && *id == sea.own));
            if !taken {
                out.push(Afloat { id: sea.ids.get(i).map_or(0, |id| *id), kind: b.kind, paint: b.paint, x: b.x, y: b.y, angle: b.angle, pose: boats::riding(world, b, t), moving: at_rest(), moves: false });
            }
        }
        for o in sea.others.iter() {
            if o.id != sea.own {
                out.push(afloat(o.id, &o.d));
            }
        }
        if let Some(d) = &self.driven {
            out.push(afloat(sea.own, d));
        }
        out
    }

    // Does a shared world's chunk have its boats here, so that `shown` has them?
    pub(crate) fn has_chunk(&self, cx: i32, cy: i32) -> bool {
        self.shared.as_ref().map_or(false, |s| s.chunks.iter().any(|c| c.cx == cx && c.cy == cy))
    }

    // The record of the boat that is shown as one's own: it is not one of the others, though the convoy may have it too.
    pub fn own(&self) -> Option<u32> {
        self.shared.as_ref().filter(|s| self.driven.is_some() && s.own != 0).map(|s| s.own)
    }

    // The boat of record `id` as it is drawn (a seed's that lies has no record, and nobody sits in it).
    pub fn find(&self, world: &World, id: u32, t: f64) -> Option<Afloat> {
        if id == 0 {
            return None;
        }
        self.shown(world, t).into_iter().find(|a| a.id == id)
    }

    // The others' boats that are in use, for the ear: the record and the boat.
    pub fn sailing(&self) -> Vec<(u32, Driven)> {
        match &self.shared {
            Some(s) => s.others.iter().map(|o| (o.id, o.d)).collect(),
            None => Vec::new(),
        }
    }

    // One of `shown` as a renderer draws it, relative to its origin (ox, oy): with less to it far from (ex, ey).
    pub fn view(&self, a: &Afloat, ox: f64, oy: f64, ex: f64, ey: f64) -> BoatView {
        let far = (a.x - ex) * (a.x - ex) + (a.y - ey) * (a.y - ey) > FAR_BOAT * FAR_BOAT;
        BoatView { mesh: boats::mesh_index(a.kind, a.paint, far), bones: boatmodel::bones(a.kind, &a.moving), model: boats::model_matrix(a.x, a.y, a.angle, &a.pose, ox, oy) }
    }

    pub fn is_shared(&self) -> bool {
        self.shared.is_some()
    }
}

// The oars or the wheel, in words, for one who would take them.
pub fn wheel_words(kind: u8) -> &'static str {
    if kind == ROW { "Take the oars" } else { "Take the wheel" }
}

// What F says of a boat that nobody is at the wheel of, as the game for one says it (Game::boat_prompt).
pub fn board_words(kind: u8) -> &'static str {
    if kind == ROW { "Row" } else if kind == FERRY { "Take the wheel" } else { "Drive boat" }
}

pub use crate::boats::EXIT_SPEED;

// The speed over the water of the ride of a boat, game units a second.
pub fn speed_of(r: &crate::ride::BoatRide) -> f64 {
    fleetboat::state_of(r).speed()
}
