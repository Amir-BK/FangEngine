// flightview - the An-2 on a flat green field with a runway, flyable with keys and mouse (FANG v2, software renderer, 640x360).
//
//   W / Up        push the nose down        S / Down      pull the nose up
//   A / Left      roll left                 D / Right     roll right
//   Q / E         rudder left / right (steers the tail wheel on the ground)
//   Shift or PageUp   throttle up           X or PageDown     throttle down
//   F flaps (0, 1/2, full)   B wheel brakes on / off (on at the start, they let go when the throttle passes 60 percent)   V camera (chase, cockpit, fly-by)   G assist on / off   1 engine on / off
//   R or Enter    start again on the runway
//   Mouse         a virtual stick (the mouse moves it, it creeps back to the centre); the keys add to it
//
// Command line (for the headless snapshot scripts): `--demo takeoff` or `--demo landing` lets a scripted pilot fly; `--orbit YAW PITCH
// DIST [ELEV AIL RUD FLAPS RPM]` parks the plane and looks at it from YAW degrees around (0 = from the front), PITCH degrees above,
// DIST metres away, the surfaces deflected as given (-1..1) and the engine at RPM; `--cam chase|cockpit|flyby` starts in that view.

use fang::batch::Batch;
use fang::color::Color;
use fang::font;
use fang::host::{Host, Input};
use fang::math::{clamp, cos, sin, Vec3, PI};
use fang::render::Renderer;
use fang::rng::Rng;

use flightlib::an2::{self, An2, Surfaces};
use flightlib::model::{CameraKind, Controls, Ground, Plane, Surface, VirtualStick};
use flightlib::pilot::{heading_rudder, wings_level, Pilot};
use flightlib::units;

const W: i32 = 640;
const H: i32 = 360;
const SKY_TOP: Color = Color { r: 92, g: 146, b: 214 };
const SKY_LOW: Color = Color { r: 178, g: 210, b: 234 };
const RUNWAY_HALF_W: f32 = 15.0;
const RUNWAY_HALF_L: f32 = 400.0;

// ------------------------------------------------------------------------------------------------ the field

struct Field;

impl Ground for Field {
    fn height(&self, _x: f32, _z: f32) -> f32 {
        0.0
    }
    fn surface(&self, x: f32, z: f32) -> Surface {
        if x.abs() < RUNWAY_HALF_W && z.abs() < RUNWAY_HALF_L {
            return Surface::Runway;
        }
        Surface::Grass
    }
}

fn hash2(x: i32, z: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(374761393).wrapping_add((z as u32).wrapping_mul(668265263));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^ (h >> 16)
}

// floor division
fn fdiv(a: i32, b: i32) -> i32 {
    let q = a / b;
    if a % b != 0 && ((a < 0) != (b < 0)) {
        q - 1
    } else {
        q
    }
}

fn field_colour(ix: i32, iz: i32) -> Color {
    let h = hash2(ix, iz);
    let k = ((h & 255) as f32) / 255.0;
    let mut c = Color::rgb(86, 138, 70).mix(Color::rgb(72, 124, 62), k);
    // some fields are ploughed or ripe
    let hf = hash2(fdiv(ix, 5), fdiv(iz, 5));
    if hf % 7 == 0 {
        c = Color::rgb(156, 148, 88).mix(Color::rgb(140, 132, 80), k);
    } else if hf % 7 == 1 {
        c = Color::rgb(112, 92, 66).mix(Color::rgb(100, 82, 60), k);
    }
    if (ix + iz) & 1 == 0 {
        c = c.scaled(0.96);
    }
    c
}

// a metre-position as renderer units
fn pt(x: f32, y: f32, z: f32) -> Vec3 {
    units::to_render(Vec3::new(x, y, z))
}

