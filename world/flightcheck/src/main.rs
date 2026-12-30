// flightcheck - scripted flights of the An-2 flight model over flat ground at height 0, headless. Prints PASS / FAIL for each
// invariant with the numbers measured. Every number is printed as an integer or a fixed-point text built by hand (no float
// formatting), so the output is byte-identical between rustc and Rattle builds, and `tools/check-flight.sh` compares the hashes.
// Exit status 1 if anything fails. p1 to p6 drive flightlib::player (the keyboard player): taxi speeds on the lever's first 30 percent, the parking brake,
// pivots and a 90 degree turn on the spot or at taxi speed, the full pedal at 40 km/h, and a take-off roll by keys alone.

use fang::math::{atan2, clamp, Vec3, PI};
use flightlib::pilot::{wings_level, wrap_pi, Phase, Pilot, SpeedHold};
use flightlib::player::{Keys, Player};
use flightlib::an2::An2;
use flightlib::geom::{BOUNDS_MAX, BOUNDS_MIN};
use flightlib::helicopter::{HeliControls, MIN_FLY_RPM, NOMINAL_RPM};
use flightlib::model::{CameraKind, Controls, Crash, FlatGround, Plane, Surface, GRAVITY};

struct Report {
    fails: u32,
    nan_steps: u32,
}

// a fixed-point decimal text of v with d digits
fn fx(v: f32, d: u32) -> String {
    let mut scale = 1.0f32;
    for _ in 0..d {
        scale = scale * 10.0;
    }
    let neg = v < 0.0;
    let a = if neg { -v } else { v };
    let n = (a * scale + 0.5) as u64;
    let s = scale as u64;
    let ip = n / s;
    let fp = n % s;
    let mut out = String::new();
    if neg && n != 0 {
        out.push('-');
    }
    out.push_str(&ip.to_string());
    if d > 0 {
        out.push('.');
        let f = fp.to_string();
        for _ in f.len()..(d as usize) {
            out.push('0');
        }
        out.push_str(&f);
    }
    out
}

impl Report {
    fn check(&mut self, id: &str, ok: bool, what: &str, detail: &str) {
        if !ok {
            self.fails += 1;
        }
        println!("{} {} {}: {}", if ok { "PASS" } else { "FAIL" }, id, what, detail);
    }
}

fn finite(p: &Plane) -> bool {
    p.pos.x.is_finite()
        && p.pos.y.is_finite()
        && p.pos.z.is_finite()
        && p.vel.x.is_finite()
        && p.vel.y.is_finite()
        && p.vel.z.is_finite()
        && p.att.x.is_finite()
        && p.att.y.is_finite()
        && p.att.z.is_finite()
        && p.att.w.is_finite()
        && p.omega.x.is_finite()
        && p.omega.y.is_finite()
        && p.omega.z.is_finite()
}

fn step(r: &mut Report, p: &mut Plane, dt: f32, c: &Controls, g: &FlatGround) {
    p.step(dt, c, g);
    if !finite(p) {
        r.nan_steps += 1;
    }
}

fn horizontal_speed(p: &Plane) -> f32 {
    (p.vel.x * p.vel.x + p.vel.z * p.vel.z).sqrt()
}

fn hdist(a: &Plane, x0: f32, z0: f32) -> f32 {
    let dx = a.pos.x - x0;
    let dz = a.pos.z - z0;
    (dx * dx + dz * dz).sqrt()
}

fn gnd() -> FlatGround {
    FlatGround::new(0.0, Surface::Grass)
}

// ---------------------------------------------------------------- a: at rest
fn check_a(r: &mut Report) {
    let g = gnd();
    let mut p = Plane::parked(0.0, 0.0, 0.0, 0.0);
    let mut c = Controls::new();
    c.brakes = 1.0;
    let dt = 1.0 / 60.0;
    let mut max_speed = 0.0f32;
    let mut max_ang = 0.0f32;
    let mut x0 = 0.0;
    let mut z0 = 0.0;
    for i in 0..4200 {
        step(r, &mut p, dt, &c, &g);
        if i == 599 {
            x0 = p.pos.x;
            z0 = p.pos.z;
        }
        if i >= 600 {
            let s = p.vel.length();
            if s > max_speed {
                max_speed = s;
            }
            let w = p.omega.length();
            if w > max_ang {
                max_ang = w;
            }
        }
    }
    let rd = p.readouts();
    let drift = hdist(&p, x0, z0);
    r.check(
        "a",
        max_speed < 0.01 && !p.crashed() && rd.pitch_deg > 9.0 && rd.pitch_deg < 13.0 && drift < 0.5 && max_ang < 0.01,
        "at rest, brakes on, engine idle, 60 s",
        &format!(
            "max speed {} m/s, max rate {} rad/s, drift {} m, pitch {} deg, crashed {}",
            fx(max_speed, 4),
            fx(max_ang, 4),
            fx(drift, 3),
            fx(rd.pitch_deg, 1),
            p.crashed()
        ),
    );
}

// ---------------------------------------------------------------- b: take-off, climb
fn check_b(r: &mut Report) {
    let g = gnd();
    let mut p = Plane::parked(0.0, 0.0, 0.0, 0.0);
    let mut pilot = Pilot::takeoff(&p);
    let dt = 1.0 / 60.0;
    let mut lift_t = -1.0f32;
    let mut lift_d = 0.0f32;
    let mut lift_ias = 0.0f32;
    let mut vs_sum = 0.0f32;
    let mut vs_n = 0;
    let mut reached = false;
    for i in 0..(60 * 100) {
        let t = (i as f32) * dt;
        let c = pilot.controls(&p, dt);
        if lift_t < 0.0 && pilot.phase != Phase::Roll {
            lift_t = t;
            lift_d = hdist(&p, 0.0, 0.0);
            lift_ias = p.readouts().ias_kmh;
        }
        if lift_t >= 0.0 && t > lift_t + 25.0 && t < lift_t + 55.0 {
            vs_sum += p.vel.y;
            vs_n += 1;
            reached = true;
        }
        step(r, &mut p, dt, &c, &g);
    }
    let climb = if vs_n > 0 { vs_sum / (vs_n as f32) } else { 0.0 };
    let rd = p.readouts();
    r.check(
        "b",
        reached && lift_d > 100.0 && lift_d < 300.0 && climb > 7.0 && climb < 13.0 && !p.crashed(),
        "take-off, flaps 0.5, full power",
        &format!(
            "ground roll {} m at {} km/h, climb {} m/s at {} km/h, agl {} m, crashed {}",
            fx(lift_d, 0),
            fx(lift_ias, 0),
            fx(climb, 2),
            fx(rd.ias_kmh, 0),
            fx(rd.altitude_agl, 0),
            p.crashed()
        ),
    );
}

// ---------------------------------------------------------------- c, d: level flight with the assist
fn level_run(r: &mut Report, alt: f32, kmh: f32, throttle: f32, secs: f32) -> (f32, f32, f32, f32, bool) {
    let g = gnd();
    let mut p = Plane::airborne(Vec3::new(0.0, alt, 0.0), 0.0, kmh / 3.6);
    let mut c = Controls::new();
    c.assist = true;
    c.throttle = throttle;
    let dt = 1.0 / 60.0;
    let n = (secs / dt) as i32;
    let mut lo = alt;
    let mut hi = alt;
    let mut ias_sum = 0.0f32;
    let mut ias_n = 0;
    let mut last = 0.0f32;
    for i in 0..n {
        step(r, &mut p, dt, &c, &g);
        if p.pos.y < lo {
            lo = p.pos.y;
        }
        if p.pos.y > hi {
            hi = p.pos.y;
        }
        let t = (i as f32) * dt;
        if t > secs - 20.0 {
            let v = p.readouts().ias_kmh;
            ias_sum += v;
            ias_n += 1;
            last = v;
        }
    }
    (lo - alt, hi - alt, ias_sum / (ias_n as f32), last, p.crashed())
}

fn check_c(r: &mut Report) {
    let (lo, hi, ias, _last, crashed) = level_run(r, 1000.0, 190.0, 0.6, 120.0);
    let dev = lo.abs().max(hi.abs());
    r.check(
        "c",
        dev < 20.0 && ias > 150.0 && ias < 210.0 && !crashed,
        "level cruise, assist, throttle 0.6, 120 s",
        &format!("altitude within {} .. {} m of start (limit 20), mean IAS of the last 20 s {} km/h", fx(lo, 1), fx(hi, 1), fx(ias, 1)),
    );
}

