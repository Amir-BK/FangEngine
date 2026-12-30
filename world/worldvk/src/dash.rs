// dash - the instruments on the screen with the richer look (FANG_VK_LOOK=1): in the car a speedometer, a rev gauge with the gear, lamps
// for the handbrake and the head lamps and, once somebody gives them a value, small gauges for fuel and damage; in the plane airspeed,
// artificial horizon, altimeter, climb, heading, revs, the throttle lever, the flaps, stall warning and brakes. They stand in the bottom
// corners, clear of the middle of the view, and their size follows the frame's height. Without them (the menu): the plain numbers of screen.rs.
//
// Drawing only: nothing here is read by the game. Revs and gear are those of the engine that is heard (worldlib's drivetrain.rs).

use fang::color::Color;
use fang::host::Input;
use fang::math::{atan2, cos, sin, Vec3, PI};
use fangvk::gpu::Gpu;
use flightlib::helicopter::{HeliState, MIN_FLY_RPM, NOMINAL_RPM, VNE_KMH};
use flightlib::model::stall_ias_kmh;
use worldlib::cardrive::{vehicle_spec, KMH_PER_SPEED};
use worldlib::flight::{Flight, AUTO_OFF};
use worldlib::game::Game;

const WHITE: Color = Color { r: 240, g: 240, b: 240 };
const GREY: Color = Color { r: 165, g: 170, b: 176 };
const DIM: Color = Color { r: 90, g: 95, b: 102 };
const RED: Color = Color { r: 255, g: 72, b: 60 };
const AMBER: Color = Color { r: 255, g: 176, b: 40 };
const GREEN: Color = Color { r: 70, g: 190, b: 100 };
const YELLOW: Color = Color { r: 235, g: 205, b: 60 };
const FACE: Color = Color { r: 12, g: 14, b: 18 };
const SKY: Color = Color { r: 66, g: 128, b: 200 };
const EARTH: Color = Color { r: 128, g: 90, b: 52 };
const FACE_COVER: f32 = 0.66;

const KMH_TOP: f32 = 70.0; // the least a car's dial goes to (a sedan reaches about 65); a faster car's goes on to its own top speed
const IDLE_RPM: f32 = 800.0;
const AIR_TOP: f32 = 320.0; // the airspeed dial, km/h
const LEVEL_TOP: f32 = 240.0; // about the model's greatest speed in level flight (flightcheck's check d): the green arc ends here
const NEVER_EXCEED: f32 = 300.0; // the flight model has no such limit; the An-2's is about this
const HELI_AIR_TOP: f32 = 260.0; // helicopter airspeed dial, km/h
const HELI_ETL_KMH: f32 = 30.0; // hover-to-translational-lift mark, km/h
const HELI_CRUISE_TOP: f32 = 200.0; // green arc ends here, km/h
const HELI_RPM_TOP: f32 = 400.0; // rotor RPM dial top
const HORIZON_SPAN: f32 = 0.6; // radians of pitch from the middle of the horizon to its rim

// What the car does not have yet: the survival game fills these in (0 to 1), and each gauge is drawn only when it has a value.
pub struct Gauges {
    pub fuel: Option<f32>,
    pub damage: Option<f32>,
}

// Does one sit beside or behind who drives or flies (a shared world)? A passenger has no dials.
pub fn passenger(game: &Game) -> bool {
    game.led.as_ref().and_then(|l| l.convoy.mine).map_or(false, |m| m.place != 0)
}

pub struct Dash {
    pub enabled: bool,
    pub gauges: Gauges,
    pub lamps: f32, // how far the head lamps are on (daylight.rs)
    handbrake: bool,
    gear: i32, // -1 reverse, 0 neutral, 1 to 4
    rpm: f32,
}

impl Dash {
    pub fn new() -> Dash {
        Dash { enabled: true, gauges: Gauges { fuel: None, damage: None }, lamps: 0.0, handbrake: false, gear: 0, rpm: IDLE_RPM }
    }

    // Once a frame, after the game's update.
    pub fn update(&mut self, input: &Input, game: &Game) {
        let (speed, train) = match &game.cars {
            Some(c) => match &c.driven {
                Some(d) => (d.state.speed as f32, d.train),
                None => {
                    self.park();
                    return;
                }
            },
            None => return,
        };
        self.handbrake = input.fire();
        // the pedal that drives: forwards it is up, backwards it is down (the other one brakes)
        let driving = !self.handbrake && ((input.up() && speed >= 0.0) || (input.down() && speed <= 0.0));
        if speed < -1.0 || (driving && input.down()) {
            self.gear = -1;
        } else if speed.abs() < 5.0 && !driving {
            self.gear = 0;
        } else {
            self.gear = train.gear as i32 + 1;
        }
        self.rpm = train.rpm;
    }

    fn park(&mut self) {
        self.handbrake = false;
        self.gear = 0;
        self.rpm = IDLE_RPM;
    }

    // Draws the instruments of what is being driven or flown. False when there are none to draw: the numbers are wanted then.
    pub fn draw(&self, gpu: &mut Gpu, game: &Game) -> bool {
        if !self.enabled {
            return false;
        }
        // one unit is a pixel of a 1280 x 720 frame; a narrow frame makes them smaller still, so that both corners fit
        let u = (gpu.height() as f32 / 720.0).min(gpu.width() as f32 / 1100.0).max(0.6);
        if game.aboard() && !passenger(game) {
            if let Some(f) = &game.flight {
                if f.rotor {
                    helicopter(gpu, f, u);
                } else {
                    plane(gpu, f, u);
                }
                return true;
            }
        }
        if game.driving() && !passenger(game) {
            if let Some(c) = &game.cars {
                if let Some(d) = &c.driven {
                    self.car(gpu, d.state.speed as f32, d.style, c.driven_label(), u);
                    return true;
                }
            }
        }
        false
    }

