// walker - one step of a figure on foot as the multiplayer server and its clients both take it (docs/design/multiplayer.md): always the
// same length of time, from what a player presses (Press) and from where the figure stands (Feet), both in whole numbers, so that
// the two ends agree to the last bit. The step itself is Character's, as in the game for one. World::settle has to have been asked
// for NEAR chunks round the figure before each step, or the two ends might meet different walls.

use fang::math::{cos, sin, TWO_PI};
use worldgen::civic::LODGE;
use worldgen::island;
use worldgen::isleroads::{towns_of, IsleRoads};
use worldgen::roads::{Town, HAMLET, OMT_F, VILLAGE};

pub use crate::feet::{angle_of, grid, lies_at, lies_in, turn_of, Feet, Press, Seen, BACK, CLIMBS, FACE, HEADS_DOWN, SNEAK, SNEAKS, SOON, SPRINT, STEP, STEPS, SWIMS, WADES};
use crate::character::{Character, BODY_RADIUS};
use crate::digest::Mix;
use crate::doorways::{self, DoorLeft, DoorName, OPEN};
use crate::fleet;
use crate::ladders;
use crate::obstacle::{Obstacle, KIND_BIKE, KIND_CAR, KIND_PLANE};
use crate::shelves;
use crate::survive_loot;
use crate::world::World;

pub const NEAR: i32 = 2; // chunks: a step can end in the next one, and a house reaches one farther

const ASIDE: f64 = 26.0; // from the feet to what they let go of
const THING_RADIUS: f64 = 5.0;

// The world that server and clients share, until the server names another.
pub const SEED: usize = 0; // of game::SEEDS

impl Character {
    // As Feet has it, so that the next step is the one it would have been. What only the picture needs stays as it is.
    pub fn stand_as(&mut self, f: &Feet, world: &World) {
        let p = f.place();
        self.x = p[0];
        self.y = p[1];
        self.z = p[2];
        self.road = f64::from_bits(f.road);
        self.depth = f64::from_bits(f.depth);
        self.yaw = f32::from_bits(f.yaw);
        self.speed = f32::from_bits(f.speed);
        self.aside = f32::from_bits(f.aside);
        self.legs = f32::from_bits(f.legs);
        self.swimming = f.state & SWIMS != 0;
        self.wading = f.state & WADES != 0;
        self.back = f.state & BACK != 0;
        self.sneaking = f.state & SNEAKS != 0;
        self.climbing = f.state & CLIMBS != 0;
        self.heads_down = f.state & HEADS_DOWN != 0;
        self.sea = world.sea;
        self.fresh = false;
        self.limp = false;
    }

    pub fn feet(&self) -> Feet {
        let mut state = 0;
        if self.swimming {
            state |= SWIMS;
        }
        if self.wading {
            state |= WADES;
        }
        if self.back {
            state |= BACK;
        }
        if self.sneaking {
            state |= SNEAKS;
        }
        if self.climbing {
            state |= CLIMBS;
        }
        if self.heads_down {
            state |= HEADS_DOWN;
        }
        Feet { x: self.x.to_bits(), y: self.y.to_bits(), z: self.z.to_bits(), road: self.road.to_bits(), depth: self.depth.to_bits(), yaw: self.yaw.to_bits(), speed: self.speed.to_bits(), aside: self.aside.to_bits(), legs: self.legs.to_bits(), state: state }
    }
}

// One step. `body` is only worked in (one serves for everybody): what counts goes in and comes out in `feet`. A step that does not end in a
// sound place has not been taken, and the answer is false.
pub fn walk(world: &World, body: &mut Character, feet: &mut Feet, press: &Press, near: &mut Vec<Obstacle>) -> bool {
    walk_so(world, body, feet, press, false, near)
}

// The same; `strolls`: upright and slow, which no key of a player's says.
pub fn walk_so(world: &World, body: &mut Character, feet: &mut Feet, press: &Press, strolls: bool, near: &mut Vec<Obstacle>) -> bool {
    body.stand_as(feet, world);
    go_so(world, body, press, strolls, near);
    let next = body.feet();
    if !next.sound() {
        return false;
    }
    *feet = next;
    true
}

// The step itself, from where the figure is.
pub fn go(world: &World, body: &mut Character, press: &Press, near: &mut Vec<Obstacle>) {
    go_so(world, body, press, false, near);
}