fn check_d(r: &mut Report) {
    let (lo, hi, ias, _last, crashed) = level_run(r, 300.0, 200.0, 1.0, 150.0);
    r.check(
        "d",
        ias > 220.0 && ias < 270.0 && !crashed,
        "maximum level speed, assist, full throttle, 150 s",
        &format!("mean IAS of the last 20 s {} km/h, altitude {} .. {} m", fx(ias, 1), fx(lo, 1), fx(hi, 1)),
    );
}

// ---------------------------------------------------------------- e: idle glide
fn check_e(r: &mut Report) {
    let g = gnd();
    let mut p = Plane::airborne(Vec3::new(0.0, 1500.0, 0.0), 0.0, 110.0 / 3.6);
    let mut c = Controls::new();
    c.throttle = 0.0;
    let mut sh = SpeedHold::new();
    let dt = 1.0 / 60.0;
    // settle 20 s, then measure over 60 s
    let mut x0 = 0.0;
    let mut z0 = 0.0;
    let mut y0 = 0.0;
    let mut steady = true;
    let mut last_vs = 0.0f32;
    let mut ias_sum = 0.0f32;
    for i in 0..(80 * 60) {
        c.elevator = sh.elevator(&p, 140.0, -0.5, dt);
        c.aileron = wings_level(&p);
        step(r, &mut p, dt, &c, &g);
        if i == 20 * 60 {
            x0 = p.pos.x;
            z0 = p.pos.z;
            y0 = p.pos.y;
        }
        if i > 20 * 60 {
            ias_sum += p.readouts().ias_kmh;
            if p.vel.y > -0.5 {
                steady = false;
            }
            last_vs = p.vel.y;
        }
    }
    let dist = hdist(&p, x0, z0);
    let drop = y0 - p.pos.y;
    let ratio = dist / drop;
    let ias = ias_sum / ((60 * 60) as f32);
    // controllable: a bank of 0.4 stick for 4 s with the assist off banks the plane, the elevator changes the pitch
    let mut q = p;
    let mut c2 = c;
    c2.assist = false;
    c2.aileron = 0.4;
    for _ in 0..(4 * 60) {
        step(r, &mut q, dt, &c2, &g);
    }
    let bank = q.readouts().bank_deg;
    r.check(
        "e",
        steady && ratio > 6.0 && ratio < 12.0 && bank > 8.0 && !p.crashed(),
        "idle glide from 1500 m, assist, 110 km/h start",
        &format!(
            "glide ratio {} over {} m of descent, mean IAS {} km/h, sink {} m/s, manual aileron 0.4 for 4 s banks {} deg",
            fx(ratio, 2),
            fx(drop, 0),
            fx(ias, 0),
            fx(-last_vs, 2),
            fx(bank, 0)
        ),
    );
}

// ---------------------------------------------------------------- f: slow flight and the mush
fn check_f(r: &mut Report) {
    let g = gnd();
    let mut p = Plane::airborne(Vec3::new(0.0, 600.0, 0.0), 0.0, 90.0 / 3.6);
    p.flaps = 1.0;
    let mut c = Controls::new();
    c.assist = true;
    c.flaps = 1.0;
    c.throttle = 1.0;
    let dt = 1.0 / 60.0;
    // slow down: the assist holds the flight path level while the power is cut back until the speed has settled
    let mut min_ias = 1000.0f32;
    let mut final_ias = 0.0f32;
    let mut alt_lo = 600.0f32;
    let mut alt_hi = 600.0f32;
    let mut thr_int = 0.7f32;
    for i in 0..(150 * 60) {
        let t = (i as f32) * dt;
        // the pilot flies the speed with the throttle (the plane is on the back of the power curve) while the assist holds the path level
        let target = if t < 40.0 { 90.0 - 22.0 * t / 40.0 } else { 68.0 };
        let e = target - p.readouts().ias_kmh;
        thr_int = clamp(thr_int + 0.01 * e * dt, 0.0, 1.0);
        c.throttle = clamp(thr_int + 0.02 * e, 0.0, 1.0);
        step(r, &mut p, dt, &c, &g);
        let v = p.readouts().ias_kmh;
        if t > 20.0 {
            if v < min_ias {
                min_ias = v;
            }
            if p.pos.y < alt_lo {
                alt_lo = p.pos.y;
            }
            if p.pos.y > alt_hi {
                alt_hi = p.pos.y;
            }
        }
        if t > 130.0 {
            final_ias = v;
        }
    }
    let sust_alt_ok = p.pos.y > 600.0 - 25.0;
    let slow_ias = p.readouts().ias_kmh;
    let vs_level = p.vel.y;
    // now the mush: assist off, full back stick, wings left alone, 10 s
    let mut q = p;
    let mut c2 = c;
    c2.assist = false;
    c2.elevator = 1.0;
    let mut max_bank = 0.0f32;
    let mut vs_min = 0.0f32;
    for _ in 0..(10 * 60) {
        step(r, &mut q, dt, &c2, &g);
        let b = q.readouts().bank_deg.abs();
        if b > max_bank {
            max_bank = b;
        }
        if q.vel.y < vs_min {
            vs_min = q.vel.y;
        }
    }
    r.check(
        "f",
        slow_ias <= 75.0 && sust_alt_ok && max_bank < 60.0 && vs_min < vs_level - 0.5 && !q.crashed(),
        "slow flight, full flaps, assist holding level",
        &format!(
            "IAS {} km/h (slowest {}), altitude kept within {} .. {} m of 600, vertical speed {} m/s, throttle {}; then full back stick 10 s: sink {} m/s, max bank {} deg, aoa {} deg",
            fx(slow_ias.max(final_ias.min(slow_ias)), 1),
            fx(min_ias, 1),
            fx(alt_lo - 600.0, 0),
            fx(alt_hi - 600.0, 0),
            fx(vs_level, 2),
            fx(p.throttle, 2),
            fx(-vs_min, 2),
            fx(max_bank, 0),
            fx(q.readouts().aoa_deg, 0)
        ),
    );
}

// ---------------------------------------------------------------- g: coordinated 30 degree turn
fn check_g(r: &mut Report) {
    let g = gnd();
    let mut p = Plane::airborne(Vec3::new(0.0, 1000.0, 0.0), 0.0, 150.0 / 3.6);
    let mut c = Controls::new();
    c.assist = true;
    c.throttle = 0.65;
    let dt = 1.0 / 60.0;
    // roll in: stick for a 30 degree bank
    c.aileron = 30.0 * PI / 180.0 / 0.8;
    let mut total = 0.0f32;
    let mut last_hd = 0.0f32;
    let mut t_done = -1.0f32;
    let mut lo = 1000.0f32;
    let mut hi = 1000.0f32;
    let mut bank_sum = 0.0f32;
    let mut bank_n = 0;
    for i in 0..(90 * 60) {
        step(r, &mut p, dt, &c, &g);
        let (b, _pi, hd) = p.bank_pitch_heading();
        let dh = wrap_pi(hd - last_hd);
        last_hd = hd;
        if i > 0 {
            total += dh;
        }
        let t = (i as f32) * dt;
        if t > 8.0 && t_done < 0.0 {
            bank_sum += b;
            bank_n += 1;
        }
        if p.pos.y < lo {
            lo = p.pos.y;
        }
        if p.pos.y > hi {
            hi = p.pos.y;
        }
        if t_done < 0.0 && total > 2.0 * PI {
            t_done = t;
        }
    }
    let bank_mean = bank_sum / (bank_n.max(1) as f32) * 180.0 / PI;
    r.check(
        "g",
        t_done > 20.0 && t_done < 60.0 && lo > 1000.0 - 40.0 && hi < 1000.0 + 40.0 && !p.crashed(),
        "coordinated 30 degree turn, assist, 360 degrees",
        &format!(
            "{} s for 360 degrees, mean bank {} deg, altitude {} .. {} m of start, final IAS {} km/h",
            fx(t_done, 1),
            fx(bank_mean, 1),
            fx(lo - 1000.0, 1),
            fx(hi - 1000.0, 1),
            fx(p.readouts().ias_kmh, 0)
        ),
    );
}

