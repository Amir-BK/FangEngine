// onlinefleet - the vehicles of a world shared with others (docs/design/vehicles.md, "Piece two"): those that roll, drawn every frame
// from the convoy, the names of who sits in the cars, and what the log says of them. Those that stand or lie are the keepers' (cardraw,
// bikedraw), and only cars and bicycles are known here.

use fang::camera::Camera;
use fang::color::Color;
use fang::math::{tan, Mat4, Vec3};
use fangvk::gpu::Gpu;
use fangvk::mesh::{push_skinned, Vertex, VERTEX_BYTES};
use worldlib::cars::CAR_RADIUS;
use worldlib::company::Fellow;
use worldlib::fleet::{BIKE, CAR};
use worldlib::game::Game;

use crate::cardraw;

const FAR_CAR: f32 = 20.0; // renderer units of 3 m: the far mesh beyond 60 m,
const FAR_BIKE: f32 = 10.0; // a bicycle's beyond 30
const BEHIND: f32 = -6.0; // farther behind the camera than this and nothing of it is seen
const KEPT_FREE: usize = 3 << 20; // of the frame's vertex buffer, for the figures and what else comes after
const LAMPS_ON: f32 = 0.3; // the day's lamps are on from here (Daylight::lamps_on)
const OVER_ROOF: f64 = 85.0; // game units from the road to the names over a car
const NAMED: f32 = 340.0; // renderer units: as far as other players are named
const WHITE: Color = Color { r: 255, g: 255, b: 255 };

fn place(game: &Game, x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(((x - game.ox) * 0.01) as f32, (z * 0.01) as f32, ((y - game.oy) * 0.01) as f32)
}

// Is this place in the chunks that cars are drawn in?
fn near(game: &Game, x: f64, y: f64) -> bool {
    let r = CAR_RADIUS.min(game.world.radius);
    ((x / 1000.0).floor() as i32 - game.ccx).abs() <= r && ((y / 1000.0).floor() as i32 - game.ccy).abs() <= r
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
    verts: Vec<Vertex>,
    mats: Vec<Mat4>,
}

impl FleetView {
    pub fn new() -> FleetView {
        FleetView { drawn: Vec::new(), verts: Vec::new(), mats: Vec::new() }
    }

    // The others' vehicles that roll: skinned like the driven one, the nearest first, the far mesh from a distance on, none beyond the
    // chunks that cars are drawn in, none behind the camera, and none when the frame's buffer runs short.
    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, camera: &Camera, lamps_on: f32, posed: &mut Vec<Vec3>) {
        self.drawn.clear();
        let led = match &game.led {
            Some(l) => l,
            None => return,
        };
        let own_car = game.cars.as_ref().and_then(|c| c.own());
        let own_bike = game.bikes.as_ref().and_then(|b| b.own());
        let mut order: Vec<(f32, usize)> = Vec::new();
        for (i, v) in led.convoy.rolling.iter().enumerate() {
            let shown_as_own = (v.kind == CAR && own_car == Some(v.id)) || (v.kind == BIKE && own_bike == Some(v.id));
            let to = place(game, v.x, v.y, v.z) - camera.position;
            if (v.kind == CAR || v.kind == BIKE) && !shown_as_own && near(game, v.x, v.y) && to.dot(camera.forward()) > BEHIND {
                order.push((to.length(), i));
            }
        }
        order.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        for &(far, i) in order.iter() {
            let v = &led.convoy.rolling[i];
            let room = gpu.dynamic_free();
            let fits = |indices: usize| indices * VERTEX_BYTES + KEPT_FREE <= room;
            self.verts.clear();
            if v.kind == CAR {
                if let Some(cars) = &game.cars {
                    if let Some(view) = cars.other_view(v, far > FAR_CAR, game.ox, game.oy) {
                        if fits(cars.mesh(view.mesh).indices.len()) {
                            push_skinned(cars.mesh(view.mesh), &view.bones, &view.model, &mut self.mats, posed, &mut self.verts);
                            cardraw::lamps(&mut self.verts, view.braking, lamps_on > LAMPS_ON);
                        }
                    }
                }
            } else if let Some(bikes) = &game.bikes {
                if let Some(view) = bikes.other_view(v, far > FAR_BIKE, game.ox, game.oy) {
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
        out
    }

    // The names of all in a car stand over its roof in one line. (A cyclist's stands over his head, as anybody's does.)
    pub fn names(&self, gpu: &mut Gpu, game: &Game, camera: &Camera, company: &[Fellow], me: u16, size: i32) {
        let led = match &game.led {
            Some(l) => l,
            None => return,
        };
        let (w, h) = (gpu.width(), gpu.height());
        let (forward, right, up) = (camera.forward(), camera.right(), camera.up());
        let focal = 0.5 * (h as f32) / tan(0.5 * camera.fov_y);
        for car in self.in_use(game).iter() {
            if car.kind != CAR {
                continue;
            }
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
            let v = place(game, car.x, car.y, car.z + OVER_ROOF) - camera.position;
            let d = v.dot(forward);
            if text.is_empty() || d < 0.3 || v.length() > NAMED {
                continue;
            }
            let x = 0.5 * (w as f32) + v.dot(right) / d * focal - 0.5 * (gpu.hud_label_width(size, &text) as f32);
            let y = 0.5 * (h as f32) - v.dot(up) / d * focal - 7.0 * (size as f32);
            if x > -200.0 && x < w as f32 && y > 0.0 && y < h as f32 {
                gpu.hud_label(x as i32, y as i32, size, WHITE, 0.9, &text);
            }
        }
    }

    // What one sits in, and every vehicle with a record that is drawn (kind=number@place:who sits in it), for FANG_ONLINE_LOG and
    // tools/check-online.mjs. None: there is no shared world yet.
    pub fn log(&self, game: &Game) -> Option<String> {
        let led = match &game.led {
            Some(l) => l,
            None => return None,
        };
        let used = self.in_use(game);
        let mut s = String::from("sits=-");
        if let Some(m) = led.convoy.mine {
            let at = used.iter().find(|u| u.id == m.id).map(|u| (u.x, u.y));
            let at = at.or_else(|| led.convoy.rolling.iter().find(|v| v.id == m.id && (v.kind == CAR || v.kind == BIKE)).map(|v| (v.x, v.y)));
            let at = at.or_else(|| led.convoy.stand(m.id).filter(|t| t.home.kind == CAR || t.home.kind == BIKE).map(|t| (f64::from_bits(t.x), f64::from_bits(t.y))));
            if let Some((x, y)) = at {
                s = format!("sits={}:{}@{:.0},{:.0}", m.id, m.place, x, y);
            }
        }
        for u in used.iter() {
            let who: Vec<String> = led.convoy.seats(u.id).iter().filter(|w| **w != 0).map(|w| w.to_string()).collect();
            let who = if who.is_empty() { String::from("-") } else { who.join("+") };
            s.push_str(&format!(" {}={}@{:.0},{:.0}:{}", if u.kind == CAR { "car" } else { "bike" }, u.id, u.x, u.y, who));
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
        Some(s)
    }
}