    fn car(&self, gpu: &mut Gpu, speed: f32, style: u8, label: &str, u: f32) {
        let foot = gpu.height() as f32 - 46.0 * u;
        // the speedometer
        let r = 86.0 * u;
        let (cx, cy) = (24.0 * u + r, foot - r);
        let kmh = speed.abs() * (KMH_PER_SPEED as f32);
        let spec_top = (((vehicle_spec(style).max_speed * KMH_PER_SPEED) as f32) / 10.0).ceil() * 10.0;
        let top = KMH_TOP.max(spec_top);
        let major = (top / 10.0) as i32;
        face(gpu, cx, cy, r);
        ticks(gpu, cx, cy, r, u, major * 2, 2, -135.0, 135.0, WHITE);
        for i in 0..(major + 1) {
            let v = (i * 10) as f32;
            let p = polar(cx, cy, r * 0.63, -135.0 + 270.0 * v / top);
            text(gpu, p.0, p.1, 11.0 * u, GREY, &format!("{}", i * 10));
        }
        text(gpu, cx, cy + r * 0.34, 8.0 * u, GREY, "KM/H");
        text(gpu, cx, cy + r * 0.66, 18.0 * u, WHITE, &format!("{}", (kmh + 0.5) as i32));
        needle(gpu, cx, cy, r * 0.88, u, -135.0 + 270.0 * (kmh / top).min(1.0));
        // the revs, with the gear
        let s = 66.0 * u;
        let (tx, ty) = (cx + r + 10.0 * u + s, foot - s);
        face(gpu, tx, ty, s);
        ring(gpu, tx, ty, s * 0.86, s * 0.94, -135.0 + 270.0 * 6.0 / 7.0, 135.0, RED, 1.0);
        ticks(gpu, tx, ty, s, u, 14, 2, -135.0, 135.0, WHITE);
        for i in 0..8 {
            let p = polar(tx, ty, s * 0.66, -135.0 + 270.0 * (i as f32) / 7.0);
            text(gpu, p.0, p.1, 11.0 * u, GREY, &format!("{}", i));
        }
        text(gpu, tx, ty + s * 0.3, 7.0 * u, GREY, "X1000");
        let gear = if self.gear < 0 { "R".to_string() } else if self.gear == 0 { "N".to_string() } else { format!("{}", self.gear) };
        text(gpu, tx, ty + s * 0.62, 18.0 * u, WHITE, &gear);
        needle(gpu, tx, ty, s * 0.86, u, -135.0 + 270.0 * (self.rpm / 7000.0).max(0.0).min(1.0));
        // the lamps, and over them the gauges there are
        let (w, h) = (66.0 * u, 22.0 * u);
        let x = tx + s + 10.0 * u;
        lamp(gpu, x, foot - h, w, h, u, "BRAKE", self.handbrake, RED);
        lamp(gpu, x, foot - 2.0 * h - 4.0 * u, w, h, u, "LAMPS", self.lamps > 0.3, WHITE);
        let mut y = foot - 2.0 * h - 12.0 * u;
        if let Some(v) = self.gauges.damage {
            small_gauge(gpu, x + 0.5 * w, y, u, "DMG", v, v > 0.7);
            y -= 52.0 * u;
        }
        if let Some(v) = self.gauges.fuel {
            small_gauge(gpu, x + 0.5 * w, y, u, "FUEL", v, v < 0.15);
            y -= 52.0 * u;
        }
        text(gpu, x + 0.5 * w, y - 6.0 * u, 8.0 * u, GREY, label);
    }
}

// A half dial of a share 0 to 1, its foot's middle at (cx, base).
fn small_gauge(gpu: &mut Gpu, cx: f32, base: f32, u: f32, name: &str, share: f32, trouble: bool) {
    let r = 30.0 * u;
    let cy = base - 16.0 * u;
    rect(gpu, cx - r - 3.0 * u, cy - r - 3.0 * u, 2.0 * r + 6.0 * u, r + 19.0 * u, FACE, FACE_COVER);
    ticks(gpu, cx, cy, r, u, 4, 2, -90.0, 90.0, GREY);
    needle(gpu, cx, cy, r * 0.85, 0.7 * u, -90.0 + 180.0 * share.max(0.0).min(1.0));
    text(gpu, cx, base - 6.0 * u, 7.0 * u, if trouble { RED } else { GREY }, name);
}

fn plane(gpu: &mut Gpu, f: &Flight, u: f32) {
    let rd = f.plane.readouts();
    let foot = gpu.height() as f32 - 46.0 * u;
    let by_hand = f.auto.mode == AUTO_OFF;
    // bottom left: airspeed, horizon, altimeter
    let r = 70.0 * u;
    let cy = foot - r;
    let step = 2.0 * r + 6.0 * u;
    airspeed(gpu, 20.0 * u + r, cy, r, u, rd.ias_kmh, rd.flaps);
    let up = f.plane.att.conjugate().rotate(Vec3::new(0.0, 1.0, 0.0));
    horizon(gpu, 20.0 * u + r + step, cy, r, u, up);
    altimeter(gpu, 20.0 * u + r + 2.0 * step, cy, r, u, rd.altitude_agl.max(0.0));
    // bottom right: climb, heading, revs, then the lever and the flaps
    let s = 62.0 * u;
    let sy = foot - s;
    let next = 2.0 * s + 6.0 * u;
    let bars = gpu.width() as f32 - 20.0 * u - 80.0 * u;
    let rx = bars - 8.0 * u - s;
    climb(gpu, rx - 2.0 * next, sy, s, u, rd.vertical_speed);
    heading(gpu, rx - next, sy, s, u, rd.heading_deg);
    revs(gpu, rx, sy, s, u, rd.rpm);
    rect(gpu, bars, foot - 124.0 * u, 80.0 * u, 124.0 * u, FACE, FACE_COVER);
    let lever = if by_hand { f.player.lever } else { rd.throttle };
    bar(gpu, bars + 22.0 * u, foot - 102.0 * u, 80.0 * u, u, lever, false, None);
    text(gpu, bars + 22.0 * u, foot - 10.0 * u, 7.0 * u, GREY, "THR");
    let chosen = if by_hand { Some(f.ctl.flaps) } else { None };
    bar(gpu, bars + 58.0 * u, foot - 102.0 * u, 80.0 * u, u, rd.flaps, true, chosen);
    text(gpu, bars + 58.0 * u, foot - 10.0 * u, 7.0 * u, GREY, "FLAP");
    text(gpu, bars + 40.0 * u, foot - 115.0 * u, 7.0 * u, WHITE, &format!("{}  {}", (lever * 100.0 + 0.5) as i32, (rd.flaps * 100.0 + 0.5) as i32));
    let h = 20.0 * u;
    lamp(gpu, bars, foot - 124.0 * u - h - 4.0 * u, 80.0 * u, h, u, "BRAKE", f.player.parking || f.player.braking, AMBER);
    lamp(gpu, bars, foot - 124.0 * u - 2.0 * h - 8.0 * u, 80.0 * u, h, u, "STALL", rd.stall_warning, RED);
    lamp(gpu, bars, foot - 124.0 * u - 3.0 * h - 12.0 * u, 80.0 * u, h, u, "ASSIST", f.ctl.assist, GREEN);
}