// ---------------------------------------------------------------- h: approach and landing
// ---------------------------------------------------------------- h: approach and landing
fn check_h(r: &mut Report) {
    let g = gnd();
    let mut p = Plane::airborne(Vec3::new(0.0, 200.0, 0.0), 0.0, 120.0 / 3.6);
    let mut pilot = Pilot::landing(&p);
    let dt = 1.0 / 60.0;
    let mut stop_d = -1.0f32;
    for _ in 0..(240 * 60) {
        let c = pilot.controls(&p, dt);
        if pilot.phase == Phase::Rollout && horizontal_speed(&p) < 0.3 && stop_d < 0.0 {
            stop_d = pilot.rollout_distance(&p);
        }
        step(r, &mut p, dt, &c, &g);
    }
    let touched = pilot.phase == Phase::Rollout;
    r.check(
        "h",
        touched && pilot.touch_sink < 2.5 && !p.crashed() && stop_d > 0.0 && stop_d < 350.0,
        "approach, flare, landing, brakes",
        &format!(
            "touchdown sink {} m/s at {} km/h, rolled {} m to a stop, crashed {} ({})",
            fx(pilot.touch_sink, 2),
            fx(pilot.touch_ias, 0),
            fx(stop_d, 0),
            p.crashed(),
            p.crash_reason().name()
        ),
    );
}

// ---------------------------------------------------------------- i: crashes
fn check_i(r: &mut Report) {
    let g = gnd();
    let dt = 1.0 / 60.0;
    // a dive into the ground
    let mut p = Plane::airborne(Vec3::new(0.0, 150.0, 0.0), 0.0, 60.0);
    p.set_attitude(0.0, -50.0 * PI / 180.0, 0.0);
    p.vel = p.att.rotate(Vec3::new(0.0, 0.0, -70.0));
    let mut c = Controls::new();
    c.throttle = 1.0;
    c.elevator = -0.3;
    let mut t_hit = -1.0f32;
    for i in 0..(40 * 60) {
        step(r, &mut p, dt, &c, &g);
        if p.crashed() && t_hit < 0.0 {
            t_hit = (i as f32) * dt;
        }
    }
    let dive_reason = p.crash_reason();
    // a wing tip strike: low and banked
    let mut q = Plane::airborne(Vec3::new(0.0, 6.0, 0.0), 0.0, 40.0);
    q.set_attitude(0.0, 0.0, 35.0 * PI / 180.0);
    q.vel = q.att.rotate(Vec3::new(0.0, 0.0, -40.0));
    q.vel.y = -1.0;
    let mut c2 = Controls::new();
    c2.throttle = 0.6;
    let mut t_hit2 = -1.0f32;
    for i in 0..(10 * 60) {
        step(r, &mut q, dt, &c2, &g);
        if q.crashed() && t_hit2 < 0.0 {
            t_hit2 = (i as f32) * dt;
        }
    }
    // landing on water
    let w = FlatGround::new(0.0, Surface::Water);
    let mut s = Plane::airborne(Vec3::new(0.0, 4.0, 0.0), 0.0, 30.0);
    let mut c3 = Controls::new();
    c3.throttle = 0.3;
    c3.flaps = 1.0;
    for _ in 0..(20 * 60) {
        s.step(dt, &c3, &w);
    }
    r.check(
        "i",
        dive_reason == Crash::Nose && q.crash_reason() == Crash::WingTip && s.crash_reason() != Crash::None,
        "crash detection",
        &format!(
            "dive: {} after {} s; low bank: {} after {} s; touching water: {}",
            dive_reason.name(),
            fx(t_hit, 1),
            q.crash_reason().name(),
            fx(t_hit2, 1),
            s.crash_reason().name()
        ),
    );
}

// ---------------------------------------------------------------- j: energy, finiteness, step-size independence
fn scripted_flight(r: &mut Report, dt: f32) -> Plane {
    let g = gnd();
    let mut p = Plane::airborne(Vec3::new(0.0, 800.0, 0.0), 0.0, 45.0);
    let mut c = Controls::new();
    c.assist = true;
    c.throttle = 0.6;
    let n = (60.0 / dt).round() as i32;
    for i in 0..n {
        let t = (i as f32) * dt;
        c.elevator = if t >= 15.0 && t < 20.0 { 0.6 } else { 0.0 };
        c.aileron = if t >= 25.0 && t < 45.0 { 0.5 } else { 0.0 };
        c.flaps = if t >= 30.0 { 0.5 } else { 0.0 };
        c.throttle = if t >= 40.0 { 0.9 } else { 0.6 };
        step(r, &mut p, dt, &c, &g);
    }
    p
}

fn check_j(r: &mut Report) {
    let g = gnd();
    let dt = 1.0 / 60.0;
    // engine off, no input, from 1000 m
    let mut p = Plane::airborne(Vec3::new(0.0, 1000.0, 0.0), 0.0, 52.0);
    let mut c = Controls::new();
    c.engine = false;
    c.throttle = 0.0;
    let mut prev = p.specific_energy();
    let e0 = prev;
    let mut max_up = -1.0e9f32;
    for _ in 0..(120 * 60) {
        step(r, &mut p, dt, &c, &g);
        let e = p.specific_energy();
        if e - prev > max_up {
            max_up = e - prev;
        }
        prev = e;
    }
    let lost = e0 - prev;
    let a = scripted_flight(r, 1.0 / 30.0);
    let b = scripted_flight(r, 1.0 / 60.0);
    let d = scripted_flight(r, 1.0 / 144.0);
    let dist_ab = (a.pos - b.pos).length();
    let dist_bd = (b.pos - d.pos).length();
    let dist_ad = (a.pos - d.pos).length();
    let dv_ab = (a.readouts().ias_kmh - b.readouts().ias_kmh).abs();
    let dv_bd = (b.readouts().ias_kmh - d.readouts().ias_kmh).abs();
    let dv_ad = (a.readouts().ias_kmh - d.readouts().ias_kmh).abs();
    let pmax = dist_ab.max(dist_bd).max(dist_ad);
    let vmax = dv_ab.max(dv_bd).max(dv_ad);
    r.check(
        "j1",
        max_up <= 0.0 && lost > 0.0,
        "energy, engine off, no input, 120 s from 1000 m",
        &format!("largest one-step change of specific energy {} J/kg (must not be above 0), total loss {} J/kg", fx(max_up, 4), fx(lost, 0)),
    );
    r.check(
        "j2",
        pmax < 5.0 && vmax < 2.0,
        "same 60 s scripted flight at 30, 60 and 144 frames/s",
        &format!("positions differ by at most {} m, indicated airspeeds by at most {} km/h", fx(pmax, 2), fx(vmax, 2)),
    );
    r.check("j3", r.nan_steps == 0, "no NaN or infinity in any step of any flight", &format!("{} bad steps", r.nan_steps));
}

// ---------------------------------------------------------------- extras: the cameras and the readouts exist
fn check_x(r: &mut Report) {
    let p = Plane::parked(100.0, 200.0, 1.0, 0.0);
    let (e, t, _u) = p.camera(CameraKind::Chase);
    let (e2, _t2, _u2) = p.camera(CameraKind::Cockpit);
    let (e3, _t3, _u3) = p.camera(CameraKind::FlyBy);
    let ok = (e - t).length() > 5.0 && (e2 - p.drawn_pos()).length() < 6.0 && (e3 - p.drawn_pos()).length() > 5.0;
    let rd = p.readouts();
    let hd_ok = (rd.heading_deg - 1.0 * 180.0 / PI).abs() < 0.5;
    r.check(
        "x",
        ok && hd_ok && rd.on_ground == false && atan2(1.0, 1.0) > 0.78 && GRAVITY > 9.8,
        "cameras and instruments of a parked plane",
        &format!("heading {} deg, eye of the cockpit view {} m from the centre of gravity", fx(rd.heading_deg, 1), fx((e2 - p.drawn_pos()).length(), 2)),
    );
}

// ---------------------------------------------------------------- m: the mesh
fn check_m(r: &mut Report) {
    // Each paint scheme must have a complete, poseable cabin, mast and tail.
    let mut valid = true;
    let mut count = 0;
    for scheme in 0..3 {
        let m = flightlib::helicopter::painted(scheme);
        let part = flightlib::helicopter::part(&m, 0.7);
        let mut seen = [false; 3];
        for i in 0..m.positions.len() {
            let bone = m.bones[i] as usize;
            if bone >= part.bones.len() || bone >= 3 {
                valid = false;
                continue;
            }
            seen[bone] = true;
            let p = part.bones[bone].transform_point(m.positions[i]);
            valid = valid && p.x.is_finite() && p.y.is_finite() && p.z.is_finite();
        }
        valid = valid && seen[0] && seen[1] && seen[2] && (scheme == 0 || count == m.colors.len());
        count = m.colors.len();
    }
    r.check("m.heli", valid, "three helicopter liveries pose on the same three bones", &format!("{} triangles each", count));
    let an = An2::new();
    let (blades, disc, low) = an.triangle_counts();
    let (lo, hi) = an.bounds();
    let span = hi.x - lo.x;
    let length = hi.z - lo.z;
    let inside = lo.x >= BOUNDS_MIN.x - 0.05 && lo.y >= BOUNDS_MIN.y - 0.05 && lo.z >= BOUNDS_MIN.z - 0.05 && hi.x <= BOUNDS_MAX.x + 0.05 && hi.y <= BOUNDS_MAX.y + 0.05 && hi.z <= BOUNDS_MAX.z + 0.05;
    r.check(
        "m",
        blades >= 1500 && blades <= 4000 && disc <= 4000 && low < 400 && span > 17.5 && span < 18.5 && inside,
        "the mesh",
        &format!(
            "{} triangles with the blades, {} with the disc, {} for the far variant; box {} x {} x {} m (upper span 18.2 m), x {} .. {}, y {} .. {}, z {} .. {}",
            blades,
            disc,
            low,
            fx(span, 2),
            fx(hi.y - lo.y, 2),
            fx(length, 2),
            fx(lo.x, 2),
            fx(hi.x, 2),
            fx(lo.y, 2),
            fx(hi.y, 2),
            fx(lo.z, 2),
            fx(hi.z, 2)
        ),
    );
}


