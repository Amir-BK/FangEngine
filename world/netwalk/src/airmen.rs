// Aircraft and jumps on the server, for tools/check-together.sh (docs/design/vehicles.md, V4c). Like the drivers of wheels.rs, whose players
// these are, nobody here goes ahead of the server: they send what is pressed and take what the server says. Before the check the players are
// put beside an An-2 at the end of a runway and beside a helicopter on its spot (`carry`). What the server says of the bits of a ride, of an
// aircraft or of one in the air, is held against what the same code gives here, stepped with the inputs that the server says are in them.

use worldlib::fleetair;
use worldlib::fleet::{self, Home, Ride, Stand, DIVER, HELICOPTER, PLANE, STANDS, WRECK};
use worldlib::ride::{DiveRide, BRAKE, LESS, MORE, OPEN};
use worldlib::obstacle::Obstacle;
use worldlib::walker::{self, Press, STEPS};
use worldlib::world::World;

use crate::ladder::{end, players, put_in};
use crate::wheels::{homes, line_of, record, settle_round, told_line, write_records, Gang, Said, Wheel};
use crate::Check;

const METRE: f64 = 1.0 / 0.03; // game units
const AN2: u32 = 1; // the record that `carry` writes
// The players.
const PILOT: usize = 0; // of the An-2: at the end he leaves the parachute to the device
const SECOND: usize = 1; // jumps from it and pulls
const STAYS: usize = 2; // stands where they took off
const FLIER: usize = 3; // of the helicopter
const WITH: usize = 4;
const RIDER: usize = 5; // sits in the helicopter to its end
const LOW: usize = 6; // jumps from the An-2 too low
const HIGH: usize = 7; // jumps from the helicopter and loses its line on the way down

// ---- before the check

fn carry(mut world: World, save: &str, kept: &str) {
    let mut check = Check::new();
    let land = walker::landing(&world);
    let _ = world.airfield_near(land.0, land.1);
    let mut fields: Vec<_> = world.cache.air.fixed.iter().filter(|a| a.ok).cloned().collect();
    fields.sort_by(|a, b| (a.cx - land.0).hypot(a.cy - land.1).total_cmp(&(b.cx - land.0).hypot(b.cy - land.1)));
    let mut near: Vec<Obstacle> = Vec::new();
    let mut done = false;
    for af in fields.iter() {
        let mut found: Vec<(Home, Stand)> = Vec::new();
        for (kind, rotor) in [(PLANE, false), (HELICOPTER, true)] {
            let p = worldlib::flight::spot(af, rotor);
            settle_round(&mut world, p, 2);
            let home = Home { kind: kind, cx: (p.0 / 1000.0).floor() as i32, cy: (p.1 / 1000.0).floor() as i32, n: 0 };
            if let Some(s) = fleet::seeded(&mut world, &home) {
                found.push((home, s));
            }
        }
        if found.len() != 2 {
            continue;
        }
        let (plane, mut stand) = found[0];
        let (heli, on) = found[1];
        // (from its spot the An-2 runs into what stands there; the far end of the runway is far from both spots, so that one who stays
        // there does not keep a wreck from going)
        let at = af.world(-af.end * 9200.0, 0.0);
        stand.x = at.0.to_bits();
        stand.y = at.1.to_bits();
        stand.angle = (af.end * af.dy).atan2(af.end * af.dx).to_bits();
        settle_round(&mut world, at, 2);
        let ride = fleet::starts(&world, &stand);
        let beside = fleet::beside(&world, &ride, 0, true, &mut near);
        settle_round(&mut world, (f64::from_bits(on.x), f64::from_bits(on.y)), 2);
        let other = fleet::starts(&world, &on);
        let other = fleet::beside(&world, &other, 0, true, &mut near);
        let (door, hatch) = match (beside, other) {
            (Some(a), Some(b)) => (a.place(), b.place()),
            _ => continue,
        };
        // the one who stays is three metres farther from it
        let (dx, dy) = (door[0] - at.0, door[1] - at.1);
        let out = 3.0 * METRE / dx.hypot(dy).max(1.0);
        let third = [door[0] + dx * out, door[1] + dy * out, door[2]];
        // (the wreck of a helicopter goes only when nobody is near its spot)
        if (third[0] - hatch[0]).hypot(third[1] - hatch[1]) < 220.0 * METRE {
            continue;
        }
        let spots: Vec<(f64, f64, f64)> = [door, door, third, hatch, hatch, hatch, door, hatch].iter().map(|p| (p[0], p[1], p[2])).collect();
        let moved = put_in(save, kept, &spots);
        std::fs::write(format!("{}.homes", kept), format!("{}{}", line_of(&plane), line_of(&heli))).unwrap();
        let mut records = Vec::new();
        record(&mut records, AN2, &(plane, stand, ride.bytes()), [(at.0 / 1000.0).floor() as i32, (at.1 / 1000.0).floor() as i32], 0);
        let written = write_records(save, 1, &records);
        check.line(written && moved == players(kept).len(), &format!("an An-2 is written into the save at the end of a runway, and {} players put beside it and beside a helicopter", moved));
        done = true;
        break;
    }
    if !done {
        check.line(false, "an airfield with an An-2 and a helicopter");
    }
    end(&check);
}