// Helicopter cockpit dashboard: bottom-left airspeed, horizon + slip ball, radar altimeter;
// bottom-right VSI (with VRS arc), heading, rotor RPM, collective/torque bars, and status lamps.
fn helicopter(gpu: &mut Gpu, f: &Flight, u: f32) {
    let rd = f.plane.readouts();
    let hs = f.plane.heli.unwrap_or(HeliState::new());
    let foot = gpu.height() as f32 - 46.0 * u;
    // bottom left: airspeed, horizon + slip ball, radar altimeter
    let r = 70.0 * u;
    let cy = foot - r;
    let step = 2.0 * r + 6.0 * u;
    heli_airspeed(gpu, 20.0 * u + r, cy, r, u, rd.ias_kmh);
    let up = f.plane.att.conjugate().rotate(Vec3::new(0.0, 1.0, 0.0));
    horizon(gpu, 20.0 * u + r + step, cy, r, u, up);
    slip_ball(gpu, 20.0 * u + r + step, cy + r * 0.72, r * 0.48, u, hs.slip);
    heli_altimeter(gpu, 20.0 * u + r + 2.0 * step, cy, r, u, rd.altitude_agl.max(0.0));
    // bottom right: climb (VRS warning arc), heading, rotor RPM, collective & torque bars
    let s = 62.0 * u;
    let sy = foot - s;
    let next = 2.0 * s + 6.0 * u;
    let bars = gpu.width() as f32 - 20.0 * u - 80.0 * u;
    let rx = bars - 8.0 * u - s;
    heli_climb(gpu, rx - 2.0 * next, sy, s, u, rd.vertical_speed, hs.vrs > 0.15);
    heading(gpu, rx - next, sy, s, u, rd.heading_deg);
    rotor_rpm(gpu, rx, sy, s, u, rd.rpm);
    rect(gpu, bars, foot - 124.0 * u, 80.0 * u, 124.0 * u, FACE, FACE_COVER);
    color_bar(gpu, bars + 22.0 * u, foot - 102.0 * u, 80.0 * u, u, hs.collective, false, Some(hs.collective_cmd), WHITE);
    text(gpu, bars + 22.0 * u, foot - 10.0 * u, 7.0 * u, GREY, "COL");
    let trq_color = if hs.torque > 0.98 {
        RED
    } else if hs.torque > 0.85 {
        AMBER
    } else {
        WHITE
    };
    let trq_share = (hs.torque / 1.15).max(0.0).min(1.0);
    color_bar(gpu, bars + 58.0 * u, foot - 102.0 * u, 80.0 * u, u, trq_share, false, None, trq_color);
    text(gpu, bars + 58.0 * u, foot - 10.0 * u, 7.0 * u, GREY, "TRQ");
    text(gpu, bars + 40.0 * u, foot - 115.0 * u, 7.0 * u, WHITE, &format!("{}  {}", (hs.collective * 100.0 + 0.5) as i32, (hs.torque * 100.0 + 0.5) as i32));
    // status & caution lamps
    let lh = 18.0 * u;
    let gap = 4.0 * u;
    // Two lamps, not one with two names: hover leaves the lever in its notch, so the height is still held when it is switched off, and
    // one lamp that stayed green looked like a hover that cannot be switched off.
    let half = 0.5 * (80.0 * u - gap);
    let holds = !rd.on_ground && hs.lever == 0.0 && (!hs.auto_hover || rd.vertical_speed.abs() < 0.5);
    lamp(gpu, bars, foot - 124.0 * u - lh - gap, half, lh, u, "HOVER", hs.auto_hover, GREEN);
    lamp(gpu, bars + half + gap, foot - 124.0 * u - lh - gap, half, lh, u, "LEVEL", holds, GREEN);
    let low_rpm_red = !rd.on_ground && rd.rpm < 300.0;
    let low_rpm_amber = rd.rpm < 312.0;
    lamp(
        gpu,
        bars,
        foot - 124.0 * u - 2.0 * lh - 2.0 * gap,
        80.0 * u,
        lh,
        u,
        "LOW RPM",
        low_rpm_red || low_rpm_amber,
        if low_rpm_red { RED } else { AMBER },
    );
    let vrs_lit = if hs.vrs > 0.35 { (f.frame / 8) % 2 == 0 } else { hs.vrs > 0.15 };
    lamp(gpu, bars, foot - 124.0 * u - 3.0 * lh - 3.0 * gap, 80.0 * u, lh, u, "VRS", vrs_lit, RED);
}

