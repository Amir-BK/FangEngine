// Boats and the ferry on the server, for tools/check-together.sh (docs/design/vehicles.md, V4d). Like the drivers of wheels.rs, whose players
// these are, nobody here goes ahead of the server: they send what is pressed and take what the server says. Before the check the players are
// put beside a rowing boat and a motor boat, and on the ferry's deck (`carry`). What the server says of the bits of a ride is held against what
// the same code gives here, stepped with the inputs that the server says are in them.

use worldlib::boatmodel::{hull, FERRY, MOTOR, ROW};
use worldlib::boats::{self, hull_point};
use worldlib::character::SWIM_IN;
use worldlib::chunk::WATER_Y;
use worldlib::fleet::{self, Home, BOAT, ROLLS, STANDS};
use worldlib::fleetboat;
use worldlib::obstacle::Obstacle;
use worldlib::world::World;
use wire_rs::ask::Ask;

use crate::ladder::{end, players, put_in};
use crate::wheels::{homes, inside, line_of, settle_round, told_line, Gang, Replay};
use crate::Check;

const METRE: f64 = 1.0 / 0.03; // game units
// The players.
const ROWER: usize = 0;
const STERN: usize = 1;
const DRIVER: usize = 2; // of the motor boat
const WITH: usize = 3;
const HELM: usize = 4; // of the ferry
const RAIL: usize = 5;
const DECK: usize = 6; // stays on the ferry's deck as she leaves
const IDLE: usize = 7; // and so does one who sends nothing
const WATCH: usize = 8; // looks on, from the ferry's landing

// ---- before a check