// a flat rectangle facing up
fn flat(b: &mut Batch, x0: f32, z0: f32, x1: f32, z1: f32, y: f32, col: Color) {
    let a = b.add_vertex(pt(x0, y, z0));
    let bb = b.add_vertex(pt(x0, y, z1));
    let c = b.add_vertex(pt(x1, y, z1));
    let d = b.add_vertex(pt(x1, y, z0));
    b.add_quad(a, bb, c, d, col);
}

// a triangle wound to face away from `inside`
fn tri_out(b: &mut Batch, p0: Vec3, p1: Vec3, p2: Vec3, inside: Vec3, col: Color) {
    let n = (p1 - p0).cross(p2 - p0);
    let mid = (p0 + p1 + p2) * (1.0 / 3.0);
    let a = b.add_vertex(p0);
    let bb = b.add_vertex(p1);
    let c = b.add_vertex(p2);
    if n.dot(mid - inside) >= 0.0 {
        b.add_tri(a, bb, c, col);
    } else {
        b.add_tri(a, c, bb, col);
    }
}

// a box of the given centre on the ground (metres), half sizes, and wall and roof colours; the roof is a ridge along X when `ridge`.
fn building(b: &mut Batch, cx: f32, cz: f32, hx: f32, hz: f32, h: f32, ridge: f32, wall: Color, roof: Color) {
    let inside = pt(cx, h * 0.5, cz);
    let c = [pt(cx - hx, 0.0, cz - hz), pt(cx + hx, 0.0, cz - hz), pt(cx + hx, 0.0, cz + hz), pt(cx - hx, 0.0, cz + hz)];
    let t = [pt(cx - hx, h, cz - hz), pt(cx + hx, h, cz - hz), pt(cx + hx, h, cz + hz), pt(cx - hx, h, cz + hz)];
    for i in 0..4 {
        let j = (i + 1) % 4;
        tri_out(b, c[i], c[j], t[j], inside, wall);
        tri_out(b, c[i], t[j], t[i], inside, wall);
    }
    if ridge > 0.0 {
        let r0 = pt(cx - hx, h + ridge, cz);
        let r1 = pt(cx + hx, h + ridge, cz);
        tri_out(b, t[0], t[1], r1, inside, roof);
        tri_out(b, t[0], r1, r0, inside, roof);
        tri_out(b, t[3], r1, t[2], inside, roof);
        tri_out(b, t[3], r0, r1, inside, roof);
        tri_out(b, t[0], r0, t[3], inside, wall);
        tri_out(b, t[1], t[2], r1, inside, wall);
    } else {
        tri_out(b, t[0], t[1], t[2], inside, roof);
        tri_out(b, t[0], t[2], t[3], inside, roof);
    }
}

fn tree(b: &mut Batch, x: f32, z: f32, h: f32, col: Color) {
    let inside = pt(x, h * 0.4, z);
    let trunk = Color::rgb(86, 62, 44);
    let r = h * 0.07;
    let p = [pt(x - r, 0.0, z - r), pt(x + r, 0.0, z - r), pt(x + r, 0.0, z + r), pt(x - r, 0.0, z + r)];
    let q = [pt(x - r, h * 0.3, z - r), pt(x + r, h * 0.3, z - r), pt(x + r, h * 0.3, z + r), pt(x - r, h * 0.3, z + r)];
    for i in 0..4 {
        let j = (i + 1) % 4;
        tri_out(b, p[i], p[j], q[j], inside, trunk);
        tri_out(b, p[i], q[j], q[i], inside, trunk);
    }
    let apex = pt(x, h, z);
    let mut ring: Vec<Vec3> = Vec::new();
    for k in 0..7 {
        let a = (k as f32) * 2.0 * PI / 7.0;
        ring.push(pt(x + h * 0.28 * cos(a), h * 0.22, z + h * 0.28 * sin(a)));
    }
    let ins2 = pt(x, h * 0.5, z);
    for k in 0..7 {
        tri_out(b, ring[k], ring[(k + 1) % 7], apex, ins2, col);
    }
}