// Helicopter airspeed: 0..260 km/h with hover/ETL band, green cruise, caution yellow, and VNE redline.
fn heli_airspeed(gpu: &mut Gpu, cx: f32, cy: f32, r: f32, u: f32, ias: f32) {
    face(gpu, cx, cy, r);
    let at = |v: f32| -> f32 { -140.0 + 280.0 * (v / HELI_AIR_TOP).max(0.0).min(1.0) };
    let (i, o) = (r * 0.85, r * 0.94);
    ring(gpu, cx, cy, i, o, at(0.0), at(HELI_ETL_KMH), SKY, 0.9);
    ring(gpu, cx, cy, i, o, at(HELI_ETL_KMH), at(HELI_CRUISE_TOP), GREEN, 1.0);
    ring(gpu, cx, cy, i, o, at(HELI_CRUISE_TOP), at(VNE_KMH), YELLOW, 1.0);
    ring(gpu, cx, cy, i, o, at(VNE_KMH), at(HELI_AIR_TOP), RED, 1.0);
    ticks(gpu, cx, cy, r, u, 13, 2, at(0.0), at(HELI_AIR_TOP), WHITE);
    let etl = at(HELI_ETL_KMH);
    line(gpu, polar(cx, cy, r * 0.96, etl), polar(cx, cy, r * 0.78, etl), 2.0 * u, WHITE, 0.95);
    let vne = at(VNE_KMH);
    line(gpu, polar(cx, cy, r * 0.96, vne), polar(cx, cy, r * 0.74, vne), 2.5 * u, RED, 1.0);
    for k in 1..7 {
        let v = (k * 40) as f32;
        let p = polar(cx, cy, r * 0.58, at(v));
        text(gpu, p.0, p.1, 10.0 * u, GREY, &format!("{}", k * 40));
    }
    text(gpu, cx, cy + r * 0.71, 7.0 * u, GREY, "KM/H");
    needle(gpu, cx, cy, r * 0.9, u, at(ias));
    readout(gpu, cx - r * 0.1, cy + r * 0.42, 14.0 * u, &format!("{}", (ias + 0.5) as i32));
}

// Lateral slip / pedal-coordination inclinometer ball, centred at (cx, cy).
fn slip_ball(gpu: &mut Gpu, cx: f32, cy: f32, half_w: f32, u: f32, slip: f32) {
    let h = 11.0 * u;
    rect(gpu, cx - half_w, cy - 0.5 * h, 2.0 * half_w, h, FACE, 0.9);
    line(gpu, (cx - half_w, cy - 0.5 * h), (cx + half_w, cy - 0.5 * h), u, GREY, 0.75);
    line(gpu, (cx - half_w, cy + 0.5 * h), (cx + half_w, cy + 0.5 * h), u, GREY, 0.75);
    let bx = cx + slip.max(-1.0).min(1.0) * (half_w - 5.5 * u);
    disc(gpu, bx, cy, 4.0 * u, WHITE, 1.0);
    let mark = 5.8 * u;
    line(gpu, (cx - mark, cy - 0.5 * h), (cx - mark, cy + 0.5 * h), 1.4 * u, AMBER, 0.95);
    line(gpu, (cx + mark, cy - 0.5 * h), (cx + mark, cy + 0.5 * h), 1.4 * u, AMBER, 0.95);
}

// Radar altimeter: long hand 100 m per revolution, short hand 1000 m per revolution, green IGE band 0..10 m.
fn heli_altimeter(gpu: &mut Gpu, cx: f32, cy: f32, r: f32, u: f32, agl: f32) {
    face(gpu, cx, cy, r);
    ring(gpu, cx, cy, r * 0.85, r * 0.94, 0.0, 36.0, GREEN, 0.95);
    ticks(gpu, cx, cy, r, u, 20, 2, 0.0, 360.0, WHITE);
    for k in 0..10 {
        let p = polar(cx, cy, r * 0.7, 36.0 * (k as f32));
        text(gpu, p.0, p.1, 11.0 * u, GREY, &format!("{}", k));
    }
    text(gpu, cx, cy - r * 0.25, 7.0 * u, GREY, "RAD ALT");
    text(gpu, cx - r * 0.34, cy, 7.0 * u, GREY, "M");
    needle(gpu, cx, cy, r * 0.52, 1.5 * u, 360.0 * (agl / 1000.0));
    needle(gpu, cx, cy, r * 0.9, u, 360.0 * (agl / 100.0));
    readout(gpu, cx, cy + r * 0.38, 14.0 * u, &format!("{}", (agl + 0.5) as i32));
}

// Vertical speed indicator with VRS sink caution arc (-4.5..-10 m/s).
fn heli_climb(gpu: &mut Gpu, cx: f32, cy: f32, r: f32, u: f32, v: f32, vrs_warn: bool) {
    face(gpu, cx, cy, r);
    let at = |v: f32| -> f32 { -90.0 + 12.0 * v.max(-10.0).min(10.0) };
    ring(gpu, cx, cy, r * 0.85, r * 0.94, at(-10.0), at(-4.5), if vrs_warn { RED } else { AMBER }, 0.9);
    ticks(gpu, cx, cy, r, u, 20, 5, at(-10.0), at(10.0), WHITE);
    let marks: [f32; 5] = [-10.0, -5.0, 0.0, 5.0, 10.0];
    for i in 0..5 {
        let p = polar(cx, cy, r * 0.68, at(marks[i]));
        text(gpu, p.0, p.1, 11.0 * u, GREY, &format!("{}", marks[i].abs() as i32));
    }
    text(gpu, cx, cy - r * 0.26, 7.0 * u, GREY, "VSI");
    text(gpu, cx + r * 0.52, cy, 7.0 * u, GREY, "M/S");
    needle(gpu, cx, cy, r * 0.88, u, at(v));
    let n = (v.abs() * 10.0 + 0.5) as i32;
    let sign = if n == 0 { "" } else if v < 0.0 { "-" } else { "+" };
    readout(gpu, cx, cy + r * 0.27, 14.0 * u, &format!("{}{}.{}", sign, n / 10, n % 10));
}

