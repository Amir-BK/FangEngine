//! What the server says to a client.

// Made from world/wire/src/tell.rt by tools/strip.sh: change that file, not this one.

use crate::ask::{KEY, LINE_MOST, LOOKS_MOST, NAME_MOST};
use crate::bytes::{put_text, put_u16, put_u32, put_u64, Rest};

/// The longest name of a world's seed, in bytes.
pub const SEED_MOST: u8 = 32;
/// The longest name of a server, in bytes.
pub const TITLE_MOST: u8 = 32;
/// How many others one message has at most.
pub const OTHERS_MOST: usize = 63;
/// The most marks one house has.
pub const MARKS_MOST: u16 = 1024;
/// How many zombies one message has at most.
pub const ZOMBIES_MOST: u16 = 512;
/// How many animals one message has at most.
pub const BEASTS_MOST: u16 = 256;
/// The most entries of a list in one message: what somebody wears and carries, or what is in a garment that lies on the ground.
pub const PIECES_MOST: u8 = 250;
/// The longest state of a ride, in bytes.
pub const RIDE_MOST: u8 = 200;
/// How many vehicles that roll one message has at most.
pub const ROLLS_MOST: u8 = 64;
/// The most places a vehicle has.
pub const SEATS_MOST: u8 = 8;

/// A client's own figure, to the bit: the client walks on from exactly here. The bits of the f64 and f32 of worldlib's Feet.
#[derive(Clone, Copy)]
pub struct Own {
    pub x: u64,
    pub y: u64,
    pub z: u64,
    pub road: u64,
    pub depth: u64,
    pub yaw: u32,
    pub speed: u32,
    pub aside: u32,
    pub legs: u32,
    pub state: u16,
}

/// Somebody else's figure, only to be drawn: 256ths of a game unit from the corner (-2^31, -2^31), 65536ths of a turn.
#[derive(Clone, Copy)]
pub struct Other {
    pub who: u16,
    pub x: u32,
    pub y: u32,
    pub z: u32,
    pub yaw: u16,
    pub speed: u16,
    pub aside: u8,
    pub state: u8,
}

/// What is not as the seed has it in one house: of the thing or front `id`, `count` have been taken, or it stands open.
#[derive(Clone, Copy)]
pub struct Mark {
    pub id: u64,
    pub count: u16,
}

/// One entry of a list, as gamerules' Entry is: `turned` is 1 or 0. It takes 7 bytes.
#[derive(Clone, Copy)]
pub struct Piece {
    pub item: u8,
    pub count: u16,
    pub place: u8,
    pub x: u8,
    pub y: u8,
    pub turned: u8,
}

/// A zombie, only to be drawn: its number, its place as near.rt packs it, 256ths of a turn, survival's kind of foe, and what it does.
#[derive(Clone, Copy)]
pub struct Zombie {
    pub id: u32,
    pub x: u16,
    pub y: u16,
    pub z: u16,
    pub turn: u8,
    pub kind: u8,
    pub state: u8,
}

/// An animal, only to be drawn: its number, its place as near.rt packs it, 256ths of a turn, species, state, and packed flags (stag, size, altitude).
#[derive(Clone, Copy)]
pub struct Beast {
    pub id: u32,
    pub x: u16,
    pub y: u16,
    pub z: u16,
    pub turn: u8,
    pub kind: u8,
    pub state: u8,
    pub flags: u8,
}

/// A vehicle that moves, only to be drawn: its record's number, its place as Other has it, the heading in 65536ths of a turn, how it is pitched
/// and rolled, how the front wheels are turned, and its speed. What the last four numbers mean is the game's. It takes 25 bytes. Somebody who
/// falls or hangs under a parachute is one too: 2^31 and the player's number.
#[derive(Clone, Copy)]
pub struct Roll {
    pub id: u32,
    pub x: u32,
    pub y: u32,
    pub z: u32,
    pub angle: u16,
    pub pitch: u16,
    pub roll: u16,
    pub steer: u8,
    pub speed: u16,
}