struct Scene {
    near: Batch,
    far: Batch,
    runway: Batch,
    scenery: Batch,
    cell_x: i32,
    cell_z: i32,
    built: bool,
}

const NEAR_TILE: f32 = 10.0;
const NEAR_HALF: i32 = 20; // tiles each way: 200 m, which is two tiles of the far grid exactly
const FAR_TILE: f32 = 100.0;
const FAR_HALF: i32 = 36; // tiles each way: 3.6 km
const CELL: f32 = 100.0;

fn in_runway_hole(x0: f32, z0: f32, x1: f32, z1: f32) -> bool {
    x1 > -RUNWAY_HALF_W - 5.0 && x0 < RUNWAY_HALF_W + 5.0 && z1 > -RUNWAY_HALF_L && z0 < RUNWAY_HALF_L
}

impl Scene {
    fn new() -> Scene {
        let mut s = Scene { near: Batch::new(), far: Batch::new(), runway: Batch::new(), scenery: Batch::new(), cell_x: 1 << 20, cell_z: 1 << 20, built: false };
        s.build_static();
        s
    }

    fn build_static(&mut self) {
        // the runway: asphalt with a worn centre line dashed every 30 m, solid edge lines, gravel shoulders; 5 m long tiles
        let b = &mut self.runway;
        let cols: [(f32, f32, u32); 9] = [
            (-20.0, -15.0, 0),
            (-15.0, -12.8, 1),
            (-12.8, -12.2, 2),
            (-12.2, -0.3, 1),
            (-0.3, 0.3, 3),
            (0.3, 12.2, 1),
            (12.2, 12.8, 2),
            (12.8, 15.0, 1),
            (15.0, 20.0, 0),
        ];
        let nz = (RUNWAY_HALF_L * 2.0 / 5.0) as i32;
        for k in 0..nz {
            let z0 = -RUNWAY_HALF_L + (k as f32) * 5.0;
            for c in 0..9 {
                let (xa, xb, kd) = cols[c];
                let mut col = Color::rgb(78, 80, 84);
                if kd == 0 {
                    col = Color::rgb(138, 126, 100);
                } else if kd == 2 {
                    col = Color::rgb(206, 206, 198);
                } else if kd == 3 {
                    col = if (k / 6) % 2 == 0 { Color::rgb(214, 214, 206) } else { Color::rgb(78, 80, 84) };
                } else if hash2(c as i32, k) % 5 == 0 {
                    col = Color::rgb(72, 74, 78);
                }
                flat(b, xa, z0, xb, z0 + 5.0, 0.0, col);
            }
        }
        // a threshold bar at both ends
        let sc = &mut self.scenery;
        let mut rng = Rng::new(4242);
        building(sc, -60.0, -120.0, 18.0, 12.0, 8.0, 4.0, Color::rgb(168, 172, 176), Color::rgb(124, 70, 60));
        building(sc, -60.0, 150.0, 8.0, 6.0, 4.5, 2.5, Color::rgb(190, 176, 150), Color::rgb(140, 84, 64));
        building(sc, 70.0, 20.0, 5.0, 4.0, 3.5, 2.0, Color::rgb(200, 190, 170), Color::rgb(110, 60, 56));
        building(sc, 10.0, -430.0, 6.0, 4.0, 3.2, 0.0, Color::rgb(186, 184, 176), Color::rgb(90, 92, 96));
        for _ in 0..90 {
            let x = (rng.next_f32() - 0.5) * 1800.0;
            let z = (rng.next_f32() - 0.5) * 1800.0;
            if x.abs() < 40.0 && z.abs() < 460.0 {
                continue;
            }
            let h = 9.0 + rng.next_f32() * 9.0;
            let g = rng.next_f32();
            tree(sc, x, z, h, Color::rgb(52, 104, 56).mix(Color::rgb(70, 118, 60), g));
        }
        self.runway.finish();
        self.scenery.finish();
    }