// ---------------------------------------------------------------- p: the player on the ground (flightlib::player)
// What a person at the keyboard does on the ground, through `Player`, the way the hosts call it: board, throttle by key, pedals by key.
struct Rig {
    p: Plane,
    pl: Player,
    base: Controls,
    g: FlatGround,
    t: f32,
    turned: f32, // the heading change so far, radians, + to the right
    last_hd: f32,
    x_min: f32, // the box the plane's centre has been in
    x_max: f32,
    z_min: f32,
    z_max: f32,
    max_bank: f32,
    max_yaw: f32,
}

impl Rig {
    fn new(surface: Surface, heading: f32) -> Rig {
        let p = Plane::parked(0.0, 0.0, heading, 0.0);
        let mut pl = Player::new();
        pl.board(&p);
        let mut base = Controls::new();
        base.assist = true;
        let (_b, _pi, hd) = p.bank_pitch_heading();
        Rig { p: p, pl: pl, base: base, g: FlatGround::new(0.0, surface), t: 0.0, turned: 0.0, last_hd: hd, x_min: 0.0, x_max: 0.0, z_min: 0.0, z_max: 0.0, max_bank: 0.0, max_yaw: 0.0 }
    }

    fn frame(&mut self, r: &mut Report, k: &Keys) {
        let dt = 1.0 / 60.0;
        let c = self.pl.controls(&self.p, &self.base, k, dt);
        step(r, &mut self.p, dt, &c, &self.g);
        self.t += dt;
        let (b, _pi, hd) = self.p.bank_pitch_heading();
        self.turned += wrap_pi(hd - self.last_hd);
        self.last_hd = hd;
        self.x_min = self.x_min.min(self.p.pos.x);
        self.x_max = self.x_max.max(self.p.pos.x);
        self.z_min = self.z_min.min(self.p.pos.z);
        self.z_max = self.z_max.max(self.p.pos.z);
        self.max_bank = self.max_bank.max(b.abs());
        self.max_yaw = self.max_yaw.max(self.p.omega.y.abs());
    }

    // `secs` seconds with the throttle-up key and a pedal (-1, 0, 1) held.
    fn hold(&mut self, r: &mut Report, secs: f32, up: bool, rudder: f32) {
        let mut k = Keys::none();
        k.throttle_up = up;
        k.rudder = rudder;
        let n = (secs * 60.0 + 0.5) as i32;
        for _ in 0..n {
            self.frame(r, &k);
        }
    }

    fn gs_kmh(&self) -> f32 {
        self.p.readouts().ground_speed_kmh
    }

    fn heading_deg(&self) -> f32 {
        self.p.readouts().heading_deg
    }

    // The radius of the circle (about the middle of the box) the plane's centre has stayed in.
    fn extent(&self) -> f32 {
        let w = self.x_max - self.x_min;
        let d = self.z_max - self.z_min;
        0.5 * w.max(d)
    }
}

fn surf_name(s: Surface) -> &'static str {
    if s == Surface::Runway {
        "asphalt"
    } else {
        "grass"
    }
}

fn deg(rad: f32) -> f32 {
    rad * 180.0 / PI
}

// p1: after the first touch of the throttle the plane creeps at taxi power: the lever's 10, 20 and 30 percent give 3 steady speeds.
fn check_p1(r: &mut Report) {
    let mut ok = true;
    let mut text = String::new();
    let levers = [0.10f32, 0.20, 0.30];
    for si in 0..2 {
        let surf = if si == 0 { Surface::Runway } else { Surface::Grass };
        text.push_str(surf_name(surf));
        text.push(':');
        for li in 0..3 {
            let mut rig = Rig::new(surf, 0.0);
            rig.hold(r, levers[li] / 0.4, true, 0.0);
            rig.hold(r, 25.0, false, 0.0);
            // the speed over the next 10 s: its mean and its spread
            let mut lo = 1.0e9f32;
            let mut hi = 0.0f32;
            let mut sum = 0.0f32;
            let n = 600;
            for _ in 0..n {
                rig.hold(r, 1.0 / 60.0, false, 0.0);
                let v = rig.gs_kmh();
                lo = lo.min(v);
                hi = hi.max(v);
                sum += v;
            }
            let mean = sum / (n as f32);
            if levers[li] > 0.15 && (mean < 10.0 || mean > 25.0 || hi - lo > 3.0) {
                ok = false;
            }
            if rig.p.crashed() || mean < 2.0 {
                ok = false;
            }
            text.push_str(&format!(" {}%->{} km/h (+-{})", fx(levers[li] * 100.0, 0), fx(mean, 1), fx(0.5 * (hi - lo), 1)));
        }
        text.push_str("; ");
    }
    r.check("p1", ok, "taxi power: the lever's 10, 20 and 30 percent give steady speeds", &text);
}


// p2: the parking brake holds the plane until the first touch of the throttle (a key or a notch of the wheel) or a tap of the brake key.
fn check_p2(r: &mut Report) {
    let surfaces = [Surface::Runway, Surface::Grass];
    let mut ok = true;
    let mut text = String::new();
    for si in 0..2 {
        // untouched for 8 s with the engine idling: it does not move
        let mut rig = Rig::new(surfaces[si], 0.0);
        rig.hold(r, 8.0, false, 0.0);
        let held = hdist(&rig.p, 0.0, 0.0);
        let still = rig.pl.parking && held < 0.05;
        // throttle key: the brake goes and it rolls
        let mut rig2 = Rig::new(surfaces[si], 0.0);
        rig2.hold(r, 0.1, true, 0.0);
        let released = !rig2.pl.parking;
        rig2.hold(r, 8.0, false, 0.0);
        let rolled = hdist(&rig2.p, 0.0, 0.0);
        // a notch of the wheel does the same
        let mut rig3 = Rig::new(surfaces[si], 0.0);
        let mut k = Keys::none();
        k.notches = 1;
        rig3.frame(r, &k);
        let notch = !rig3.pl.parking && (rig3.pl.lever - 0.05).abs() < 1.0e-4;
        // a tap of the brake key lets it go without any power; held it is a brake
        let mut rig4 = Rig::new(surfaces[si], 0.0);
        let mut ks = Keys::none();
        ks.space = true;
        for _ in 0..12 {
            rig4.frame(r, &ks);
        }
        let held_space = rig4.pl.parking;
        rig4.frame(r, &Keys::none());
        let tapped = !rig4.pl.parking && !rig4.pl.braking;
        if !(still && released && rolled > 3.0 && notch && held_space && tapped) {
            ok = false;
        }
        text.push_str(&format!("{}: 8 s untouched moved {} m, after a key {} m in 8 s, wheel notch lever {}, tap {}; ", surf_name(surfaces[si]), fx(held, 3), fx(rolled, 1), fx(rig3.pl.lever, 2), tapped));
    }
    r.check("p2", ok, "the parking brake holds until the throttle comes up or the brake key is tapped", &text);
}

