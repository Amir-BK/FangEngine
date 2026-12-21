// flightcheck - scripted flights of the An-2 flight model over flat ground at height 0, headless. Prints PASS / FAIL for each
// invariant with the numbers measured. Every number is printed as an integer or a fixed-point text built by hand (no float
// formatting), so the output is byte-identical between rustc and Rattle builds, and `tools/check-flight.sh` compares the hashes.
// Exit status 1 if anything fails.

use fang::math::{atan2, clamp, Vec3, PI};
use flightlib::pilot::{wings_level, wrap_pi, Phase, Pilot, SpeedHold};
use flightlib::an2::An2;
use flightlib::geom::{BOUNDS_MAX, BOUNDS_MIN};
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
        reached && lift_d > 100.0 && lift_d < 300.0 && climb > 2.0 && climb < 5.0 && !p.crashed(),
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
    let ok = (e - t).length() > 5.0 && (e2 - p.pos).length() < 6.0 && (e3 - p.pos).length() > 5.0;
    let rd = p.readouts();
    let hd_ok = (rd.heading_deg - 1.0 * 180.0 / PI).abs() < 0.5;
    r.check(
        "x",
        ok && hd_ok && rd.on_ground == false && atan2(1.0, 1.0) > 0.78 && GRAVITY > 9.8,
        "cameras and instruments of a parked plane",
        &format!("heading {} deg, eye of the cockpit view {} m from the centre of gravity", fx(rd.heading_deg, 1), fx((e2 - p.pos).length(), 2)),
    );
}

// ---------------------------------------------------------------- m: the mesh
fn check_m(r: &mut Report) {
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
    if r.fails == 0 {
        println!("ALL PASS");
    } else {
        println!("{} FAILED", r.fails);
        std::process::exit(1);
    }
}