pub enum Tell {
    /// The answer to a Hello: who one is, the key to keep (empty if the client's own is good), and the world.
    Welcome { who: u16, step: u32, key: Vec<u8>, seed: Vec<u8>, island: u32, options: u16 },
    /// The other answer; the server hangs up after it.
    No { why: u8 },
    /// Somebody is here, or wears something else now.
    Came { who: u16, name: Vec<u8>, looks: Vec<u8> },
    Left { who: u16 },
    /// How things stand after `step`; `answered` is the last input that is in it, and `waiting` how many have come but wait for their step.
    Now { step: u32, answered: u32, waiting: u8, own: Own, others: Vec<Other> },
    /// The answer to Who: `players` of `most` are on, and `options` has 1 where a word is asked for and the number of
    /// the mode in its bits 1 to 3 (survival's mode.rs), as in a Welcome. It stays as it is in every version.
    Here { protocol: u16, world: u32, players: u8, most: u8, options: u16, title: Vec<u8> },
    /// The keeper says something to everybody.
    Notice { text: Vec<u8> },
    /// A line of the answer to Keep. The last one is empty.
    Kept { line: Vec<u8> },
    /// How a door is that is not as it was made: `state` has 1 open, 2 a front door, 4 barred; `points` is what it still bears.
    Door { lot_x: u64, lot_y: u64, n: u16, state: u8, points: u16, mends: u8 },
    /// The answer to Ask's House: what the house is laid from, and all its marks, in place of what the client had.
    House { lot_x: u64, lot_y: u64, seed: u32, marks: Vec<Mark> },
    /// One mark of a house is so from now on. A count of 0: as the seed has it.
    Mark { lot_x: u64, lot_y: u64, id: u64, count: u16 },
    /// What one wears and carries now, the whole of it.
    Bag { pieces: Vec<Piece> },
    /// So a thing lies on the ground from now on, at a place as Other has it. A count of 0: it is gone.
    Lies { id: u32, item: u8, count: u16, x: u32, y: u32, z: u32 },
    /// What is in a garment one looks into where it lies, the garment first (`there` 1); or it is looked into no more (`there` 0, no entries):
    /// it is gone, out of reach, or nothing that can be looked into. (A look that the client itself ends, with `Open` 0, is not answered.)
    Cargo { id: u32, there: u8, pieces: Vec<Piece> },
    /// All the zombies near a chunk (its two numbers plus 32768, from which their places are counted) after `step`. One that is not in it is not there.
    Herd { step: u32, area_x: u16, area_y: u16, list: Vec<Zombie> },
    /// The figure has been taken away; where it is now the next Now says. `why`: 1 a zombie has caught it, 2 it was in an aircraft that has
    /// crashed, 3 it came down too hard, 4 a wolf or a boar has bitten it.
    Moved { why: u8 },
    /// From now on this is one's turn (Ask's Step has it), and one sits in that place of the vehicle of that record, or is on foot (`id` 0):
    /// then `place` is 0 got out, 1 fell off, 2 taken out, 3 jumped and in the air, 4 down again (the turn is as it was).
    Seated { turn: u8, id: u32, place: u8 },
    /// The ride one drives or dives in after `step`, to the bit; `answered` is the last input that is in it. `bits` are the game's.
    Ride { step: u32, answered: u32, id: u32, kind: u8, bits: Vec<u8> },
    /// The vehicles that move near one after `step`.
    Rolls { step: u32, list: Vec<Roll> },
    /// How a record is now: what it is and which of the seed's it was (as Ask's Board has them), how it is (gone, stands, lies, rolls, a wreck),
    /// where and which way (the bits of f64), what it looks like, how high and how tilted a wreck lies (else 0), and who sits in each place (0:
    /// nobody).
    Stands { id: u32, kind: u8, area_x: u16, area_y: u16, n: u16, how: u8, x: u64, y: u64, angle: u64, style: u8, look: u8, paint: u8, z: u32, pitch: u16, roll: u16, seats: Vec<u16> },
    /// Something near one that is heard once, at a place as Other has it: 1 a bicycle's bell, 2 somebody comes off a bicycle, 3 a car hits
    /// something, 4 an aircraft crashes, 5 a car hits a zombie. `loud`: how fast it was, in metres a second.
    Heard { what: u8, loud: u8, x: u32, y: u32, z: u32 },
    /// A fence, a post or another such thing that cars knock down is so from now on: `how` 0 it stands again, 1 it has just been broken, 2 it lies.
    /// Which one: its kind and the bits of its place, as the game has them.
    Broke { how: u8, kind: u8, x: u64, y: u64 },
    /// All the animals near a chunk (its two numbers plus 32768, from which their places are counted) after `step`.
    Fauna { step: u32, area_x: u16, area_y: u16, list: Vec<Beast> },
}