// p3: at taxi power the plane pivots through 360 degrees either way inside a small circle.
fn check_p3(r: &mut Report) {
    let surfaces = [Surface::Runway, Surface::Grass];
    let mut ok = true;
    let mut text = String::new();
    let mut worst_r = 0.0f32;
    let mut worst_t = 0.0f32;
    for si in 0..2 {
        for di in 0..2 {
            let dir = if di == 0 { -1.0f32 } else { 1.0 };
            let mut rig = Rig::new(surfaces[si], 0.0);
            rig.hold(r, 0.625, true, 0.0); // lever 25 percent
            rig.hold(r, 6.0, false, 0.0); // rolling at about taxi speed
            // from here the pedal is held until the plane has come round
            rig.x_min = rig.p.pos.x;
            rig.x_max = rig.p.pos.x;
            rig.z_min = rig.p.pos.z;
            rig.z_max = rig.p.pos.z;
            rig.turned = 0.0;
            let t0 = rig.t;
            let mut k = Keys::none();
            k.rudder = dir;
            let mut guard = 0;
            while rig.turned.abs() < 2.0 * PI && guard < 60 * 60 && !rig.p.crashed() {
                rig.frame(r, &k);
                guard += 1;
            }
            let took = rig.t - t0;
            let rad = rig.extent();
            if rig.turned.abs() < 2.0 * PI || rig.p.crashed() || rad > 25.0 || took > 40.0 {
                ok = false;
            }
            worst_r = worst_r.max(rad);
            worst_t = worst_t.max(took);
            text.push_str(&format!("{} {}: {} s, circle {} m, {} km/h, bank {}; ", surf_name(surfaces[si]), if di == 0 { "left" } else { "right" }, fx(took, 1), fx(rad, 1), fx(rig.gs_kmh(), 0), fx(deg(rig.max_bank), 1)));
        }
    }
    r.check("p3", ok, "pivots through 360 degrees both ways at taxi power inside a 25 m circle", &text);
}

// p4: a 90 degree turn from the taxi line at 10 to 25 km/h: the pedal is let go ahead of the new heading, the plane comes to rest on it and
// the heading hold keeps what it has (it does not swing back to the old heading).
fn check_p4(r: &mut Report) {
    let surfaces = [Surface::Runway, Surface::Grass];
    let mut ok = true;
    let mut text = String::new();
    for si in 0..2 {
        for di in 0..2 {
            let dir = if di == 0 { -1.0f32 } else { 1.0 };
            let mut rig = Rig::new(surfaces[si], 0.0);
            rig.hold(r, 0.625, true, 0.0);
            rig.hold(r, 8.0, false, 0.0);
            let speed = rig.gs_kmh();
            let hd0 = rig.heading_deg();
            rig.turned = 0.0;
            let mut k = Keys::none();
            k.rudder = dir;
            let mut guard = 0;
            while rig.turned.abs() < 0.5 * PI - 0.07 && guard < 60 * 30 && !rig.p.crashed() {
                rig.frame(r, &k);
                guard += 1;
            }
            let t_turn = guard as f32 / 60.0;
            // the pedal is let go: 6 s later, and 12 s after that, what is the heading?
            rig.hold(r, 6.0, false, 0.0);
            let h6 = rig.turned;
            let g6 = rig.gs_kmh();
            rig.hold(r, 12.0, false, 0.0);
            let h18 = rig.turned;
            let swing = deg((h18 - h6).abs());
            let total = deg(h18.abs());
            if rig.p.crashed() || total < 80.0 || total > 105.0 || swing > 1.5 || t_turn > 10.0 || speed < 10.0 || speed > 25.0 || g6 < 5.0 {
                ok = false;
            }
            let _ = hd0;
            text.push_str(&format!("{} {}: at {} km/h, pedal {} s, then {} deg after 6 s and {} deg after 18 s ({} km/h); ", surf_name(surfaces[si]), if di == 0 { "left" } else { "right" }, fx(speed, 0), fx(t_turn, 1), fx(deg(h6.abs()), 1), fx(total, 1), fx(g6, 0)));
        }
    }
    r.check("p4", ok, "a 90 degree turn onto the runway at taxi speed, and the heading hold keeps the new heading", &text);
}

// p5: the pedal held to the stop at up to 40 km/h and a little over, on the power that gives it: no strike, no ground loop.
fn check_p5(r: &mut Report) {
    let surfaces = [Surface::Runway, Surface::Grass];
    let mut ok = true;
    let mut text = String::new();
    for si in 0..2 {
        for di in 0..2 {
            let dir = if di == 0 { -1.0f32 } else { 1.0 };
            let mut rig = Rig::new(surfaces[si], 0.0);
            // up to 50 percent on the lever, then the key is let go and the plane runs up to 40 km/h
            rig.hold(r, 1.25, true, 0.0);
            let mut guard = 0;
            while rig.gs_kmh() < 40.0 && guard < 60 * 20 {
                rig.hold(r, 1.0 / 60.0, false, 0.0);
                guard += 1;
            }
            let v0 = rig.gs_kmh();
            rig.max_bank = 0.0;
            rig.max_yaw = 0.0;
            rig.turned = 0.0;
            rig.hold(r, 10.0, false, dir);
            let v1 = rig.gs_kmh();
            if rig.p.crashed() || v0 < 39.0 || deg(rig.max_bank) > 12.0 || rig.p.readouts().pitch_deg > 20.0 {
                ok = false;
            }
            text.push_str(&format!("{} {}: from {} km/h, 10 s of pedal: {} deg turned, at {} km/h, bank at most {}, yaw rate at most {} deg/s, {}; ", surf_name(surfaces[si]), if di == 0 { "left" } else { "right" }, fx(v0, 0), fx(deg(rig.turned.abs()), 0), fx(v1, 0), fx(deg(rig.max_bank), 1), fx(deg(rig.max_yaw), 0), if rig.p.crashed() { rig.p.crash_reason().name() } else { "no crash" }));
        }
    }
    r.check("p5", ok, "the pedal held to the stop at 40 km/h: no wing tip strike, no ground loop", &text);
}

// p6: a take-off roll with the throttle key and nothing else, the assist on: it keeps the runway's heading and stays on the strip.
fn check_p6(r: &mut Report) {
    let mut rig = Rig::new(Surface::Runway, 0.0);
    let mut max_x = 0.0f32;
    let mut max_hd = 0.0f32;
    let mut at100 = 0.0f32;
    let mut lift = -1.0f32;
    let mut guard = 0;
    while guard < 60 * 40 && !rig.p.crashed() {
        rig.hold(r, 1.0 / 60.0, true, 0.0);
        guard += 1;
        let rd = rig.p.readouts();
        if lift < 0.0 && rd.ground_speed_kmh < 100.0 {
            max_x = max_x.max(rig.p.pos.x.abs());
            let h = if rd.heading_deg > 180.0 { rd.heading_deg - 360.0 } else { rd.heading_deg };
            max_hd = max_hd.max(h.abs());
            at100 = -rig.p.pos.z;
        }
        if lift < 0.0 && !rd.on_ground {
            lift = rig.t;
        }
        if rd.altitude_agl > 30.0 {
            break;
        }
    }
    let ok = !rig.p.crashed() && max_x < 5.0 && max_hd < 5.0 && lift > 0.0;
    r.check(
        "p6",
        ok,
        "take-off roll with the throttle key alone and the assist on",
        &format!("off the centre line by at most {} m and {} deg until 100 km/h, 100 km/h after {} m, airborne after {} s, {}", fx(max_x, 2), fx(max_hd, 1), fx(at100, 0), fx(lift, 1), if rig.p.crashed() { rig.p.crash_reason().name() } else { "no crash" }),
    );
}

// ---------------------------------------------------------------- h: helicopter (ARMA 2 dynamics)
fn hstep(r: &mut Report, p: &mut Plane, dt: f32, c: &HeliControls, g: &FlatGround) {
    p.step_helicopter(dt, c, g);
    if !finite(p) {
        r.nan_steps += 1;
    }
}

// Helper: a helicopter on flat ground with its rotor started and up to speed, optionally climbing to ~alt m AGL.
fn heli_ready(r: &mut Report, g: &FlatGround, hover_alt: f32) -> Plane {
    let mut p = Plane::helicopter(0.0, 0.0, 0.0, 0.0);
    let dt = 1.0 / 60.0;
    let mut c = HeliControls::new();
    p.running = true;
    for _ in 0..720 {
        hstep(r, &mut p, dt, &c, g);
    }
    if hover_alt > 0.0 {
        c.auto_hover = true;
        c.collective = 1.0;
        for _ in 0..2400 {
            if p.readouts().altitude_agl >= hover_alt {
                break;
            }
            hstep(r, &mut p, dt, &c, g);
        }
        c.collective = 0.0;
        for _ in 0..180 {
            hstep(r, &mut p, dt, &c, g);
        }
        c.auto_hover = false;
        hstep(r, &mut p, dt, &c, g);
    }
    p
}

