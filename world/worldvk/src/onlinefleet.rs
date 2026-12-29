// onlinefleet - the vehicles of a world shared with others (docs/design/vehicles.md, "Piece two"): the cars and bicycles that roll, drawn
// every frame from the convoy, the names of who sits in the cars, boats and aircraft, and what the log says of all of them. Cars and bicycles that
// stand or lie are the keepers' (cardraw, bikedraw); boats are all drawn by boatdraw; aircraft are all flightshown.rs's and drawn with one's
// own (main.rs).

use fang::camera::Camera;
use fang::color::Color;
use fang::math::{tan, Mat4, Vec3};
use fangvk::gpu::Gpu;
use fangvk::mesh::{push_skinned, Vertex, VERTEX_BYTES};
use worldlib::boats::{Grasp, Pose, Seated};
use worldlib::carbody;
use worldlib::cars::CAR_RADIUS;
use worldlib::company::Fellow;
use worldlib::fleet::{BIKE, BOAT, CAR};
use worldlib::boatmodel::FERRY;
use worldlib::fleetair::{self, HELICOPTER, PLANE};
use worldlib::flight::GU;
use worldlib::flightshown;
use worldlib::game::Game;
use worldlib::rigdata;

use crate::cardraw;

const FAR_CAR: f32 = 20.0; // renderer units of 3 m: the far mesh beyond 60 m,
const FAR_BIKE: f32 = 10.0; // a bicycle's beyond 30
const BEHIND: f32 = -6.0; // farther behind the camera than this and nothing of it is seen
// Of the frame's vertex buffer, for the figures and what else comes after. Less than a quarter of the buffer as it starts: the
// vehicles can then fill it past three quarters, at which the backend makes it larger for the next frame.
pub const KEPT_FREE: usize = 3 << 19;
const LAMPS_ON: f32 = 0.3; // the day's lamps are on from here (Daylight::lamps_on)
const OVER_ROOF: f64 = 85.0; // game units from the road to the names over a car,
const OVER_PLANE: f64 = 130.0; // and from the centre of gravity to those over the An-2
const OVER_HELICOPTER: f64 = 100.0; // and the helicopter
const OVER_BOAT: f64 = 110.0; // and from the water to those over a boat
const OVER_FERRY: f64 = 260.0; // and over the ferry's wheelhouse
const NAMED: f32 = 340.0; // renderer units: as far as other players are named
const WHITE: Color = Color { r: 255, g: 255, b: 255 };
const SEEN_INSIDE: f64 = 3000.0; // game units (90 m): farther off nothing is made out through a car's glass

fn place(game: &Game, x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(((x - game.ox) * 0.01) as f32, (z * 0.01) as f32, ((y - game.oy) * 0.01) as f32)
}

// Is this place in the chunks that cars are drawn in? (What rolls beyond them is afardraw.rs's.)
pub fn near(game: &Game, x: f64, y: f64) -> bool {
    let r = CAR_RADIUS.min(game.world.radius);
    ((x / 1000.0).floor() as i32 - game.ccx).abs() <= r && ((y / 1000.0).floor() as i32 - game.ccy).abs() <= r
}

// The figure of one who sits at `place` of the car with record `id`, where that car is drawn (one's own as its keeper has it, another's
// as the convoy has it), and the car's place. None: no such car is drawn, or too far off to be looked into.
pub fn figure_in(game: &Game, id: u32, place: u8) -> Option<(Seated, [f64; 3])> {
    let convoy = match game.convoy() {
        Some(c) => c,
        None => return None,
    };
    let rolls = convoy.rolling.iter().find(|v| v.id == id);
    if convoy.stand(id).map(|s| s.home.kind).or(rolls.map(|v| v.kind)).map_or(false, fleetair::is_aircraft) {
        return flightshown::figure_aboard(game, id, place);
    }
    let own = game.cars.as_ref().filter(|c| c.own() == Some(id)).and_then(|c| c.driven.as_ref().map(|d| ([d.state.x, d.state.y, d.z], d.state.angle, d.pitch, d.roll, d.look)));
    let other = rolls.filter(|v| v.kind == CAR).map(|v| ([v.x, v.y, v.z], v.angle, v.pitch, v.roll, v.looks[1]));
    let (at, angle, pitch, roll, look) = match own.or(other) {
        Some(c) => c,
        None => return None,
    };
    let (dx, dy) = (at[0] - game.cam.x, at[1] - game.cam.y);
    if dx * dx + dy * dy > SEEN_INSIDE * SEEN_INSIDE {
        return None;
    }
    seat_in_car(at, angle, pitch, roll, look, place).map(|s| (s, at))
}