fn put_own(out: &mut Vec<u8>, o: &Own) {
    put_u64(out, o.x);
    put_u64(out, o.y);
    put_u64(out, o.z);
    put_u64(out, o.road);
    put_u64(out, o.depth);
    put_u32(out, o.yaw);
    put_u32(out, o.speed);
    put_u32(out, o.aside);
    put_u32(out, o.legs);
    put_u16(out, o.state);
}

fn own(r: &mut Rest) -> Option<Own> {
    let x = r.u64()?;
    let y = r.u64()?;
    let z = r.u64()?;
    let road = r.u64()?;
    let depth = r.u64()?;
    let yaw = r.u32()?;
    let speed = r.u32()?;
    let aside = r.u32()?;
    let legs = r.u32()?;
    let state = r.u16()?;
    Some(Own { x, y, z, road, depth, yaw, speed, aside, legs, state })
}

fn put_other(out: &mut Vec<u8>, o: &Other) {
    put_u16(out, o.who);
    put_u32(out, o.x);
    put_u32(out, o.y);
    put_u32(out, o.z);
    put_u16(out, o.yaw);
    put_u16(out, o.speed);
    out.push(o.aside);
    out.push(o.state);
}

fn other(r: &mut Rest) -> Option<Other> {
    let who = r.u16()?;
    let x = r.u32()?;
    let y = r.u32()?;
    let z = r.u32()?;
    let yaw = r.u16()?;
    let speed = r.u16()?;
    let aside = r.u8()?;
    let state = r.u8()?;
    Some(Other { who, x, y, z, yaw, speed, aside, state })
}

fn put_mark(out: &mut Vec<u8>, m: &Mark) {
    put_u64(out, m.id);
    put_u16(out, m.count);
}

fn mark(r: &mut Rest) -> Option<Mark> {
    let id = r.u64()?;
    let count = r.u16()?;
    Some(Mark { id, count })
}

fn put_piece(out: &mut Vec<u8>, p: &Piece) {
    out.push(p.item);
    put_u16(out, p.count);
    out.push(p.place);
    out.push(p.x);
    out.push(p.y);
    out.push(p.turned);
}

fn piece(r: &mut Rest) -> Option<Piece> {
    let item = r.u8()?;
    let count = r.u16()?;
    let place = r.u8()?;
    let x = r.u8()?;
    let y = r.u8()?;
    let turned = r.u8()?;
    Some(Piece { item, count, place, x, y, turned })
}

fn put_zombie(out: &mut Vec<u8>, o: &Zombie) {
    put_u32(out, o.id);
    put_u16(out, o.x);
    put_u16(out, o.y);
    put_u16(out, o.z);
    out.push(o.turn);
    out.push(o.kind);
    out.push(o.state);
}

fn zombie(r: &mut Rest) -> Option<Zombie> {
    let id = r.u32()?;
    let x = r.u16()?;
    let y = r.u16()?;
    let z = r.u16()?;
    let turn = r.u8()?;
    let kind = r.u8()?;
    let state = r.u8()?;
    Some(Zombie { id, x, y, z, turn, kind, state })
}

fn put_beast(out: &mut Vec<u8>, o: &Beast) {
    put_u32(out, o.id);
    put_u16(out, o.x);
    put_u16(out, o.y);
    put_u16(out, o.z);
    out.push(o.turn);
    out.push(o.kind);
    out.push(o.state);
    out.push(o.flags);
}

fn beast(r: &mut Rest) -> Option<Beast> {
    let id = r.u32()?;
    let x = r.u16()?;
    let y = r.u16()?;
    let z = r.u16()?;
    let turn = r.u8()?;
    let kind = r.u8()?;
    let state = r.u8()?;
    let flags = r.u8()?;
    Some(Beast { id, x, y, z, turn, kind, state, flags })
}

fn put_roll(out: &mut Vec<u8>, o: &Roll) {
    put_u32(out, o.id);
    put_u32(out, o.x);
    put_u32(out, o.y);
    put_u32(out, o.z);
    put_u16(out, o.angle);
    put_u16(out, o.pitch);
    put_u16(out, o.roll);
    out.push(o.steer);
    put_u16(out, o.speed);
}