// How long an engine that was cut turns on, seconds, and whether it slowed all the way (0.1 s at a time; 60 s at most).
fn runs_down(p: &mut Plane) -> (f32, bool) {
    let mut t = 0.0f32;
    let mut slows = true;
    while p.rpm > 0.0 && t < 60.0 {
        let was = p.rpm;
        p.run_down(0.1);
        slows = slows && p.rpm < was;
        t += 0.1;
    }
    (t, slows)
}

// h1: the rotor stands until the lever is raised, winds up, idles on the ground, and winds down when it is left
fn check_h1(r: &mut Report) {
    let g = gnd();
    let mut p = Plane::helicopter(0.0, 0.0, 0.0, 0.0);
    let mut c = HeliControls::new();
    let dt = 1.0 / 60.0;
    for _ in 0..600 {
        hstep(r, &mut p, dt, &c, &g);
    }
    let still = p.rpm == 0.0 && p.prop_angle == 0.0;
    c.collective = 1.0;
    hstep(r, &mut p, dt, &c, &g);
    c.collective = 0.0;
    let mut up = dt;
    while p.rpm < MIN_FLY_RPM && up < 60.0 {
        hstep(r, &mut p, dt, &c, &g);
        up += dt;
    }
    for _ in 0..600 {
        hstep(r, &mut p, dt, &c, &g);
    }
    let rd = p.readouts();
    let drift = hdist(&p, 0.0, 0.0);
    r.check(
        "h1",
        still && up > 7.0 && up < 10.0 && rd.on_ground && drift < 0.05 && rd.rpm > MIN_FLY_RPM && !p.crashed(),
        "the rotor stands for 10 s, a touch of the lever starts it, and it idles on the ground",
        &format!("stood {}, fast enough to fly after {} s, drift {} m, rpm {}, on_ground {}, crashed {}", still, fx(up, 1), fx(drift, 3), fx(rd.rpm, 1), rd.on_ground, p.crashed()),
    );
    p.shut_down();
    p.run_down(2.0);
    let two = p.rpm;
    // somebody gets in again and touches nothing: it goes on slowing; then the lever
    for _ in 0..60 {
        hstep(r, &mut p, dt, &c, &g);
    }
    let three = p.rpm;
    c.collective = 1.0;
    hstep(r, &mut p, dt, &c, &g);
    let caught = p.rpm;
    p.shut_down();
    let (rest, slows) = runs_down(&mut p);
    r.check(
        "h1",
        two > 200.0 && two < NOMINAL_RPM - 20.0 && three > 100.0 && three < two && (caught - three).abs() < 2.0 && caught > three && slows && rest > 8.0 && rest < 20.0,
        "left, it winds down; who gets in finds it as it is, and starts it from there",
        &format!("rpm {} after 2 s, {} after 3 s, {} with the lever; then {} s to rest", fx(two, 0), fx(three, 0), fx(caught, 0), fx(rest, 1)),
    );
}

// h1: the same for the An-2's engine, which gives no power before it idles
fn check_starts(r: &mut Report) {
    let g = gnd();
    let mut p = Plane::parked(0.0, 0.0, 0.0, 0.0);
    p.cold();
    let mut c = Controls::new();
    let dt = 1.0 / 60.0;
    for _ in 0..600 {
        p.step(dt, &c, &g);
    }
    let still = p.rpm == 0.0 && p.prop_angle == 0.0;
    c.throttle = 1.0;
    let mut up = 0.0f32;
    let mut early = 0.0f32;
    while p.rpm < 700.0 && up < 60.0 {
        p.step(dt, &c, &g);
        up += dt;
        if p.rpm < 700.0 {
            early = early.max(p.power);
        }
    }
    for _ in 0..180 {
        p.step(dt, &c, &g);
    }
    let full = p.rpm;
    c.throttle = 0.0;
    c.brakes = 1.0;
    for _ in 0..180 {
        p.step(dt, &c, &g);
    }
    let idle = p.rpm;
    p.shut_down();
    let (rest, slows) = runs_down(&mut p);
    r.check(
        "h1",
        still && up > 2.5 && up < 5.0 && early == 0.0 && full > 2190.0 && (idle - 775.0).abs() < 1.0 && slows && rest > 5.0 && rest < 10.0,
        "the An-2's engine stands until the throttle is opened, winds up, and winds down when it is left",
        &format!("stood {}, idles after {} s, rpm {} at full power, {} without, {} s to rest", still, fx(up, 1), fx(full, 0), fx(idle, 0), fx(rest, 1)),
    );
}

// h2: vertical lift and ground effect decay
fn check_h2(r: &mut Report) {
    let g = gnd();
    let mut p = heli_ready(r, &g, 0.0);
    let ige_low = match p.heli { Some(h) => h.ige, None => 0.0 };
    let mut c = HeliControls::new();
    c.collective = 1.0;
    let dt = 1.0 / 60.0;
    for _ in 0..360 {
        hstep(r, &mut p, dt, &c, &g);
    }
    let rd = p.readouts();
    let ige_high = match p.heli { Some(h) => h.ige, None => 1.0 };
    r.check(
        "h2",
        ige_low > 0.7 && rd.altitude_agl > 15.0 && ige_high < 0.05 && !p.crashed(),
        "helicopter vertical lift and ground effect (IGE) decay",
        &format!("IGE ground {} -> high {}, agl {} m, vs {} m/s, crashed {}", fx(ige_low, 2), fx(ige_high, 2), fx(rd.altitude_agl, 1), fx(rd.vertical_speed, 1), p.crashed()),
    );
}

// h3: manual cyclic forward flight, momentum persistence & ETL
fn check_h3(r: &mut Report) {
    let g = gnd();
    let mut p = heli_ready(r, &g, 40.0);
    let dt = 1.0 / 60.0;
    let mut c = HeliControls::new();
    c.pitch = -0.78;
    c.collective = 0.15;
    for _ in 0..300 {
        hstep(r, &mut p, dt, &c, &g);
    }
    let gs_accel = p.readouts().ground_speed_kmh;
    let etl_peak = match p.heli { Some(h) => h.etl, None => 0.0 };
    // release all controls: real inertia keeps moving (no arcade hover brake)
    c = HeliControls::new();
    for _ in 0..180 {
        hstep(r, &mut p, dt, &c, &g);
    }
    let gs_coast = p.readouts().ground_speed_kmh;
    r.check(
        "h3",
        gs_accel > 60.0 && etl_peak > 0.8 && gs_coast > 25.0 && !p.crashed(),
        "helicopter manual forward flight, ETL, and momentum persistence",
        &format!("after 4 s pitch: {} km/h (ETL {}), after 3 s release: {} km/h, crashed {}", fx(gs_accel, 1), fx(etl_peak, 2), fx(gs_coast, 1), p.crashed()),
    );
}

// h4: banked turn coordination and vertical lift loss without extra collective
fn check_h4(r: &mut Report) {
    let g = gnd();
    let mut p = heli_ready(r, &g, 100.0);
    let dt = 1.0 / 60.0;
    let mut c = HeliControls::new();
    c.pitch = -0.70; // the lever stays in its notch
    for _ in 0..300 {
        hstep(r, &mut p, dt, &c, &g);
    }
    // level pitch briefly, note heading and altitude, then bank steeply right with zero extra collective
    c = HeliControls::new();
    for _ in 0..60 {
        hstep(r, &mut p, dt, &c, &g);
    }
    let (_, _, hd0) = p.bank_pitch_heading();
    let alt0 = p.pos.y;
    let mut turned = 0.0f32;
    let mut last_hd = hd0;
    c.roll = 0.90;
    for _ in 0..240 {
        hstep(r, &mut p, dt, &c, &g);
        let (_, _, hd) = p.bank_pitch_heading();
        turned += wrap_pi(hd - last_hd);
        last_hd = hd;
    }
    let drop = alt0 - p.pos.y;
    let turn_deg = deg(turned);
    r.check(
        "h4",
        turn_deg > 12.0 && drop > 0.3 && !p.crashed(),
        "helicopter banked turn coordination and vertical lift loss",
        &format!("turned {} deg right, descended {} m without added collective, {} km/h", fx(turn_deg, 1), fx(drop, 2), fx(p.readouts().ground_speed_kmh, 0)),
    );
}