// The ferry and, of the boats of each other kind, the nearest to her that somebody can walk up to: its home, and where one stands to get in.
fn berths(world: &mut World) -> Option<[(Home, [f64; 3]); 3]> {
    // (where she lies, by the one deck there is in a world where nobody has touched a boat)
    let (fx, fy) = world.rafts.first().map(|r| (r.x, r.y))?;
    let at = [(fx / 1000.0).floor() as i32, (fy / 1000.0).floor() as i32];
    let mut all: Vec<(f64, Home, boats::Boat)> = Vec::new();
    for dy in -60..=60 {
        for dx in -60..=60 {
            let (cx, cy) = (at[0] + dx, at[1] + dy);
            for (n, b) in fleetboat::boats_in(world, cx, cy).into_iter().enumerate() {
                let far = (b.x - fx).hypot(b.y - fy);
                all.push((far, Home { kind: BOAT, cx: cx, cy: cy, n: n as u16 }, b));
            }
        }
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut near: Vec<Obstacle> = Vec::new();
    let mut found = Vec::new();
    for kind in [ROW, MOTOR, FERRY] {
        for (far, home, b) in all.iter().filter(|a| a.2.kind == kind) {
            settle_round(world, (b.x, b.y), 2);
            let stand = match fleet::seeded(world, home) {
                Some(s) => s,
                None => continue,
            };
            let ride = fleet::starts(world, &stand);
            let spot = match fleet::beside(world, &ride, 0, true, &mut near) {
                Some(s) => s,
                None => continue,
            };
            if spot.state & worldlib::walker::SWIMS != 0 || !fleet::reaches(world, &spot, &stand, &mut near) {
                continue;
            }
            println!("     a boat of kind {} {:.0} m from the ferry", kind, far / 30.0);
            found.push((*home, spot.place()));
            break;
        }
    }
    if found.len() == 3 { Some([found[0], found[1], found[2]]) } else { None }
}

// The height of the deck of a ferry that lies, and a place on it: so far ahead of her middle and to starboard.
fn on_deck(world: &mut World, home: &Home, ahead: f64, aside: f64) -> Option<(f64, f64, f64)> {
    let b = fleetboat::boats_in(world, home.cx, home.cy).into_iter().nth(home.n as usize)?;
    settle_round(world, (b.x, b.y), 2);
    let p = hull_point(b.x, b.y, b.angle, ahead, aside);
    Some((p.0, p.1, boats::level_at(world, FERRY, b.x, b.y, b.angle) + hull(FERRY).floor as f64))
}

fn carry(mut world: World, save: &str, kept: &str) {
    let mut check = Check::new();
    match berths(&mut world) {
        Some([row, motor, ferry]) => {
            let mut spots: Vec<(f64, f64, f64)> = Vec::new();
            for (at, n) in [(row.1, 2), (motor.1, 2)] {
                for _ in 0..n {
                    spots.push((at[0], at[1], at[2]));
                }
            }
            for (ahead, aside) in [(100.0, 0.0), (150.0, 0.0), (-100.0, 40.0), (-150.0, 40.0)] {
                spots.push(on_deck(&mut world, &ferry.0, ahead, aside).unwrap());
            }
            spots.push((ferry.1[0], ferry.1[1], ferry.1[2]));
            let moved = put_in(save, kept, &spots);
            std::fs::write(format!("{}.homes", kept), format!("{}{}{}", line_of(&row.0), line_of(&motor.0), line_of(&ferry.0))).unwrap();
            check.line(moved == players(kept).len(), &format!("{} players are put beside a rowing boat and a motor boat, on the ferry's deck and at her landing", moved));
        }
        None => check.line(false, "a rowing boat and a motor boat that one can walk up to, and the ferry"),
    }
    end(&check);
}

// ---- what is asked of a player

fn own(g: &Gang, k: usize) -> [f64; 3] {
    g.all[k].own.unwrap_or([0.0; 3])
}

fn flat(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

// How deep the water is where `k` is, and how far under its still surface his feet are.
fn water(world: &mut World, g: &Gang, k: usize) -> (f64, f64) {
    let o = own(g, k);
    settle_round(world, (o[0], o[1]), 1);
    (world.water_over(o[0], o[1]), world.water(o[0], o[1]) - o[2])
}

// Is `k` in water deeper than one stands in, and low in it?
fn swims(world: &mut World, g: &Gang, k: usize) -> bool {
    let (deep, under) = water(world, g, k);
    deep > SWIM_IN && under > 20.0
}

fn seats(g: &Gang, k: usize, id: u32) -> Vec<u16> {
    g.all[k].stands.get(&id).map_or(Vec::new(), |t| t.seats.clone())
}

fn how(g: &Gang, k: usize, id: u32) -> u8 {
    g.all[k].stands.get(&id).map_or(0, |t| t.how)
}

fn empty(g: &Gang, k: usize, id: u32) -> bool {
    seats(g, k, id).iter().all(|&s| s == 0)
}

// Into the record `id`, at the first free place.
fn climbs_in(g: &mut Gang, k: usize, id: u32) -> bool {
    g.board(k, Home { kind: 0, cx: 0, cy: 0, n: 0 }, id)
}

// Frames go by, and what `replay`'s player is told of his ride is held against what this program makes of it.
fn holds(g: &mut Gang, world: &mut World, replay: &mut Replay, seconds: f64) {
    let end = g.now() + seconds;
    while g.now() < end {
        g.frame();
        let k = replay.k;
        replay.take(world, &g.all[k]);
    }
}

// The same while the one at the wheel presses so.
fn drives(g: &mut Gang, world: &mut World, replay: &mut Replay, ahead: u8, aside: u8, seconds: f64) {
    g.all[replay.k].keys = (ahead, aside, 0, 0);
    holds(g, world, replay, seconds);
    g.all[replay.k].keys = (128, 128, 0, 0);
}

// Out to where the water is deeper than one stands in: astern, from the beach. How far it is from where it started, metres.
fn to_sea(g: &mut Gang, world: &mut World, replay: &mut Replay, most: f64) -> f64 {
    let k = replay.k;
    let from = own(g, k);
    let limit = g.now() + most;
    while g.now() < limit && !(water(world, g, k).0 > 2.0 * SWIM_IN && flat(own(g, k), from) > 8.0 * METRE) {
        drives(g, world, replay, 0, 128, 0.5);
    }
    flat(own(g, k), from) / METRE
}

// The one at the wheel presses against the way she makes until she is slow enough to get off.
fn stops(g: &mut Gang, world: &mut World, replay: &mut Replay) -> bool {
    let k = replay.k;
    let limit = g.now() + 60.0;
    while g.now() < limit {
        let speed = match g.all[k].ride {
            Some(r) => (fleet::rolls(&r).speed as f64 - 32768.0) / 8.0,
            None => return false,
        };
        if speed.abs() < 30.0 {
            return true;
        }
        drives(g, world, replay, if speed > 0.0 { 0 } else { 255 }, 128, 0.25);
    }
    false
}

// ---- the check

// The ferry: the first aboard takes her deck with him, she crosses, and the last one off stands on her deck again.
fn ferry(g: &mut Gang, world: &mut World, check: &mut Check, home: Home) {
    let deck = own(g, HELM)[2];
    g.run(1.0);
    let still = [DECK, IDLE, HELM, RAIL].iter().all(|&k| (own(g, k)[2] - deck).abs() < 8.0);
    check.line(still && deck > WATER_Y + 25.0, &format!("four stand on the deck of the ferry that lies, {:.0} units over the sea, also one who sends nothing", deck - WATER_Y));
    let first = g.board(HELM, home, 0);
    let id = g.all[HELM].id;
    check.line(first && g.all[HELM].place == 0, "one gets to her wheel");
    g.run(2.0);
    let fell = [DECK, IDLE, RAIL].map(|k| deck - own(g, k)[2]);
    check.line(fell.iter().all(|&d| d > 25.0), &format!("her deck is gone with that: the three who stood on it are in the water, also the one who sends nothing ({:.0}, {:.0}, {:.0} units lower)", fell[0], fell[1], fell[2]));
    // he gets out again before she has moved: she lies over those who swim where she is
    let out = g.leave(HELM);
    let lies = g.until(10.0, move |g| how(g, WATCH, id) == STANDS && empty(g, WATCH, id));
    g.run(1.0);
    let stands = g.all[WATCH].stands.clone();
    let clear = [DECK, IDLE, RAIL].map(|k| !inside(world, &stands, own(g, k)));
    let up = [DECK, IDLE, RAIL].map(|k| own(g, k)[2] - WATER_Y);
    let aboard = [DECK, IDLE, RAIL].map(|k| (own(g, k)[2] - deck).abs() < 8.0);
    check.line(out && lies && clear == [true; 3] && aboard == [true; 3], &format!("he gets out before she moves: she lies again over the three who swim there, and they are on her deck, not in her hull ({:?}; {:.0}, {:.0}, {:.0} units over the sea)", clear, up[0], up[1], up[2]));
    let again = climbs_in(g, HELM, id);
    g.run(2.0);
    check.line(again && g.all[HELM].place == 0 && deck - own(g, RAIL)[2] > 25.0, "and gets to her wheel again, and they are in the water again");
    let second = climbs_in(g, RAIL, id);
    check.line(second && g.all[RAIL].place == 1 && (own(g, RAIL)[2] - deck).abs() < 8.0, "one of them climbs aboard from the water, and stands at her rail");
    let mut replay = Replay::new(g, HELM, id);
    let from = own(g, HELM);
    drives(g, world, &mut replay, 0, 128, 10.0);
    drives(g, world, &mut replay, 0, 200, 4.0);
    let went = flat(own(g, HELM), from) / METRE;
    let told = seats(g, WATCH, id);
    let rolls = g.all[WATCH].rolls.get(&id).is_some();
    check.line(went > 5.0 && told.len() == 8 && told[0] == g.all[HELM].who && told[1] == g.all[RAIL].who && rolls, &format!("her crossing has begun, {:.0} m: the one who looks on is told who is aboard, and where she is", went));
    let at_rail = flat(own(g, RAIL), own(g, HELM));
    check.line(at_rail > 100.0 && at_rail < 500.0, &format!("who stands at the rail goes with her, {:.0} units from the wheel", at_rail));
    let slow = stops(g, world, &mut replay);
    let out = g.leave(RAIL);
    g.run(1.0);
    let off = water(world, g, RAIL);
    check.line(slow && out && g.all[RAIL].id == 0 && how(g, WATCH, id) == ROLLS && (deck - own(g, RAIL)[2]) > 20.0, &format!("she is stopped, and the one at the rail gets off while the other stays aboard: he is not on a deck ({:.0} units of water)", off.0));
    let speed = g.all[HELM].ride.map_or(1.0e9, |r| (fleet::rolls(&r).speed as f64 - 32768.0).abs() / 8.0);
    replay.says(check, "the ferry", 100);
    let out = g.leave(HELM);
    g.run(2.0);
    let on = own(g, HELM);
    check.line(out && speed < 90.0 && (on[2] - deck).abs() < 8.0 && !swims(world, g, HELM), &format!("the last one off stands on her deck, {:.0} units over the sea", on[2] - WATER_Y));
    check.line(how(g, WATCH, id) == STANDS && empty(g, WATCH, id), "and everybody is told that she lies there, with nobody aboard");
}

// The rowing boat, with two: out into deep water, one over the side and back in, and both get off there.
fn rowing(g: &mut Gang, world: &mut World, check: &mut Check, home: Home) {
    let both = g.board(ROWER, home, 0) && g.board(STERN, home, 0);
    let id = g.all[ROWER].id;
    check.line(both && g.all[ROWER].place == 0 && g.all[STERN].place == 1 && g.all[STERN].id == id, "two get into a rowing boat, the first at the oars");
    let mut replay = Replay::new(g, ROWER, id);
    let went = to_sea(g, world, &mut replay, 60.0);
    let deep = water(world, g, ROWER).0;
    check.line(went > 8.0 && deep > SWIM_IN, &format!("the rower takes it out, {:.0} m, to {:.0} units of water", went, deep));
    check.line(seats(g, WATCH, id).len() == 2 && g.all[WATCH].rolls.get(&id).is_some(), "others are told who sits in it and where it rolls");
    let slow = stops(g, world, &mut replay);
    let out = g.leave(STERN);
    g.run(2.0);
    check.line(slow && out && g.all[STERN].id == 0 && swims(world, g, STERN), "the other gets out of it there, and swims");
    let again = climbs_in(g, STERN, id);
    check.line(again && g.all[STERN].place == 1, "and climbs back in from the water");
    drives(g, world, &mut replay, 255, 128, 3.0);
    let slow = stops(g, world, &mut replay);
    replay.says(check, "the rowing boat", 100);
    let out = g.leave(STERN) && g.leave(ROWER);
    let lies = g.until(30.0, move |g| how(g, WATCH, id) == STANDS && empty(g, WATCH, id));
    g.run(1.0);
    let wet = swims(world, g, ROWER) && swims(world, g, STERN);
    check.line(slow && out && lies && wet, "both get out: they swim, and the boat lies there with a record");
    let stands = g.all[ROWER].stands.clone();
    let clear = [ROWER, STERN].iter().all(|&k| !inside(world, &stands, own(g, k)));
    check.line(clear, "and neither of them is in her hull");
}

// The motor boat: the pilot's line breaks for a while, and then for longer than he keeps the wheel.
fn motor(g: &mut Gang, world: &mut World, check: &mut Check, url: &str, home: Home) {
    let both = g.board(DRIVER, home, 0) && g.board(WITH, home, 0);
    let id = g.all[DRIVER].id;
    check.line(both && g.all[DRIVER].place == 0 && g.all[WITH].place == 1, "two get into a motor boat, the first at the wheel");
    let mut replay = Replay::new(g, DRIVER, id);
    let went = to_sea(g, world, &mut replay, 30.0);
    drives(g, world, &mut replay, 0, 220, 2.0);
    drives(g, world, &mut replay, 255, 128, 3.0);
    check.line(went > 8.0 && water(world, g, WITH).0 > 0.0, &format!("its driver takes it out, {:.0} m astern and then ahead, with a passenger", went));
    // (let go of everything before the line breaks: what did not reach the server is then the same as nobody there)
    drives(g, world, &mut replay, 255, 128, 1.0);
    holds(g, world, &mut replay, 0.3);
    replay.breaks(g);
    let at = own(g, WITH);
    g.run(4.0);
    g.all[DRIVER].keys = (128, 128, 0, 0);
    g.come_back(DRIVER, url);
    let back = g.until(10.0, move |g| g.all[DRIVER].id == id && g.all[DRIVER].place == 0);
    let still = replay.over_a_gap(world, g);
    let glided = flat(own(g, WITH), at) / METRE;
    check.line(back && still.map_or(false, |n| n > 60) && glided > 3.0, &format!("his line breaks for 4 s: he comes back at the wheel, and she has glided on as with nobody there, {} steps and {:.0} m", still.map_or(-1, |n| n as i32), glided));
    holds(g, world, &mut replay, 2.0);
    replay.says(check, "the motor boat", 60);
    // his page is not shown for 4 s: the line is there, and no input comes. (Nothing moves in the first second of it.)
    drives(g, world, &mut replay, 255, 128, 1.0);
    holds(g, world, &mut replay, 0.3);
    g.all[DRIVER].away = true;
    holds(g, world, &mut replay, 0.5);
    let at = own(g, WITH);
    g.run(3.5);
    replay.seen = g.all[DRIVER].ridden.len();
    let still = replay.over_a_gap(world, g);
    let glided = flat(own(g, WITH), at) / METRE;
    g.all[DRIVER].away = false;
    check.line(g.all[DRIVER].id == id && still.map_or(false, |n| n > 60) && glided > 1.0, &format!("he sends nothing for 4 s with his line open: he keeps the wheel, and she glides on, {} steps and {:.0} m", still.map_or(-1, |n| n as i32), glided));
    // (some more such steps go by before his inputs come: taken up anew)
    g.run(0.5);
    replay.body = None;
    holds(g, world, &mut replay, 2.0);
    let who = [g.all[DRIVER].who, g.all[WITH].who];
    g.drop_line(DRIVER);
    let free = g.until(25.0, move |g| seats(g, WATCH, id).first() == Some(&0) && seats(g, WATCH, id).get(1) == Some(&who[1]));
    check.line(free && how(g, WATCH, id) == ROLLS, "it breaks for longer: after 15 s the wheel is free, and the passenger still sits");
    g.all[WITH].say(Ask::Board { kind: 0, area_x: 0, area_y: 0, n: 0, id: id, place: 0 });
    let over = g.until(5.0, |g| g.all[WITH].place == 0 && g.all[WITH].id != 0);
    check.line(over, "he moves over to it");
    let mut own_of = Replay::new(g, WITH, id);
    drives(g, world, &mut own_of, 255, 128, 3.0);
    let slow = stops(g, world, &mut own_of);
    own_of.says(check, "who took the wheel", 30);
    g.come_back(DRIVER, url);
    let there = g.until(10.0, |g| g.all[DRIVER].who != 0 && g.all[DRIVER].own.is_some());
    g.run(1.0);
    check.line(there && g.all[DRIVER].id == 0 && swims(world, g, DRIVER), "who comes back after 20 s is in the water where he was put out, swimming");
    let out = g.leave(WITH);
    let lies = g.until(30.0, move |g| how(g, WATCH, id) == STANDS && empty(g, WATCH, id));
    g.run(1.0);
    // (where that is, the water may be shallow enough to stand in)
    let wet = water(world, g, WITH);
    check.line(slow && out && lies && (wet.0 <= SWIM_IN || swims(world, g, WITH)) && wet.1 < SWIM_IN + 1.0, &format!("the other gets out, and the motor boat lies there with a record: he is in {:.0} units of water, and {:.0} under it", wet.0, wet.1));
    let stands = g.all[WITH].stands.clone();
    check.line(!inside(world, &stands, own(g, WITH)), "and he is not in her hull");
}

fn run(mut world: World, stamp: u32, url: &str, word: &str, kept: &str) {
    let mut check = Check::new();
    let homes = homes(kept);
    let mut g = Gang::new(url, word, stamp, kept);
    check.line(g.arrive(0), "nine come: by a rowing boat, by a motor boat, on the ferry and at her landing");
    // (one sends nothing from here on)
    g.all[IDLE].away = true;
    g.run(1.0);
    ferry(&mut g, &mut world, &mut check, homes[2]);
    rowing(&mut g, &mut world, &mut check, homes[0]);
    motor(&mut g, &mut world, &mut check, url, homes[1]);
    end(&check);
}

// ---- tools/check-saves.sh

// One rows out and leaves the boat there, one stays at the motor boat's wheel on the open water, one at the ferry's. What the server holds goes
// into `out`, and the lines stay open: the server is killed with them.
fn keep(mut world: World, stamp: u32, url: &str, word: &str, kept: &str, out: &str) {
    let mut check = Check::new();
    let homes = homes(kept);
    let mut g = Gang::new(url, word, stamp, kept);
    check.line(g.arrive(0), "nine come: by a rowing boat, by a motor boat, on the ferry and at her landing");
    g.run(1.0);
    let up = g.board(ROWER, homes[0], 0);
    let row = g.all[ROWER].id;
    let mut replay = Replay::new(&g, ROWER, row);
    let went = to_sea(&mut g, &mut world, &mut replay, 60.0);
    let slow = stops(&mut g, &mut world, &mut replay);
    let left = g.leave(ROWER) && g.until(30.0, move |g| how(g, WATCH, row) == STANDS && empty(g, WATCH, row));
    check.line(up && slow && left && went > 8.0 && swims(&mut world, &g, ROWER), &format!("one rows out, {:.0} m, and leaves the boat there", went));
    let up = g.board(DRIVER, homes[1], 0);
    let motor = g.all[DRIVER].id;
    let mut replay = Replay::new(&g, DRIVER, motor);
    let went = to_sea(&mut g, &mut world, &mut replay, 30.0);
    let slow = stops(&mut g, &mut world, &mut replay);
    check.line(up && slow && went > 8.0, &format!("another takes the motor boat out, {:.0} m, and stays at her wheel", went));
    let up = g.board(HELM, homes[2], 0);
    let big = g.all[HELM].id;
    let mut replay = Replay::new(&g, HELM, big);
    drives(&mut g, &mut world, &mut replay, 0, 128, 10.0);
    let slow = stops(&mut g, &mut world, &mut replay);
    check.line(up && slow, "a third takes the ferry off her landing, and stays at her wheel");
    g.run(2.0);
    let mut text = String::new();
    if let Some(t) = g.all[WATCH].stands.get(&row) {
        text.push_str(&told_line(row, t, t.how, t.at));
    }
    // (of the two that are aboard: where they are when the server is killed)
    for k in [ROWER, DRIVER, HELM] {
        let o = own(&g, k);
        text.push_str(&format!("{} {} {} {}\n", k, o[0], o[1], o[2]));
    }
    for (k, id) in [(DRIVER, motor), (HELM, big)] {
        if let Some(r) = g.all[k].ride {
            let v = fleet::rolls(&r);
            let at = |v: u32| ((v as f64) - 2147483648.0) / 256.0;
            text.push_str(&format!("boat {} {} {}\n", id, at(v.x), at(v.y)));
        }
    }
    check.line(text.lines().count() == 6, "what the server holds is written down");
    std::fs::write(out, text).unwrap();
    println!("READY");
    g.run(90.0);
    end(&check);
}

// The server has been started again: the three boats are where they were, nobody is in them, and nobody is under water or inside one.
fn back(mut world: World, stamp: u32, url: &str, word: &str, kept: &str, out: &str) {
    let mut check = Check::new();
    let was = std::fs::read_to_string(out).unwrap();
    let mut g = Gang::new(url, word, stamp, kept);
    // (walking would set him right all the same: it is the server that is to have done it)
    g.mute = true;
    let there = g.arrive(3);
    g.run(3.0);
    let stands = g.all[WATCH].stands.clone();
    let all = stands.values().all(|t| t.home.kind == BOAT && t.how == STANDS && t.seats.iter().all(|&s| s == 0));
    check.line(there && all && stands.len() == 3, &format!("three boats are there, lying, with nobody in them: {} records", stands.len()));
    let mut wheres: Vec<[f64; 3]> = Vec::new();
    for l in was.lines() {
        let w: Vec<&str> = l.split(' ').collect();
        if w.len() == 12 {
            let id: u32 = w[0].parse().unwrap();
            let same = stands.get(&id).map_or(false, |t| told_line(id, t, t.how, t.at).trim_end() == l);
            check.line(same, "the rowing boat lies where it was left, on the open water");
        } else if w[0] == "boat" {
            let id: u32 = w[1].parse().unwrap();
            let far = stands.get(&id).map_or(1.0e9, |t| (f64::from_bits(t.at[0]) - w[2].parse::<f64>().unwrap()).hypot(f64::from_bits(t.at[1]) - w[3].parse::<f64>().unwrap()) / METRE);
            // (with somebody at the wheel she never lies still: she goes on slowly until the server is killed)
            check.line(far < 15.0, &format!("the boat that one was aboard lies where she was, {:.1} m off", far));
        } else {
            wheres.push([w[1].parse().unwrap(), w[2].parse().unwrap(), w[3].parse().unwrap()]);
        }
    }
    let swam = wheres[0];
    check.line(flat(own(&g, ROWER), swam) < 3.0 * METRE && swims(&mut world, &g, ROWER), "who swam there swims there");
    let by = flat(own(&g, DRIVER), wheres[1]) / METRE;
    let (deep, under) = water(&mut world, &g, DRIVER);
    check.line(by < 6.0 && under < 50.0 && !inside(&mut world, &stands, own(&g, DRIVER)), &format!("who was saved at the motor boat's wheel is beside her, {:.1} m, in {:.0} units of water and {:.0} under it, and not in her", by, deep, under));
    let on = own(&g, HELM);
    check.line(on[2] > WATER_Y + 25.0 && flat(on, wheres[2]) < 25.0 * METRE && !inside(&mut world, &stands, on), &format!("who was saved at the ferry's wheel stands on her deck, {:.0} units over the sea", on[2] - WATER_Y));
    end(&check);
}

pub fn part(world: World, stamp: u32, args: &[String]) {
    let a = |n: usize| args[n].as_str();
    match a(0) {
        "carry" => carry(world, a(1), a(2)),
        "run" => run(world, stamp, a(1), a(2), a(3)),
        "keep" => keep(world, stamp, a(1), a(2), a(3), a(4)),
        "back" => back(world, stamp, a(1), a(2), a(3), a(4)),
        _ => {
            println!("no such part of netwalk crews: {}", a(0));
            std::process::exit(2);
        }
    }
}