    // Rebuilds the ground patches around the plane when it has moved into another 100 m cell.
    fn follow(&mut self, x: f32, z: f32) {
        let cx = (x / CELL).floor() as i32;
        let cz = (z / CELL).floor() as i32;
        if self.built && cx == self.cell_x && cz == self.cell_z {
            return;
        }
        self.built = true;
        self.cell_x = cx;
        self.cell_z = cz;
        let ox = (cx as f32) * CELL;
        let oz = (cz as f32) * CELL;
        let mut near = Batch::new();
        let n = NEAR_HALF;
        for i in -n..n {
            for k in -n..n {
                let x0 = ox + (i as f32) * NEAR_TILE;
                let z0 = oz + (k as f32) * NEAR_TILE;
                if in_runway_hole(x0, z0, x0 + NEAR_TILE, z0 + NEAR_TILE) {
                    continue;
                }
                let ix = (x0 / NEAR_TILE).floor() as i32;
                let iz = (z0 / NEAR_TILE).floor() as i32;
                flat(&mut near, x0, z0, x0 + NEAR_TILE, z0 + NEAR_TILE, 0.0, field_colour(ix, iz));
            }
        }
        near.finish();
        self.near = near;
        let mut far = Batch::new();
        let f = FAR_HALF;
        let inner = (NEAR_HALF as f32) * NEAR_TILE;
        for i in -f..f {
            for k in -f..f {
                let x0 = ox + (i as f32) * FAR_TILE;
                let z0 = oz + (k as f32) * FAR_TILE;
                // leave out what the fine patch covers
                if x0 >= ox - inner && x0 + FAR_TILE <= ox + inner && z0 >= oz - inner && z0 + FAR_TILE <= oz + inner {
                    continue;
                }
                let ix = (x0 / FAR_TILE).floor() as i32;
                let iz = (z0 / FAR_TILE).floor() as i32;
                // 0.5 m below the fine patch and the runway, so that nothing is coplanar where they overlap
                flat(&mut far, x0, z0, x0 + FAR_TILE, z0 + FAR_TILE, -0.5, field_colour(ix * 10, iz * 10));
            }
        }
        far.finish();
        self.far = far;
    }
}

// ------------------------------------------------------------------------------------------------ the HUD

fn put_int(r: &mut Renderer, x: i32, y: i32, col: Color, v: i32) -> i32 {
    let mut cx = x;
    if v < 0 {
        font::draw_text(&mut r.fb, cx, y, 1, col, "-");
        cx += 6;
    }
    let a = if v < 0 { (-v) as u32 } else { v as u32 };
    cx + font::draw_number(&mut r.fb, cx, y, 1, col, a) + 1
}

fn hud_line(r: &mut Renderer, y: i32, label: &str, v: i32, unit: &str) {
    font::draw_text(&mut r.fb, 6, y, 1, Color::rgb(200, 230, 255), label);
    let x = put_int(r, 48, y, Color::WHITE, v);
    font::draw_text(&mut r.fb, x + 2, y, 1, Color::rgb(160, 190, 210), unit);
}