// Main rotor RPM gauge: nominal green 312..345 RPM (NOMINAL_RPM = 327).
fn rotor_rpm(gpu: &mut Gpu, cx: f32, cy: f32, r: f32, u: f32, rpm: f32) {
    face(gpu, cx, cy, r);
    let at = |v: f32| -> f32 { -135.0 + 270.0 * (v / HELI_RPM_TOP).max(0.0).min(1.0) };
    ring(gpu, cx, cy, r * 0.85, r * 0.94, at(0.0), at(295.0), RED, 0.85);
    ring(gpu, cx, cy, r * 0.85, r * 0.94, at(295.0), at(312.0), AMBER, 1.0);
    ring(gpu, cx, cy, r * 0.85, r * 0.94, at(312.0), at(345.0), GREEN, 1.0);
    ring(gpu, cx, cy, r * 0.85, r * 0.94, at(345.0), at(HELI_RPM_TOP), RED, 1.0);
    ticks(gpu, cx, cy, r, u, 16, 4, at(0.0), at(HELI_RPM_TOP), WHITE);
    let nom = at(NOMINAL_RPM);
    line(gpu, polar(cx, cy, r * 0.95, nom), polar(cx, cy, r * 0.78, nom), 1.8 * u, WHITE, 0.9);
    let min_fly = at(MIN_FLY_RPM);
    line(gpu, polar(cx, cy, r * 0.95, min_fly), polar(cx, cy, r * 0.82, min_fly), 1.6 * u, YELLOW, 0.9);
    for k in 1..5 {
        let p = polar(cx, cy, r * 0.62, at(100.0 * (k as f32)));
        text(gpu, p.0, p.1, 11.0 * u, GREY, &format!("{}", k));
    }
    text(gpu, cx, cy - r * 0.24, 7.0 * u, GREY, "ROTOR");
    needle(gpu, cx, cy, r * 0.88, u, at(rpm));
    readout(gpu, cx, cy + r * 0.5, 14.0 * u, &format!("{}", (rpm + 0.5) as i32));
}

// The white arc is the range that needs flaps, between the two stalls with the engine idle (the slipstream lets the wing fly slower
// under power), and the red mark on it is the idle stall with the flaps as they are now.
fn airspeed(gpu: &mut Gpu, cx: f32, cy: f32, r: f32, u: f32, ias: f32, flaps: f32) {
    face(gpu, cx, cy, r);
    let at = |v: f32| -> f32 { -140.0 + 280.0 * (v / AIR_TOP).max(0.0).min(1.0) };
    let (clean, flapped) = (stall_ias_kmh(0.0), stall_ias_kmh(1.0));
    let (i, o) = (r * 0.85, r * 0.94);
    ring(gpu, cx, cy, i, o, at(flapped), at(clean), WHITE, 0.9);
    ring(gpu, cx, cy, i, o, at(clean), at(LEVEL_TOP), GREEN, 1.0);
    ring(gpu, cx, cy, i, o, at(LEVEL_TOP), at(NEVER_EXCEED), YELLOW, 1.0);
    ring(gpu, cx, cy, i, o, at(NEVER_EXCEED), at(AIR_TOP), RED, 1.0);
    ticks(gpu, cx, cy, r, u, 16, 5, at(0.0), at(AIR_TOP), WHITE);
    let p = polar(cx, cy, r * 0.96, at(NEVER_EXCEED));
    let q = polar(cx, cy, r * 0.74, at(NEVER_EXCEED));
    line(gpu, p, q, 2.5 * u, RED, 1.0);
    let stall = at(stall_ias_kmh(flaps));
    line(gpu, polar(cx, cy, r * 0.96, stall), polar(cx, cy, r * 0.76, stall), 2.5 * u, RED, 1.0);
    for k in 1..4 {
        let v = (k * 100) as f32;
        let p = polar(cx, cy, r * 0.58, at(v));
        text(gpu, p.0, p.1, 11.0 * u, GREY, &format!("{}", k * 100));
    }
    text(gpu, cx, cy + r * 0.71, 7.0 * u, GREY, "KM/H");
    needle(gpu, cx, cy, r * 0.9, u, at(ias));
    readout(gpu, cx - r * 0.1, cy + r * 0.42, 14.0 * u, &format!("{}", (ias + 0.5) as i32));
}

// The artificial horizon. `up` is the world's up in the plane's own axes (x right, y up, nose to -z): on the instrument the sky lies
// towards (up.x, up.y), and the horizon moves away from the sky as the nose comes up. Right in every attitude, upside down too.
fn horizon(gpu: &mut Gpu, cx: f32, cy: f32, r: f32, u: f32, up: Vec3) {
    let flat = (up.x * up.x + up.y * up.y).sqrt();
    // the sky's direction on the screen (y down); straight up or down there is none, and it is taken to be upwards
    let (sx, sy) = if flat > 1.0e-3 { (up.x / flat, -up.y / flat) } else { (0.0, -1.0) };
    let pitch = atan2(-up.z, flat);
    let k = r / HORIZON_SPAN;
    face(gpu, cx, cy, r);
    let ri = r * 0.92;
    let n = segments(ri);
    let mut circle: Vec<(f32, f32)> = Vec::new();
    for i in 0..n {
        circle.push(polar(cx, cy, ri, 360.0 * (i as f32) / (n as f32)));
    }
    polygon(gpu, &circle, SKY, 1.0);
    // the ground: the part of the circle on the far side of the horizon from the sky
    let depth = |p: (f32, f32)| -> f32 { (p.0 - cx) * sx + (p.1 - cy) * sy + pitch * k };
    let mut ground: Vec<(f32, f32)> = Vec::new();
    let mut ends: Vec<(f32, f32)> = Vec::new();
    for i in 0..n {
        let (a, b) = (circle[i], circle[(i + 1) % n]);
        let (da, db) = (depth(a), depth(b));
        if da <= 0.0 {
            ground.push(a);
        }
        if (da <= 0.0) != (db <= 0.0) {
            let t = da / (da - db);
            let p = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            ground.push(p);
            ends.push(p);
        }
    }
    if ground.len() > 2 {
        polygon(gpu, &ground, EARTH, 1.0);
    }
    if ends.len() == 2 {
        line(gpu, ends[0], ends[1], 1.6 * u, WHITE, 1.0);
    }
    // the pitch ladder, every ten degrees
    for step in 0..13 {
        let deg = (step - 6) * 10;
        if deg == 0 {
            continue;
        }
        let off = ((deg as f32) * PI / 180.0 - pitch) * k;
        if off.abs() > ri * 0.72 {
            continue;
        }
        let half = if deg % 20 == 0 { r * 0.3 } else { r * 0.17 };
        let m = (cx + sx * off, cy + sy * off);
        line(gpu, (m.0 + sy * half, m.1 - sx * half), (m.0 - sy * half, m.1 + sx * half), u, WHITE, 0.85);
    }
    // the bank scale is fixed to the case, its pointer keeps to the sky
    let marks: [f32; 11] = [-90.0, -60.0, -45.0, -30.0, -15.0, 0.0, 15.0, 30.0, 45.0, 60.0, 90.0];
    for i in 0..11 {
        let a = marks[i];
        let long = i == 0 || i == 3 || i == 5 || i == 7 || i == 10 || i == 1 || i == 9;
        line(gpu, polar(cx, cy, r * 0.99, a), polar(cx, cy, r * if long { 0.86 } else { 0.91 }, a), 1.2 * u, WHITE, 0.95);
    }
    let tip = (cx + sx * r * 0.86, cy + sy * r * 0.86);
    let base = (cx + sx * r * 0.71, cy + sy * r * 0.71);
    polygon(gpu, &[tip, (base.0 - sy * 5.0 * u, base.1 + sx * 5.0 * u), (base.0 + sy * 5.0 * u, base.1 - sx * 5.0 * u)], AMBER, 1.0);
    // the plane itself, fixed
    for side in [-1.0f32, 1.0] {
        let a = (cx + side * r * 0.5, cy);
        let b = (cx + side * r * 0.18, cy);
        line(gpu, a, b, 3.0 * u, AMBER, 1.0);
        line(gpu, b, (b.0, cy + 6.0 * u), 3.0 * u, AMBER, 1.0);
    }
    disc(gpu, cx, cy, 2.5 * u, AMBER, 1.0);
}

