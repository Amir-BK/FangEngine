// The aircraft and jumpers of a shared world as a client shows them (worldlib's flightshown.rs; docs/design/vehicles.md, "Aircraft, jumps and
// parachutes"), with no server: what one would have told is put into the convoy and the records, and one's own aircraft is stepped by ride.rs
// as a client's going ahead does.

use fang::batch::Batch;
use fang::host::KEY_V;
use fang::math::{atan2, Vec3};
use worldlib::character::Character;
use worldlib::convoy::{Falling, Mine, Rolling};
use worldlib::fleet::{Home, Stand, ROLLS, STANDS, WRECK};
use worldlib::fleetair::{self, HELICOPTER, PLANE};
use worldlib::flight::{self, GU};
use worldlib::flightshown::{self, Fall, Stick};
use worldlib::game::Game;
use worldlib::obstacle::Obstacle;
use worldlib::ride::{self, Aircraft, DiveRide, Flown};
use worldlib::skydive::Dive;
use worldlib::sounding::{self, Emitter};
use worldlib::survive_sounds::Once;
use worldlib::walker;

use super::{fx, input, rung, Report, DT};

const REACH: f64 = 8000.0; // game units: how far one that stands is seen here

fn stand(kind: u8, how: u8, at: [f64; 3], pitch: f32) -> Stand {
    let home = Home { kind: kind, cx: 9000, cy: 9000, n: 0 };
    let z = (at[2] * 256.0 + 2147483648.0) as u32;
    Stand { home: home, how: how, x: at[0].to_bits(), y: at[1].to_bits(), angle: 0.0f64.to_bits(), style: 0, look: 0, paint: 0, z: z, pitch: walker::turn_of(pitch), roll: 0 }
}

fn rolling(id: u32, kind: u8, at: [f64; 3], steer: f64) -> Rolling {
    Rolling { id: id, kind: kind, looks: [0, 0, 0], x: at[0], y: at[1], z: at[2], angle: 0.0, pitch: 0.0, roll: 0.0, steer: steer, speed: 40.0 * GU, slows: false, seats: Vec::new() }
}

fn record(g: &mut Game, id: u32, s: &Stand) {
    g.world.fleet_put(id, s);
    if let Some(led) = g.led.as_mut() {
        led.convoy.stands(id, s, &[0; 8]);
    }
}

fn others(g: &mut Game, at: (f64, f64), dt: f32) {
    if let (Some(led), Some(f)) = (g.led.as_ref(), g.flight.as_mut()) {
        f.others(&mut g.world, &led.convoy, at, REACH, dt);
    }
}

// (records of the others, how many of the seed's, and how many fly)
fn told(g: &Game) -> (Vec<u32>, usize, usize) {
    let mut ids = Vec::new();
    let (mut seed, mut flying) = (0, 0);
    if let Some(f) = &g.flight {
        for o in f.shown_others().iter() {
            if o.id == 0 {
                seed += 1;
            } else {
                ids.push(o.id);
            }
            if o.flies {
                flying += 1;
            }
        }
    }
    ids.sort();
    (ids, seed, flying)
}

fn canopies(g: &Game) -> usize {
    let mut b = Batch::new();
    g.parachute(&mut b);
    b.triangle_count()
}

// Where one's own is drawn and where the camera is, metres of the world.
fn drawn(g: &Game) -> (Vec3, Vec3, f32) {
    match &g.flight {
        Some(f) => {
            let o = Vec3::new(f.origin.0 as f32, 0.0, f.origin.1 as f32);
            let nose = f.plane.drawn_att().rotate(Vec3::new(0.0, 0.0, -1.0));
            (o + f.plane.drawn_pos(), o + f.eye, atan2(nose.z, nose.x))
        }
        None => (Vec3::ZERO, Vec3::ZERO, 0.0),
    }
}