fn go_so(world: &World, body: &mut Character, press: &Press, strolls: bool, near: &mut Vec<Obstacle>) {
    let view = angle_of(press.yaw);
    let ahead = (press.ahead as f32) - 128.0;
    let aside = (press.aside as f32) - 128.0;
    let sneaks = press.held & SNEAK != 0 && !body.swimming;
    let dx = -sin(view) * ahead + cos(view) * aside;
    let dy = -cos(view) * ahead - sin(view) * aside;
    let len = (dx * dx + dy * dy).sqrt();
    let dir = if len > 1.0 { Some((dx / len, dy / len)) } else { None };
    // (as in Game::update: going aside or back it keeps facing where the player looks)
    let faces = press.held & FACE != 0 && !body.swimming;
    let face = if aside != 0.0 || ahead < 0.0 || faces { Some(view) } else { None };
    let (ox, oy) = (body.x, body.y);
    if body.climb(world, STEP, ahead, dir, press.held & SPRINT != 0) {
        return;
    }
    body.sneaking = sneaks;
    body.step(STEP, dir, face, sneaks || strolls, press.held & SPRINT != 0 && !sneaks);
    if faces && dir.is_none() {
        body.turn_to(view, STEP);
    }
    body.collide(ox, oy, world, near);
    fleet::push_off(world, &mut body.x, &mut body.y, body.z, near);
    body.keep_swimming(ox, oy, world, STEP);
    body.drift_water(world, STEP, near);
    if !body.swimming && body.speed > 1.0 {
        if let Some((x, y)) = doorways::guide(world, (ox, oy), (body.x, body.y), body.z, STEP as f64, near) {
            body.x = x;
            body.y = y;
        }
    }
    body.ground(world);
}

// The settings of the shared world, in the order that makes the caches only once more than needed: the game's island with everything on it that
// stops a walker, and doors that work, shut until somebody opens them.
pub fn dress(world: &mut World) {
    world.collide = true;
    world.set_airfield(true);
    world.seed.civic = true;
    world.doors.worked = true;
    world.doors.full = survival::door::HP;
    world.set_rich(true);
    world.set_forest(true);
    world.set_relief(true);
    world.set_island(island::DEFAULT_RADIUS);
    world.set_sea(true);
    world.set_roads(true);
    world.set_houses(true);
}

// A figure works a door. `others`: where everybody stands, the figure too; nobody has a door shut on them. How it is then; None: it cannot, or is so already.
pub fn work_door(world: &mut World, feet: &Feet, name: &DoorName, open: bool, others: &[Feet], near: &mut Vec<Obstacle>) -> Option<DoorLeft> {
    let at = world.door_named(name)?;
    let was = world.door_left(at);
    if (was.state & OPEN != 0) == open || was.state & doorways::BARRED != 0 {
        return None;
    }
    let p = feet.place();
    if !world.reaches_door(at, p[0], p[1], p[2], near) {
        return None;
    }
    if !open {
        for o in others.iter() {
            let q = o.place();
            if doorways::in_door(world, at, q[0], q[1], q[2], BODY_RADIUS - 1.0) {
                return None;
            }
        }
    }
    world.set_door(at, open);
    Some(world.door_left(at))
}

// Where a stack comes to lie that a figure lets go of, x, y and z as Seen has them: beside its feet, each (`turn` counts them) a little way round from the one
// before, if a figure could stand there and nothing is between; else at its feet. From a ladder it falls to the foot, as in the game for one. None: it swims.
pub fn lay(world: &World, feet: &Feet, turn: u32, near: &mut Vec<Obstacle>) -> Option<[u32; 3]> {
    if feet.state & SWIMS != 0 {
        return None;
    }
    let [x, y, z] = feet.place();
    if feet.state & CLIMBS != 0 {
        if let Some(h) = world.ladder_by(x, y, z) {
            let (fx, fy) = h.at(0.0, 6.0);
            return Some([grid(fx), grid(fy), grid(h.foot)]);
        }
    }
    let a = TWO_PI * ((turn % 13) as f32) * (5.0 / 13.0);
    let (px, py) = (x + ASIDE * (cos(a) as f64), y + ASIDE * (sin(a) as f64));
    let pz = world.stand(px, py, z);
    let (mut qx, mut qy) = (px, py);
    let free = (pz - z).abs() < 12.0
        && world.water_over(px, py) <= 0.0
        && !world.collide_solid(&mut qx, &mut qy, THING_RADIUS, pz, near)
        && world.sight_blocked([x, y, z + 20.0], [px, py, pz + 20.0], near).is_none();
    let p = if free { [px, py, pz] } else { [x, y, world.stand(x, y, z)] };
    Some([grid(p[0]), grid(p[1]), grid(p[2])])
}

// May a figure pick up what lies there? Within an arm, as the game for one has it, and a little more, since the figure has gone on since.
pub fn reaches_lying(world: &World, feet: &Feet, at: [u32; 3], near: &mut Vec<Obstacle>) -> bool {
    if feet.state & SWIMS != 0 {
        return false;
    }
    let [x, y, z] = feet.place();
    shelves::reaches_ground(world, (x, y, z), lies_at(at), near)
}