// Height above the ground: the long hand goes round once in 1000 m, the short one once in 10 000.
fn altimeter(gpu: &mut Gpu, cx: f32, cy: f32, r: f32, u: f32, agl: f32) {
    face(gpu, cx, cy, r);
    ticks(gpu, cx, cy, r, u, 20, 2, 0.0, 360.0, WHITE);
    for k in 0..10 {
        let p = polar(cx, cy, r * 0.7, 36.0 * (k as f32));
        text(gpu, p.0, p.1, 11.0 * u, GREY, &format!("{}", k));
    }
    text(gpu, cx - r * 0.34, cy, 7.0 * u, GREY, "M AGL");
    needle(gpu, cx, cy, r * 0.52, 1.5 * u, 360.0 * (agl / 10000.0));
    needle(gpu, cx, cy, r * 0.9, u, 360.0 * (agl / 1000.0));
    readout(gpu, cx, cy + r * 0.38, 14.0 * u, &format!("{}", (agl + 0.5) as i32));
}

// Climb and sink, m/s: level at nine o'clock, up over the top.
fn climb(gpu: &mut Gpu, cx: f32, cy: f32, r: f32, u: f32, v: f32) {
    face(gpu, cx, cy, r);
    let at = |v: f32| -> f32 { -90.0 + 12.0 * v.max(-10.0).min(10.0) };
    ticks(gpu, cx, cy, r, u, 20, 5, at(-10.0), at(10.0), WHITE);
    let marks: [f32; 5] = [-10.0, -5.0, 0.0, 5.0, 10.0];
    for i in 0..5 {
        let p = polar(cx, cy, r * 0.68, at(marks[i]));
        text(gpu, p.0, p.1, 11.0 * u, GREY, &format!("{}", marks[i].abs() as i32));
    }
    text(gpu, cx, cy - r * 0.26, 7.0 * u, GREY, "CLIMB");
    text(gpu, cx + r * 0.52, cy, 7.0 * u, GREY, "M/S");
    needle(gpu, cx, cy, r * 0.88, u, at(v));
    let n = (v.abs() * 10.0 + 0.5) as i32;
    let sign = if n == 0 { "" } else if v < 0.0 { "-" } else { "+" };
    readout(gpu, cx, cy + r * 0.27, 14.0 * u, &format!("{}{}.{}", sign, n / 10, n % 10));
}

// A compass card that turns under a fixed mark.
fn heading(gpu: &mut Gpu, cx: f32, cy: f32, r: f32, u: f32, deg: f32) {
    face(gpu, cx, cy, r);
    for k in 0..24 {
        let a = 15.0 * (k as f32) - deg;
        let long = k % 6 == 0;
        line(gpu, polar(cx, cy, r * 0.93, a), polar(cx, cy, r * if long { 0.8 } else { 0.86 }, a), u, WHITE, if long { 0.95 } else { 0.6 });
    }
    let names: [&str; 4] = ["N", "E", "S", "W"];
    for k in 0..4 {
        let p = polar(cx, cy, r * 0.62, 90.0 * (k as f32) - deg);
        text(gpu, p.0, p.1, 11.0 * u, WHITE, names[k]);
    }
    polygon(gpu, &[(cx, cy - r * 0.78), (cx + 5.0 * u, cy - r - 1.0 * u), (cx - 5.0 * u, cy - r - 1.0 * u)], AMBER, 1.0);
    let n = ((deg + 0.5) as i32) % 360;
    readout(gpu, cx, cy, 14.0 * u, &format!("{}{}{}", n / 100, (n / 10) % 10, n % 10));
}