fn show(g: &mut Game, stick: Option<&Stick>, seat: Option<(&Rolling, u8)>, keys: u64) {
    if let Some(f) = g.flight.as_mut() {
        f.show(&mut g.world, stick, seat, &input(keys), 1.0);
    }
}

pub fn check(rep: &mut Report) {
    let mut g = Game::with_options(8, true, true, false);
    g.world.radius = 3;
    g.enable_shared();
    g.world.reset_fleet();
    g.world.set_fleet(true);
    let af = match g.world.airfield_near(g.cam.x, g.cam.y) {
        Some(a) => a,
        None => {
            rep.check("a.field", false, "there is an airfield", "none");
            return;
        }
    };
    let (p, h) = (flight::spot(&af, false), flight::spot(&af, true));
    let at = ((p.0 + h.0) * 0.5, (p.1 + h.1) * 0.5);
    g.world.stream((at.0 / 1000.0).floor() as i32, (at.1 / 1000.0).floor() as i32, 3, 0);
    let ground = g.world.footing(at.0, at.1);

    // the seed's two on their spots, until a record takes one
    others(&mut g, at, DT);
    let (_, both, _) = told(&g);
    let mut moved = stand(PLANE, STANDS, [at.0 + 600.0, at.1, ground], 0.0);
    moved.home = Home { kind: PLANE, cx: (p.0 / 1000.0).floor() as i32, cy: (p.1 / 1000.0).floor() as i32, n: 0 };
    record(&mut g, 7, &moved);
    record(&mut g, 8, &stand(HELICOPTER, WRECK, [at.0 - 600.0, at.1, ground + 80.0], -1.15));
    others(&mut g, at, DT);
    let (ids, left, _) = told(&g);
    let nose = g.flight.as_ref().and_then(|f| f.shown_others().iter().find(|o| o.id == 8).map(|o| o.plane.bank_pitch_heading().1)).unwrap_or(0.0);
    rep.check("a.stand", both == 2 && left == 1 && ids == vec![7, 8] && (nose + 1.15).abs() < 0.01, "the aircraft stand on their spots and where records have them, a wreck as it lies", &format!("seed {} then {}, records {:?}, wreck's nose {}", both, left, ids, fx(nose as f64, 2)));

    // those that fly, out to 6 km; the two nearest engines; a crash
    if let Some(led) = g.led.as_mut() {
        led.convoy.rolling.push(rolling(11, PLANE, [at.0 + 2500.0 * GU, at.1, ground + 3000.0], 0.8));
        led.convoy.rolling.push(rolling(12, HELICOPTER, [at.0 + 100.0 * GU, at.1, ground + 900.0], 0.9));
        led.convoy.rolling.push(rolling(13, PLANE, [at.0 + 6500.0 * GU, at.1, ground + 3000.0], 0.8));
        led.convoy.rolling.push(rolling(14, PLANE, [at.0 + 800.0 * GU, at.1, ground + 3000.0], 0.7));
    }
    others(&mut g, at, DT);
    g.cam.x = at.0;
    g.cam.y = at.1;
    g.cam.alt = ground + 60.0;
    let mut views = Vec::new();
    if let Some(f) = &g.flight {
        f.other_views(0.0, 0.0, (at.0, at.1, ground), REACH, &mut views);
    }
    let turned = g.flight.as_ref().and_then(|f| f.shown_others().iter().find(|o| o.id == 12).map(|o| o.plane.drawn_prop_angle())).unwrap_or(0.0);
    let mut once = Once::new();
    let mut out: Vec<Emitter> = Vec::new();
    sounding::sounds(&g, &mut once, DT, &mut out);
    let mut heard: Vec<u32> = out.iter().filter(|e| e.patch == "motor" && e.key >= 0x1000_0000 && e.key < 0x2000_0000).map(|e| e.key & 0x0fff_ffff).collect();
    heard.sort();
    // (records 11, 12, 14 in reach of the eye's 6 km, 13 not; the standing two and the seed's one besides)
    rep.check("a.fly", views.len() == 6 && turned > 0.0 && heard == vec![12, 14], "flying ones are drawn out to 6 km, their engines turn, and the two nearest are heard", &format!("{} drawn, rotor turned {}, heard {:?}", views.len(), fx(turned as f64, 3), heard));
    let flew = stand(PLANE, ROLLS, [at.0 + 800.0 * GU, at.1, ground + 3000.0], 0.0);
    record(&mut g, 14, &flew);
    once.step(&g, DT);
    let before = rung(&once, "hit_car");
    record(&mut g, 14, &stand(PLANE, WRECK, [at.0 + 800.0 * GU, at.1, ground + 60.0], -0.5));
    if let Some(led) = g.led.as_mut() {
        led.convoy.rolling.retain(|r| r.id != 14);
    }
    once.step(&g, DT);
    once.step(&g, DT);
    rep.check("a.crash", before == 0 && rung(&once, "hit_car") == 1, "a crash rings once", &format!("before {}, after {}", before, rung(&once, "hit_car")));

    // divers: a canopy over one, and lying where one came down, as long as one's own
    if let Some(led) = g.led.as_mut() {
        led.convoy.rolling.clear();
        led.convoy.falling.push(Falling { who: 3, x: at.0, y: at.1, z: ground + 100.0, yaw: 0.0, tip: 0.0, turn: 0.0, open: 1.0, brakes: 0.0 });
    }
    others(&mut g, at, DT);
    let over = canopies(&g);
    let mut ch = Character::new();
    let diver = g.led.as_ref().map(|l| l.convoy.falling[0]);
    if let Some(d) = diver {
        flightshown::pose_diver(&g.world, &mut ch, &d, 1.0, DT);
    }
    let hangs = ch.z == ground + 100.0 && ch.rig().is_some();
    flightshown::diver_down(&mut ch, at.0, at.1, 0.0);
    let walks = ch.rig().is_none();
    if let Some(led) = g.led.as_mut() {
        led.convoy.falling.clear();
    }
    others(&mut g, at, DT);
    let lies = canopies(&g);
    for _i in 0..90 {
        others(&mut g, at, 0.1);
    }
    let gone = canopies(&g);
    rep.check("a.diver", over > 0 && hangs && walks && lies > 0 && gone == 0, "a diver hangs under his canopy, which lies where he came down and goes", &format!("over {}, posed {}, walks again {}, lying {}, later {}", over, hangs, walks, lies, gone));

    // one's own at the stick: 30 steps a second, 60 pictures
    let mut air = fleetair::picture(PLANE, 1.5707964, 0.0, 0.0);
    let origin = ((at.0 / GU).floor(), (at.1 / GU).floor());
    air.pos = Vec3::new((at.0 / GU - origin.0) as f32, (ground / GU) as f32 + 200.0, (at.1 / GU - origin.1) as f32);
    air.vel = Vec3::new(40.0, 0.0, 0.0);
    let mut now = Flown { air: Aircraft::boarded(false, air, origin).ride(), alone: 0 };
    let mut scratch: Vec<Obstacle> = Vec::new();
    let press = fleetair::still_flying();
    let (mut least, mut most, mut uneven, mut cam_uneven) = (1.0e9f32, 0.0f32, 0.0f32, 0.0f32);
    let mut went: Option<(f32, f32)> = None; // how far the two went in the picture before
    let mut last: Option<(Vec3, Vec3)> = None;
    let mut spun = true;
    for step in 0..120 {
        let before = now;
        let (px, py) = (now.body().place()[0], now.body().place()[1]);
        g.world.stream((px / 1000.0).floor() as i32, (py / 1000.0).floor() as i32, 1, 0);
        ride::fly_on(&mut g.world, &mut now, Some(&press), &mut scratch);
        for half in 0..2 {
            let s = Stick { id: 1, before: before, now: now, part: 0.5 * half as f64, off: [0.0; 4] };
            let was = g.flight.as_ref().map_or(0.0, |f| f.plane.drawn_prop_angle());
            show(&mut g, Some(&s), None, 0);
            spun = spun && (step == 0 || g.flight.as_ref().map_or(false, |f| f.plane.drawn_prop_angle() != was));
            let (place, eye, _) = drawn(&g);
            // (after the camera has settled into its lag)
            if step > 60 {
                if let Some((was_place, was_eye)) = last {
                    let (d, c) = ((place - was_place).length(), (eye - was_eye).length());
                    least = least.min(d);
                    most = most.max(d);
                    if let Some((d0, c0)) = went {
                        uneven = uneven.max((d - d0).abs());
                        cam_uneven = cam_uneven.max((c - c0).abs());
                    }
                    went = Some((d, c));
                }
            }
            last = Some((place, eye));
        }
    }
    let (place, eye, _) = drawn(&g);
    let behind = (place - eye).length();
    // (pictures that alternated between going a step and standing would differ by all they go)
    let smooth = least > 0.4 && uneven < 0.03 && cam_uneven < 0.03;
    rep.check("a.smooth", smooth && spun, "one's own goes evenly at 60 pictures a second from 30 steps, and so does the camera behind it", &format!("{} to {} m a picture, from one to the next at most {} (the camera {}), propeller {}", fx(least as f64, 3), fx(most as f64, 3), fx(uneven as f64, 3), fx(cam_uneven as f64, 3), spun));
    let aboard = g.flight.as_ref().map_or(false, |f| f.aboard && f.at_stick);
    rep.check("a.chase", aboard && behind > 20.0 && behind < 40.0, "the camera follows behind", &format!("aboard {}, {} m behind", aboard, fx(behind as f64, 1)));

    // a correction that is left to ease away moves and turns the picture
    let (p0, _, a0) = drawn(&g);
    let s = Stick { id: 1, before: now, now: now, part: 1.0, off: [100.0, 0.0, 50.0, 0.2] };
    show(&mut g, Some(&s), None, 0);
    let (p1, _, _) = drawn(&g);
    show(&mut g, Some(&s), None, 0);
    let (p2, _, a2) = drawn(&g);
    let s0 = Stick { id: 1, before: now, now: now, part: 1.0, off: [0.0; 4] };
    show(&mut g, Some(&s0), None, 0);
    let (p3, _, a3) = drawn(&g);
    let shift = p2 - p3;
    let turn = a2 - a3;
    rep.check("a.off", (shift.x - 3.0).abs() < 0.01 && (shift.y - 1.5).abs() < 0.01 && shift.z.abs() < 0.01 && (turn - 0.2).abs() < 0.01 && (p1 - p2).length() < 0.01 && (p0 - p3).length() < 2.0 && (a0 - a3).abs() < 0.05, "a correction moves the picture and turns it, and goes", &format!("moved {} {} {}, turned {}", fx(shift.x as f64, 2), fx(shift.y as f64, 2), fx(shift.z as f64, 2), fx(turn as f64, 3)));

    // a passenger: the outside camera, and with V the look out of the cabin
    let r = rolling(1, PLANE, [at.0, at.1, ground + 3000.0], 0.8);
    if let Some(led) = g.led.as_mut() {
        led.convoy.mine = Some(Mine { id: 1, place: 1 });
    }
    show(&mut g, None, None, 0);
    let off = g.flight.as_ref().map_or(false, |f| !f.aboard && !f.at_stick);
    show(&mut g, None, Some((&r, 1)), 0);
    let (place, eye, _) = drawn(&g);
    let outside = (place - eye).length();
    show(&mut g, None, Some((&r, 1)), KEY_V);
    let (place, eye, _) = drawn(&g);
    let inside = (place - eye).length();
    let sits = g.flight.as_ref().map_or(false, |f| f.aboard && !f.at_stick);
    let may = g.flight.as_ref().map_or(false, |f| f.airborne());
    // and out of a helicopter as out of the An-2
    let h = rolling(2, HELICOPTER, [at.0, at.1, ground + 3000.0], 0.8);
    show(&mut g, None, None, 0);
    show(&mut g, None, Some((&h, 2)), 0);
    let may_heli = g.flight.as_ref().map_or(false, |f| f.airborne());
    rep.check("a.seat", off && sits && outside > 20.0 && inside < 5.0 && may && may_heli, "a passenger looks from outside or out of the cabin, and may jump", &format!("off {}, sits {}, camera {} m, then {}, may jump {} and from a helicopter {}", off, sits, fx(outside as f64, 1), fx(inside as f64, 1), may, may_heli));

    // who sits in one is drawn from near
    let spot = fleetair::stood(&g.world, HELICOPTER, at.0, at.1, 0.0).body().place();
    show(&mut g, None, None, 0);
    if let Some(led) = g.led.as_mut() {
        led.convoy.mine = None;
    }
    record(&mut g, 9, &stand(HELICOPTER, STANDS, spot, 0.0));
    others(&mut g, at, DT);
    g.cam.x = spot[0] + 20.0 * GU;
    g.cam.y = spot[1];
    let near = flightshown::figure_aboard(&g, 9, 0).map(|s| s.0.seat);
    g.cam.x = spot[0] + 120.0 * GU;
    let far = flightshown::figure_aboard(&g, 9, 0).is_none();
    let seat = near.unwrap_or(Vec3::ZERO);
    rep.check("a.inside", near.is_some() && far, "who is aboard is drawn inside up to 90 m", &format!("seat {} {} {}, from far none {}", fx(seat.x as f64, 2), fx(seat.y as f64, 2), fx(seat.z as f64, 2), far));

    // one's own fall, the parachute opened at once: the figure and the camera are where it is, and after the landing it stands and the canopy lies
    let before_any = canopies(&g);
    let mut now = DiveRide::of(&Dive::new(at.0, at.1, ground + 150.0 * GU, [0.0, 0.0, 0.0], 0.0));
    let mut landed = None;
    let (mut under, mut boom, mut there, mut steps) = (false, 0.0f64, true, 0u32);
    while landed.is_none() && steps < 3000 {
        let before = now;
        let held = if steps == 0 { ride::OPEN } else { 0 };
        let press = walker::Press { ahead: 128, aside: 128, held: held, yaw: 0, pitch: walker::turn_of(1.5707964) };
        g.world.stream((now.dive().x / 1000.0).floor() as i32, (now.dive().y / 1000.0).floor() as i32, 1, 0);
        ride::dive(&g.world, &mut now, &press, false, &mut landed);
        steps += 1;
        if landed.is_none() {
            g.pretend_fall(Some(&Fall { before: before, now: now, part: 1.0, off: [0.0; 3] }), &input(0));
            if steps == 200 {
                let d = now.dive();
                there = (g.ch.x - d.x).abs() < 1.0 && (g.ch.y - d.y).abs() < 1.0 && (g.ch.z - d.z).abs() < 1.0;
                under = g.dive.map_or(false, |v| v.now.open > 0.9) && canopies(&g) > before_any;
                let (dx, dy, dz) = (g.cam.x - d.x, g.cam.y - d.y, g.cam.alt - d.z);
                boom = (dx * dx + dy * dy + dz * dz).sqrt() / GU;
            }
        }
    }
    let mut stands = false;
    if let Some(l) = landed {
        g.pretend_landing(&l);
        stands = g.dive.is_none() && g.landed.is_some() && (g.ch.z - l.z).abs() < 1.0 && canopies(&g) > before_any;
    }
    rep.check("a.fall", there && under && stands && boom > 2.0 && boom < 40.0, "one's own fall and landing are shown as in the game for one", &format!("there {}, under the canopy {}, camera {} m, stands after {} steps {}", there, under, fx(boom, 1), steps, stands));
}