// Who sits at `place` of a car that is drawn there. None: that body has no such seat.
pub fn seat_in_car(at: [f64; 3], angle: f64, pitch: f64, roll: f64, look: u8, place: u8) -> Option<Seated> {
    if (look as usize) >= carbody::LOOKS {
        return None;
    }
    let s = carbody::seat_at(look, place)?;
    let (x, y, z) = (s[0], s[1], s[2]);
    // (the car's x, y, z are the renderer's x, z, y) the driver's hands on the wheel's rim, another's in his lap
    let wheel = carbody::wheel_held(look);
    let held = |i: usize| Vec3::new(wheel[i][0], wheel[i][2], wheel[i][1]);
    let lap = |side: f32| Vec3::new((x + 9.0) * 0.01, (z + 3.0) * 0.01, (y + 6.0 * side) * 0.01);
    let (left, right, hold) = if place == 0 { (held(2) * 0.01, held(3) * 0.01, Grasp::Wheel { hub: held(0) * 0.01, ahead: held(1) }) } else { (lap(-1.0), lap(1.0), Grasp::Lap) };
    let clip = if place == 0 { rigdata::CLIP_DRIVE } else { rigdata::CLIP_SIT };
    Some(Seated { clip: clip, x: at[0], y: at[1], angle: angle, pose: Pose { z: at[2], pitch: pitch, roll: roll }, seat: Vec3::new(x * 0.01, z * 0.01, y * 0.01), floor: 0.13, aft: false, left: left, right: right, hold: hold, lean: -0.15 })
}

// A vehicle in use, where it is drawn: one of the others', or one's own.
struct InUse {
    kind: u8,
    id: u32,
    x: f64,
    y: f64,
    z: f64,
}

pub struct FleetView {
    drawn: Vec<u32>, // the others' vehicles that the last frame drew
    behind: Vec<u32>, // and those that were behind the camera
    verts: Vec<Vertex>,
    mats: Vec<Mat4>,
}

impl FleetView {
    pub fn new() -> FleetView {
        FleetView { drawn: Vec::new(), behind: Vec::new(), verts: Vec::new(), mats: Vec::new() }
    }