// h5: collective-to-yaw torque coupling, pedal yaw authority, and RPM governor droop
fn check_h5(r: &mut Report) {
    let g = gnd();
    let dt = 1.0 / 60.0;
    // torque coupling and RPM droop at full collective
    let mut p = heli_ready(r, &g, 35.0);
    let (_, _, hd0) = p.bank_pitch_heading();
    let mut c = HeliControls::new();
    c.collective = 1.0;
    let mut min_rpm = 999.0f32;
    let mut yaw_sum = 0.0f32;
    let mut last_hd = hd0;
    for _ in 0..240 {
        hstep(r, &mut p, dt, &c, &g);
        if p.rpm < min_rpm {
            min_rpm = p.rpm;
        }
        let (_, _, hd) = p.bank_pitch_heading();
        yaw_sum += wrap_pi(hd - last_hd);
        last_hd = hd;
    }
    let torque_yaw_deg = deg(yaw_sum);
    // pedal yaw left and right
    let mut pl = heli_ready(r, &g, 35.0);
    let mut pr = pl;
    let (_, _, hdl0) = pl.bank_pitch_heading();
    let mut cl = HeliControls::new();
    cl.yaw = -1.0;
    let mut cr = HeliControls::new();
    cr.yaw = 1.0;
    let mut yl = 0.0f32;
    let mut yr = 0.0f32;
    let mut ll = hdl0;
    let mut lr = hdl0;
    for _ in 0..90 {
        hstep(r, &mut pl, dt, &cl, &g);
        hstep(r, &mut pr, dt, &cr, &g);
        let (_, _, hl) = pl.bank_pitch_heading();
        let (_, _, hr) = pr.bank_pitch_heading();
        yl += wrap_pi(hl - ll);
        yr += wrap_pi(hr - lr);
        ll = hl;
        lr = hr;
    }
    let left_deg = deg(yl);
    let right_deg = deg(yr);
    r.check(
        "h5",
        torque_yaw_deg > 2.0 && min_rpm < NOMINAL_RPM - 0.5 && min_rpm > 295.0 && left_deg < -30.0 && right_deg > 30.0,
        "helicopter collective torque yaw, governor droop, and pedal authority",
        &format!("torque yaw {} deg right, min rpm {} (nom {}), pedal L {} / R {} deg", fx(torque_yaw_deg, 1), fx(min_rpm, 1), fx(NOMINAL_RPM, 0), fx(left_deg, 1), fx(right_deg, 1)),
    );
}

// h6: vortex ring state onset and forward-cyclic recovery
fn check_h6(r: &mut Report) {
    let g = gnd();
    let mut p = heli_ready(r, &g, 190.0);
    let dt = 1.0 / 60.0;
    // drop vertically at low airspeed to build steep sink
    let mut c = HeliControls::new();
    c.collective = -1.0;
    for _ in 0..150 {
        hstep(r, &mut p, dt, &c, &g);
    }
    // pull collective while still sinking vertically -> settles into VRS
    c.collective = 0.7;
    let mut max_vrs = 0.0f32;
    let mut worst_vy = 0.0f32;
    for _ in 0..180 {
        hstep(r, &mut p, dt, &c, &g);
        if let Some(h) = p.heli {
            if h.vrs > max_vrs {
                max_vrs = h.vrs;
            }
        }
        if p.vel.y < worst_vy {
            worst_vy = p.vel.y;
        }
    }
    // recover by pitching forward to fly out of downwash, then level off and climb away
    c.pitch = -0.80;
    c.collective = 0.90;
    for _ in 0..180 {
        hstep(r, &mut p, dt, &c, &g);
    }
    c.pitch = 0.0;
    c.collective = 0.90;
    for _ in 0..150 {
        hstep(r, &mut p, dt, &c, &g);
    }
    let rec_vrs = match p.heli { Some(h) => h.vrs, None => 1.0 };
    let rec_gs = p.readouts().ground_speed_kmh;
    let rec_vy = p.vel.y;
    r.check(
        "h6",
        max_vrs > 0.3 && rec_gs > 35.0 && rec_vrs < 0.05 && rec_vy > 0.0 && !p.crashed(),
        "helicopter vortex ring state (VRS) onset and forward-cyclic recovery",
        &format!("peak VRS {}, worst sink {} m/s; recovered to {} km/h, VRS {}, vs {} m/s, agl {} m, crashed {}", fx(max_vrs, 2), fx(worst_vy, 1), fx(rec_gs, 1), fx(rec_vrs, 2), fx(rec_vy, 1), fx(p.readouts().altitude_agl, 1), p.crashed()),
    );
}

// h7: auto-hover stabilization, gentle skid landing, hard landing and water crash
fn check_h7(r: &mut Report) {
    let g = gnd();
    let mut p = heli_ready(r, &g, 40.0);
    let dt = 1.0 / 60.0;
    // accelerate forward to ~25 m/s
    let mut c = HeliControls::new();
    c.pitch = -0.78;
    c.collective = 0.15;
    for _ in 0..300 {
        hstep(r, &mut p, dt, &c, &g);
    }
    let gs0 = p.readouts().ground_speed_kmh;
    // enable auto-hover and wait for arrest
    c = HeliControls::new();
    c.auto_hover = true;
    for _ in 0..600 {
        hstep(r, &mut p, dt, &c, &g);
    }
    let v_hover = (p.vel.x * p.vel.x + p.vel.z * p.vel.z).sqrt();
    // gentle landing in auto-hover
    c.collective = -1.0;
    for _ in 0..1200 {
        hstep(r, &mut p, dt, &c, &g);
        if p.readouts().on_ground {
            break;
        }
    }
    let landed_ok = p.readouts().on_ground && !p.crashed();
    // hard vertical drop
    let mut q = heli_ready(r, &g, 40.0);
    let mut cq = HeliControls::new();
    cq.collective = -1.0;
    for _ in 0..600 {
        hstep(r, &mut q, dt, &cq, &g);
        if q.crashed() {
            break;
        }
    }
    // water touchdown
    let w = FlatGround::new(0.0, Surface::Water);
    let mut s = heli_ready(r, &g, 8.0);
    let mut cs = HeliControls::new();
    cs.auto_hover = true;
    cs.collective = -1.0;
    for _ in 0..600 {
        hstep(r, &mut s, dt, &cs, &w);
        if s.crashed() {
            break;
        }
    }
    r.check(
        "h7",
        gs0 > 60.0 && v_hover < 0.25 && landed_ok && q.crash_reason() == Crash::HardLanding && s.crash_reason() == Crash::Water,
        "helicopter auto-hover arrest, skid landing, hard landing and water crash",
        &format!("from {} km/h -> hover {} m/s, landed ok {}, drop {}, water {}", fx(gs0, 0), fx(v_hover, 2), landed_ok, q.crash_reason().name(), s.crash_reason().name()),
    );
}

// h9: a landing by keys alone, as a player does it: the lever tapped down from a height it holds, or Down held to the ground, or with some
// drift left. h10: the lever stays where it is let go, and holds the height in its notch.
fn land_by_keys(r: &mut Report, from: f32, drift: f32, tap: i32, again: i32) -> (bool, f32, f32) {
    let g = gnd();
    let mut p = heli_ready(r, &g, from);
    p.vel.x = drift;
    p.vel.z = -drift;
    let dt = 1.0 / 60.0;
    let mut c = HeliControls::new();
    let mut sink = 0.0f32;
    for i in 0..(120 * 60) {
        c.collective = if i % again < tap && i < 3 * again { -1.0 } else { 0.0 };
        hstep(r, &mut p, dt, &c, &g);
        let v = if p.readouts().altitude_agl < 0.5 { p.vel.y } else { 0.0 };
        sink = sink.max(-v);
        if p.readouts().on_ground || p.crashed() {
            return (p.readouts().on_ground && !p.crashed(), sink, (i as f32) * dt);
        }
    }
    (false, sink, 120.0)
}

fn check_h9(r: &mut Report) {
    let mut ok = true;
    let mut text = String::new();
    let ways: [(&str, f32, f32, i32, i32); 5] = [("one tap", 20.0, 0.0, 18, 100000), ("three taps", 40.0, 0.0, 18, 90), ("held", 12.0, 0.0, 6000, 6000), ("held from high", 25.0, 0.0, 6000, 6000), ("drifting", 20.0, 3.5, 18, 90)];
    for w in ways {
        let (landed, sink, secs) = land_by_keys(r, w.1, w.2, w.3, w.4);
        ok = ok && landed && sink < 3.0 && secs < 60.0;
        text.push_str(&format!("{} from {} m: landed {}, {} m/s after {} s; ", w.0, fx(w.1, 0), landed, fx(sink, 1), fx(secs, 0)));
    }
    r.check("h9", ok, "helicopter landings with the lever's keys alone", &text);
}