fn roll(r: &mut Rest) -> Option<Roll> {
    let id = r.u32()?;
    let x = r.u32()?;
    let y = r.u32()?;
    let z = r.u32()?;
    let angle = r.u16()?;
    let pitch = r.u16()?;
    let roll = r.u16()?;
    let steer = r.u8()?;
    let speed = r.u16()?;
    Some(Roll { id, x, y, z, angle, pitch, roll, steer, speed })
}

pub fn write(tell: &Tell) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    match tell {
        Tell::Welcome { who, step, key, seed, island, options } => {
            out.push(1);
            put_u16(&mut out, *who);
            put_u32(&mut out, *step);
            put_text(&mut out, key);
            put_text(&mut out, seed);
            put_u32(&mut out, *island);
            put_u16(&mut out, *options);
        }
        Tell::No { why } => {
            out.push(2);
            out.push(*why);
        }
        Tell::Came { who, name, looks } => {
            out.push(3);
            put_u16(&mut out, *who);
            put_text(&mut out, name);
            put_text(&mut out, looks);
        }
        Tell::Left { who } => {
            out.push(4);
            put_u16(&mut out, *who);
        }
        Tell::Now { step, answered, waiting, own, others } => {
            out.push(5);
            put_u32(&mut out, *step);
            put_u32(&mut out, *answered);
            out.push(*waiting);
            put_own(&mut out, own);
            out.push(others.len() as u8);
            put_others(&mut out, others);
        }
        Tell::Here { protocol, world, players, most, options, title } => {
            out.push(6);
            put_u16(&mut out, *protocol);
            put_u32(&mut out, *world);
            out.push(*players);
            out.push(*most);
            put_u16(&mut out, *options);
            put_text(&mut out, title);
        }
        Tell::Notice { text } => {
            out.push(7);
            put_text(&mut out, text);
        }
        Tell::Kept { line } => {
            out.push(8);
            put_text(&mut out, line);
        }
        Tell::Door { lot_x, lot_y, n, state, points, mends } => {
            out.push(9);
            put_u64(&mut out, *lot_x);
            put_u64(&mut out, *lot_y);
            put_u16(&mut out, *n);
            out.push(*state);
            put_u16(&mut out, *points);
            out.push(*mends);
        }
        Tell::House { lot_x, lot_y, seed, marks } => {
            out.push(10);
            put_u64(&mut out, *lot_x);
            put_u64(&mut out, *lot_y);
            put_u32(&mut out, *seed);
            put_u16(&mut out, marks.len() as u16);
            put_marks(&mut out, marks);
        }
        Tell::Mark { lot_x, lot_y, id, count } => {
            out.push(11);
            put_u64(&mut out, *lot_x);
            put_u64(&mut out, *lot_y);
            put_u64(&mut out, *id);
            put_u16(&mut out, *count);
        }
        Tell::Bag { pieces } => {
            out.push(12);
            out.push(pieces.len() as u8);
            put_pieces(&mut out, pieces);
        }
        Tell::Lies { id, item, count, x, y, z } => {
            out.push(13);
            put_u32(&mut out, *id);
            out.push(*item);
            put_u16(&mut out, *count);
            put_u32(&mut out, *x);
            put_u32(&mut out, *y);
            put_u32(&mut out, *z);
        }
        Tell::Cargo { id, there, pieces } => {
            out.push(14);
            put_u32(&mut out, *id);
            out.push(*there);
            out.push(pieces.len() as u8);
            put_pieces(&mut out, pieces);
        }
        Tell::Herd { step, area_x, area_y, list } => {
            out.push(15);
            put_u32(&mut out, *step);
            put_u16(&mut out, *area_x);
            put_u16(&mut out, *area_y);
            put_u16(&mut out, list.len() as u16);
            put_zombies(&mut out, list);
        }
        Tell::Moved { why } => {
            out.push(16);
            out.push(*why);
        }
        Tell::Seated { turn, id, place } => {
            out.push(17);
            out.push(*turn);
            put_u32(&mut out, *id);
            out.push(*place);
        }
        Tell::Ride { step, answered, id, kind, bits } => {
            out.push(18);
            put_u32(&mut out, *step);
            put_u32(&mut out, *answered);
            put_u32(&mut out, *id);
            out.push(*kind);
            put_text(&mut out, bits);
        }
        Tell::Rolls { step, list } => {
            out.push(19);
            put_u32(&mut out, *step);
            out.push(list.len() as u8);
            put_rolls(&mut out, list);
        }
        Tell::Stands { id, kind, area_x, area_y, n, how, x, y, angle, style, look, paint, z, pitch, roll, seats } => {
            out.push(20);
            put_u32(&mut out, *id);
            out.push(*kind);
            put_u16(&mut out, *area_x);
            put_u16(&mut out, *area_y);
            put_u16(&mut out, *n);
            out.push(*how);
            put_u64(&mut out, *x);
            put_u64(&mut out, *y);
            put_u64(&mut out, *angle);
            out.push(*style);
            out.push(*look);
            out.push(*paint);
            put_u32(&mut out, *z);
            put_u16(&mut out, *pitch);
            put_u16(&mut out, *roll);
            out.push(seats.len() as u8);
            put_seats(&mut out, seats);
        }
        Tell::Heard { what, loud, x, y, z } => {
            out.push(21);
            out.push(*what);
            out.push(*loud);
            put_u32(&mut out, *x);
            put_u32(&mut out, *y);
            put_u32(&mut out, *z);
        }
        Tell::Broke { how, kind, x, y } => {
            out.push(22);
            out.push(*how);
            out.push(*kind);
            put_u64(&mut out, *x);
            put_u64(&mut out, *y);
        }
        Tell::Fauna { step, area_x, area_y, list } => {
            out.push(23);
            put_u32(&mut out, *step);
            put_u16(&mut out, *area_x);
            put_u16(&mut out, *area_y);
            put_u16(&mut out, list.len() as u16);
            put_beasts(&mut out, list);
        }
    }
    out
}