// ---- tools/check-online-vehicles.mjs

// The first four players beside an An-2 at the end of a runway, as rides-carry puts them beside a car: the first farther out on the pilot's
// side, from where he walks up to it, the second at the other front door.
pub fn by_the_plane(mut world: World, save: &str, kept: &str) {
    let mut check = Check::new();
    let land = walker::landing(&world);
    let _ = world.airfield_near(land.0, land.1);
    let mut fields: Vec<_> = world.cache.air.fixed.iter().filter(|a| a.ok).cloned().collect();
    fields.sort_by(|a, b| (a.cx - land.0).hypot(a.cy - land.1).total_cmp(&(b.cx - land.0).hypot(b.cy - land.1)));
    let mut near: Vec<Obstacle> = Vec::new();
    let mut moved = 0;
    for af in fields.iter() {
        let p = worldlib::flight::spot(af, false);
        settle_round(&mut world, p, 2);
        let home = Home { kind: PLANE, cx: (p.0 / 1000.0).floor() as i32, cy: (p.1 / 1000.0).floor() as i32, n: 0 };
        let mut stand = match fleet::seeded(&mut world, &home) {
            Some(s) => s,
            None => continue,
        };
        let at = af.world(-af.end * 9200.0, 0.0);
        stand.x = at.0.to_bits();
        stand.y = at.1.to_bits();
        stand.angle = (af.end * af.dy).atan2(af.end * af.dx).to_bits();
        settle_round(&mut world, at, 2);
        let ride = fleet::starts(&world, &stand);
        let doors = (fleet::beside(&world, &ride, 0, true, &mut near), fleet::beside(&world, &ride, 1, true, &mut near));
        let (door, other) = match doors {
            (Some(a), Some(b)) => (a.place(), b.place()),
            _ => continue,
        };
        let farther = |p: [f64; 3], metres: f64| {
            let (dx, dy) = (p[0] - at.0, p[1] - at.1);
            let out = metres * METRE / dx.hypot(dy).max(1.0);
            (p[0] + dx * out, p[1] + dy * out, p[2])
        };
        moved = put_in(save, kept, &[farther(door, 3.0), farther(other, 0.0), farther(door, 6.0), farther(other, 6.0)]);
        let mut records = Vec::new();
        record(&mut records, AN2, &(home, stand, ride.bytes()), [(at.0 / 1000.0).floor() as i32, (at.1 / 1000.0).floor() as i32], 0);
        if write_records(save, 1, &records) {
            println!("     a plane at {:.0} {:.0}", at.0, at.1);
        }
        break;
    }
    check.line(moved == 4, &format!("{} of them are put beside an An-2 in the save", moved));
    end(&check);
}

// ---- what a ride's bits are held against

// What one player's inputs step: the ride that it drives, or itself in the air.
#[derive(Clone, Copy)]
enum Body {
    Sits(Ride),
    Falls(DiveRide),
}

impl Body {
    fn of(kind: u8, bits: &[u8]) -> Option<Body> {
        if kind == DIVER { DiveRide::get(bits).map(Body::Falls) } else { Ride::from_bytes(kind, bits).map(Body::Sits) }
    }

    // What an input counts as when what was pressed in it does not count.
    fn still(&self, press: &Press) -> Press {
        match self {
            Body::Sits(r) => r.still(press),
            Body::Falls(d) => fleetair::still_diving(d),
        }
    }

    fn step(&mut self, world: &mut World, press: &Press, near: &mut Vec<Obstacle>) {
        match self {
            Body::Sits(r) => {
                let c = r.chunk();
                world.settle(c[0], c[1], walker::NEAR);
                let _ = fleet::step(world, r, Some(press), near);
            }
            Body::Falls(d) => {
                let c = fleetair::feet_of(d).chunk();
                world.settle(c[0], c[1], walker::NEAR);
                let _ = fleetair::dive(world, d, press);
            }
        }
    }

    fn bytes(&self) -> Vec<u8> {
        match self {
            Body::Sits(r) => r.bytes(),
            Body::Falls(d) => d.bytes(),
        }
    }
}