// Can a figure be put at a place (its x and y): dry ground, not steep, nothing within a step of it, not in a building? As it would stand there, looking `yaw`.
// The chunks round it have to be settled.
pub fn arrive(world: &World, body: &mut Character, at: &Feet, yaw: u16, near: &mut Vec<Obstacle>) -> Option<Feet> {
    let [x, y, _] = at.place();
    if !world.settled((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, 1) {
        return None;
    }
    let z = world.footing(x, y);
    if world.water_over(x, y) > 0.0 || world.indoors(x, y, z + 1.0) {
        return None;
    }
    for k in 0..8 {
        let a = TWO_PI * (k as f32) / 8.0;
        let h = world.footing(x + 60.0 * (cos(a) as f64), y + 60.0 * (sin(a) as f64));
        if (h - z).abs() > 25.0 {
            return None;
        }
    }
    let (mut px, mut py) = (x, y);
    if world.collide_circle(&mut px, &mut py, BODY_RADIUS + 20.0, z, near) {
        return None;
    }
    body.place(x, y, angle_of(yaw));
    body.ground(world);
    body.ground(world); // (the second time from the height of the first)
    let f = body.feet();
    if f.sound() && f.state & SWIMS == 0 {
        Some(f)
    } else {
        None
    }
}

// The place `east` and `south` of another in game units, both less MIDST, so that MIDST is right there; standing, and looking the same way.
// Only its x and y count: `arrive` says whether one can stand there.
pub const MIDST: u32 = 5000;

pub fn beside(by: &Feet, east: u32, south: u32) -> Feet {
    let p = by.place();
    let mut f = Feet::nowhere();
    f.x = (p[0] + (east as f64) - (MIDST as f64)).to_bits();
    f.y = (p[1] + (south as f64) - (MIDST as f64)).to_bits();
    f.yaw = by.yaw;
    f
}

// The landing as a place.
pub fn home(world: &World) -> Feet {
    let (x, y) = landing(world);
    let mut f = Feet::nowhere();
    f.x = x.to_bits();
    f.y = y.to_bits();
    f
}

// Where the first player comes to: the edge, towards the sea, of the village or hamlet that is nearest to the coast.
pub fn landing(world: &World) -> (f64, f64) {
    let list = towns_of(&world.seed);
    let mut best = (1.0e18, 0.0, 0.0);
    for t in list.iter() {
        let t: &Town = t;
        if t.class != HAMLET && t.class != VILLAGE {
            continue;
        }
        let x = (t.cx as f64) * OMT_F;
        let y = (t.cy as f64) * OMT_F;
        let coast = island::coast_dist(&world.seed, x, y);
        // on the main island, and with streets that do not reach the beach
        if (x * x + y * y).sqrt() > (world.seed.island as f64) || coast < t.r {
            continue;
        }
        if coast < best.0 {
            let up = island::inland(&world.seed, x, y);
            best = (coast, x - up.0 * t.r * 0.8, y - up.1 * t.r * 0.8);
        }
    }
    (best.1, best.2)
}

// The world in one number: the ground, the water and all that stops a walker, walls of rooms included, in a few chunks near the start, at the ski
// lodge and at the landing; and the plan of the whole island, for what stands or lies elsewhere. A client with another number has another
// generator. Builds those chunks; with a world for many its eyes are left there.
pub fn stamp(world: &mut World) -> u32 {
    let (x, y) = landing(world);
    let mut m = Mix::new();
    mix_place(&mut m, world, 0.0, 0.0);
    // (the plan is there once the first chunk is)
    let mut lodge = None;
    match world.cache.laid(&world.seed) {
        Some(net) => {
            mix_plan(&mut m, net);
            lodge = net.lots.iter().find(|l| l.civic == LODGE).map(|l| (l.x, l.y));
            if let Some(park) = net.places.park.as_ref().filter(|_| net.civic) {
                // the park's stairs: ground of their own (statuepark_stairs.rs)
                for k in 0..5 {
                    for v in crate::statuepark_stairs::way(park, k).numbers() {
                        m.long(v);
                    }
                }
            }
        }
        None => m.word(0),
    }
    if world.seed.flow {
        // the falls: ground that is a step here and none there
        if let Some(net) = world.cache.network(&world.seed) {
            for s in net.segs.iter() {
                if s.lip > 0.0 {
                    for v in [s.lip, s.lc, s.ld] {
                        m.long(v);
                    }
                }
            }
        }
    }
    if let Some((x, y)) = lodge {
        mix_place(&mut m, world, x, y);
    }
    // (the landing last: `rules` finds its chunks here)
    mix_place(&mut m, world, x, y);
    let h = m.get();
    (h ^ (h >> 32)) as u32
}

// What is the same here as on the server when both have the same rules for what lies in the houses (survive_loot.rs) and the same ladders (ladders.rs). Right after `stamp`, whose last place
// is still there. A save compares only the stamp, so that a new table does not cost the doors.
pub fn rules(world: &World) -> u32 {
    let (x, y) = landing(world);
    let (cx, cy) = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
    ladders::mix(world, cx, cy, survive_loot::rules(world, cx, cy))
}

// Both in one number, for the handshake.
pub fn sign(stamp: u32, rules: u32) -> u32 {
    stamp ^ rules.rotate_left(16)
}

// Every road, crossing, airfield and lone building of the island, the ground and the floors of the places there is one of, the cable car and the power grid. (The houses in the towns are not in it: their plans are made
// when somebody comes near.)
fn mix_plan(m: &mut Mix, net: &IsleRoads) {
    m.word(net.pieces.len() as u64);
    for p in net.pieces.iter() {
        for v in [p.x1, p.y1, p.x2, p.y2, p.hw, p.d0, p.d1] {
            m.long(v);
        }
    }
    m.word(net.nodes.len() as u64);
    m.word(net.fields.len() as u64);
    for f in net.fields.iter() {
        m.flag(f.ok);
        for v in [f.cx, f.cy, f.dx, f.dy, f.alt, f.side, f.end] {
            m.long(v);
        }
    }
    m.word(net.sites.len() as u64);
    for s in net.sites.iter() {
        m.word(s.2.kind as u64);
        for v in [s.2.x, s.2.y, s.2.z, s.2.half] {
            m.long(v);
        }
    }
    m.word(net.lots.len() as u64);
    for l in net.lots.iter() {
        m.word(l.civic as u64);
        m.flag(l.through);
        for v in [l.x, l.y, l.fx, l.fy, l.w, l.d, l.front_b, l.shift, l.alt, l.px, l.py, l.phw, l.phd] {
            m.long(v);
        }
    }
    for list in [net.standing(), if net.civic { net.places.decks() } else { Vec::new() }] {
        m.word(list.len() as u64);
        for p in list.iter() {
            for v in p.iter() {
                m.long(*v);
            }
        }
    }
    if let Some(lift) = &net.lift {
        m.word(lift.stands.len() as u64);
        for s in lift.stands.iter() {
            for v in [s.x, s.y, s.z, s.rope] {
                m.long(v);
            }
        }
    }
    if let Some(power) = &net.power {
        m.word(power.stands.len() as u64);
        for s in power.stands.iter() {
            m.word(s.kind as u64);
            m.word(s.fate as u64);
            m.flag(s.nest);
            for v in [s.x, s.y, s.z, s.ux, s.uy, s.tall, s.tip] {
                m.long(v);
            }
        }
        m.word(power.spans.len() as u64);
        for s in power.spans.iter() {
            m.word(s.a as u64);
            m.word(s.b as u64);
            m.word(s.parted as u64);
            m.long(s.sag);
        }
        m.word(power.yards.len() as u64);
        for y in power.yards.iter() {
            for v in [y.x, y.y, y.z, y.ux, y.uy, y.low] {
                m.long(v);
            }
        }
    }
}

fn mix_place(m: &mut Mix, world: &mut World, x: f64, y: f64) {
    let p = [(x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32];
    if world.many {
        world.set_eyes(&[p]);
    }
    world.settle(p[0], p[1], 1);
    for dy in -1..2 {
        for dx in -1..2 {
            if let Some(i) = world.get(p[0] + dx, p[1] + dy) {
                mix_chunk(m, world, i);
            }
        }
    }
}

fn mix_chunk(m: &mut Mix, world: &World, i: usize) {
    let c = &world.slots[i];
    for k in 0..121 {
        m.real(c.hn[k]);
        m.real(c.wn[k]);
        m.real(c.rn[k]);
    }
    for v in c.lift.iter() {
        m.word(*v as u64);
    }
    // (not the vehicles of a shared world, which come and go: fleet.rs)
    let fixed = |o: &&Obstacle| o.kind != KIND_CAR && o.kind != KIND_BIKE && o.kind != KIND_PLANE;
    m.word(c.obs.iter().filter(fixed).count() as u64);
    for o in c.obs.iter().filter(fixed) {
        m.word(o.kind as u64);
        for v in [o.x, o.y, o.ux, o.uy, o.hu, o.hv, o.z0, o.top, o.rise] {
            m.long(v);
        }
    }
    m.word(c.open.len() as u64);
    for h in c.open.iter() {
        for w in h.walls.iter() {
            for v in [w.b.a0, w.b.a1, w.b.f0, w.b.f1, w.b.z0, w.b.z1] {
                m.long(v);
            }
        }
        for list in [&h.solid, &h.floors] {
            for b in list.iter() {
                for v in [b.a0, b.a1, b.f0, b.f1, b.z0, b.z1] {
                    m.long(v);
                }
            }
        }
    }
}