fn put_marks(out: &mut Vec<u8>, marks: &[Mark]) {
    for m in marks {
        put_mark(out, m);
    }
}

fn put_pieces(out: &mut Vec<u8>, pieces: &[Piece]) {
    for p in pieces {
        put_piece(out, p);
    }
}

fn put_zombies(out: &mut Vec<u8>, list: &[Zombie]) {
    for o in list {
        put_zombie(out, o);
    }
}

fn put_beasts(out: &mut Vec<u8>, list: &[Beast]) {
    for o in list {
        put_beast(out, o);
    }
}

fn put_rolls(out: &mut Vec<u8>, list: &[Roll]) {
    for o in list {
        put_roll(out, o);
    }
}

fn put_seats(out: &mut Vec<u8>, seats: &[u16]) {
    for &s in seats {
        put_u16(out, s);
    }
}

/// Exactly n vehicles that roll, and nothing after them.
fn rolls(mut r: Rest, n: u8) -> Option<Vec<Roll>> {
    let mut out: Vec<Roll> = Vec::new();
    let mut left = n;
    while left > 0 {
        let o = roll(&mut r)?;
        out.push(o);
        left -= 1;
    }
    if !r.done() {
        return None;
    }
    Some(out)
}

/// Exactly n places, and nothing after them.
fn seats(mut r: Rest, n: u8) -> Option<Vec<u16>> {
    let mut out: Vec<u16> = Vec::new();
    let mut left = n;
    while left > 0 {
        let s = r.u16()?;
        out.push(s);
        left -= 1;
    }
    if !r.done() {
        return None;
    }
    Some(out)
}

/// Exactly n zombies, and nothing after them.
fn zombies(mut r: Rest, n: u16) -> Option<Vec<Zombie>> {
    let mut out: Vec<Zombie> = Vec::new();
    let mut left = n;
    while left > 0 {
        let o = zombie(&mut r)?;
        out.push(o);
        left -= 1;
    }
    if !r.done() {
        return None;
    }
    Some(out)
}

/// Exactly n animals, and nothing after them.
fn beasts(mut r: Rest, n: u16) -> Option<Vec<Beast>> {
    let mut out: Vec<Beast> = Vec::new();
    let mut left = n;
    while left > 0 {
        let o = beast(&mut r)?;
        out.push(o);
        left -= 1;
    }
    if !r.done() {
        return None;
    }
    Some(out)
}