// The ride or the dive of one player, as this program makes it from his inputs.
struct Replay {
    k: usize,  // the player
    id: u32,   // of the vehicle; 0: in the air
    body: Option<Body>,
    turn: u8,
    upto: u32, // the last input that is in it
    seen: usize,
    judged: u32,
    wrong: u32,
    let_go: u32, // the server had more inputs than it keeps, and let some go: not judged
}

impl Replay {
    // Taken up anew: the next that is told is where it starts.
    fn new(g: &Gang, k: usize, id: u32) -> Replay {
        Replay { k: k, id: id, body: None, turn: g.all[k].turn, upto: 0, seen: g.all[k].ridden.len(), judged: 0, wrong: 0, let_go: 0 }
    }

    fn take(&mut self, world: &mut World, w: &Wheel) {
        while self.seen < w.ridden.len() {
            let r = &w.ridden[self.seen];
            self.seen += 1;
            if r.id != self.id || (r.kind == DIVER) != (self.id == 0) {
                continue;
            }
            let mut body = match self.body {
                Some(body) => body,
                None => {
                    self.body = Body::of(r.kind, &r.bits);
                    self.upto = r.answered;
                    continue;
                }
            };
            // the inputs that have come into it since
            let new: Vec<(Press, u8)> = w.pressed.iter().filter(|p| p.0 > self.upto && p.0 <= r.answered).map(|p| (p.1, p.2)).collect();
            self.upto = r.answered;
            if new.len() > 12 {
                self.body = Body::of(r.kind, &r.bits);
                self.let_go += 1;
                continue;
            }
            for (&id, t) in w.stands.iter() {
                world.fleet_put(id, &Stand { home: t.home, how: t.how, x: t.at[0], y: t.at[1], angle: t.at[2], style: t.looks[0], look: t.looks[1], paint: t.looks[2], z: t.tilt.0, pitch: t.tilt.1, roll: t.tilt.2 });
            }
            let mut near = Vec::new();
            for (press, turn) in new {
                let press = if turn == self.turn { press } else { body.still(&press) };
                body.step(world, &press, &mut near);
            }
            self.judged += 1;
            if body.bytes() != r.bits {
                self.wrong += 1;
                self.body = Body::of(r.kind, &r.bits);
            } else {
                self.body = Some(body);
            }
        }
    }

    // The line of this one's player breaks: what is pressed from here on does not reach the server.
    fn breaks(&mut self, g: &mut Gang) {
        self.upto = g.all[self.k].seq;
        g.drop_line(self.k);
    }

    // Inputs did not reach the server for a while: how many steps with nothing pressed give the next that is told? None of up to 900: not so.
    fn over_a_gap(&mut self, world: &mut World, g: &mut Gang) -> Option<u32> {
        let (mut body, k, seen) = (self.body?, self.k, self.seen);
        if !g.until(10.0, move |g| g.all[k].ridden.len() > seen) {
            return None;
        }
        let r = &g.all[k].ridden[self.seen];
        self.seen += 1;
        // (the server's count of inputs starts anew with a line)
        self.upto = self.upto.max(r.answered);
        let mut near = Vec::new();
        for n in 0..900 {
            if body.bytes() == r.bits {
                self.body = Some(body);
                self.turn = g.all[k].turn;
                return Some(n);
            }
            let press = body.still(&fleetair::still_flying());
            body.step(world, &press, &mut near);
        }
        self.wrong += 1;
        self.body = Body::of(r.kind, &r.bits);
        self.turn = g.all[k].turn;
        None
    }

    fn says(&self, check: &mut Check, what: &str, least: u32) {
        let ok = self.wrong == 0 && self.judged > least && self.let_go * 10 < self.judged;
        check.line(ok, &format!("{}: every Ride that is told is bit for bit what this program makes of the inputs: {} told, {} not so, {} not judged", what, self.judged, self.wrong, self.let_go));
    }
}

// ---- at the stick

// What `k` presses at the stick, until it is changed: ahead over 128 puts the nose down, the lever goes by the held keys.
fn stick(g: &mut Gang, k: usize, ahead: u8, held: u16) {
    g.all[k].keys = (ahead, 128, held, 0);
    g.all[k].pitch = 0;
}

fn rest_of(g: &mut Gang, k: usize) {
    g.all[k].keys = (128, 128, 0, 0);
    g.all[k].pitch = 16384;
}

// Out of the door: true if it is in the air then, with nothing pressed yet.
fn jumps(g: &mut Gang, k: usize) -> bool {
    rest_of(g, k);
    g.leave(k) && g.until(5.0, move |g| g.all[k].place == 3)
}