fn check_h10(r: &mut Report) {
    let g = gnd();
    let mut p = heli_ready(r, &g, 60.0);
    let dt = 1.0 / 60.0;
    let mut c = HeliControls::new();
    // hands off, then flying off fast: the height stays
    let y0 = p.pos.y;
    for i in 0..(20 * 60) {
        c.pitch = if i > 600 { -0.5 } else { 0.0 };
        hstep(r, &mut p, dt, &c, &g);
    }
    let off = p.pos.y - y0;
    // a tap down: it sinks, and goes on sinking at that rate
    c.pitch = 0.0;
    c.collective = -1.0;
    for _ in 0..24 {
        hstep(r, &mut p, dt, &c, &g);
    }
    c.collective = 0.0;
    let mut rate = [0.0f32; 2];
    for i in 0..(6 * 60) {
        hstep(r, &mut p, dt, &c, &g);
        if i == 180 {
            rate[0] = p.vel.y;
        }
    }
    rate[1] = p.vel.y;
    // Up held for a second stops in the notch: level again
    c.collective = 1.0;
    let mut n = 0;
    while n < 90 && !(match p.heli { Some(h) => h.lever == 0.0, None => true }) {
        hstep(r, &mut p, dt, &c, &g);
        n += 1;
    }
    c.collective = 0.0;
    for _ in 0..180 {
        hstep(r, &mut p, dt, &c, &g);
    }
    r.check(
        "h10",
        off.abs() < 8.0 && rate[0] < -0.8 && rate[0] > -4.0 && (rate[0] - rate[1]).abs() < 0.8 && n < 60 && p.vel.y.abs() < 0.4,
        "helicopter lever stays where it is let go, and holds the height in its notch",
        &format!("height kept within {} m over 20 s; after a tap {} then {} m/s; back in the notch after {} s, {} m/s", fx(off, 1), fx(rate[0], 2), fx(rate[1], 2), fx((n as f32) * dt, 2), fx(p.vel.y, 2)),
    );
}

// h11: auto-hover gives back what it stopped: the lever is where it was before it, unless the height was changed in hover
fn check_h11(r: &mut Report) {
    let g = gnd();
    let dt = 1.0 / 60.0;
    let lever = |p: &Plane| -> f32 { p.heli.map_or(9.0, |h| h.lever) };
    let mut said = String::new();
    let mut ok = true;
    // a climb, a sink, and a climb after which it is taken down some way in hover
    for (key, taken) in [(1.0f32, false), (-1.0, false), (1.0, true)] {
        let mut p = heli_ready(r, &g, 150.0);
        let mut c = HeliControls::new();
        let fly = |r: &mut Report, p: &mut Plane, c: &HeliControls, n: i32| {
            for _ in 0..n {
                hstep(r, p, dt, c, &g);
            }
        };
        fly(r, &mut p, &c, 240);
        c.collective = key;
        // (from wherever the lever is, over its notch)
        let mut n = 0;
        while n < 240 && lever(&p) * key < 0.1 {
            fly(r, &mut p, &c, 1);
            n += 1;
        }
        c.collective = 0.0;
        fly(r, &mut p, &c, 180);
        let (was, before) = (lever(&p), p.vel.y);
        c.auto_hover = true;
        fly(r, &mut p, &c, 240);
        let held = p.vel.y;
        if taken {
            c.collective = -1.0;
            fly(r, &mut p, &c, 60);
            c.collective = 0.0;
            fly(r, &mut p, &c, 120);
        }
        c.auto_hover = false;
        fly(r, &mut p, &c, 180);
        let (now, after) = (lever(&p), p.vel.y);
        ok = ok && before * key > 0.8 && held.abs() < 0.2 && !p.crashed();
        ok = ok && if taken { now == 0.0 && after.abs() < 0.4 } else { now == was && (after - before).abs() < 0.8 };
        said.push_str(&format!("{}{} m/s, in hover {}, then {}; ", if taken { "taken down in hover: " } else { "" }, fx(before, 2), fx(held, 2), fx(after, 2)));
    }
    r.check("h11", ok, "helicopter auto-hover switched off gives back the climb or sink before it, or holds a height chosen in it", &said);
}

// k: over the mountains: full power and the stick pulled back, with the assist and without
fn check_k(r: &mut Report) {
    let g = gnd();
    let mut c = Controls::new();
    c.assist = true;
    c.throttle = 1.0;
    c.elevator = 1.0;
    let mut p = Plane::airborne(Vec3::new(0.0, 60.0, 0.0), 0.0, 38.0);
    let dt = 1.0 / 60.0;
    let mut slow = 1000.0f32;
    let mut n = 0;
    while n < 300 * 60 && p.pos.y < 800.0 && !p.crashed() {
        step(r, &mut p, dt, &c, &g);
        slow = slow.min(p.readouts().ias_kmh);
        n += 1;
    }
    let run = hdist(&p, 0.0, 0.0);
    let secs = (n as f32) * dt;
    // and on over the continent's highest crests (1,500 m), in thinner air
    while n < 400 * 60 && p.pos.y < 1650.0 && !p.crashed() {
        step(r, &mut p, dt, &c, &g);
        slow = slow.min(p.readouts().ias_kmh);
        n += 1;
    }
    let far = hdist(&p, 0.0, 0.0);
    r.check(
        "k",
        p.pos.y >= 1650.0 && run < 3500.0 && far < 8000.0 && slow > 100.0,
        "steep climb from 60 to 800 and 1,650 m, assist, full power, stick back",
        &format!("{} s over {} m of ground: {} m/s, one up for {} forward; at 1,650 m after {} m; slowest {} km/h", fx(secs, 0), fx(run, 0), fx(740.0 / secs, 1), fx(run / 740.0, 1), fx(far, 0), fx(slow, 0)),
    );
}

// h8: camera, rotor angle, and origin-shift smoothness under jittery 144 Hz frame times
fn check_h8(r: &mut Report) {
    let g = gnd();
    let mut p = heli_ready(r, &g, 50.0);
    let mut c = HeliControls::new();
    c.pitch = -0.60;
    c.collective = 0.15;
    for _ in 0..120 {
        hstep(r, &mut p, 1.0 / 60.0, &c, &g);
    }
    let dts: [f32; 6] = [0.005, 0.011, 0.006, 0.013, 0.007, 0.009];
    let mut prev_d = (p.drawn_pos() - p.drawn_cam_pos()).length();
    let mut prev_a = p.drawn_prop_angle();
    let mut max_dd = 0.0f32;
    let mut min_da = 100.0f32;
    let mut shift_err = 0.0f32;
    for i in 0..180 {
        let dt = dts[i % 6];
        hstep(r, &mut p, dt, &c, &g);
        let d = (p.drawn_pos() - p.drawn_cam_pos()).length();
        let dd = (d - prev_d).abs();
        if dd > max_dd {
            max_dd = dd;
        }
        prev_d = d;
        let a = p.drawn_prop_angle();
        let mut da = a - prev_a;
        while da < -PI {
            da += 2.0 * PI;
        }
        if da < min_da {
            min_da = da;
        }
        prev_a = a;
        if i == 90 {
            let d0 = (p.drawn_pos() - p.drawn_cam_pos()).length();
            p.shift(-256.0, -256.0);
            let d1 = (p.drawn_pos() - p.drawn_cam_pos()).length();
            shift_err = (d1 - d0).abs();
            prev_d = d1;
        }
    }
    r.check(
        "h8",
        max_dd < 0.18 && min_da > 0.05 && shift_err < 0.001,
        "helicopter camera, rotor, and origin-shift smoothness at jittery 144 Hz",
        &format!("max cam dist jump {} m, min rotor advance {} rad/frame, shift err {} m", fx(max_dd, 3), fx(min_da, 3), fx(shift_err, 5)),
    );
}

fn main() {
    let mut r = Report { fails: 0, nan_steps: 0 };
    check_m(&mut r);
    check_a(&mut r);
    check_b(&mut r);
    check_c(&mut r);
    check_d(&mut r);
    check_e(&mut r);
    check_f(&mut r);
    check_g(&mut r);
    check_h(&mut r);
    check_i(&mut r);
    check_j(&mut r);
    check_x(&mut r);
    check_p1(&mut r);
    check_p2(&mut r);
    check_p3(&mut r);
    check_p4(&mut r);
    check_p5(&mut r);
    check_p6(&mut r);
    check_h1(&mut r);
    check_starts(&mut r);
    check_h2(&mut r);
    check_h3(&mut r);
    check_h4(&mut r);
    check_h5(&mut r);
    check_h6(&mut r);
    check_h7(&mut r);
    check_h8(&mut r);
    check_h9(&mut r);
    check_h10(&mut r);
    check_h11(&mut r);
    check_k(&mut r);
    if r.fails == 0 {
        println!("ALL PASS");
    } else {
        println!("{} FAILED", r.fails);
        std::process::exit(1);
    }
}