fn draw_hud(r: &mut Renderer, plane: &Plane, assist: bool, brakes: bool, cam: &str, mouse_stick: &VirtualStick, frame: u32) {
    let rd = plane.readouts();
    r.fb.fill_rect(2, 2, 130, 82, Color::rgb(16, 28, 44));
    hud_line(r, 6, "IAS", ri(rd.ias_kmh), "KMH");
    hud_line(r, 16, "ALT", ri(rd.altitude_msl), "M");
    hud_line(r, 26, "AGL", ri(rd.altitude_agl), "M");
    hud_line(r, 36, "VS", ri(rd.vertical_speed * 10.0), "DM/S");
    hud_line(r, 46, "HDG", ri(rd.heading_deg), "DEG");
    hud_line(r, 56, "RPM", ri(rd.rpm), "");
    hud_line(r, 66, "FLAPS", ri(rd.flaps * 100.0), "%");
    hud_line(r, 76, "G", ri(rd.g_load * 10.0), "/10");
    let thr = ri(rd.throttle * 100.0);
    font::draw_text(&mut r.fb, 80, 66, 1, Color::rgb(200, 230, 255), "THR");
    put_int(r, 104, 66, Color::WHITE, thr);
    let mut flags = String::new();
    if assist {
        flags.push_str("ASSIST ");
    }
    if brakes {
        flags.push_str("BRAKES ");
    }
    font::draw_text(&mut r.fb, 140, 6, 1, Color::rgb(255, 214, 90), &flags);
    font::draw_text(&mut r.fb, W - 6 - font::text_width(cam, 1), 6, 1, Color::rgb(200, 230, 255), cam);
    if rd.stall_warning && (frame / 8) % 2 == 0 {
        font::draw_text(&mut r.fb, W / 2 - 18, 40, 2, Color::rgb(255, 80, 60), "STALL");
    }
    if plane.crashed() {
        let t = plane.crash_reason().name();
        font::draw_text(&mut r.fb, W / 2 - font::text_width("CRASHED", 3) / 2, 100, 3, Color::rgb(255, 70, 50), "CRASHED");
        font::draw_text(&mut r.fb, W / 2 - font::text_width(t, 1) / 2, 130, 1, Color::WHITE, t);
        font::draw_text(&mut r.fb, W / 2 - 60, 146, 1, Color::WHITE, "R OR ENTER TO RESTART");
    }
    // the virtual stick: a small box with a dot
    let bx = W - 40;
    let by = H - 40;
    r.fb.fill_rect(bx - 18, by - 18, 36, 36, Color::rgb(16, 28, 44));
    r.fb.fill_rect(bx - 1, by - 18, 1, 36, Color::rgb(60, 80, 100));
    r.fb.fill_rect(bx - 18, by - 1, 36, 1, Color::rgb(60, 80, 100));
    r.fb.fill_rect(bx + ((mouse_stick.x * 16.0) as i32) - 2, by + ((mouse_stick.y * 16.0) as i32) - 2, 4, 4, Color::YELLOW);
}

fn ri(v: f32) -> i32 {
    if v < 0.0 {
        -((-v + 0.5) as i32)
    } else {
        (v + 0.5) as i32
    }
}

// ------------------------------------------------------------------------------------------------ main

fn arg_f32(args: &Vec<String>, i: usize, default: f32) -> f32 {
    if i < args.len() {
        match args[i].parse::<f32>() {
            Ok(v) => v,
            Err(_) => default,
        }
    } else {
        default
    }
}

fn cycle_flaps(f: f32) -> f32 {
    if f < 0.25 {
        0.5
    } else if f < 0.75 {
        1.0
    } else {
        0.0
    }
}

