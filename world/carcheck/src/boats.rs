// The boats and the ferry of a shared world as a client shows them (worldlib's boatshown.rs; docs/design/vehicles.md, "Boats and the ferry"),
// with no server: what one would have told is put into the convoy and the records, and one's own is stepped by ride.rs as a client's going
// ahead does.

use fang::host::{KEY_F, KEY_UP};
use worldlib::boatmodel::{hull, FERRY, MOTOR, ROW};
use worldlib::boats;
use worldlib::boatshown::{self, Aboard};
use worldlib::character::SIGHT_UP;
use worldlib::convoy::Rolling;
use worldlib::fleet::{Home, Ride, Stand, Standing, BOAT, GONE, ROLLS, STANDS};
use worldlib::fleetboat;
use worldlib::game::Game;
use worldlib::ride;
use worldlib::sounding::{self, Emitter};
use worldlib::survive_sounds::Once;

use super::{fx, input, rung, Report};

const QUARTER: f64 = 1.5707963267948966;

fn stand(kind: u8, how: u8, x: f64, y: f64, angle: f64) -> Stand {
    let home = Home { kind: BOAT, cx: 9000, cy: 9000, n: 0 };
    Stand { home: home, how: how, x: x.to_bits(), y: y.to_bits(), angle: angle.to_bits(), style: kind, look: 0, paint: 1, z: 0, pitch: 0, roll: 0 }
}

fn record(g: &mut Game, id: u32, s: &Stand, seats: &[u16]) {
    g.world.fleet_put(id, s);
    if let Some(led) = g.led.as_mut() {
        led.convoy.stands(id, s, seats);
    }
}

fn gone(g: &mut Game, id: u32) {
    let mut s = stand(ROW, GONE, 0.0, 0.0, 0.0);
    s.how = GONE;
    record(g, id, &s, &[0; 8]);
}

// One under way as the convoy would have it, its record too.
fn rolls(g: &mut Game, id: u32, kind: u8, x: f64, y: f64, stroke: f64, wheel: f64, seats: &[u16]) {
    record(g, id, &stand(kind, ROLLS, x, y, 0.3), seats);
    let z = g.world.water(x, y);
    if let Some(led) = g.led.as_mut() {
        led.convoy.rolling.retain(|r| r.id != id);
        led.convoy.rolling.push(Rolling { id: id, kind: BOAT, looks: [kind, 0, 1], x: x, y: y, z: z, angle: 0.3, pitch: stroke, roll: QUARTER, steer: wheel, speed: 60.0, slows: false, seats: seats.to_vec() });
    }
}

fn still(g: &mut Game) {
    if let Some(led) = g.led.as_mut() {
        led.convoy.rolling.clear();
    }
}

fn stream(g: &mut Game, at: (f64, f64)) {
    let (cx, cy) = ((at.0 / 1000.0).floor() as i32, (at.1 / 1000.0).floor() as i32);
    g.world.stream(cx, cy, 3, 0);
    for _i in 0..30 {
        if let Some(b) = g.boats.as_mut() {
            b.stream(&mut g.world, cx, cy);
        }
    }
}

fn others(g: &mut Game) {
    if let (Some(led), Some(b)) = (g.led.as_ref(), g.boats.as_mut()) {
        b.others(&g.world, &led.convoy, 1.0 / 60.0, g.seconds);
    }
}

// How many boats of `kind` there are to be seen: those that lie (the seed's still meshes and the records') and those in use.
fn count(g: &Game, kind: u8) -> usize {
    match &g.boats {
        Some(b) => b.lying().iter().filter(|x| x.kind == kind).count() + b.shown(&g.world, g.seconds).iter().filter(|a| a.moves && a.kind == kind).count(),
        None => 0,
    }
}