    // The others' vehicles that roll: skinned like the driven one, the nearest first, the far mesh from a distance on, none beyond the
    // chunks that cars are drawn in (`near`), none behind the camera, and none when the frame's buffer runs short.
    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, camera: &Camera, lamps_on: f32, posed: &mut Vec<Vec3>) {
        self.drawn.clear();
        self.behind.clear();
        let convoy = match game.convoy() {
            Some(c) => c,
            None => return,
        };
        let own_car = game.cars.as_ref().and_then(|c| c.own());
        let own_bike = game.bikes.as_ref().and_then(|b| b.own());
        let mut order: Vec<(f32, usize)> = Vec::new();
        for (i, v) in convoy.rolling.iter().enumerate() {
            let shown_as_own = (v.kind == CAR && own_car == Some(v.id)) || (v.kind == BIKE && own_bike == Some(v.id));
            let to = place(game, v.x, v.y, v.z) - camera.position;
            if (v.kind == CAR || v.kind == BIKE) && !shown_as_own && near(game, v.x, v.y) {
                if to.dot(camera.forward()) > BEHIND {
                    order.push((to.length(), i));
                } else {
                    self.behind.push(v.id);
                }
            }
        }
        order.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let closer = crate::offline::vehicles(game);
        for &(far, i) in order.iter() {
            let v = &convoy.rolling[i];
            let room = gpu.dynamic_free();
            let fits = |indices: usize| indices * VERTEX_BYTES + KEPT_FREE <= room;
            self.verts.clear();
            if v.kind == CAR {
                if let Some(cars) = &game.cars {
                    if let Some(view) = cars.other_view(v, far > FAR_CAR * closer, game.ox, game.oy) {
                        if fits(cars.mesh(view.mesh).indices.len()) {
                            push_skinned(cars.mesh(view.mesh), &view.bones, &view.model, &mut self.mats, posed, &mut self.verts);
                            cardraw::lamps(&mut self.verts, view.braking, lamps_on > LAMPS_ON);
                        }
                    }
                }
            } else if let Some(bikes) = &game.bikes {
                if let Some(view) = bikes.other_view(v, far > FAR_BIKE * closer, game.ox, game.oy) {
                    if fits(bikes.mesh(view.mesh).indices.len()) {
                        push_skinned(bikes.mesh(view.mesh), &view.bones, &view.model, &mut self.mats, posed, &mut self.verts);
                    }
                }
            }
            if self.verts.len() > 0 && gpu.draw_dynamic(&self.verts) {
                self.drawn.push(v.id);
            }
        }
    }

    // What is in use and drawn: the others' as the last frame had them, and one's own as its keeper shows it.
    fn in_use(&self, game: &Game) -> Vec<InUse> {
        let mut out: Vec<InUse> = Vec::new();
        let led = match &game.led {
            Some(l) => l,
            None => return out,
        };
        let own_car = game.cars.as_ref().and_then(|c| c.own().and_then(|id| c.driven.as_ref().map(|d| (id, d.state.x, d.state.y, d.z))));
        if let Some((id, x, y, z)) = own_car {
            out.push(InUse { kind: CAR, id: id, x: x, y: y, z: z });
        }
        let own_bike = game.bikes.as_ref().and_then(|b| b.own().and_then(|id| b.ridden.as_ref().map(|r| (id, r.state.x, r.state.y))));
        if let Some((id, x, y)) = own_bike {
            out.push(InUse { kind: BIKE, id: id, x: x, y: y, z: game.ch.z });
        }
        for v in led.convoy.rolling.iter() {
            if self.drawn.contains(&v.id) {
                out.push(InUse { kind: v.kind, id: v.id, x: v.x, y: v.y, z: v.z });
            }
        }
        // boats: every one with a record that is near, lying or under way (boatdraw draws them)
        if let Some(b) = &game.boats {
            for a in b.shown(&game.world, game.seconds).iter().filter(|a| a.id != 0 && near(game, a.x, a.y)) {
                out.push(InUse { kind: BOAT, id: a.id, x: a.x, y: a.y, z: a.pose.z });
            }
        }
        // aircraft: one's own, and the others' with a record (flightshown.rs draws them)
        if let Some(f) = &game.flight {
            if let Some(m) = led.convoy.mine.filter(|_| f.aboard) {
                let (x, y, z) = f.pos_game();
                out.push(InUse { kind: if f.rotor { HELICOPTER } else { PLANE }, id: m.id, x: x, y: y, z: z });
            }
            for o in f.shown_others().iter().filter(|o| o.id != 0) {
                let p = o.plane.pos;
                out.push(InUse { kind: if o.rotor { HELICOPTER } else { PLANE }, id: o.id, x: (o.origin.0 + p.x as f64) * GU, y: (o.origin.1 + p.z as f64) * GU, z: p.y as f64 * GU });
            }
        }
        out
    }

    // The names of all in a car stand over its roof in one line, and so do those of an aircraft. (A cyclist's stands over his head, as
    // anybody's does.)
    pub fn names(&self, gpu: &mut Gpu, game: &Game, camera: &Camera, company: &[Fellow], me: u16, size: i32) {
        let led = match &game.led {
            Some(l) => l,
            None => return,
        };
        let (w, h) = (gpu.width(), gpu.height());
        let (forward, right, up) = (camera.forward(), camera.right(), camera.up());
        let focal = 0.5 * (h as f32) / tan(0.5 * camera.fov_y);
        for car in self.in_use(game).iter() {
            let over = match car.kind {
                CAR => OVER_ROOF,
                PLANE => OVER_PLANE,
                HELICOPTER => OVER_HELICOPTER,
                BOAT => if led.convoy.stand(car.id).map_or(false, |s| s.style == FERRY) { OVER_FERRY } else { OVER_BOAT },
                _ => continue,
            };
            let mut text = String::new();
            for &who in led.convoy.seats(car.id).iter() {
                if who == me {
                    continue;
                }
                if let Some(f) = company.iter().find(|f| f.who == who) {
                    if !text.is_empty() {
                        text.push_str(", ");
                    }
                    text.push_str(&f.name);
                }
            }
            let v = place(game, car.x, car.y, car.z + over) - camera.position;
            let d = v.dot(forward);
            if text.is_empty() || d < 0.3 || v.length() > NAMED {
                continue;
            }
            // (with how far it is, as the name of one on foot has it)
            let (dx, dy) = (car.x - game.cam.x, car.y - game.cam.y);
            let far = (dx * dx + dy * dy).sqrt();
            if far > 1500.0 {
                text = format!("{}  {} m", text, (far * 0.03) as i32);
            }
            let x = 0.5 * (w as f32) + v.dot(right) / d * focal - 0.5 * (gpu.hud_label_width(size, &text) as f32);
            let y = 0.5 * (h as f32) - v.dot(up) / d * focal - 7.0 * (size as f32);
            if x > -200.0 && x < w as f32 && y > 0.0 && y < h as f32 {
                gpu.hud_label(x as i32, y as i32, size, WHITE, if far > 1500.0 { 0.6 } else { 0.9 }, &text);
            }
        }
    }

    // What one sits in, every vehicle with a record that is drawn, or would be if one turned round (kind=number@place:who sits in it), and
    // every other who is in the air (diver=who@place), for FANG_ONLINE_LOG and tools/check-online.mjs. None: there is no shared world yet.
    pub fn log(&self, game: &Game) -> Option<String> {
        let led = match &game.led {
            Some(l) => l,
            None => return None,
        };
        let mut used = self.in_use(game);
        for v in led.convoy.rolling.iter().filter(|v| self.behind.contains(&v.id)) {
            used.push(InUse { kind: v.kind, id: v.id, x: v.x, y: v.y, z: v.z });
        }
        let mut s = String::from("sits=-");
        if let Some(m) = led.convoy.mine {
            let at = used.iter().find(|u| u.id == m.id).map(|u| (u.x, u.y));
            let at = at.or_else(|| led.convoy.rolling.iter().find(|v| v.id == m.id).map(|v| (v.x, v.y)));
            let at = at.or_else(|| led.convoy.stand(m.id).map(|t| (f64::from_bits(t.x), f64::from_bits(t.y))));
            if let Some((x, y)) = at {
                s = format!("sits={}:{}@{:.0},{:.0}", m.id, m.place, x, y);
            }
        }
        for u in used.iter() {
            let who: Vec<String> = led.convoy.seats(u.id).iter().filter(|w| **w != 0).map(|w| w.to_string()).collect();
            let who = if who.is_empty() { String::from("-") } else { who.join("+") };
            let word = match u.kind {
                CAR => "car",
                PLANE => "plane",
                HELICOPTER => "heli",
                BOAT => "boat",
                _ => "bike",
            };
            s.push_str(&format!(" {}={}@{:.0},{:.0}:{}", word, u.id, u.x, u.y, who));
        }
        let mut cars: Vec<(u32, f64, f64)> = Vec::new();
        if let Some(c) = &game.cars {
            c.standing_records(game.ccx, game.ccy, game.world.radius, &mut cars);
        }
        for &(id, x, y) in cars.iter() {
            s.push_str(&format!(" car={}@{:.0},{:.0}:-", id, x, y));
        }
        let mut bikes: Vec<(u32, f64, f64, bool)> = Vec::new();
        if let Some(b) = &game.bikes {
            b.standing_records(game.ccx, game.ccy, game.world.radius, &mut bikes);
        }
        for &(id, x, y, lies) in bikes.iter() {
            s.push_str(&format!(" bike={}@{:.0},{:.0}:{}", id, x, y, if lies { "lies" } else { "-" }));
        }
        for d in led.convoy.falling.iter() {
            s.push_str(&format!(" diver={}@{:.0},{:.0}", d.who, d.x, d.y));
        }
        Some(s)
    }
}