// The propeller's revolutions; the model's engine gives 2200 at full power.
fn revs(gpu: &mut Gpu, cx: f32, cy: f32, r: f32, u: f32, rpm: f32) {
    face(gpu, cx, cy, r);
    let at = |v: f32| -> f32 { -135.0 + 270.0 * (v / 2500.0).max(0.0).min(1.0) };
    ring(gpu, cx, cy, r * 0.86, r * 0.94, at(1400.0), at(2100.0), GREEN, 1.0);
    ring(gpu, cx, cy, r * 0.86, r * 0.94, at(2200.0), at(2500.0), RED, 1.0);
    ticks(gpu, cx, cy, r, u, 10, 2, at(0.0), at(2500.0), WHITE);
    for k in 1..5 {
        let p = polar(cx, cy, r * 0.62, at(500.0 * (k as f32)));
        text(gpu, p.0, p.1, 11.0 * u, GREY, &format!("{}", 5 * k));
    }
    text(gpu, cx, cy - r * 0.24, 7.0 * u, GREY, "RPM");
    needle(gpu, cx, cy, r * 0.88, u, at(rpm));
    readout(gpu, cx, cy + r * 0.5, 14.0 * u, &format!("{}", (rpm + 0.5) as i32));
}

// An upright bar of a share 0 to 1: filled from the foot up, or (`hang`) from the top down; `mark`: a line at what has been asked for.
fn bar(gpu: &mut Gpu, cx: f32, top: f32, h: f32, u: f32, share: f32, hang: bool, mark: Option<f32>) {
    color_bar(gpu, cx, top, h, u, share, hang, mark, WHITE);
}

fn color_bar(gpu: &mut Gpu, cx: f32, top: f32, h: f32, u: f32, share: f32, hang: bool, mark: Option<f32>, color: Color) {
    let w = 12.0 * u;
    let s = share.max(0.0).min(1.0);
    rect(gpu, cx - 0.5 * w, top, w, h, DIM, 0.6);
    let fill = h * s;
    rect(gpu, cx - 0.5 * w, if hang { top } else { top + h - fill }, w, fill, color, 0.72);
    for k in 0..3 {
        let y = top + h * 0.5 * (k as f32);
        line(gpu, (cx - 0.5 * w - 4.0 * u, y), (cx - 0.5 * w, y), u, GREY, 1.0);
    }
    let end = if hang { top + fill } else { top + h - fill };
    line(gpu, (cx - 0.9 * w, end), (cx + 0.9 * w, end), 2.5 * u, color, 1.0);
    if let Some(m) = mark {
        let m = m.max(0.0).min(1.0);
        let y = if hang { top + h * m } else { top + h * (1.0 - m) };
        polygon(gpu, &[(cx + 0.55 * w, y), (cx + 1.25 * w, y - 4.5 * u), (cx + 1.25 * w, y + 4.5 * u)], AMBER, 1.0);
    }
}

// A warning light: a small plate that is lit or dark.
fn lamp(gpu: &mut Gpu, x: f32, y: f32, w: f32, h: f32, u: f32, name: &str, lit: bool, color: Color) {
    rect(gpu, x, y, w, h, FACE, FACE_COVER);
    if lit {
        rect(gpu, x + 2.0 * u, y + 2.0 * u, w - 4.0 * u, h - 4.0 * u, color, 0.95);
    }
    let ink = if !lit { DIM } else if color.g > 120 { FACE } else { WHITE };
    text(gpu, x + 0.5 * w, y + 0.5 * h, 8.0 * u, ink, name);
}

// ---- shapes -----------------------------------------------------------------------------------------------------------

// The point at `deg` degrees clockwise from twelve o'clock, `r` from (cx, cy).
fn polar(cx: f32, cy: f32, r: f32, deg: f32) -> (f32, f32) {
    let a = deg * PI / 180.0;
    (cx + r * sin(a), cy - r * cos(a))
}

fn ink(c: Color, cover: f32) -> [u8; 4] {
    [c.r, c.g, c.b, (cover.max(0.0).min(1.0) * 255.0 + 0.5) as u8]
}

// A four-cornered piece with its own cover along each of two edges: a, b have `near`, c, d have `far`.
fn quad(gpu: &mut Gpu, a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32), near: [u8; 4], far: [u8; 4]) {
    gpu.hud_triangle([[a.0, a.1], [b.0, b.1], [c.0, c.1]], [near, near, far]);
    gpu.hud_triangle([[a.0, a.1], [c.0, c.1], [d.0, d.1]], [near, far, far]);
}

// A filled convex polygon, its edge faded over one pixel.
fn polygon(gpu: &mut Gpu, pts: &[(f32, f32)], color: Color, cover: f32) {
    let n = pts.len();
    let mut turn = 0.0;
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        turn += a.0 * b.1 - b.0 * a.1;
    }
    let flip = if turn < 0.0 { -1.0 } else { 1.0 };
    // the outward direction at each corner, long enough to move both its edges by one pixel (no more than four at a sharp corner)
    let normal = |a: (f32, f32), b: (f32, f32)| -> (f32, f32) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = (dx * dx + dy * dy).sqrt().max(1.0e-4);
        (flip * dy / l, -flip * dx / l)
    };
    let mut inner: Vec<(f32, f32)> = Vec::with_capacity(n);
    let mut outer: Vec<(f32, f32)> = Vec::with_capacity(n);
    for i in 0..n {
        let p = pts[i];
        let e = normal(pts[(i + n - 1) % n], p);
        let f = normal(p, pts[(i + 1) % n]);
        let k = 0.5 / (1.0 + e.0 * f.0 + e.1 * f.1).max(0.25);
        let m = ((e.0 + f.0) * k, (e.1 + f.1) * k);
        inner.push((p.0 - m.0, p.1 - m.1));
        outer.push((p.0 + m.0, p.1 + m.1));
    }
    let full = ink(color, cover);
    let none = ink(color, 0.0);
    for i in 1..(n - 1) {
        let (a, b, c) = (inner[0], inner[i], inner[i + 1]);
        gpu.hud_triangle([[a.0, a.1], [b.0, b.1], [c.0, c.1]], [full, full, full]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        quad(gpu, inner[i], inner[j], outer[j], outer[i], full, none);
    }
}