pub fn check(rep: &mut Report) {
    let mut g = Game::with_options(8, true, true, false);
    g.world.radius = 3;
    g.enable_shared();
    g.world.reset_fleet();
    g.world.set_fleet(true);
    let berth = match boats::survey(&g.world, (0.0, 0.0)).into_iter().find(|b| b.what == boats::AT_FERRY) {
        Some(b) => b,
        None => {
            rep.check("b.landing", false, "there is a ferry's landing", "none");
            return;
        }
    };
    let out = (-berth.spots[0].ix, -berth.spots[0].iy);
    let at = (berth.x + out.0 * 900.0, berth.y + out.1 * 900.0);
    let water = g.world.water(at.0, at.1);
    stream(&mut g, at);

    // the seed's where the seed has them, and where a record has taken one, there and not at its berth
    let ferries = count(&g, FERRY);
    let (cx, cy) = ((berth.x / 1000.0).floor() as i32, (berth.y / 1000.0).floor() as i32);
    let mut there: Vec<Standing> = Vec::new();
    let mut home: Option<Home> = None;
    for dy in -1..2 {
        for dx in -1..2 {
            g.world.fleet_in(cx + dx, cy + dy, &mut there);
            if let Some(s) = there.iter().find(|s| s.id == 0 && s.stand.home.kind == BOAT && s.stand.style == FERRY) {
                home = Some(s.stand.home);
            }
        }
    }
    let mut moved = stand(FERRY, STANDS, at.0, at.1, 0.5);
    if let Some(h) = home {
        moved.home = h;
    }
    record(&mut g, 7, &moved, &[0; 8]);
    stream(&mut g, at);
    let after = count(&g, FERRY);
    let found = g.boats.as_ref().and_then(|b| b.find(&g.world, 7, g.seconds));
    let (place, height) = found.map_or((false, -999.0), |a| ((a.x - at.0).abs() < 0.1 && (a.y - at.1).abs() < 0.1, a.pose.z - water));
    gone(&mut g, 7);
    stream(&mut g, at);
    let back = count(&g, FERRY);
    rep.check("b.lie", ferries == 1 && home.is_some() && after == 1 && place && height.abs() < 8.0 && back == 1 && g.boats.as_ref().map_or(false, |b| b.find(&g.world, 7, g.seconds).is_none()), "the seed's ferry lies at her berth, and where a record has her, once and at the water's height", &format!("{} then {} then {}, there {}, {} above the water", ferries, after, back, place, fx(height, 1)));

    // others' boats that move: once each, with their stroke and wheel
    let rows = count(&g, ROW);
    rolls(&mut g, 11, ROW, at.0, at.1, 0.4, 0.0, &[2, 3]);
    rolls(&mut g, 12, MOTOR, at.0 + 300.0, at.1, 0.0, 0.8, &[4]);
    stream(&mut g, at);
    others(&mut g);
    let row = |g: &Game, id: u32| g.boats.as_ref().and_then(|b| b.find(&g.world, id, g.seconds));
    let first = row(&g, 11).map(|a| a.moving);
    let once = g.boats.as_ref().map_or(0, |b| b.shown(&g.world, g.seconds).iter().filter(|a| a.id == 11).count());
    rolls(&mut g, 11, ROW, at.0, at.1, 1.4, 0.0, &[2, 3]);
    others(&mut g);
    let second = row(&g, 11).map(|a| a.moving);
    let swung = match (first, second) {
        (Some(a), Some(b)) => (a.sweep - b.sweep).abs() + (a.dip - b.dip).abs(),
        _ => 0.0,
    };
    let steered = row(&g, 12).map_or(0.0, |a| a.moving.steer);
    let height = row(&g, 12).map_or(-999.0, |a| a.pose.z - water);
    // (a record that already says it lies, with the convoy not yet done with it)
    record(&mut g, 12, &stand(MOTOR, STANDS, at.0 + 300.0, at.1, 0.3), &[0; 8]);
    stream(&mut g, at);
    let both = g.boats.as_ref().map_or(0, |b| b.shown(&g.world, g.seconds).iter().filter(|a| a.id == 12).count());
    still(&mut g);
    gone(&mut g, 11);
    gone(&mut g, 12);
    stream(&mut g, at);
    others(&mut g);
    let left = g.boats.as_ref().map_or(9, |b| b.shown(&g.world, g.seconds).iter().filter(|a| a.id != 0).count());
    rep.check("b.told", once == 1 && swung > 0.1 && steered.abs() > 0.1 && height.abs() < 8.0 && both == 1 && left == 0 && count(&g, ROW) == rows, "others' boats move once each with their oars and wheel, and nothing is left of them", &format!("row {} time(s), oars swung {}, wheel {}, {} above the water, lying and told {}, left {}", once, fx(swung as f64, 2), fx(steered as f64, 2), fx(height, 1), both, left));

    // everybody at his place
    rolls(&mut g, 13, MOTOR, at.0, at.1, 0.0, 0.0, &[2, 3, 4, 5]);
    rolls(&mut g, 14, FERRY, at.0, at.1 + 800.0, 0.0, 0.0, &[2; 8]);
    stream(&mut g, at);
    others(&mut g);
    let (mut seats, mut stands) = (0, 0);
    if let Some(a) = row(&g, 13) {
        for p in 1..4u8 {
            let (want, _, _) = fleetboat::place_of(MOTOR, p);
            if let Aboard::Sits(s) = boatshown::aboard(&a, p) {
                seats += ((s.seat.x as f64 - want[0] * 0.01).abs() < 0.001 && (s.seat.z as f64 - want[1] * 0.01).abs() < 0.001) as u32;
            }
        }
    }
    if let Some(a) = row(&g, 14) {
        for p in 1..8u8 {
            let (want, _, _) = fleetboat::place_of(FERRY, p);
            if let Aboard::Stands(p, _) = boatshown::aboard(&a, p) {
                let (dx, dy) = (p[0] - a.x, p[1] - a.y);
                let ahead = dx * a.angle.cos() + dy * a.angle.sin();
                let side = dy * a.angle.cos() - dx * a.angle.sin();
                stands += ((ahead - want[0]).abs() < 8.0 && (side - want[1]).abs() < 8.0 && (p[2] - a.pose.z - hull(FERRY).floor as f64).abs() < 15.0) as u32;
            }
        }
    }
    rep.check("b.seat", seats == 3 && stands == 7, "passengers sit at their places and stand at the ferry's rail", &format!("{} of 3 seated, {} of 7 at the rail", seats, stands));
    still(&mut g);
    gone(&mut g, 13);
    gone(&mut g, 14);

    // others' engines, the two nearest, and the oars of one who rows: once a stroke
    g.cam.x = at.0;
    g.cam.y = at.1;
    g.cam.alt = water + 100.0;
    for (id, far) in [(15u32, 900.0), (16, 300.0), (17, 1500.0)] {
        rolls(&mut g, id, MOTOR, at.0 + far, at.1, 0.0, 0.0, &[2]);
    }
    let mut once = Once::new();
    stream(&mut g, at);
    let mut oars = Vec::new();
    for stroke in [5.5, 6.2, 0.4, 1.2] {
        rolls(&mut g, 18, ROW, at.0, at.1 + 200.0, stroke, 0.0, &[3]);
        others(&mut g);
        once.step(&g, 1.0 / 60.0);
        oars.push(rung(&once, "oars"));
    }
    let mut out: Vec<Emitter> = Vec::new();
    sounding::sounds(&g, &mut once, 1.0 / 60.0, &mut out);
    let mut heard: Vec<u32> = out.iter().filter(|e| e.patch == "motor").map(|e| e.key & 0x00ff_ffff).collect();
    heard.sort();
    rep.check("b.hear", heard == [15, 16] && oars == [0, 0, 1, 1], "the two nearest engines of others' boats are heard, and a stroke of oars once", &format!("heard {:?}, strokes rung {:?}", heard, oars));
    still(&mut g);
    for id in 15..19 {
        gone(&mut g, id);
    }
    others(&mut g);

    // what F says by a boat, and nothing where there is none
    let mut said: Vec<String> = Vec::new();
    for (k, (kind, driver)) in [(ROW, 0u16), (MOTOR, 0), (FERRY, 0), (MOTOR, 9)].iter().enumerate() {
        let id = 20 + k as u32;
        let p = (at.0 + 1500.0 * (k as f64), at.1);
        record(&mut g, id, &stand(*kind, STANDS, p.0, p.1, 0.0), &[*driver, 0, 0, 0, 0, 0, 0, 0]);
        let beside = hull(*kind).half as f64 + 30.0;
        if let Some(led) = g.led.as_mut() {
            led.placed = true;
            led.feet.x = p.0.to_bits();
            led.feet.y = (p.1 + beside).to_bits();
            led.feet.z = (water - 20.0).to_bits();
        }
        stream(&mut g, p);
        for _i in 0..4 {
            g.update(&input(0));
        }
        said.push(g.ride_prompts().iter().map(|p| p.1).collect::<Vec<&str>>().join(","));
        gone(&mut g, id);
    }
    for _i in 0..2 {
        g.update(&input(0));
    }
    said.push(g.ride_prompts().iter().map(|p| p.1).collect::<Vec<&str>>().join(","));
    rep.check("b.prompt", said == ["Row", "Drive boat", "Take the wheel", "Get in", ""], "F says what the game for one says of each boat, and Get in of one that is driven", &format!("{:?}", said));

    // one's own at the oars: 30 steps a second, 60 pictures
    stream(&mut g, at);
    // (the stroke near its end, so that it goes round while looked at)
    let mut boat = ride::Boat::at(at.0, at.1, 0.0, ROW);
    boat.state.stroke = 5.2;
    let boat = boat.ride();
    record(&mut g, 30, &stand(ROW, ROLLS, at.0, at.1, 0.0), &[1, 0, 0, 0, 0, 0, 0, 0]);
    if let Some(led) = g.led.as_mut() {
        led.seated(0, 30, 0);
        led.ride = Some(Ride::Boat(boat));
        led.placed = true;
    }
    // (the camera starts where the chase camera will be, behind the stern, so that what is looked at is not its way there)
    g.cam.x = at.0 - 330.0;
    g.cam.y = at.1;
    g.cam.alt = water + 150.0;
    g.cam.yaw = -1.5707964;
    let (mut least, mut most, mut uneven, mut cam_uneven, mut back) = (1.0e9f64, 0.0f64, 0.0f64, 0.0f64, 0);
    let mut went: Option<(f64, f64)> = None;
    let mut last: Option<(f64, f64, f64, f64, f64)> = None;
    // (no server answers here, and led.rs keeps only so many unanswered: two seconds of them, of which some are spent)
    for frame in 0..96 {
        g.update(&input(KEY_UP));
        if let Some(d) = g.boats.as_ref().and_then(|b| b.driven) {
            let now = (d.state.x, d.state.y, g.cam.x, g.cam.y, d.state.stroke);
            if let Some(was) = last {
                let step = ((now.0 - was.0) * (now.0 - was.0) + (now.1 - was.1) * (now.1 - was.1)).sqrt();
                let cam = ((now.2 - was.2) * (now.2 - was.2) + (now.3 - was.3) * (now.3 - was.3)).sqrt();
                let turned = now.4 - was.4;
                back += (turned < 0.0 && turned > -6.0) as u32;
                // (after it has got under way and the camera has settled)
                if frame > 40 {
                    least = least.min(step);
                    most = most.max(step);
                    if let Some((a, b)) = went {
                        uneven = uneven.max((step - a).abs());
                        cam_uneven = cam_uneven.max((cam - b).abs());
                    }
                    went = Some((step, cam));
                }
            }
            last = Some(now);
        }
    }
    rep.check("b.even", least > 0.3 && uneven < 0.15 && cam_uneven < 0.15 && back == 0, "one's own goes evenly at 60 pictures a second from 30 steps, and so does the camera", &format!("{} to {} a picture, from one to the next at most {} (the camera {}), oars back {} times", fx(least, 2), fx(most, 2), fx(uneven, 3), fx(cam_uneven, 3), back));
    let d = g.boats.as_ref().and_then(|b| b.driven);
    let behind = d.map_or(0.0, |d| ((g.cam.x - d.state.x) * (g.cam.x - d.state.x) + (g.cam.y - d.state.y) * (g.cam.y - d.state.y)).sqrt());
    // (the line is where it has been, and two points at where it is: more than those, or there is no wake behind it)
    let wake = g.boats.as_ref().map_or(0, |b| {
        let mut line = Vec::new();
        b.wake_line(0.0, 0.0, &mut line);
        line.len()
    });
    let mine = count(&g, ROW) - rows;
    rep.check("b.own", g.boating() && g.ch.seated() && behind > 80.0 && behind < 600.0 && wake > 2 && mine == 1, "one sits in it, the camera behind it and its wake drawn, and it is drawn once", &format!("boating {}, seated {}, camera {} behind, wake of {} points, {} more rowing boat(s)", g.boating(), g.ch.seated(), fx(behind, 0), wake, mine));
    for _i in 0..30 {
        let mut i = input(0);
        i.dy = -120;
        g.update(&i);
    }
    rep.check("b.up", g.boating() && (g.cam.pitch - SIGHT_UP).abs() < 0.001 && g.cam.alt > water, "in it one looks up as far as on foot, the camera over the water", &format!("{}, {} over it", fx(g.cam.pitch as f64, 2), fx(g.cam.alt - water, 0)));

    // out of it: nothing of one's own is left
    if let Some(led) = g.led.as_mut() {
        led.seated(0, 0, 0);
        // (and the server's word of where the figure is)
        led.placed = true;
    }
    gone(&mut g, 30);
    for _i in 0..3 {
        g.update(&input(KEY_F));
    }
    let off = !g.boating() && g.boats.as_ref().map_or(false, |b| b.driven.is_none());
    rep.check("b.off", off, "out of it, one is in no boat", &format!("boating {}", g.boating()));

    // a passenger at the ferry's rail stands there and may take the wheel
    rolls(&mut g, 40, FERRY, at.0, at.1, 0.0, 0.0, &[0, 1, 0, 0, 0, 0, 0, 0]);
    if let Some(led) = g.led.as_mut() {
        led.seated(0, 40, 1);
        led.placed = true;
    }
    for _i in 0..5 {
        g.update(&input(0));
    }
    let (want, _, _) = fleetboat::place_of(FERRY, 1);
    let (dx, dy) = (g.ch.x - at.0, g.ch.y - at.1);
    let ahead = dx * 0.3f64.cos() + dy * 0.3f64.sin();
    let side = dy * 0.3f64.cos() - dx * 0.3f64.sin();
    let prompts: Vec<&str> = g.ride_prompts().iter().map(|p| p.1).collect();
    rep.check("b.rail", g.boating() && !g.ch.seated() && (ahead - want[0]).abs() < 8.0 && (side - want[1]).abs() < 8.0 && prompts.contains(&"Take the wheel") && prompts.contains(&"Get out"), "a passenger stands at the ferry's rail, and may take the wheel", &format!("at {} {}, prompts {:?}", fx(ahead, 0), fx(side, 0), prompts));
    still(&mut g);
    if let Some(led) = g.led.as_mut() {
        led.seated(0, 0, 0);
    }
    gone(&mut g, 40);
}