/// Exactly n marks, and nothing after them.
fn marks(mut r: Rest, n: u16) -> Option<Vec<Mark>> {
    let mut out: Vec<Mark> = Vec::new();
    let mut left = n;
    while left > 0 {
        let m = mark(&mut r)?;
        out.push(m);
        left -= 1;
    }
    if !r.done() {
        return None;
    }
    Some(out)
}

/// Exactly n pieces, and nothing after them.
fn pieces(mut r: Rest, n: u8) -> Option<Vec<Piece>> {
    let mut out: Vec<Piece> = Vec::new();
    let mut left = n;
    while left > 0 {
        let p = piece(&mut r)?;
        out.push(p);
        left -= 1;
    }
    if !r.done() {
        return None;
    }
    Some(out)
}

fn put_others(out: &mut Vec<u8>, others: &[Other]) {
    for o in others {
        put_other(out, o);
    }
}

/// Exactly n others, and nothing after them.
fn others(mut r: Rest, n: u8) -> Option<Vec<Other>> {
    let mut out: Vec<Other> = Vec::new();
    let mut left = n;
    while left > 0 {
        let o = other(&mut r)?;
        out.push(o);
        left -= 1;
    }
    if !r.done() {
        return None;
    }
    Some(out)
}

fn welcome(mut r: Rest) -> Option<Tell> {
    let who = r.u16()?;
    let step = r.u32()?;
    let key = r.text(KEY)?;
    let seed = r.text(SEED_MOST)?;
    let island = r.u32()?;
    let options = r.last_u16()?;
    Some(Tell::Welcome { who, step, key, seed, island, options })
}

fn came(mut r: Rest) -> Option<Tell> {
    let who = r.u16()?;
    let name = r.text(NAME_MOST)?;
    let looks = r.last_text(LOOKS_MOST)?;
    Some(Tell::Came { who, name, looks })
}

fn here(mut r: Rest) -> Option<Tell> {
    let protocol = r.u16()?;
    let world = r.u32()?;
    let players = r.u8()?;
    let most = r.u8()?;
    let options = r.u16()?;
    let title = r.last_text(TITLE_MOST)?;
    Some(Tell::Here { protocol, world, players, most, options, title })
}

fn now(mut r: Rest) -> Option<Tell> {
    let step = r.u32()?;
    let answered = r.u32()?;
    let waiting = r.u8()?;
    let mine = own(&mut r)?;
    let n = r.u8()?;
    if n as usize > OTHERS_MOST {
        return None;
    }
    let them = others(r, n)?;
    Some(Tell::Now { step, answered, waiting, own: mine, others: them })
}

fn door(mut r: Rest) -> Option<Tell> {
    let lot_x = r.u64()?;
    let lot_y = r.u64()?;
    let n = r.u16()?;
    let state = r.u8()?;
    let points = r.u16()?;
    let mends = r.last_u8()?;
    Some(Tell::Door { lot_x, lot_y, n, state, points, mends })
}

fn house(mut r: Rest) -> Option<Tell> {
    let lot_x = r.u64()?;
    let lot_y = r.u64()?;
    let seed = r.u32()?;
    let n = r.u16()?;
    if n > MARKS_MOST {
        return None;
    }
    let them = marks(r, n)?;
    Some(Tell::House { lot_x, lot_y, seed, marks: them })
}

fn one_mark(mut r: Rest) -> Option<Tell> {
    let lot_x = r.u64()?;
    let lot_y = r.u64()?;
    let id = r.u64()?;
    let count = r.last_u16()?;
    Some(Tell::Mark { lot_x, lot_y, id, count })
}

fn bag(mut r: Rest) -> Option<Tell> {
    let n = r.u8()?;
    if n > PIECES_MOST {
        return None;
    }
    let them = pieces(r, n)?;
    Some(Tell::Bag { pieces: them })
}

fn cargo(mut r: Rest) -> Option<Tell> {
    let id = r.u32()?;
    let there = r.u8()?;
    let n = r.u8()?;
    if n > PIECES_MOST {
        return None;
    }
    let them = pieces(r, n)?;
    Some(Tell::Cargo { id, there, pieces: them })
}

fn lies(mut r: Rest) -> Option<Tell> {
    let id = r.u32()?;
    let item = r.u8()?;
    let count = r.u16()?;
    let x = r.u32()?;
    let y = r.u32()?;
    let z = r.u32()?;
    if !r.done() {
        return None;
    }
    Some(Tell::Lies { id, item, count, x, y, z })
}