fn new_plane() -> Plane {
    Plane::parked(0.0, 360.0, 0.0, 0.0)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut demo = 0; // 1 takeoff, 2 landing
    let mut orbit = false;
    let mut orbit_yaw = 0.0f32;
    let mut orbit_pitch = 0.0f32;
    let mut orbit_dist = 22.0f32;
    let mut orbit_surf = Surfaces::neutral();
    let mut orbit_rpm = 700.0f32;
    let mut cam_kind = CameraKind::Chase;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--demo" && i + 1 < args.len() {
            demo = if args[i + 1] == "landing" { 2 } else { 1 };
            i += 1;
        } else if args[i] == "--orbit" {
            orbit = true;
            orbit_yaw = arg_f32(&args, i + 1, 0.0);
            orbit_pitch = arg_f32(&args, i + 2, 0.0);
            orbit_dist = arg_f32(&args, i + 3, 22.0);
            orbit_surf = Surfaces { elevator: arg_f32(&args, i + 4, 0.0), aileron: arg_f32(&args, i + 5, 0.0), rudder: arg_f32(&args, i + 6, 0.0), flaps: arg_f32(&args, i + 7, 0.0) };
            orbit_rpm = arg_f32(&args, i + 8, 700.0);
            i += 8;
        } else if args[i] == "--cam" && i + 1 < args.len() {
            cam_kind = match args[i + 1].as_str() {
                "cockpit" => CameraKind::Cockpit,
                "flyby" => CameraKind::FlyBy,
                _ => CameraKind::Chase,
            };
            i += 1;
        }
        i += 1;
    }

    let mut host = Host::new(W, H);
    let mut r = Renderer::new(W, H);
    r.fog_color = SKY_LOW;
    r.fog_start = 150.0;
    r.fog_end = 900.0;
    r.light_dir = Vec3::new(0.45, 0.8, 0.35);
    r.camera.near = 0.06;
    r.camera.far = 1500.0;
    let an = An2::new();
    let field = Field;
    let mut scene = Scene::new();
    let mut plane = new_plane();
    if demo == 2 {
        plane = Plane::airborne(Vec3::new(0.0, 200.0, 3000.0), 0.0, 120.0 / 3.6);
    }
    let mut pilot = if demo == 2 { Pilot::landing(&plane) } else { Pilot::takeoff(&plane) };
    let mut ctl = Controls::new();
    ctl.brakes = if demo == 0 && !orbit { 1.0 } else { 0.0 };
    let mut stick = VirtualStick::new();
    let mut prev_keys: u64 = 0;
    let mut hold_heading = 0.0f32;
    let mut frame: u32 = 0;
    let mut orbit_prop = 0.0f32;

    loop {
        let input: Input = match host.poll() {
            Some(i) => i,
            None => break,
        };
        let dt = input.dt;
        let rising = input.keys & !prev_keys;
        prev_keys = input.keys;
        if rising & (fang::host::KEY_RESTART | fang::host::KEY_R) != 0 {
            plane = new_plane();
            ctl = Controls::new();
            ctl.brakes = 1.0;
            stick = VirtualStick::new();
        }
        if rising & fang::host::KEY_V != 0 {
            cam_kind = match cam_kind {
                CameraKind::Chase => CameraKind::Cockpit,
                CameraKind::Cockpit => CameraKind::FlyBy,
                CameraKind::FlyBy => CameraKind::Chase,
            };
        }
        if rising & fang::host::KEY_F != 0 {
            ctl.flaps = cycle_flaps(ctl.flaps);
        }
        if rising & fang::host::KEY_B != 0 {
            ctl.brakes = if ctl.brakes > 0.5 { 0.0 } else { 1.0 };
        }
        if rising & fang::host::KEY_G != 0 {
            ctl.assist = !ctl.assist;
        }
        if rising & fang::host::KEY_1 != 0 {
            ctl.engine = !ctl.engine;
        }

        if demo != 0 {
            let c = pilot.controls(&plane, dt);
            ctl = c;
        } else if !orbit {
            // keys and mouse
            stick.feed(input.mouse_dx(), input.mouse_dy(), dt);
            let mut e = stick.elevator();
            let mut a = stick.aileron();
            let mut ru = 0.0;
            if input.down() {
                e += 0.5;
            }
            if input.up() {
                e -= 0.5;
            }
            if input.right() {
                a += 0.55;
            }
            if input.left() {
                a -= 0.55;
            }
            if input.strafe_right() {
                ru += 0.7;
            }
            if input.strafe_left() {
                ru -= 0.7;
            }
            let rd = plane.readouts();
            let (_b, _p, hd) = plane.bank_pitch_heading();
            // on the ground with the assist on the plane keeps its heading and its wings level by itself
            if ctl.assist && rd.on_ground && ru == 0.0 {
                if rd.ground_speed_kmh < 8.0 {
                    hold_heading = hd;
                }
                ru = heading_rudder(&plane, hold_heading);
                if a == 0.0 {
                    a = wings_level(&plane);
                }
            } else {
                hold_heading = hd;
            }
            if input.thrust() || input.page_up() {
                ctl.throttle = clamp(ctl.throttle + 0.4 * dt, 0.0, 1.0);
            }
            if input.brake() || input.page_down() {
                ctl.throttle = clamp(ctl.throttle - 0.4 * dt, 0.0, 1.0);
            }
            ctl.elevator = clamp(e, -1.0, 1.0);
            ctl.aileron = clamp(a, -1.0, 1.0);
            ctl.rudder = clamp(ru, -1.0, 1.0);
        }

        if !orbit {
            // the parking brake lets go as the throttle comes up past half (full power against locked brakes would stand the plane on its nose)
            let mut drive = ctl;
            if demo == 0 {
                drive.brakes = ctl.brakes * clamp((0.6 - ctl.throttle) / 0.1, 0.0, 1.0);
            }
            plane.step(dt, &drive, &field);
        } else {
            orbit_prop += orbit_rpm * 2.0 * PI / 60.0 * dt * 0.5;
        }

        // camera
        let (eye, target, up) = if orbit {
            let yaw = orbit_yaw * PI / 180.0;
            let pit = orbit_pitch * PI / 180.0;
            let d = Vec3::new(sin(yaw) * cos(pit), sin(pit), -cos(yaw) * cos(pit)) * orbit_dist;
            // yaw 0 looks at the nose from the front: the plane points to -Z (north), so the viewer stands at -Z
            (plane.pos + Vec3::new(d.x, d.y, d.z), plane.pos + Vec3::new(0.0, 0.3, 0.0), Vec3::new(0.0, 1.0, 0.0))
        } else {
            plane.camera(cam_kind)
        };
        let eye_r = units::to_render(eye);
        let tgt_r = units::to_render(target);
        r.camera.position = eye_r;
        r.camera.orientation = units::look_quat(eye_r, tgt_r, up);
        r.camera.fov_y = if cam_kind == CameraKind::Cockpit && !orbit { 74.0 * PI / 180.0 } else { 58.0 * PI / 180.0 };
        let near_m = if orbit && orbit_dist < 12.0 { 0.1 } else { 0.2 };
        r.camera.near = near_m / 3.0;

        scene.follow(plane.pos.x, plane.pos.z);
        r.begin_frame(SKY_LOW);
        r.fb.gradient_rows(0, H, SKY_TOP, SKY_LOW);
        r.draw_batch(&scene.far, Vec3::ZERO);
        r.draw_batch(&scene.near, Vec3::ZERO);
        r.draw_batch(&scene.runway, Vec3::ZERO);
        r.draw_batch(&scene.scenery, Vec3::ZERO);

        let model = units::render_matrix(&plane.model_matrix(), Vec3::ZERO);
        let (surf, prop_angle, rpm) = if orbit { (orbit_surf, orbit_prop, orbit_rpm) } else { (plane.surfaces(), plane.prop_angle, plane.rpm) };
        let pose = an2::pose(&surf, prop_angle);
        let far_away = (eye - plane.pos).length() > 350.0;
        let show_prop = orbit || cam_kind != CameraKind::Cockpit;
        an.draw_with(&mut r, &model, &pose, rpm, far_away, show_prop);
        an.draw_disc(&mut r, &model, &pose, rpm, far_away, show_prop);

        let cam_name = match cam_kind {
            CameraKind::Chase => "CHASE",
            CameraKind::Cockpit => "COCKPIT",
            CameraKind::FlyBy => "FLY-BY",
        };
        if !orbit {
            draw_hud(&mut r, &plane, ctl.assist, ctl.brakes > 0.5 && (demo != 0 || ctl.throttle < 0.6), cam_name, &stick, frame);
        }
        host.present(&r.fb);
        frame = frame.wrapping_add(1);
    }
}