// A straight line `w` pixels wide with smooth sides.
fn line(gpu: &mut Gpu, a: (f32, f32), b: (f32, f32), w: f32, color: Color, cover: f32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = (dx * dx + dy * dy).sqrt();
    if l < 1.0e-3 {
        return;
    }
    let (nx, ny) = (-dy / l, dx / l);
    let core = 0.5 * (w - 1.0).max(0.0);
    let edge = core + 1.0;
    let full = ink(color, cover * w.min(1.0));
    let none = ink(color, 0.0);
    let at = |p: (f32, f32), s: f32| -> (f32, f32) { (p.0 + nx * s, p.1 + ny * s) };
    if core > 0.0 {
        quad(gpu, at(a, core), at(b, core), at(b, -core), at(a, -core), full, full);
    }
    quad(gpu, at(a, core), at(b, core), at(b, edge), at(a, edge), full, none);
    quad(gpu, at(a, -core), at(b, -core), at(b, -edge), at(a, -edge), full, none);
}

fn segments(r: f32) -> usize {
    ((r * 0.45) as usize).max(16).min(72)
}

fn disc(gpu: &mut Gpu, cx: f32, cy: f32, r: f32, color: Color, cover: f32) {
    let n = segments(r);
    let mut pts: Vec<(f32, f32)> = Vec::with_capacity(n);
    for i in 0..n {
        pts.push(polar(cx, cy, r, 360.0 * (i as f32) / (n as f32)));
    }
    polygon(gpu, &pts, color, cover);
}

// The band between radii r0 and r1 from a0 to a1 degrees, its two curved sides smooth.
fn ring(gpu: &mut Gpu, cx: f32, cy: f32, r0: f32, r1: f32, a0: f32, a1: f32, color: Color, cover: f32) {
    let n = ((segments(r1) as f32) * (a1 - a0).abs() / 360.0) as usize + 1;
    let full = ink(color, cover);
    let none = ink(color, 0.0);
    for i in 0..n {
        let a = a0 + (a1 - a0) * (i as f32) / (n as f32);
        let b = a0 + (a1 - a0) * ((i + 1) as f32) / (n as f32);
        let p = |r: f32, d: f32| -> (f32, f32) { polar(cx, cy, r, d) };
        if r1 - r0 > 1.01 {
            quad(gpu, p(r0 + 0.5, a), p(r0 + 0.5, b), p(r1 - 0.5, b), p(r1 - 0.5, a), full, full);
        }
        quad(gpu, p(r1 - 0.5, a), p(r1 - 0.5, b), p(r1 + 0.5, b), p(r1 + 0.5, a), full, none);
        quad(gpu, p(r0 + 0.5, a), p(r0 + 0.5, b), p(r0 - 0.5, b), p(r0 - 0.5, a), full, none);
    }
}

// The dial itself: dark, a little see-through, with a thin light rim.
fn face(gpu: &mut Gpu, cx: f32, cy: f32, r: f32) {
    // a plain fan: its edge lies under the rim
    let n = segments(r);
    let c = ink(FACE, FACE_COVER);
    for i in 0..n {
        let a = polar(cx, cy, r, 360.0 * (i as f32) / (n as f32));
        let b = polar(cx, cy, r, 360.0 * ((i + 1) as f32) / (n as f32));
        gpu.hud_triangle([[cx, cy], [a.0, a.1], [b.0, b.1]], [c, c, c]);
    }
    ring(gpu, cx, cy, r - 0.5, r + 0.5, 0.0, 360.0, WHITE, 0.35);
}

// `count` steps from a0 to a1 degrees, every `every`th tick longer.
fn ticks(gpu: &mut Gpu, cx: f32, cy: f32, r: f32, u: f32, count: i32, every: i32, a0: f32, a1: f32, color: Color) {
    let last = if a1 - a0 >= 360.0 { count } else { count + 1 };
    for i in 0..last {
        let a = a0 + (a1 - a0) * (i as f32) / (count as f32);
        let long = i % every == 0;
        line(gpu, polar(cx, cy, r * 0.95, a), polar(cx, cy, r * if long { 0.82 } else { 0.89 }, a), if long { 1.4 * u } else { u }, color, if long { 0.95 } else { 0.6 });
    }
}

fn needle(gpu: &mut Gpu, cx: f32, cy: f32, len: f32, u: f32, deg: f32) {
    let tip = polar(cx, cy, len, deg);
    let tail = polar(cx, cy, len * 0.18, deg + 180.0);
    let left = polar(cx, cy, 2.6 * u, deg - 90.0);
    let right = polar(cx, cy, 2.6 * u, deg + 90.0);
    polygon(gpu, &[tail, left, tip, right], WHITE, 1.0);
    disc(gpu, cx, cy, 4.5 * u, GREY, 1.0);
}

fn rect(gpu: &mut Gpu, x: f32, y: f32, w: f32, h: f32, color: Color, cover: f32) {
    if w > 0.0 && h > 0.0 {
        let c = ink(color, cover);
        quad(gpu, (x, y), (x + w, y), (x + w, y + h), (x, y + h), c, c);
    }
}

// Text centred on (cx, cy) with capitals about `cap` pixels high, on the whole pixels.
fn text(gpu: &mut Gpu, cx: f32, cy: f32, cap: f32, color: Color, s: &str) {
    let scale = ((cap / 7.0 + 0.5) as i32).max(1);
    let x = cx - 0.5 * (gpu.hud_words_width(scale, s) as f32);
    let y = cy - 3.5 * (scale as f32);
    gpu.hud_words((x + 0.5) as i32, (y + 0.5) as i32, scale, color, 1.0, s);
}

// A dial's number on a plate of its own, so that the hand passing behind it does not spoil it.
fn readout(gpu: &mut Gpu, cx: f32, cy: f32, cap: f32, s: &str) {
    let scale = ((cap / 7.0 + 0.5) as i32).max(1);
    let w = (gpu.hud_words_width(scale, s) + 4 * scale) as f32;
    let h = (11 * scale) as f32;
    rect(gpu, cx - 0.5 * w, cy - 0.5 * h, w, h, FACE, 0.85);
    text(gpu, cx, cy, cap, WHITE, s);
}