fn herd(mut r: Rest) -> Option<Tell> {
    let step = r.u32()?;
    let area_x = r.u16()?;
    let area_y = r.u16()?;
    let n = r.u16()?;
    if n > ZOMBIES_MOST {
        return None;
    }
    let them = zombies(r, n)?;
    Some(Tell::Herd { step, area_x, area_y, list: them })
}

fn seated(mut r: Rest) -> Option<Tell> {
    let turn = r.u8()?;
    let id = r.u32()?;
    let place = r.last_u8()?;
    Some(Tell::Seated { turn, id, place })
}

fn ride(mut r: Rest) -> Option<Tell> {
    let step = r.u32()?;
    let answered = r.u32()?;
    let id = r.u32()?;
    let kind = r.u8()?;
    let bits = r.last_text(RIDE_MOST)?;
    Some(Tell::Ride { step, answered, id, kind, bits })
}

fn rolling(mut r: Rest) -> Option<Tell> {
    let step = r.u32()?;
    let n = r.u8()?;
    if n > ROLLS_MOST {
        return None;
    }
    let them = rolls(r, n)?;
    Some(Tell::Rolls { step, list: them })
}

fn stands(mut r: Rest) -> Option<Tell> {
    let id = r.u32()?;
    let kind = r.u8()?;
    let area_x = r.u16()?;
    let area_y = r.u16()?;
    let n = r.u16()?;
    let how = r.u8()?;
    let x = r.u64()?;
    let y = r.u64()?;
    let angle = r.u64()?;
    let style = r.u8()?;
    let look = r.u8()?;
    let paint = r.u8()?;
    let z = r.u32()?;
    let pitch = r.u16()?;
    let roll = r.u16()?;
    let places = r.u8()?;
    if places > SEATS_MOST {
        return None;
    }
    let them = seats(r, places)?;
    Some(Tell::Stands { id, kind, area_x, area_y, n, how, x, y, angle, style, look, paint, z, pitch, roll, seats: them })
}

fn heard(mut r: Rest) -> Option<Tell> {
    let what = r.u8()?;
    let loud = r.u8()?;
    let x = r.u32()?;
    let y = r.u32()?;
    let z = r.u32()?;
    if !r.done() {
        return None;
    }
    Some(Tell::Heard { what, loud, x, y, z })
}

fn broke(mut r: Rest) -> Option<Tell> {
    let how = r.u8()?;
    let kind = r.u8()?;
    let x = r.u64()?;
    let y = r.u64()?;
    if !r.done() {
        return None;
    }
    Some(Tell::Broke { how, kind, x, y })
}

fn fauna(mut r: Rest) -> Option<Tell> {
    let step = r.u32()?;
    let area_x = r.u16()?;
    let area_y = r.u16()?;
    let n = r.u16()?;
    if n > BEASTS_MOST {
        return None;
    }
    let them = beasts(r, n)?;
    Some(Tell::Fauna { step, area_x, area_y, list: them })
}

/// The message these bytes are, if they are one, to the last byte.
pub fn read(bytes: &[u8]) -> Option<Tell> {
    let mut r = Rest::of(bytes);
    match r.u8()? {
        1 => return welcome(r),
        2 => return Some(Tell::No { why: r.last_u8()? }),
        3 => return came(r),
        4 => return Some(Tell::Left { who: r.last_u16()? }),
        5 => return now(r),
        6 => return here(r),
        7 => return Some(Tell::Notice { text: r.last_text(LINE_MOST)? }),
        8 => return Some(Tell::Kept { line: r.last_text(LINE_MOST)? }),
        9 => return door(r),
        10 => return house(r),
        11 => return one_mark(r),
        12 => return bag(r),
        13 => return lies(r),
        14 => return cargo(r),
        15 => return herd(r),
        16 => return Some(Tell::Moved { why: r.last_u8()? }),
        17 => return seated(r),
        18 => return ride(r),
        19 => return rolling(r),
        20 => return stands(r),
        21 => return heard(r),
        22 => return broke(r),
        23 => return fauna(r),
        _ => return None,
    }
}

/// The promise of this file in one line: what is written is what is read.
pub fn there_and_back(tell: &Tell) -> Option<Tell> {
    read(&write(tell))
}