fn pulls(g: &mut Gang, k: usize, down: bool) {
    g.all[k].keys.2 = if down { OPEN } else { 0 };
}

// The number among what moves of `k` in the air.
fn diver(g: &Gang, k: usize) -> u32 {
    fleetair::DIVERS + g.all[k].who as u32
}

// Since the mark, has `k` been told this?
fn told(g: &Gang, k: usize, mark: usize, what: Said) -> bool {
    g.all[k].said[mark..].contains(&what)
}

fn flat(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

// How many metres `k` is above what is below it.
fn above(world: &mut World, g: &Gang, k: usize) -> f64 {
    let o = g.all[k].own.unwrap_or([0.0; 3]);
    settle_round(world, (o[0], o[1]), 1);
    (o[2] - world.footing(o[0], o[1]).max(world.water(o[0], o[1]))) / METRE
}

// Is there dry ground below `k` and on for 180 m, along the way that it has come from `from`?
fn dry_ahead(world: &mut World, g: &Gang, k: usize, from: [f64; 3]) -> bool {
    let at = g.all[k].own.unwrap_or(from);
    let far = flat(at, from).max(1.0);
    (0..=6).all(|n| {
        let on = n as f64 * 1000.0;
        let p = (at[0] + (at[0] - from[0]) / far * on, at[1] + (at[1] - from[1]) / far * on);
        settle_round(world, p, 1);
        world.water(p.0, p.1) <= world.footing(p.0, p.1)
    })
}

// Where `k` is told that the record stands, in game units.
fn stands_at(g: &Gang, k: usize, id: u32) -> Option<[f64; 3]> {
    g.all[k].stands.get(&id).map(|t| [f64::from_bits(t.at[0]), f64::from_bits(t.at[1]), 0.0])
}

fn seats(g: &Gang, k: usize, id: u32) -> Vec<u16> {
    g.all[k].stands.get(&id).map_or(Vec::new(), |t| t.seats.iter().cloned().filter(|&s| s != 0).collect())
}

// Where `k` is told that the vehicle that moves is, in game units: x, y, z.
fn rolls_at(g: &Gang, k: usize, id: u32) -> Option<[f64; 3]> {
    g.all[k].rolls.get(&id).map(|(r, _)| [r.x, r.y, r.z].map(|v| ((v as f64) - 2147483648.0) / 256.0))
}

// ---- the check

// On the ground: in, over to the pilot's place, out, and the aircraft stands there again for all.
fn ground(g: &mut Gang, check: &mut Check, an2: Home) {
    let first = g.board(PILOT, an2, AN2);
    let second = g.board(SECOND, an2, AN2);
    let who = [g.all[PILOT].who, g.all[SECOND].who];
    let told = g.until(5.0, move |g| seats(g, STAYS, AN2) == who.to_vec());
    check.line(first && second && told && g.all[PILOT].place == 0 && g.all[SECOND].place == 1, "two get into the An-2, the first at the stick, and the third is told who sits where");
    g.run(1.0);
    let at = stands_at(g, STAYS, AN2);
    let out = g.leave(PILOT);
    g.run(0.5);
    let beside = match (at, g.all[PILOT].own) {
        (Some(at), Some(own)) => flat(at, own) / METRE,
        _ => 1.0e9,
    };
    check.line(out && beside < 8.0, &format!("the pilot gets out on the ground, and stands beside it, {:.1} m from its middle", beside));
    g.all[SECOND].say(wire_rs::ask::Ask::Board { kind: 0, area_x: 0, area_y: 0, n: 0, id: AN2, place: 0 });
    let over = g.until(5.0, |g| g.all[SECOND].place == 0 && g.all[SECOND].id == AN2);
    check.line(over, "the other moves over to the stick");
    let out = g.leave(SECOND);
    let stood = g.until(10.0, |g| seats(g, STAYS, AN2).is_empty() && g.all[STAYS].stands.get(&AN2).map_or(false, |t| t.how == STANDS));
    check.line(out && stood, "and out: it stands there for all, with nobody in it");
}

// Off the ground from the end of the runway, four aboard: full lever, and after 20 s the nose held a little up, so that it climbs. One goes
// out too low, one pulls, and the pilot leaves it to the device after the aircraft is let be.
fn an2(g: &mut Gang, world: &mut World, check: &mut Check, url: &str, an2: Home) {
    g.run(0.5);
    let in_again = g.board(PILOT, an2, AN2) && g.board(SECOND, an2, AN2) && g.board(LOW, an2, AN2);
    check.line(in_again && g.all[PILOT].place == 0, "three get into the An-2 again");
    g.run(1.0);
    let mut replay = Replay::new(g, PILOT, AN2);
    let from = g.all[PILOT].seq;
    let ground = height(g, PILOT);
    let climb = |g: &mut Gang, world: &mut World, replay: &mut Replay| {
        let t = g.all[PILOT].seq - from;
        stick(g, PILOT, if t > 20 * STEPS as u32 { 96 } else { 128 }, MORE);
        g.frame();
        replay.take(world, &g.all[PILOT]);
    };
    // one goes out low, over dry land (water takes much of a fall)
    let start = g.all[PILOT].own.unwrap_or([0.0; 3]);
    let limit = g.now() + 60.0;
    while g.now() < limit && !(height(g, PILOT) - ground >= 30.0 * METRE && dry_ahead(world, g, PILOT, start)) {
        climb(g, world, &mut replay);
    }
    let mark = g.all[LOW].said.len();
    let at = (height(g, LOW) - ground) / METRE;
    let out = jumps(g, LOW);
    let down = g.until(15.0, move |g| told(g, LOW, mark, Said::Moved(3)));
    check.line(out && down, &format!("one goes out {:.0} m up and does not pull: carried off when it lands, and told why", at));
    // (the ground rises and falls under the way out: what a parachute has room in is measured from what is below)
    let limit = g.now() + 60.0;
    while g.now() < limit && above(world, g, PILOT) < 80.0 {
        climb(g, world, &mut replay);
    }
    // one pulls
    let mark = g.all[SECOND].said.len();
    let out = jumps(g, SECOND);
    let turn = g.all[SECOND].turn;
    let mut fall = Replay::new(g, SECOND, 0);
    pulls(g, SECOND, true);
    let (mut high, mut walks, mut open) = (0.0_f64, false, 0u8);
    let limit = g.now() + 45.0;
    // (the two hear of the landing each by his own line, so only the first seconds say something about who walks)
    let in_the_air = g.now() + 6.0;
    while g.now() < limit && g.all[SECOND].place == 3 {
        climb(g, world, &mut replay);
        fall.take(world, &g.all[SECOND]);
        walks = walks || g.now() < in_the_air && g.all[PILOT].others.contains(&g.all[SECOND].who);
        let id = diver(g, SECOND);
        if let (Some(at), Some((r, _))) = (rolls_at(g, STAYS, id), g.all[STAYS].rolls.get(&id)) {
            high = high.max(at[2] - ground);
            open = open.max(r.steer);
        }
    }
    pulls(g, SECOND, false);
    let lands = g.all[SECOND].place == 4 && g.all[SECOND].turn == turn && !told(g, SECOND, mark, Said::Moved(3));
    check.line(out && high > 40.0 * METRE && open == 255 && !walks, &format!("another jumps and pulls: the one who stays is told of it in the air, {:.0} m up and its canopy open ({} of 255), and nobody has it walking ({})", high / METRE, open, walks));
    check.line(lands, "it lands, in the turn in which it jumped, and nobody carries it off");
    fall.says(check, "its fall", 30);
    g.run(0.5);
    let was = g.all[SECOND].own.unwrap_or([0.0; 3]);
    g.press(SECOND, 255, 128, 0, 1.0);
    let went = flat(g.all[SECOND].own.unwrap_or([0.0; 3]), was) / METRE;
    check.line(went > 0.5, &format!("and from then on it walks: {:.1} m in a second", went));
    g.drop_line(SECOND);
    // the pilot: up to where the device has room, the lever down, and out
    let limit = g.now() + 90.0;
    while g.now() < limit && above(world, g, PILOT) < 250.0 {
        climb(g, world, &mut replay);
    }
    stick(g, PILOT, 128, LESS);
    hover(g, world, &mut replay, 4.0);
    replay.says(check, "the An-2", 300);
    let mark = g.all[PILOT].said.len();
    let out = jumps(g, PILOT);
    let mut fall = Replay::new(g, PILOT, 0);
    let free = g.until(5.0, |g| seats(g, STAYS, AN2).is_empty());
    check.line(out && free, "the pilot jumps too: nobody is left aboard");
    g.run(1.0);
    fall.take(world, &g.all[PILOT]);
    // its line breaks on the way down
    fall.breaks(g);
    g.run(4.0);
    g.come_back(PILOT, url);
    let back = g.until(10.0, |g| g.all[PILOT].who != 0 && g.all[PILOT].place == 3 && g.all[PILOT].id == 0);
    let still = fall.over_a_gap(world, g);
    check.line(back && still.map_or(false, |n| n > 60), &format!("its line breaks for 4 s on the way down: it has fallen on as with nothing pressed, {} steps", still.map_or(-1, |n| n as i32)));
    let limit = g.now() + 60.0;
    while g.now() < limit && g.all[PILOT].place == 3 {
        g.frame();
        fall.take(world, &g.all[PILOT]);
    }
    check.line(g.all[PILOT].place == 4 && !told(g, PILOT, mark, Said::Moved(3)), "it leaves the parachute to the device, and lands under it");
    fall.says(check, "the pilot's fall", 15);
    g.drop_line(PILOT);
    let lies = g.until(200.0, |g| g.all[STAYS].stands.get(&AN2).map_or(false, |t| t.how == WRECK && t.tilt.0 != 0));
    check.line(lies && seats(g, STAYS, AN2).is_empty(), "the aircraft comes down alone, and the one who stays is told that its wreck lies there");
    let gone = g.until(40.0, |g| !g.all[STAYS].stands.contains_key(&AN2));
    check.line(gone, "and before long that it is gone");
}

// The record of that kind that `k` is told of, if there is one: its number, how it is, and how high it lies.
fn told_of(g: &Gang, k: usize, kind: u8) -> Option<(u32, u8, u32)> {
    g.all[k].stands.iter().find(|(_, t)| t.home.kind == kind).map(|(&id, t)| (id, t.how, t.tilt.0))
}

// How high `k`'s own figure is.
fn height(g: &Gang, k: usize) -> f64 {
    g.all[k].own.map_or(0.0, |o| o[2])
}

// Frames go by, and what the one at the stick is told of his ride is held against what this program makes of it.
fn hover(g: &mut Gang, world: &mut World, replay: &mut Replay, seconds: f64) {
    // (the one who is at the stick, or in the air)
    let end = g.now() + seconds;
    while g.now() < end {
        g.frame();
        let k = replay.k;
        replay.take(world, &g.all[k]);
    }
}

// One jumps from high up and loses its line: it falls on, and after 15 s it is put on the ground, out of the air.
fn high(g: &mut Gang, world: &mut World, check: &mut Check, url: &str, own: &mut Replay, ground: f64) {
    let id = diver(g, HIGH);
    let out = jumps(g, HIGH);
    hover(g, world, own, 1.0);
    g.drop_line(HIGH);
    let dropped = std::time::Instant::now();
    hover(g, world, own, 20.0);
    let last = g.all[STAYS].rolls.get(&id).map(|(_, when)| when.saturating_duration_since(dropped).as_secs_f64());
    let up = rolls_at(g, STAYS, id).map_or(0.0, |at| at[2] - ground);
    check.line(out && last.map_or(false, |s| s > 13.0 && s < 18.0) && up > 30.0 * METRE, &format!("one jumps from high and loses its line: it is in the air for {:.0} s more, and then, still {:.0} m up, no more", last.unwrap_or(0.0), up / METRE));
    g.come_back(HIGH, url);
    let there = g.until(10.0, |g| g.all[HIGH].who != 0 && g.all[HIGH].own.is_some());
    g.run(1.0);
    let low = height(g, HIGH) - ground;
    check.line(there && g.all[HIGH].id == 0 && g.all[HIGH].place != 3 && low < 20.0 * METRE, &format!("coming back it stands on the ground, {:.0} m above where the helicopter rose from", low / METRE));
    g.drop_line(HIGH);
}

// The pilot's line breaks for 5 s, and then for longer than he keeps the stick: the other one takes it.
fn breaks(g: &mut Gang, world: &mut World, check: &mut Check, url: &str, replay: &mut Replay, ground: f64) {
    let id = replay.id;
    let who = [g.all[FLIER].who, g.all[WITH].who];
    let low = height(g, WITH);
    stick(g, FLIER, 128, 0);
    hover(g, world, replay, 1.0);
    replay.breaks(g);
    g.run(5.0);
    g.come_back(FLIER, url);
    let back = g.until(10.0, move |g| g.all[FLIER].id == id && g.all[FLIER].place == 0);
    stick(g, FLIER, 128, 0);
    let still = replay.over_a_gap(world, g);
    check.line(back && still.map_or(false, |n| n > 90), &format!("the pilot's line breaks for 5 s: he comes back at the stick, and the helicopter has flown on as with nothing pressed, {} steps", still.map_or(-1, |n| n as i32)));
    hover(g, world, replay, 2.0);
    // his page is not shown for 4 s: the line is there, and no input comes. (Nothing moves in the first second of it.)
    g.all[FLIER].away = true;
    hover(g, world, replay, 0.5);
    g.run(3.5);
    replay.seen = g.all[FLIER].ridden.len();
    let still = replay.over_a_gap(world, g);
    g.all[FLIER].away = false;
    check.line(g.all[FLIER].id == id && still.map_or(false, |n| n > 60), &format!("he sends nothing for 4 s with his line open: he keeps the stick, and the helicopter flies on, {} steps", still.map_or(-1, |n| n as i32)));
    // (some more such steps go by before his inputs come: taken up anew)
    g.run(1.0);
    replay.body = None;
    replay.seen = g.all[FLIER].ridden.len();
    hover(g, world, replay, 2.0);
    g.drop_line(FLIER);
    let free = g.until(20.0, move |g| g.all[WITH].stands.get(&id).map_or(false, |t| t.seats.first() == Some(&0) && t.seats.get(1) == Some(&who[1])));
    let up = height(g, WITH);
    check.line(free && up - low > 50.0 * METRE, &format!("it breaks for longer: after 15 s the stick is free, with the helicopter {:.0} m higher than when it broke", (up - low) / METRE));
    g.all[WITH].say(wire_rs::ask::Ask::Board { kind: 0, area_x: 0, area_y: 0, n: 0, id: id, place: 0 });
    let over = g.until(5.0, |g| g.all[WITH].place == 0 && g.all[WITH].id != 0);
    check.line(over, "the other one moves over to it in the air");
    stick(g, WITH, 128, 0);
    let mut own = Replay::new(g, WITH, id);
    hover(g, world, &mut own, 4.0);
    own.says(check, "who took the stick", 30);
    high(g, world, check, url, &mut own, ground);
    g.come_back(FLIER, url);
    let there = g.until(10.0, |g| g.all[FLIER].who != 0 && g.all[FLIER].own.is_some());
    g.run(1.0);
    let below = height(g, WITH) - height(g, FLIER);
    check.line(there && g.all[FLIER].id == 0 && below > 60.0 * METRE, &format!("who comes back after 20 s stands on the ground, {:.0} m under it", below / METRE));
}

// Two get into the helicopter and go up with it, the pilot's line breaks, and at the end the lever goes down and stays there.
fn crash(g: &mut Gang, world: &mut World, check: &mut Check, url: &str, heli: Home) {
    let ground = height(g, FLIER);
    let first = g.board(FLIER, heli, 0);
    let second = g.board(WITH, heli, 0);
    let third = g.board(RIDER, heli, 0) && g.board(HIGH, heli, 0);
    check.line(first && second && third && g.all[FLIER].place == 0 && g.all[WITH].place == 1 && g.all[RIDER].place == 2, "four get into the helicopter");
    let id = g.all[FLIER].id;
    g.run(1.0);
    let mut replay = Replay::new(g, FLIER, id);
    let from = g.all[FLIER].seq;
    while g.all[FLIER].seq - from < 8 * STEPS as u32 && g.all[FLIER].id != 0 {
        stick(g, FLIER, 128, MORE);
        g.frame();
        replay.take(world, &g.all[FLIER]);
    }
    breaks(g, world, check, url, &mut replay, ground);
    replay.says(check, "the helicopter", 100);
    let marks = [g.all[WITH].said.len(), g.all[RIDER].said.len()];
    stick(g, WITH, 128, LESS);
    let hit = g.until(60.0, move |g| g.all[WITH].said[marks[0]..].contains(&Said::Moved(2)));
    g.run(1.0);
    rest_of(g, WITH);
    let off = |g: &Gang, k: usize, mark: usize| g.all[k].said[mark..].contains(&Said::Moved(2)) && g.all[k].id == 0 && g.all[k].place == 2;
    check.line(hit && off(g, WITH, marks[0]) && off(g, RIDER, marks[1]), "the lever goes down and stays there: it comes down too hard, and both who are aboard are carried off, told why");
    // (nobody is left near its spot, so that it can go)
    for k in [FLIER, WITH, RIDER] {
        g.drop_line(k);
    }
    let lies = g.until(30.0, |g| told_of(g, STAYS, HELICOPTER).map_or(false, |(_, how, z)| how == WRECK && z != 0));
    let empty = seats(g, STAYS, id).is_empty();
    check.line(lies && empty, "the one who stays is told that its wreck lies there, how high, with nobody in it");
    let gone = g.until(40.0, move |g| !g.all[STAYS].stands.contains_key(&id));
    check.line(gone, "and before long that it is gone (10 minutes, here 60 times sooner)");
}

fn fly(mut world: World, stamp: u32, url: &str, word: &str, kept: &str) {
    let mut check = Check::new();
    let homes = homes(kept);
    let mut g = Gang::new(url, word, stamp, kept);
    check.line(g.arrive(1), "eight come: three beside an An-2 at the end of a runway, one who stays there, four beside a helicopter");
    g.run(1.0);
    ground(&mut g, &mut check, homes[0]);
    crash(&mut g, &mut world, &mut check, url, homes[1]);
    an2(&mut g, &mut world, &mut check, url, homes[0]);
    end(&check);
}

// ---- tools/check-saves.sh

// One leaves the An-2 away from its spot, two go up in the helicopter and one of them jumps with the parachute. What the server holds of the
// An-2 then goes into `out`, and the lines stay open: the server is killed with one of them flying and one in the air.
fn keep(stamp: u32, url: &str, word: &str, kept: &str, out: &str) {
    let mut check = Check::new();
    let homes = homes(kept);
    let mut g = Gang::new(url, word, stamp, kept);
    check.line(g.arrive(1), "five come: two beside an An-2, one who stays there, two beside a helicopter");
    g.run(1.0);
    let in_plane = g.board(PILOT, homes[0], AN2);
    g.press(PILOT, 128, 128, MORE, 3.0);
    g.press(PILOT, 128, 128, LESS | BRAKE, 8.0);
    g.press(PILOT, 128, 128, BRAKE, 2.0);
    let left = g.leave(PILOT);
    let stood = g.until(20.0, |g| g.all[STAYS].stands.get(&AN2).map_or(false, |t| t.how == STANDS && t.seats.iter().all(|&s| s == 0)));
    check.line(in_plane && left && stood, "one taxies the An-2 off and leaves it: it stands there");
    let up = g.board(FLIER, homes[1], 0) && g.board(WITH, homes[1], 0);
    let ground = height(&g, STAYS);
    let limit = g.now() + 60.0;
    while g.now() < limit && height(&g, FLIER) - ground < 260.0 * METRE {
        stick(&mut g, FLIER, 128, MORE);
        g.frame();
    }
    stick(&mut g, FLIER, 128, 0);
    let out_of_it = jumps(&mut g, WITH);
    pulls(&mut g, WITH, true);
    g.run(5.0);
    check.line(up && out_of_it && g.all[WITH].place == 3 && g.all[FLIER].id != 0, &format!("two go up in the helicopter, and one of them jumps, {:.0} m up: one flies and one falls", (height(&g, FLIER) - ground) / METRE));
    let mut text = String::new();
    if let Some(t) = g.all[STAYS].stands.get(&AN2) {
        text.push_str(&told_line(AN2, t, t.how, t.at));
    }
    check.line(text.lines().count() == 1, "what the server holds of the An-2 is written down");
    std::fs::write(out, text).unwrap();
    println!("READY");
    g.run(90.0);
    end(&check);
}

// The server has been started again: the An-2 stands where it was left, the helicopter has no record, so the seed's stands on its spot, and
// who flew and who fell stand on the ground.
fn back(mut world: World, stamp: u32, url: &str, word: &str, kept: &str, out: &str) {
    let mut check = Check::new();
    let was = std::fs::read_to_string(out).unwrap();
    let mut g = Gang::new(url, word, stamp, kept);
    g.mute = true;
    let there = g.arrive(1);
    g.run(2.0);
    let now: String = g.all[STAYS].stands.iter().map(|(&id, t)| told_line(id, t, t.how, t.at)).collect();
    check.line(there && now == was && seats(&g, STAYS, AN2).is_empty(), &format!("the An-2 is there as it was left, with nobody in it, and nothing else: {} records", g.all[STAYS].stands.len()));
    if now != was {
        println!("     was {:?}\n     is  {:?}", was, now);
    }
    for (k, who) in [(FLIER, "flew"), (WITH, "fell")] {
        let own = g.all[k].own.unwrap_or([0.0; 3]);
        settle_round(&mut world, (own[0], own[1]), 2);
        let above = (own[2] - world.footing(own[0], own[1])) / METRE;
        check.line(g.all[k].who != 0 && g.all[k].id == 0 && g.all[k].place != 3 && above.abs() < 3.0, &format!("who {} is on the ground, {:.1} m above it, in no vehicle and not falling", who, above));
    }
    end(&check);
}

pub fn part(world: World, stamp: u32, args: &[String]) {
    let a = |n: usize| args[n].as_str();
    match a(0) {
        "carry" => carry(world, a(1), a(2)),
        "fly" => fly(world, stamp, a(1), a(2), a(3)),
        "keep" => keep(stamp, a(1), a(2), a(3), a(4)),
        "back" => back(world, stamp, a(1), a(2), a(3), a(4)),
        _ => {
            println!("no such part of netwalk airmen: {}", a(0));
            std::process::exit(2);
        }
    }
}
