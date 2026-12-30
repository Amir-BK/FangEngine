// survive_foes - the zombies of the survival game: who lives where, where they are, what they are doing, how they walk, their attack,
// being hit by a blow or a car, and the dead. Rules: survival::foe and survival::senses. Owner: the foes slice.
//
// Population: every 1000-unit chunk has its residents, a pure function of the seed, the chunk and the place the life began. A chunk is
// planned once, when it comes within POP_IN chunks of the player and the chunks round it are there (its habitat counts their front
// doors); its residents wait in the chunk's record and are put into the world where the player cannot see it happen. Those that end up
// farther than POP_OUT chunks away go back into the record of the chunk they stand in, as they are. A dead one is not in any record,
// so it stays dead.

use fang::anim::Pose;
use fang::math::{atan2, cos, sin, Mat4, Vec3, PI, TWO_PI};
use fang::rng::Rng;
use survival::blast;
use survival::blaze;
use survival::building;
use survival::framing;
use survival::door::{self, Bash};
use survival::foe::{self, FoeKind};
use survival::item::ItemId;
use survival::senses::{self, Brain, Mind};
use survival::siege::{self, Place};
use worldgen::biome::biome_at;
use worldgen::outposts;
use worldgen::rng::MixRng;
use worldgen::roads::Town;

use crate::digest::Mix;
use crate::lying;
use crate::cardrive::{world_point, HALF_LENGTH, HALF_WIDTH};
use crate::cellways::Cells;
use crate::character::Boom;
use crate::character::{Character, SWIM_IN};
use crate::breakwall::{self, Length, WallHit};
use crate::doors::DoorAt;
use crate::housechange::{self, HouseChange};
use crate::farforest::{in_town, towns_near};
use crate::housewalk::{self, to_local, to_world, Block, Cut, HouseWalk, WallRun, HEAD, STEP_UP};
use crate::ladders::Hold;
use crate::obstacle::{Obstacle, KIND_BOX, KIND_FENCE};
use crate::onslaught::{self, Figure, Onslaught};
use crate::people;
use crate::ragdoll::{self, Bumper, Doll, Kick};
use crate::rigdata::{CLIP_JOG, CLIP_SYNC, CLIP_WALK};
use crate::sites;
use crate::survive::{EventKind, Step, Survival, CHEST};
use crate::survive_npceyes::Heard;
use crate::survive_camp;
use crate::survive_course::{self, Order};
use crate::survive_collapse;
use crate::survive_harm::{By, Harmed};
use crate::survive_npcs::PLAYER;
use crate::survive_rooms::{on_stairs, Rooms};
use crate::survive_sill::Sill;
use crate::town::HouseSpec;
use crate::world::World;
use crate::zombie_pose::{self, Anim, Seen, Slot};

const BLOW: f64 = 0.7; // seconds one swings at a door before the blow lands
const FALL: f64 = 0.6; // seconds a dying one takes to go down
const RISE_LIMIT: f64 = 40.0; // nobody bites another storey
const SEE_RISE: f64 = 260.0; // nor sees something this much higher or lower (an aeroplane)
const EYE: f64 = 50.0; // a zombie's eyes above its feet, times its size
const LOOK_EVERY: f64 = 0.2; // seconds between two looks (and ears) of one zombie
const SIM_FAR: f64 = 2000.0; // farther than this from the player they notice nothing (sim/zombies.js) and only stand and stroll
const TURNS_AT: f64 = 0.7; // of the way to whom it is after: so much nearer somebody else has to be, and it turns to that one
const HALT: f32 = 0.9; // cycles a second at which one that stops brings its feet together
const IDLE_RATE: f64 = 0.24; // idle cycles a second
const SWAY: f32 = 0.05; // radians one that stands about sways forwards and back
const DOWN_MOST: f32 = 4.0; // seconds one that a car knocked down waits at most for its body to lie still before it gets up
const CHUNK: f64 = 1000.0;
const POP_IN: i32 = 3; // residents come with chunks this near (a square), so at least 2000 units off in ordinary walking,
const POP_OUT: i32 = 4; // and are put away beyond this
const POP_SIDE: i32 = 2 * POP_IN + 1;
const PLAN_PER_STEP: usize = 3; // chunks planned in a step
const PLACE_PER_STEP: usize = 7; // chunks whose waiting residents are tried in a step
const ALL_CAP: usize = 700; // where those of a whole island are up at once (Foes::all_up): more than one has
const ROOMS_FAR: i32 = 12; // chunks from the player: one in a house this far off goes back into the record before the house shuts round it (royale.rs, ROOMS_KEEP)
const SHOTS_KEPT: usize = 64; // the latest shots, by which one that comes knows that it goes to one (Foes::shots)
const SIEGE_FROM: f64 = 350.0; // this near where a shot fell in a house, it knows that somebody is in there ...
const SIEGE_NEAR: f64 = 400.0; // ... if he has not gone farther than this from where he fired,
const SIEGE: f64 = 25.0; // and is after him for so many seconds, doors and windows or not
const FRESH: f64 = 3.0; // seconds at the start of a life in which they are put in wherever they live: nothing has been seen yet
const SEEN_FAR: f64 = 1900.0; // after that nobody appears nearer than this in front of the camera with a free line to it,
const NEVER_NEAR: f64 = 300.0; // and nobody this near at all
const VIEW_COS: f64 = 0.5; // the camera's view: 60 degrees to either side
const DAY_CAP: usize = 90; // residents in the world at once: under foe::AWAKE_CAP, so that the night's pack finds room
const NIGHT_CAP: usize = 60;
const PACK_LOST: f64 = 7000.0; // one of a pack left this far behind is gone
const WADE: f64 = 0.5; // the share of its speed in water (biomes.js SHALLOW_SPEED)
const STUCK_AFTER: f64 = 0.2; // seconds pressed against something before the sidestep,
const STUCK_FLIP: f64 = 3.5; // and before it tries the other side
const ANCHOR: f64 = 60.0; // one that wants to walk and does not get this far from a spot
const GIVE_UP: f64 = 8.0; // in this many seconds gives up,
const LOST: f64 = 2.0; // seconds after which one held up in a house looks for a way round the furniture
const REST: f64 = 5.0; // and takes no notice of anything for this long
const ALERT_NOTICE: f64 = 180.0; // nearby idle/wandering zombies alerted when one spots the player
const ALERT_ATTACK: f64 = 240.0; // and when one begins an attack
const CROWD_FLANK_DIST: f64 = 180.0; // range within which another chasing/hunting zombie triggers flanking spread
const FLANK_ANGLES: [f32; 5] = [0.0, 0.24, -0.24, 0.42, -0.42];
const TURN: f32 = 7.0; // radians a second
const FOREVER: f64 = 1.0e18;
const UPSTAIRS: f32 = 0.45; // of those in a house of several storeys (ours: the original has them all on the ground floor)
const SHARED: usize = 6; // the numbers of a chunk's residents, of eight: the last two are for the two in a police station (a bunker's five take more)
const ATTEMPTS: usize = 50; // at finding a resident a place
const CELL: f64 = 64.0; // the neighbour grid: cells wider than two zombies,
const GRID: usize = 80; // this many each way, centred on the player
const NO_CELL: u32 = 0xFFFFFFFF;
pub(crate) const WAY_KEEP: f64 = 0.15; // seconds a way point near a house is kept
const VEHICLE_GIRTH: f64 = 18.0; // half a car's width less the player's own radius: they beat on the door
const BODY: f64 = 11.0; // how wide a walker is taken to be on a way through a house
const GRAPHS: usize = 48; // house graphs kept
const NODES: usize = 40; // points in one, at most
const POST_NEAR: f64 = 30.0; // one that waits at a siege stands when it is so near its post,
const WAIT_BITE: f64 = 6.0;  // and after a bite it is so long before it bites again
const DOLL_MAP_CAP: usize = 256; // power of 2, > 3 * onslaught::DOLLS (72)

// Where a resident belongs.
pub const OUTDOORS: u8 = 0;
pub const INDOORS_WAITING: u8 = 1; // in a house that has not been opened yet: no place in it so far
pub const INDOORS: u8 = 2;

// Whether a ladder has taken it somewhere (Zombie::rung).
pub const GROUNDED: u8 = 0;
pub const GOES_UP: u8 = 1;
pub const GOES_DOWN: u8 = 2;
pub const ALOFT: u8 = 3; // up where one leads
pub const THROUGH: u8 = 4; // in a window (survive_sill.rs)
const LURES: f64 = 800.0; // a lit pipe bomb is heard so far off (half as far through walls),
const LURES_AFTER: f64 = 1.0; // from so many seconds after the throw on,
const LURE_KEEPS: f64 = 110.0; // by all but those who have their prey so near,
const LURE_HASTE: f64 = 1.25; // and they run to it, so much faster than they walk at somebody,
const LURE_STANDS: f64 = 40.0; // and stand round it from so near
const CLIMB: f64 = 30.0; // units a second, of one that walks at CLIMB_WALK; the quicker climb quicker
const CLIMB_WALK: f64 = 98.0;
const CLIMB_ACROSS: f64 = 60.0; // over the edge
const CLIMB_APART: f64 = 64.0; // from one's feet to the next one's on a ladder, and to the player's
const CLIMB_GRAB: f64 = 72.0; // it gets at the legs of a climber over it, and at the head of one under it, from this far

#[derive(Clone, Copy, PartialEq)]
pub enum Move {
    Free,
    Windup,
    Lunge,
    Recover,
}

#[derive(Clone, Copy)]
pub struct Zombie {
    pub id: u32,
    pub kind: FoeKind,
    pub x: f64,
    pub y: f64,
    pub z: f64, // the feet
    pub yaw: f32,
    pub hp: f64,
    pub speed: f64,
    pub mind: Mind,
    pub goal_x: f64,
    pub goal_y: f64,
    pub timer: f64, // of the mind: how long it has left to idle, wander or go to look
    pub act: Move,
    pub act_t: f64, // into `act`
    pub bitten: bool, // this lunge has landed
    pub recover: f64,
    pub stagger: f64, // seconds it still reels
    pub phase: f32,   // of the walk, 0..1
    pub standing: bool, // has stopped, its feet together: drawn standing about, not in the middle of a stride
    pub pack: bool,   // one of the night's pack: it knows where the player is
    pub down: f64,    // seconds since it died; below 0: alive
    pub hunt: f64,    // seconds it still knows where the player is after losing sight
    pub face_x: f64,  // where it looks (unit)
    pub face_y: f64,
    pub sees: bool,   // at its last look it saw the player
    pub look_t: f64,  // seconds to its next look
    pub ready: f64,   // seconds before it may begin another attack
    pub dir_x: f64,   // of the lunge, set when the wind-up starts
    pub dir_y: f64,
    pub moved: f64,   // how far the lunge has gone
    pub stuck: f64,   // seconds pressed against something
    pub side: f64,    // which way it steps round it: 1 or -1
    pub anchor_x: f64,
    pub anchor_y: f64,
    pub idle: f64,    // seconds it has wanted to walk without leaving its anchor
    pub rest: f64,    // seconds it still takes no notice, having given up
    pub knock: f64,   // seconds it is still down, hit by a car
    pub car_wait: f64,
    pub rush: f64, // a brute: seconds of its charge still to come; below zero: since it ended
    pub burn: f64, // seconds it still burns (survive_fire.rs)
    pub resident: bool, // one of the population
    pub home_x: f64,    // where it was first put
    pub home_y: f64,
    pub inside: u8,     // OUTDOORS, INDOORS_WAITING or INDOORS
    pub lot_x: f64,     // the house it lives in (indoors)
    pub lot_y: f64,
    pub way_x: f64,     // the way point it walks to while a house is in the way,
    pub way_y: f64,
    pub way_t: f64,     // and how long it still keeps it
    pub bash: Bash,     // the door it is beating on
    pub kept: f64,      // for how long what the player built has kept it from somebody
    pub back: f64,      // so far behind where it stands it is drawn: its head and arms strike what it is at and do not come through
    pub rung: u8,       // GROUNDED, GOES_UP, GOES_DOWN, ALOFT or THROUGH
    pub sill: Sill,     // the window it climbs through
    pub pathed: bool,   // it finds its way round the furniture of the house it is in (survive_rooms.rs)
    pub anim: Anim,     // how it holds itself (the richer look; drawing only, in no fingerprint)
    pub after: u32,     // whom it is after: 0 the player, else the number of one who is no player (survive_npcs.rs)
    pub siege: Place,   // the way into a house it has chosen (survival::siege)
}

impl Zombie {
    // Where it is drawn, from where it stands.
    fn set_back(&self) -> (f64, f64) {
        if !self.alive() || self.knock > 0.0 || self.climbs() || self.in_window() {
            return (0.0, 0.0);
        }
        (sin(self.yaw) as f64 * self.back, cos(self.yaw) as f64 * self.back)
    }

    pub fn alive(&self) -> bool {
        self.down < 0.0
    }

    // Is it after the player, and not after one of the others?
    pub fn after_player(&self) -> bool {
        self.after == 0 && (self.mind == Mind::Chase || self.mind == Mind::Hunt)
    }

    pub fn climbs(&self) -> bool {
        self.rung == GOES_UP || self.rung == GOES_DOWN
    }

    // Its legs in a step of dt seconds: `rate` walk cycles a second, 0 when it does not walk. One that stops finishes the stride it is
    // in, up to where one foot passes the other.
    pub(crate) fn legs(&mut self, dt: f32, rate: f32) {
        if rate > 0.0 {
            self.standing = false;
            self.phase += dt * rate;
            self.phase -= self.phase.floor();
        } else if !self.standing {
            let clip = if foe::def(self.kind).figure == foe::FIGURE_RUNNER { CLIP_JOG } else { CLIP_WALK };
            let mut left = CLIP_SYNC[clip] - self.phase; // of the cycle, to the next of its two passings
            while left < 0.0 {
                left += 0.5;
            }
            let step = dt * HALT;
            if step >= left {
                self.phase += left;
                self.standing = true;
            } else {
                self.phase += step;
            }
            self.phase -= self.phase.floor();
        }
    }
}

const FALL_EASE: f32 = 0.18; // seconds the richer look takes from what was shown to the falling body

// A fall being eased in what is drawn: the bones shown when it was hit, about (x, y, z), and the seconds gone. Only drawing reads it.
struct Ease {
    id: u32,
    x: f64,
    y: f64,
    z: f64,
    from: Vec<Mat4>,
    t: f32,
}

// Somebody just hit so that they fall: the figure the rules let fall, the one that was shown, and what sends them off.
struct Fling {
    figure: Figure, // of the rules: the same whatever the look and the camera
    shown: Figure,
    kick: Kick,
}

pub(crate) fn blank(id: u32, kind: FoeKind, x: f64, y: f64, z: f64, yaw: f32, speed: f64, mind: Mind, pack: bool) -> Zombie {
    let hunt = if pack {
        FOREVER
    } else if mind == Mind::Hunt {
        senses::HUNT_MEMORY
    } else {
        0.0
    };
    let side = if id & 1 == 0 { 1.0 } else { -1.0 };
    Zombie { id: id, kind: kind, x: x, y: y, z: z, yaw: yaw, hp: foe::def(kind).hp, speed: speed, mind: mind, goal_x: x, goal_y: y, timer: senses::IDLE_MIN, act: Move::Free, act_t: 0.0, bitten: false, recover: 0.0, stagger: 0.0, phase: 0.0, standing: true, pack: pack, down: -1.0, hunt: hunt, face_x: -(sin(yaw) as f64), face_y: -(cos(yaw) as f64), sees: false, look_t: ((id % 12) as f64) / 60.0, ready: 0.0, dir_x: 0.0, dir_y: 0.0, moved: 0.0, stuck: 0.0, side: side, anchor_x: x, anchor_y: y, idle: 0.0, rest: 0.0, knock: 0.0, car_wait: 0.0, rush: -RUSH_REST, burn: 0.0, resident: false, home_x: x, home_y: y, inside: OUTDOORS, lot_x: 0.0, lot_y: 0.0, way_x: x, way_y: y, way_t: 0.0, bash: Bash::none(), kept: 0.0, back: 0.0, rung: GROUNDED, sill: Sill::none(), pathed: false, anim: Anim::none(), after: 0, siege: Place::none() }
}

#[derive(Clone, Copy)]
pub struct Noise {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub radius: f64,
    pub carries: f64, // times the radius, to a zombie's ears (Mode::gunfire)
}

// A dead one that can still be seen (and searched).
#[derive(Clone, Copy)]
pub struct Body {
    pub id: u32,
    pub kind: FoeKind,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub left: f64, // seconds before it is gone
}

// One storey of a house as places to walk by: a point before and behind each inner doorway (2n, 2n+1 of door n), then the points off
// the free ends of its walls (rooms are not all rectangles), and how far it is between two where one can walk straight (else FOREVER).
pub(crate) struct Graph {
    lot_x: f64,
    lot_y: f64,
    floor: usize,
    tick: u32,
    doors: Vec<Cut>,
    pts: Vec<(f64, f64)>,
    link: Vec<f64>,
}

// A chunk's residents that are not in the world.
struct Rec {
    cx: i32,
    cy: i32,
    planned: bool,
    waiting: Vec<Zombie>,
}

fn mix_zombie(z: &Zombie, m: &mut Mix) {
    m.int(z.id as i64);
    m.int(z.kind as i64);
    m.int(z.mind as i64);
    m.int(z.act as i64);
    let v = [z.x, z.y, z.z, z.hp, z.speed, z.goal_x, z.goal_y, z.timer, z.act_t, z.recover, z.stagger, z.down, z.hunt, z.look_t, z.ready, z.stuck, z.rest, z.knock, z.way_t, z.bash.pressed];
    for i in 0..v.len() {
        m.long(v[i]);
    }
    m.real(z.yaw);
    if z.rung != GROUNDED {
        m.int(z.rung as i64);
    }
    if z.in_window() {
        m.long(z.sill.t);
    }
    if z.after != 0 {
        m.int(z.after as i64);
    }
    if z.siege.way != siege::NONE {
        m.int(z.siege.way as i64);
        m.int(z.siege.side as i64);
        m.long(z.siege.at);
        m.long(z.siege.idle);
        m.long(z.siege.waited);
        m.flag(z.siege.again);
    }
    if z.siege.holler > 0.0 {
        m.long(z.siege.holler);
    }
}

pub struct Foes {
    pub list: Vec<Zombie>, // the ones in the world, the fallen among them
    pub fast: bool, // the kinds and speeds of the mode (Survival::set_mode)
    pub kept: bool, // none is put away or lost for being far from the player (stage.rs)
    pub nobody: bool, // no residents: only who is called comes (testmap.rs)
    pub all_up: bool, // those of the whole island are in the world from the start, wherever the player is (foes_everywhere)
    shots: Vec<(f64, f64)>, // where the latest shots fell, while they are all up
    pub notice: f64, // farther than this from everybody they notice nothing: SIM_FAR
    pub noises: Vec<Noise>, // made since the last foes_step, which answers and clears them
    cries: Vec<Noise>, // of those that noticed the player in this step
    pub knocks: Vec<(DoorAt, f64)>, // the blows of this step on doors, and their damage (survive_doors.rs lands and clears them)
    pub stored: usize,      // alive but not in the world (population kept per chunk)
    pub dolls: Vec<Doll>,   // the bodies of the dead and of those a car has knocked down (ragdoll.rs), by who they are
    flings: Vec<Fling>,     // hit in this step: foes_dolls makes their bodies
    far_rng: Rng,           // the dice of those too far away to notice anything: theirs, so that they change nobody's
    pub car_drag: f64,      // what the driven car keeps of its speed after this step's hits (Game::update_horde applies it)
    pub car_cost: f64,      // and what of its condition they cost it
    next_id: u32,
    rng: Rng,
    pub bite_wait: f64, // until the next bite may land
    records: Vec<Rec>, // by (cy, cx)
    start_x: f64,      // where this life began
    start_y: f64,
    pub(crate) age: f64, // seconds since then
    step_t: f64,   // to the next footstep noise
    cursor: usize, // into `around`
    around: Vec<(i32, i32)>, // the chunks of the population square, nearest ring first
    cell_of: Vec<u32>,
    cell_start: Vec<u32>,
    cell_pos: Vec<u32>,
    cell_items: Vec<u32>,
    graphs: Vec<Graph>,
    pub(crate) cells: Cells, // and the ways through what players have built
    rooms: Rooms,
    graph_tick: u32,
    siege: Siege, // who is at which way into a house
    // O(1) id -> index lookup tables (sentinel id == 0; zombie ids start at 1).
    doll_map_id: Vec<u32>,
    doll_map_idx: Vec<u32>,
    list_map_id: Vec<u32>,
    list_map_idx: Vec<u32>,
    // persistent per-frame scratch buffers
    bones_scratch: Vec<Mat4>,
    goal_scratch: Vec<Mat4>,
    from_scratch: Vec<Mat4>,
    drawn_scratch: Vec<Mat4>,
    want_pose: Option<Pose>,
    tmp_pose: Option<Pose>,
    // the richer look: the near ones' own bones (zombie_pose.rs), made at the end of each step
    pub own: Vec<Slot>,
    pub own_most: usize,        // how many may have them
    pub pose_view: Option<[f64; 3]>, // the direction the posing takes the camera to look in, instead of the aim's (for the checks)
    eases: Vec<Ease>,
    rich: bool,                 // the look was on at the last step
    near: Vec<(f64, usize)>,    // working space
}

// What all zombies are told about the player in a step, and about each of the people who are not players.
#[derive(Clone, Copy)]
struct Prey {
    who: u32, // as Zombie::after: 0 the player
    x: f64,
    y: f64,
    z: f64,
    alive: bool,
    in_reach: bool, // on foot, or in a car or plane that stands
    girth: f64,     // of the car or plane it sits in: so much farther off a zombie stands and still gets at it
    sneaking: bool,
    lying: bool, // flat on the ground (docs/design/arms.md)
    mid: f64,    // the height of the middle of the body: what is seen and bitten at
    light: f64,
    house: Option<(usize, usize)>, // the open house the player is in (chunk slot, number)
    perch: Option<(Hold, usize, usize)>, // the ladder the player is on, or that leads to where the player stands, and its house
}

impl Foes {
    // For Game::fingerprint: everything that decides where they go next, those that wait in their chunks included.
    pub(crate) fn mix(&self, m: &mut Mix) {
        m.word(self.rng.state as u64);
        m.word(self.far_rng.state as u64);
        m.int(self.next_id as i64);
        m.long(self.bite_wait);
        m.long(self.car_drag);
        for s in self.shots.iter() {
            m.long(s.0);
            m.long(s.1);
        }
        for i in 0..self.list.len() {
            mix_zombie(&self.list[i], m);
        }
        self.siege.mix(m);
        for r in self.records.iter() {
            m.int(r.cx as i64);
            m.int(r.cy as i64);
            m.flag(r.planned);
            for i in 0..r.waiting.len() {
                mix_zombie(&r.waiting[i], m);
            }
        }
        for d in self.dolls.iter() {
            m.int(d.id as i64);
            m.flag(d.awake);
            m.long(d.x);
            m.long(d.y);
            m.long(d.z);
        }
    }

    pub fn new(seed: u32) -> Foes {
        let mut around: Vec<(i32, i32)> = Vec::new();
        for ring in 0..(POP_IN + 1) {
            for dy in -ring..(ring + 1) {
                for dx in -ring..(ring + 1) {
                    if dx.abs().max(dy.abs()) == ring {
                        around.push((dx, dy));
                    }
                }
            }
        }
        let mut cell_start: Vec<u32> = Vec::new();
        let mut cell_pos: Vec<u32> = Vec::new();
        for _c in 0..(GRID * GRID) {
            cell_start.push(0);
            cell_pos.push(0);
        }
        cell_start.push(0);
        Foes { list: Vec::new(), fast: true, kept: false, nobody: false, all_up: false, shots: Vec::new(), notice: SIM_FAR, noises: Vec::new(), cries: Vec::new(), knocks: Vec::new(), stored: 0, dolls: Vec::new(), flings: Vec::new(), far_rng: Rng::new((seed ^ 0x5bd1e995) | 1), car_drag: 1.0, car_cost: 0.0, next_id: 1, rng: Rng::new(seed | 1), bite_wait: 0.0, records: Vec::new(), start_x: 0.0, start_y: 0.0, age: 0.0, step_t: 0.0, cursor: 0, around: around, cell_of: Vec::new(), cell_start: cell_start, cell_pos: cell_pos, cell_items: Vec::new(), graphs: Vec::new(), cells: Cells::new(), rooms: Rooms::new(), graph_tick: 0, siege: Siege::new(), doll_map_id: vec![0; DOLL_MAP_CAP], doll_map_idx: vec![0; DOLL_MAP_CAP], list_map_id: vec![0; DOLL_MAP_CAP], list_map_idx: vec![0; DOLL_MAP_CAP], bones_scratch: Vec::new(), goal_scratch: Vec::new(), from_scratch: Vec::new(), drawn_scratch: Vec::new(), want_pose: None, tmp_pose: None, own: Vec::new(), own_most: zombie_pose::OWN, pose_view: None, eases: Vec::new(), rich: false, near: Vec::new() }
    }

    fn rebuild_doll_map(&mut self) {
        let mask = self.doll_map_id.len() - 1;
        for i in 0..self.doll_map_id.len() {
            self.doll_map_id[i] = 0;
        }
        for k in 0..self.dolls.len() {
            let id = self.dolls[k].id;
            let mut slot = (id.wrapping_mul(0x9E3779B1) as usize) & mask;
            while self.doll_map_id[slot] != 0 {
                slot = (slot + 1) & mask;
            }
            self.doll_map_id[slot] = id;
            self.doll_map_idx[slot] = k as u32;
        }
    }

    pub(crate) fn doll_index(&self, id: u32) -> Option<usize> {
        let mask = self.doll_map_id.len() - 1;
        let mut slot = (id.wrapping_mul(0x9E3779B1) as usize) & mask;
        loop {
            let cur = self.doll_map_id[slot];
            if cur == 0 {
                return None;
            }
            if cur == id {
                return Some(self.doll_map_idx[slot] as usize);
            }
            slot = (slot + 1) & mask;
        }
    }

    fn doll_map_insert(&mut self, id: u32, idx: usize) {
        let mask = self.doll_map_id.len() - 1;
        let mut slot = (id.wrapping_mul(0x9E3779B1) as usize) & mask;
        while self.doll_map_id[slot] != 0 && self.doll_map_id[slot] != id {
            slot = (slot + 1) & mask;
        }
        self.doll_map_id[slot] = id;
        self.doll_map_idx[slot] = idx as u32;
    }

    fn rebuild_list_map(&mut self) {
        let need = self.list.len().saturating_mul(2);
        let mut cap = self.list_map_id.len();
        if cap < need {
            while cap < need {
                cap *= 2;
            }
            self.list_map_id = vec![0; cap];
            self.list_map_idx = vec![0; cap];
        } else {
            for i in 0..cap {
                self.list_map_id[i] = 0;
            }
        }
        let mask = cap - 1;
        for i in 0..self.list.len() {
            let id = self.list[i].id;
            let mut slot = (id.wrapping_mul(0x9E3779B1) as usize) & mask;
            while self.list_map_id[slot] != 0 {
                slot = (slot + 1) & mask;
            }
            self.list_map_id[slot] = id;
            self.list_map_idx[slot] = i as u32;
        }
    }

    fn list_index(&self, id: u32) -> Option<usize> {
        let mask = self.list_map_id.len() - 1;
        let mut slot = (id.wrapping_mul(0x9E3779B1) as usize) & mask;
        loop {
            let cur = self.list_map_id[slot];
            if cur == 0 {
                return None;
            }
            if cur == id {
                return Some(self.list_map_idx[slot] as usize);
            }
            slot = (slot + 1) & mask;
        }
    }

    // Puts a zombie into the world (a switched-off kind becomes a walker). Answers its id.
    pub fn spawn(&mut self, kind: FoeKind, x: f64, y: f64, z: f64, yaw: f32, mind: Mind, pack: bool) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let (usual, wide) = foe::pace(kind, self.fast);
        let speed = usual + (self.rng.next_f32() as f64 - 0.5) * wide;
        let mut born = blank(id, kind, x, y, z, yaw, speed, mind, pack);
        born.phase = self.rng.next_f32();
        born.timer = senses::idle_time(self.rng.next_f32() as f64);
        self.list.push(born);
        id
    }

    // Alive and in the world: those that are stepped.
    pub fn awake(&self) -> usize {
        let mut n = 0;
        for i in 0..self.list.len() {
            if self.list[i].alive() {
                n += 1;
            }
        }
        n
    }

    // Stealth awareness indicator: 0 hidden, 1 caution (investigating/hunting), 2 spotted (seen/chasing).
    pub fn alert_level(&self) -> u8 {
        let mut lvl = 0u8;
        for i in 0..self.list.len() {
            let z = self.list[i];
            if !z.alive() {
                continue;
            }
            if z.sees || z.mind == Mind::Chase {
                return 2;
            }
            if z.mind == Mind::Hunt || z.mind == Mind::Investigate {
                lvl = 1;
            }
        }
        lvl
    }

    // All that are alive.
    pub fn alive(&self) -> usize {
        self.awake() + self.stored
    }

    // A noise at a point, heard by those within its radius (survival::senses::hears), each once.
    pub fn noise(&mut self, x: f64, y: f64, z: f64, radius: f64) {
        self.noises.push(Noise { x: x, y: y, z: z, radius: radius, carries: 1.0 });
    }

    // Idle/wandering/investigating outdoor zombies turn toward nearby live non-crow animals and strike them if within melee reach.
    // Never redirects zombies already chasing or attacking the player.
    pub fn notice_wildlife(&mut self, animals: &mut [crate::wildlife::Animal], _dt: f64) {
        if animals.is_empty() {
            return;
        }
        const NOTICE_RANGE: f64 = 260.0;
        const REACH: f64 = 44.0;
        const DAMAGE: f64 = 22.0;
        const COOLDOWN: f64 = 1.2;
        for z in self.list.iter_mut() {
            if !z.alive() || z.inside != OUTDOORS || z.act != Move::Free || z.knock > 0.0 || z.rung != GROUNDED {
                continue;
            }
            if z.mind != Mind::Idle && z.mind != Mind::Wander && z.mind != Mind::Investigate {
                continue;
            }
            let mut best: Option<(usize, f64)> = None;
            for (i, a) in animals.iter().enumerate() {
                if !a.alive() || a.kind == crate::wildlife::CROW || (a.z - z.z).abs() > 80.0 {
                    continue;
                }
                let dx = a.x - z.x;
                let dy = a.y - z.y;
                let d = (dx * dx + dy * dy).sqrt();
                if d <= NOTICE_RANGE && best.map_or(true, |b| d < b.1) {
                    best = Some((i, d));
                }
            }
            if let Some((i, d)) = best {
                let ax = animals[i].x;
                let ay = animals[i].y;
                z.mind = Mind::Investigate;
                z.goal_x = ax;
                z.goal_y = ay;
                z.timer = 4.0;
                if d <= REACH && z.ready <= 0.0 {
                    animals[i].hurt(DAMAGE);
                    z.ready = COOLDOWN;
                    z.act = Move::Recover;
                    z.act_t = 0.0;
                }
            }
        }
    }

    // A shot, which zombies hear so many times farther.
    pub fn shot(&mut self, x: f64, y: f64, z: f64, radius: f64, carries: f64) {
        self.noises.push(Noise { x: x, y: y, z: z, radius: radius, carries: carries });
        if self.all_up {
            if self.shots.len() >= SHOTS_KEPT {
                self.shots.remove(0);
            }
            self.shots.push((x, y));
        }
    }

    // The dead that still lie, at most foe::BODIES_CAP, into `out` (which is emptied first).
    pub fn bodies(&self, out: &mut Vec<Body>) {
        out.clear();
        for i in 0..self.list.len() {
            let z = self.list[i];
            if !z.alive() && out.len() < foe::BODIES_CAP {
                out.push(Body { id: z.id, kind: z.kind, x: z.x, y: z.y, z: z.z, left: (foe::BODY_STAYS - z.down).max(0.0) });
            }
        }
    }

    // The residents waiting outside the world, appended to `out`, in the order of their chunks.
    pub fn waiting(&self, out: &mut Vec<Zombie>) {
        for r in 0..self.records.len() {
            for i in 0..self.records[r].waiting.len() {
                out.push(self.records[r].waiting[i]);
            }
        }
    }

    // The first living zombie the line from `from` along the unit vector `dir` meets within `reach` (each a standing cylinder), and
    // how far that is. Walls are the caller's to ask about.
    pub fn ray_hit(&self, from: [f64; 3], dir: [f64; 3], reach: f64) -> Option<(usize, f64)> {
        let mut best: Option<(usize, f64)> = None;
        let mut near = reach;
        let flat = dir[0] * dir[0] + dir[1] * dir[1];
        if flat < 1.0e-9 {
            return None;
        }
        for i in 0..self.list.len() {
            let z = self.list[i];
            if !z.alive() {
                continue;
            }
            let def = foe::def(z.kind);
            let dx = from[0] - z.x;
            let dy = from[1] - z.y;
            let b = dx * dir[0] + dy * dir[1];
            let c = dx * dx + dy * dy - def.radius * def.radius;
            let disc = b * b - flat * c;
            if disc <= 0.0 {
                continue;
            }
            let t = ((-b - disc.sqrt()) / flat).max(0.0);
            if t > near || (-b + disc.sqrt()) < 0.0 {
                continue;
            }
            let h = from[2] + dir[2] * t - z.z;
            let tall = if z.knock > foe::GET_UP_SECONDS { 20.0 } else { 62.0 * def.scale };
            if h < 0.0 || h > tall {
                continue;
            }
            near = t;
            best = Some((i, t));
        }
        best
    }

    // Everybody under this house, which has just given way, in the world or waiting: gone, with nothing left to search. Returns the living ones.
    pub(crate) fn bury(&mut self, s: &HouseSpec) -> Vec<Zombie> {
        let mut died: Vec<Zombie> = Vec::new();
        let is_under = |z: &Zombie| {
            // (one that waits to be given its place in the house has none yet; one in a window is half out of it)
            if z.inside == INDOORS_WAITING {
                z.lot_x == s.lcx && z.lot_y == s.lcy
            } else {
                survive_collapse::under(s, z.x, z.y, z.z, if z.in_window() { wall_radius(z.kind) + 8.0 } else { 0.0 }) == survive_collapse::INSIDE
            }
        };
        let mut write = 0;
        for read in 0..self.list.len() {
            let z = self.list[read];
            if !is_under(&z) {
                self.list[write] = z;
                write += 1;
            } else if z.alive() {
                died.push(z);
            }
        }
        self.list.truncate(write);
        for r in 0..self.records.len() {
            let mut write = 0;
            for read in 0..self.records[r].waiting.len() {
                let z = self.records[r].waiting[read];
                if !is_under(&z) {
                    self.records[r].waiting[write] = z;
                    write += 1;
                } else if z.alive() {
                    died.push(z);
                }
            }
            self.records[r].waiting.truncate(write);
        }
        died
    }

    // Houses changed (survive.rs, follow_houses), at once: those who live in a changed one are out of doors.
    pub(crate) fn turn_out(&mut self, world: &mut World, change: &mut HouseChange) {
        for i in 0..self.list.len() {
            let mut z = self.list[i];
            turned_out(&mut z, world, change);
            self.list[i] = z;
        }
        for r in 0..self.records.len() {
            for i in 0..self.records[r].waiting.len() {
                let mut z = self.records[r].waiting[i];
                turned_out(&mut z, world, change);
                self.records[r].waiting[i] = z;
            }
        }
        self.graphs.clear();
        self.rooms.clear();
        self.cells.clear();
    }

    // Furniture changed (survive.rs, follow_furniture) and the chunks are built again: everybody who stands in a piece that stops
    // walkers, in the world or waiting, is put out of it.
    pub(crate) fn follow_furniture(&mut self, world: &mut World) {
        for i in 0..self.list.len() {
            let mut z = self.list[i];
            if z.alive() {
                out_of_furniture(&mut z, world);
                self.list[i] = z;
            }
        }
        for r in 0..self.records.len() {
            for i in 0..self.records[r].waiting.len() {
                let mut z = self.records[r].waiting[i];
                out_of_furniture(&mut z, world);
                self.records[r].waiting[i] = z;
            }
        }
        self.graphs.clear();
        self.rooms.clear();
        self.cells.clear();
    }

    // The ways through houses are found anew where somebody walks.
    pub(crate) fn forget_ways(&mut self) {
        self.graphs.clear();
        self.rooms.clear();
        self.cells.clear();
    }

    // Then, when the chunks are built again: everybody, in the world or waiting, and the bodies.
    pub(crate) fn follow_houses(&mut self, world: &mut World, change: &mut HouseChange) {
        for i in 0..self.list.len() {
            let mut z = self.list[i];
            house_moved(&mut z, world, change);
            self.list[i] = z;
        }
        for r in 0..self.records.len() {
            for i in 0..self.records[r].waiting.len() {
                let mut z = self.records[r].waiting[i];
                house_moved(&mut z, world, change);
                self.records[r].waiting[i] = z;
            }
        }
        // a body sleeps where it came to rest: one in or by a changed house falls, or lies again
        const BY_IT: f64 = 250.0;
        for k in 0..self.dolls.len() {
            let (x, y) = (self.dolls[k].x, self.dolls[k].y);
            let new = change.over(world, x, y, 12.0, true);
            if let Some(h) = new {
                let (bx, by) = housechange::beside(&h, x, y, 30.0);
                self.dolls[k].stir(bx - x, by - y);
            } else if change.over(world, x, y, BY_IT, true).is_some() || change.over(world, x, y, BY_IT, false).is_some() {
                self.dolls[k].stir(0.0, 0.0);
            }
        }
        self.graphs.clear();
        self.rooms.clear();
        self.cells.clear();
    }

    // Is there a record of the chunk, and at which place is it (or would it be)?
    fn record(&self, cx: i32, cy: i32) -> (bool, usize) {
        let mut lo = 0;
        let mut hi = self.records.len();
        while lo < hi {
            let mid = (lo + hi) / 2;
            let r = &self.records[mid];
            if r.cy < cy || (r.cy == cy && r.cx < cx) {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        (lo < self.records.len() && self.records[lo].cx == cx && self.records[lo].cy == cy, lo)
    }

    fn record_at(&mut self, cx: i32, cy: i32) -> usize {
        let (found, at) = self.record(cx, cy);
        if !found {
            self.records.insert(at, Rec { cx: cx, cy: cy, planned: false, waiting: Vec::new() });
        }
        at
    }

    // Takes zombie `i` of the list out of the world into the record of the chunk it stands in.
    fn put_away(&mut self, i: usize) {
        let mut z = self.list.remove(i);
        z.mind = Mind::Idle;
        z.act = Move::Free;
        z.sees = false;
        z.hunt = 0.0;
        z.stagger = 0.0;
        z.knock = 0.0;
        z.siege = Place::none();
        z.let_go();
        let at = self.record_at(chunk_of(z.x), chunk_of(z.y));
        self.records[at].waiting.push(z);
    }
}

// The next point on zombie `z`'s way to its end of a ladder.
fn ladder_way(graphs: &mut Vec<Graph>, graph_tick: &mut u32, world: &World, z: &Zombie, l: &(Hold, usize, usize, bool)) -> (f64, f64, bool) {
    let (h, slot, k, up) = l;
    if !*up {
        let top = h.at(0.0, -h.over);
        return (top.0, top.1, true);
    }
    let foot = h.at(0.0, 2.0);
    let r = wall_radius(z.kind);
    let indoors = house_at(world, foot.0, foot.1, h.foot).is_some(); // (a loft's)
    if indoors || house_at(world, z.x, z.y, z.z).is_some() {
        let way = route(graphs, graph_tick, world, [z.x, z.y, z.z], [foot.0, foot.1, h.foot], r, if indoors { Some((*slot, *k)) } else { None }, None);
        return (way.0, way.1, true);
    }
    let house = &world.slots[*slot].open[*k];
    let next = round_the_house(house, to_local(&house.spec, z.x, z.y), to_local(&house.spec, foot.0, foot.1), r);
    let w = to_world(&house.spec, next.0, next.1);
    (w.0, w.1, true)
}

// The deepest water a foe of a kind goes into: where one swims from, and less for the small, so that their heads stay out.
pub(crate) fn most_deep(kind: FoeKind) -> f64 {
    SWIM_IN * foe::def(kind).scale.min(1.0)
}

// How far under the still surface its feet are held at the most: with the deep sea as deep as it goes (and whoever is thrown in
// further stands with the head out); without it they are lifted in the shallows as they always were.
pub(crate) fn under(world: &World, kind: FoeKind) -> f64 {
    if world.sea {
        most_deep(kind)
    } else {
        25.0
    }
}

// With the deep sea, where a step from `from` to `to` may end: not in water one would have to swim in, unless it leads out of it.
// Where the step is refused, the part of it along one axis is tried if that is most of it, so that they move along the shore.
// The bool: it was the water that held it.
pub(crate) fn ashore(world: &World, kind: FoeKind, from: (f64, f64), to: (f64, f64)) -> (f64, f64, bool) {
    if !world.sea {
        return (to.0, to.1, false);
    }
    let over = world.water_over(to.0, to.1);
    let most = most_deep(kind);
    if over <= most {
        return (to.0, to.1, false);
    }
    let was = world.water_over(from.0, from.1);
    if over < was {
        return (to.0, to.1, false);
    }
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    let least = 0.4 * (dx * dx + dy * dy).sqrt();
    let may = |x: f64, y: f64| {
        let o = world.water_over(x, y);
        o <= most || o < was
    };
    if dx.abs() >= least && may(to.0, from.1) {
        return (to.0, from.1, true);
    }
    if dy.abs() >= least && may(from.0, to.1) {
        return (from.0, to.1, true);
    }
    (from.0, from.1, true)
}

// The way out of water that is too deep, for one that was thrown in: towards the shallowest of eight places round it.
pub(crate) fn wade_out(world: &World, x: f64, y: f64, step: f64) -> (f64, f64) {
    let mut best = world.water_over(x, y);
    let mut to = (0.0, 0.0);
    for k in 0..8 {
        let a = (k as f32) * TWO_PI / 8.0;
        let (ux, uy) = (cos(a) as f64, sin(a) as f64);
        let o = world.water_over(x + ux * 200.0, y + uy * 200.0);
        if o < best {
            best = o;
            to = (ux * step, uy * step);
        }
    }
    to
}

pub(crate) fn chunk_of(v: f64) -> i32 {
    (v / CHUNK).floor() as i32
}

pub(crate) fn turned(yaw: f32, want: f32, most: f32) -> f32 {
    let mut d = want - yaw;
    while d > PI {
        d -= 2.0 * PI;
    }
    while d < -PI {
        d += 2.0 * PI;
    }
    yaw + d.max(-most).min(most)
}

pub(crate) fn flat(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    ((bx - ax) * (bx - ax) + (by - ay) * (by - ay)).sqrt()
}

// How far back it is drawn from where it stands: at a shut door, and at a wall that somebody built, by how near that is.
fn foe_back(world: &World, z: &Zombie) -> f64 {
    let scale = foe::def(z.kind).scale;
    let mut back = if z.bash.pressed > 0.0 { DOOR_BACK * scale } else { 0.0 };
    let far = if z.act == Move::Free { ARMS } else { ARMS_BITE } * scale;
    if let Some((t, i)) = world.blocks.barrier((z.x, z.y), (z.x - sin(z.yaw) as f64 * far, z.y - cos(z.yaw) as f64 * far), z.z, HANDS * scale) {
        // (between the posts of a bare frame they do reach through)
        if framing::stage_of(world.blocks.list[i].kind) > 1 {
            back = back.max((1.0 - t) * far);
        }
    }
    if back > 0.0 {
        // (and not into what is behind it)
        let (r, long) = (wall_radius(z.kind), back + 1.0);
        if let Some((t, _i)) = world.blocks.barrier((z.x, z.y), (z.x + sin(z.yaw) as f64 * long, z.y + cos(z.yaw) as f64 * long), z.z, r * 0.9) {
            back = back.min(t * long);
        }
    }
    back
}

// The radius a zombie takes to walls and trees: less than its body, as in the crowd of the onslaught, so that it fits a door.
pub fn wall_radius(kind: FoeKind) -> f64 {
    (foe::def(kind).radius * 0.6).min(12.0)
}

// Walk cycles a second at which the feet of one that goes at `pace` do not slide.
pub(crate) fn foe_cycles(crowd: &Onslaught, kind: FoeKind, pace: f64) -> f32 {
    let def = foe::def(kind);
    crowd.cycle_rate(def.figure == foe::FIGURE_RUNNER, pace as f32, def.scale as f32)
}

const WAYS_OUT: [(f64, f64); 8] = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (0.7, 0.7), (-0.7, 0.7), (0.7, -0.7), (-0.7, -0.7)];

// ---- houses ---------------------------------------------------------------------------------------------------------------

// The house a box obstacle stands for, as far as the box says it (its looks are not in there).
fn spec_of(o: &Obstacle) -> HouseSpec {
    let fx = o.uy;
    let fy = -o.ux;
    let dx = o.x - o.lot_x;
    let dy = o.y - o.lot_y;
    let base = o.z0 + 10.0;
    let d = o.hv * 2.0;
    HouseSpec { civic: o.civic, lcx: o.lot_x, lcy: o.lot_y, fx: fx, fy: fy, w: o.hu * 2.0, d: d, front_b: dx * fx + dy * fy + d * 0.5, shift: dx * o.ux + dy * o.uy, storeys: crate::sites::storeys_in(o.civic, o.top - base), wi: 0, ri: 0, pitched: false, ridge_lat: false, base: base, door_side: o.door_side }
}

// The houses whose lot is in a loaded chunk, appended to `out`.
fn own_houses(world: &World, cx: i32, cy: i32, out: &mut Vec<HouseSpec>) {
    if let Some(i) = world.get(cx, cy) {
        let obs = &world.slots[i].obs;
        for k in 0..obs.len() {
            let o = &obs[k];
            // (nobody lives in a barn)
            if o.kind == KIND_BOX && o.house && !crate::sites::of_sites(o.civic) && !crate::barn::is(o.civic) && o.own_cx == cx && o.own_cy == cy {
                out.push(spec_of(o));
            }
        }
    }
}

// The chunk that draws a lot's house, which has its rooms. For an organic lot that is the chunk of the house's middle, often not the
// lot's own; the house's box, which every chunk near it has, says which. Without such a box (the house is gone) it is the lot's own.
fn drawn_in(world: &World, lot_x: f64, lot_y: f64) -> Option<usize> {
    if let Some(d) = world.deep.filter(|d| d.house.lcx == lot_x && d.house.lcy == lot_y) {
        return world.get(chunk_of(d.at.0), chunk_of(d.at.1)); // the bunker: its hut's
    }
    let own = world.get(chunk_of(lot_x), chunk_of(lot_y));
    if let Some(i) = own {
        let obs = &world.slots[i].obs;
        for k in 0..obs.len() {
            let o = &obs[k];
            if o.kind == KIND_BOX && o.house && o.lot_x == lot_x && o.lot_y == lot_y {
                return world.get(o.own_cx, o.own_cy);
            }
        }
    }
    own
}

// The open house of a lot: its chunk's slot and its number there.
pub(crate) fn open_house(world: &World, lot_x: f64, lot_y: f64) -> Option<(usize, usize)> {
    if let Some(i) = drawn_in(world, lot_x, lot_y) {
        let open = &world.slots[i].open;
        for k in 0..open.len() {
            if open[k].spec.lcx == lot_x && open[k].spec.lcy == lot_y {
                return Some((i, k));
            }
        }
    }
    None
}

// What a zombie was walking to, or keeps to, is where it is now.
fn stay_here(z: &mut Zombie) {
    z.goal_x = z.x;
    z.goal_y = z.y;
    z.anchor_x = z.x;
    z.anchor_y = z.y;
    z.home_x = z.x;
    z.home_y = z.y;
    z.way_x = z.x;
    z.way_y = z.y;
    z.way_t = 0.0;
}

// One whose own house changed is out of doors from here on, a resident still.
fn turned_out(z: &mut Zombie, world: &mut World, change: &mut HouseChange) -> bool {
    let out = z.inside != OUTDOORS && change.renamed(world, z.lot_x, z.lot_y);
    if out {
        z.inside = OUTDOORS;
        stay_here(z);
    }
    out
}

// A zombie after houses changed and their chunks are built again: one in a new house's way is put beside it, and whoever is out of
// doors stands on what is there now.
fn house_moved(z: &mut Zombie, world: &mut World, change: &mut HouseChange) {
    // (one drawn for a chunk in the meantime, from a house that still stood)
    let mut moved = turned_out(z, world, change);
    if z.inside != OUTDOORS {
        return;
    }
    let r = wall_radius(z.kind);
    if let Some(h) = change.over(world, z.x, z.y, r, true) {
        let (x, y) = housechange::beside(&h, z.x, z.y, r);
        z.x = x;
        z.y = y;
        moved = true;
    }
    // what it was walking to, or keeps to, may be a room of the new house
    if moved || change.over(world, z.anchor_x, z.anchor_y, r, true).is_some() || change.over(world, z.home_x, z.home_y, r, true).is_some() {
        stay_here(z);
    }
    if world.has(chunk_of(z.x), chunk_of(z.y)) {
        z.z = world.floor_under(z.x, z.y, z.z);
    }
}

// May one that stood at `from` in the house `h` be put at `to`: indoors on the same floor, touching nothing, no wall or shut door
// between?
fn clear_spot(h: &HouseWalk, from: (f64, f64), to: (f64, f64), z: f64, r: f64) -> bool {
    let floor = match h.surface(to.0, to.1, z) {
        Some((v, true)) => (v - z).abs() < 4.0,
        _ => false,
    };
    let (mut x, mut y) = to;
    // (low down, under every window)
    floor && !h.push(&mut x, &mut y, r - 0.5, z) && h.sight([from.0, from.1, z + 10.0], [to.0, to.1, z + 10.0]) >= 1.0
}

// One who stands in a piece of furniture that stops walkers is put out of it by the collision there is; if that takes it through a
// wall or leaves it in something, to the nearest clear place instead.
fn out_of_furniture(z: &mut Zombie, world: &mut World) {
    let (i, k) = match house_at(world, z.x, z.y, z.z) {
        Some(v) => v,
        None => return,
    };
    let r = wall_radius(z.kind);
    let (a, f) = housewalk::to_local(&world.slots[i].open[k].spec, z.x, z.y);
    if !world.slots[i].open[k].pieces.iter().any(|b| housewalk::holds(b, a, f, z.z, r)) {
        return;
    }
    let from = (z.x, z.y);
    let (mut x, mut y) = from;
    let mut scratch = Vec::new();
    world.collide_circle(&mut x, &mut y, r, z.z, &mut scratch);
    let h = &world.slots[i].open[k];
    let mut to = if clear_spot(h, from, (x, y), z.z, r) { Some((x, y)) } else { None };
    let mut far = 6.0;
    while to.is_none() && far <= 240.0 {
        for d in WAYS_OUT {
            let c = (from.0 + d.0 * far, from.1 + d.1 * far);
            if to.is_none() && clear_spot(h, from, c, z.z, r) {
                to = Some(c);
            }
        }
        far += 6.0;
    }
    if let Some(c) = to {
        z.x = c.0;
        z.y = c.1;
        stay_here(z);
    }
}

// The open house a point (feet at z) is in.
pub(crate) fn house_at(world: &World, x: f64, y: f64, z: f64) -> Option<(usize, usize)> {
    if !world.houses {
        return None;
    }
    let cx = chunk_of(x);
    let cy = chunk_of(y);
    for dy in -1..2 {
        for dx in -1..2 {
            if let Some(i) = world.get(cx + dx, cy + dy) {
                let open = &world.slots[i].open;
                for k in 0..open.len() {
                    if open[k].indoors(x, y, z + 30.0) {
                        return Some((i, k));
                    }
                }
            }
        }
    }
    None
}

// The point `v` across the wall of a doorway, in its middle, in the house's frame.
fn across(c: &Cut, v: f64) -> (f64, f64) {
    let mid = (c.lo + c.hi) * 0.5;
    if c.along_i {
        (mid, v)
    } else {
        (v, mid)
    }
}

// Is (a, f) in the passage of a doorway, so that walking straight through is safe?
fn in_doorway(c: &Cut, a: f64, f: f64) -> bool {
    let (u, v) = if c.along_i { (a, f) } else { (f, a) };
    (u - (c.lo + c.hi) * 0.5).abs() < (c.hi - c.lo) * 0.5 - 10.0 && v > c.t0 - 30.0 && v < c.t1 + 30.0
}

// The points outside and inside an outer doorway, `clear` from the wall's two faces.
fn door_points(c: &Cut, clear: f64) -> ((f64, f64), (f64, f64)) {
    if c.side == 0 || c.side == 2 {
        (across(c, c.t0 - clear), across(c, c.t1 + clear))
    } else {
        (across(c, c.t1 + clear), across(c, c.t0 - clear))
    }
}

// Does the stretch from p to q go through the rectangle from `lo` to `hi`?
fn meets(lo: [f64; 2], hi: [f64; 2], p: (f64, f64), q: (f64, f64)) -> bool {
    let from = [p.0, p.1];
    let to = [q.0, q.1];
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    for k in 0..2 {
        let d = to[k] - from[k];
        if d.abs() < 1.0e-9 {
            if from[k] <= lo[k] || from[k] >= hi[k] {
                return false;
            }
            continue;
        }
        let u = (lo[k] - from[k]) / d;
        let v = (hi[k] - from[k]) / d;
        t0 = t0.max(u.min(v));
        t1 = t1.min(u.max(v));
    }
    t0 < t1
}

// Does the stretch from p to q go through the footprint of the house widened by `m`?
fn crosses(h: &HouseWalk, p: (f64, f64), q: (f64, f64), m: f64) -> bool {
    meets([h.a0 - m, h.f0 - m], [h.a1 + m, h.f1 + m], p, q)
}

// The next point on the way from p to q round the outside of a house: q itself, or a corner of it.
fn round_the_house(h: &HouseWalk, p: (f64, f64), q: (f64, f64), r: f64) -> (f64, f64) {
    way_round(h, p, q, r).0
}

// The same, and how long the way round is.
fn way_round(h: &HouseWalk, p: (f64, f64), q: (f64, f64), r: f64) -> ((f64, f64), f64) {
    let solid = r * 0.7;
    if !crosses(h, p, q, solid) {
        return (q, flat(p.0, p.1, q.0, q.1));
    }
    let m = r + 16.0;
    let corners = [(h.a0 - m, h.f0 - m), (h.a1 + m, h.f0 - m), (h.a1 + m, h.f1 + m), (h.a0 - m, h.f1 + m)];
    let mut best = FOREVER;
    let mut go = q;
    for i in 0..4 {
        let c = corners[i];
        if flat(p.0, p.1, c.0, c.1) < 14.0 || crosses(h, p, c, solid) {
            continue;
        }
        let mut rest = FOREVER;
        if !crosses(h, c, q, solid) {
            rest = flat(c.0, c.1, q.0, q.1);
        } else {
            for j in 0..4 {
                let n = corners[j];
                if j != i && !crosses(h, c, n, solid) && !crosses(h, n, q, solid) {
                    rest = rest.min(flat(c.0, c.1, n.0, n.1) + flat(n.0, n.1, q.0, q.1));
                }
            }
            if rest >= FOREVER {
                rest = 4000.0 + flat(c.0, c.1, q.0, q.1); // two more corners: it will see from there
            }
        }
        let cost = flat(p.0, p.1, c.0, c.1) + rest;
        if cost < best {
            best = cost;
            go = c;
        }
    }
    (go, if best < FOREVER { best } else { flat(p.0, p.1, q.0, q.1) })
}

// The storey of a house that feet at z stand on.
fn storey_of(h: &HouseWalk, z: f64) -> usize {
    let mut k = 0;
    while k + 1 < h.storeys && z > h.floor_z(k + 1) - 20.0 {
        k += 1;
    }
    k
}

// Can a body of radius r walk straight from p to q (house frame) at height z: the middle line and one along each side are free?
// Shut doors do not count: the way goes through them, and who gets there has to break them down.
fn walkable(h: &HouseWalk, p: (f64, f64), q: (f64, f64), z: f64, floor: usize, r: f64) -> bool {
    let len = flat(p.0, p.1, q.0, q.1);
    if len < 1.0e-6 {
        return true;
    }
    // round a stair, not into its side
    for i in 0..h.stairs.len() {
        let s = h.stairs[i];
        // (who has just stepped off it is within the 4 round it, and must get away)
        let wide = Block::new(s.b.a0 - 4.0, s.b.a1 + 4.0, s.b.f0 - 4.0, s.b.f1 + 4.0, s.b.z0, s.b.z1);
        let b = if wide.has(p.0, p.1) || wide.has(q.0, q.1) { s.b } else { wide };
        if s.floor == floor && !s.b.has(p.0, p.1) && !s.b.has(q.0, q.1) && meets([b.a0, b.f0], [b.a1, b.f1], p, q) {
            return false;
        }
    }
    // nor through the rail round a stair hole, which the eye goes over
    for i in 0..h.rails.len() {
        let w = h.rails[i];
        if w.floor == floor && meets([w.b.a0 - r, w.b.f0 - r], [w.b.a1 + r, w.b.f1 + r], p, q) {
            return false;
        }
    }
    let na = -(q.1 - p.1) / len * r;
    let nf = (q.0 - p.0) / len * r;
    for k in 0..3 {
        let s = (k as f64) - 1.0;
        let a = to_world(&h.spec, p.0 + na * s, p.1 + nf * s);
        let b = to_world(&h.spec, q.0 + na * s, q.1 + nf * s);
        if h.sight_walls([a.0, a.1, z], [b.0, b.1, z]) < 1.0 {
            return false;
        }
    }
    true
}

// Is point `i` of a graph beside a doorway that (a, f) is standing in?
fn in_its_doorway(g: &Graph, i: usize, a: f64, f: f64) -> bool {
    i < 2 * g.doors.len() && in_doorway(&g.doors[i / 2], a, f)
}

// The graph of a storey, made the first time somebody walks there. Answers its place in `graphs`.
// Uses single-entry LRU eviction when capacity is reached instead of clearing the whole cache.
fn graph_of(graphs: &mut Vec<Graph>, graph_tick: &mut u32, h: &HouseWalk, floor: usize) -> usize {
    *graph_tick = graph_tick.wrapping_add(1);
    let tick = *graph_tick;
    for i in 0..graphs.len() {
        if graphs[i].floor == floor && graphs[i].lot_x == h.spec.lcx && graphs[i].lot_y == h.spec.lcy {
            graphs[i].tick = tick;
            return i;
        }
    }
    let mut victim = graphs.len();
    if graphs.len() >= GRAPHS {
        let mut oldest = 0usize;
        let mut oldest_age = 0u32;
        for i in 0..graphs.len() {
            let age = tick.wrapping_sub(graphs[i].tick);
            if i == 0 || age > oldest_age {
                oldest_age = age;
                oldest = i;
            }
        }
        victim = oldest;
    }
    let mut doors: Vec<Cut> = Vec::new();
    let mut pts: Vec<(f64, f64)> = Vec::new();
    for n in 0..h.passages() {
        let c = h.passage(n);
        if c.door && c.side < 0 && c.floor == floor {
            doors.push(c);
            pts.push(across(&c, c.t0 - BODY - 6.0));
            pts.push(across(&c, c.t1 + BODY + 6.0));
        }
    }
    // where one steps onto and off the stairs of this storey, far enough out to turn round the end of the rail
    for n in 0..h.stairs.len() {
        let (foot, head) = h.stairs[n].ends(22.0);
        if h.stairs[n].floor == floor {
            pts.push(foot);
        } else if h.stairs[n].floor + 1 == floor {
            pts.push(head);
        }
    }
    let m = BODY + 5.0;
    let mut runs: Vec<WallRun> = Vec::new(); // what stands in the way on this storey: rails (first: without their corners there is no way round a stair hole) and walls
    for n in 0..h.rails.len() {
        if h.rails[n].floor == floor {
            runs.push(h.rails[n]);
        }
    }
    for n in 0..h.walls.len() {
        if h.walls[n].floor == floor {
            runs.push(h.walls[n]);
        }
    }
    for n in 0..runs.len() {
        let w = runs[n];
        let corners = [(w.b.a0 - m, w.b.f0 - m), (w.b.a1 + m, w.b.f0 - m), (w.b.a0 - m, w.b.f1 + m), (w.b.a1 + m, w.b.f1 + m)];
        for k in 0..4 {
            let (a, f) = corners[k];
            // a wall end that runs into another wall has no way round it
            let mut free = a > h.a0 + BODY && a < h.a1 - BODY && f > h.f0 + BODY && f < h.f1 - BODY;
            for o in 0..runs.len() {
                let v = runs[o];
                if a > v.b.a0 - BODY && a < v.b.a1 + BODY && f > v.b.f0 - BODY && f < v.b.f1 + BODY {
                    free = false;
                }
            }
            // nor is there floor on a flight or in the hole it comes up through
            for o in 0..h.stairs.len() {
                let s = h.stairs[o];
                if (s.floor == floor || s.floor + 1 == floor) && s.b.has(a, f) {
                    free = false;
                }
            }
            if free && pts.len() < NODES {
                pts.push((a, f));
            }
        }
    }
    let count = pts.len();
    let z = h.floor_z(floor) + 30.0;
    let mut link: Vec<f64> = Vec::new();
    for _k in 0..(count * count) {
        link.push(FOREVER);
    }
    for i in 0..count {
        for j in (i + 1)..count {
            // the two sides of one doorway are joined by it
            if (i / 2 == j / 2 && j < 2 * doors.len()) || walkable(h, pts[i], pts[j], z, floor, BODY - 1.0) {
                let d = flat(pts[i].0, pts[i].1, pts[j].0, pts[j].1);
                link[i * count + j] = d;
                link[j * count + i] = d;
            }
        }
    }
    let built = Graph { lot_x: h.spec.lcx, lot_y: h.spec.lcy, floor: floor, tick: tick, doors: doors, pts: pts, link: link };
    if victim < graphs.len() {
        graphs[victim] = built;
        victim
    } else {
        graphs.push(built);
        graphs.len() - 1
    }
}

// The next point on the way from p to q, both in one house (in its frame, with their feet's heights): straight if a body can walk
// there, else by the shortest way through the inner doorways; to another storey by its stair.
fn inside_the_house(graphs: &mut Vec<Graph>, graph_tick: &mut u32, h: &HouseWalk, p: (f64, f64), pz: f64, q: (f64, f64), qz: f64) -> (f64, f64) {
    let from = storey_of(h, pz);
    let to = storey_of(h, qz);
    let mut goal = q;
    // on a flight, between two floors: to its end first
    for i in 0..h.stairs.len() {
        let s = h.stairs[i];
        if s.carries(p.0, p.1, pz) {
            return s.next(p.0, p.1, to > s.floor);
        }
    }
    if from != to {
        let low = if from < to { from } else { from - 1 }; // a storey at a time
        for i in 0..h.stairs.len() {
            let s = h.stairs[i];
            if s.floor != low {
                continue;
            }
            let (foot, head) = s.ends(14.0);
            let start = if from < to { foot } else { head };
            if s.begun(p.0, p.1, from < to) || flat(p.0, p.1, start.0, start.1) < 16.0 {
                return s.next(p.0, p.1, from < to);
            }
            goal = start;
        }
    }
    let z = h.floor_z(from) + 30.0;
    if walkable(h, p, goal, z, from, BODY) {
        return goal;
    }
    let at = graph_of(graphs, graph_tick, h, from);
    let g = &graphs[at];
    let count = g.pts.len();
    // how far it is from each doorway point to the goal (Dijkstra from the goal)
    let mut far: Vec<f64> = Vec::new();
    let mut done: Vec<bool> = Vec::new();
    for i in 0..count {
        let near = walkable(h, g.pts[i], goal, z, from, BODY - 1.0);
        far.push(if near { flat(g.pts[i].0, g.pts[i].1, goal.0, goal.1) } else { FOREVER });
        done.push(false);
    }
    for _round in 0..count {
        let mut best = FOREVER;
        let mut i = count;
        for k in 0..count {
            if !done[k] && far[k] < best {
                best = far[k];
                i = k;
            }
        }
        if i == count {
            break;
        }
        done[i] = true;
        for j in 0..count {
            far[j] = far[j].min(best + g.link[i * count + j]);
        }
    }
    let mut best = FOREVER;
    let mut pick = count;
    for i in 0..count {
        let d = flat(p.0, p.1, g.pts[i].0, g.pts[i].1);
        if far[i] + d < best && (in_its_doorway(g, i, p.0, p.1) || walkable(h, p, g.pts[i], z, from, BODY - 3.0)) {
            best = far[i] + d;
            pick = i;
        }
    }
    if pick == count {
        return goal;
    }
    // there already: on to the next one
    if flat(p.0, p.1, g.pts[pick].0, g.pts[pick].1) < 9.0 {
        let mut next = FOREVER;
        let mut go = goal;
        for j in 0..count {
            let d = g.link[pick * count + j];
            if d + far[j] < next && j != pick {
                next = d + far[j];
                go = g.pts[j];
            }
        }
        if flat(g.pts[pick].0, g.pts[pick].1, goal.0, goal.1) <= next && walkable(h, p, goal, z, from, BODY - 3.0) {
            return goal;
        }
        return go;
    }
    g.pts[pick]
}

// The piece of furniture a body of radius r walking from p to q (feet at z) meets first, and how far along that is.
fn piece_ahead(h: &HouseWalk, p: (f64, f64), q: (f64, f64), z: f64, r: f64) -> Option<usize> {
    let mut first = 1.0;
    let mut found = None;
    for i in 0..h.pieces.len() {
        let b = h.pieces[i];
        if z + HEAD <= b.z0 || z >= b.z1 - 1.0 {
            continue;
        }
        let wide = Block::new(b.a0 - r, b.a1 + r, b.f0 - r, b.f1 + r, b.z0, b.z1);
        if wide.has(p.0, p.1) || wide.has(q.0, q.1) || !meets([wide.a0, wide.f0], [wide.a1, wide.f1], p, q) {
            continue; // (who touches it already gets off it by himself; what stands by the goal is not in the way to it)
        }
        let len = flat(p.0, p.1, q.0, q.1).max(1.0);
        let near = flat(p.0, p.1, p.0.max(wide.a0).min(wide.a1), p.1.max(wide.f0).min(wide.f1)) / len;
        if near < first {
            first = near;
            found = Some(i);
        }
    }
    found
}

// The way from p to q, which no wall crosses, led round the piece of furniture on it: by the corner of the piece that makes the shortest
// way, of those one gets to. q itself where there is none, or no such corner (then it steps aside as anybody who is stuck does).
fn round_furniture(h: &HouseWalk, p: (f64, f64), q: (f64, f64), z: f64, r: f64) -> (f64, f64) {
    const OFF: f64 = 5.0; // so far from its corner, beyond the body
    let i = match piece_ahead(h, p, q, z, r - 1.0) {
        Some(i) => i,
        None => return q,
    };
    let b = h.pieces[i];
    let floor = storey_of(h, z);
    let m = r + OFF;
    let corners = [(b.a0 - m, b.f0 - m), (b.a1 + m, b.f0 - m), (b.a0 - m, b.f1 + m), (b.a1 + m, b.f1 + m)];
    let mut best = FOREVER;
    let mut go = q;
    for k in 0..4 {
        let c = corners[k];
        let d = flat(p.0, p.1, c.0, c.1);
        let way = d + flat(c.0, c.1, q.0, q.1);
        if d < 9.0 || way >= best || piece_ahead(h, p, c, z, r - 1.0).is_some() || !walkable(h, p, c, z + 30.0, floor, r - 1.0) {
            continue;
        }
        best = way;
        go = c;
    }
    go
}

// What one that hunts knows beside the doors: windows it can climb through, and a way round the furniture.
pub(crate) struct Wits<'a> {
    pub(crate) sills: bool,
    pub(crate) pathed: bool,
    pub(crate) rooms: &'a mut Rooms,
    pub(crate) scratch: &'a mut Vec<Obstacle>,
}

// The same as inside_the_house round the furniture. None on a stair and close before one, or if no way was found.
fn round_the_room(rooms: &mut Rooms, h: &HouseWalk, p: (f64, f64), pz: f64, q: (f64, f64), qz: f64) -> Option<(f64, f64)> {
    let from = storey_of(h, pz);
    let goal = on_the_storey(h, from, q, qz);
    let to = storey_of(h, qz);
    let begun = from != to && h.stairs.iter().any(|s| s.floor == if from < to { from } else { from - 1 } && s.begun(p.0, p.1, from < to));
    if on_stairs(h, p.0, p.1, pz) || begun || from != to && flat(p.0, p.1, goal.0, goal.1) < 24.0 {
        return None;
    }
    rooms.next(h, from, p, goal)
}

// Where one on storey `from` has to get to on it who wants to get to q: there, or to the stair that leads on.
fn on_the_storey(h: &HouseWalk, from: usize, q: (f64, f64), qz: f64) -> (f64, f64) {
    let to = storey_of(h, qz);
    let mut goal = q;
    if from != to {
        let low = if from < to { from } else { from - 1 };
        for i in 0..h.stairs.len() {
            if h.stairs[i].floor == low {
                let (foot, head) = h.stairs[i].ends(14.0);
                goal = if from < to { foot } else { head };
            }
        }
    }
    goal
}

// The next point for a walker at `from` that wants to get to `to`, when a walk-in house is in the way: into it or out of it by the
// outer door that makes the shortest way, round its corners to get there, and through the doorways inside. `goal` is the house of
// `to`. Straight to `to` when no house is involved; the third value says whether one was.
// With `wits` it may also go through a window, if that is shorter with what the climb and the door cost added (survive_sill.rs), and
// if there is a way on from it.
pub(crate) fn route(graphs: &mut Vec<Graph>, graph_tick: &mut u32, world: &World, from: [f64; 3], to: [f64; 3], r: f64, goal: Option<(usize, usize)>, wits: Option<Wits>) -> (f64, f64, bool) {
    let own = house_at(world, from[0], from[1], from[2]);
    let pick = match own {
        Some(h) => Some(h),
        None => goal,
    };
    let (slot, k) = match pick {
        Some(h) => h,
        None => return (to[0], to[1], false),
    };
    let h = &world.slots[slot].open[k];
    let p = to_local(&h.spec, from[0], from[1]);
    let q = to_local(&h.spec, to[0], to[1]);
    let same = match own {
        Some(a) => match goal {
            Some(b) => a.0 == b.0 && a.1 == b.1,
            None => false,
        },
        None => false,
    };
    let mut wits = wits;
    let next = if same {
        let found = match wits.as_mut() {
            Some(w) if w.pathed => round_the_room(w.rooms, h, p, from[2], q, to[2]),
            _ => None,
        };
        match found {
            Some(v) => v,
            None => {
                let way = inside_the_house(graphs, graph_tick, h, p, from[2], q, to[2]);
                round_furniture(h, p, way, from[2], r)
            }
        }
    } else {
        // through an outer door
        let leaving = own.is_some();
        let mut best = FOREVER;
        let mut by: Option<Cut> = None;
        let way = |c: &Cut| {
            let (outer, inner) = door_points(c, r + 8.0);
            let (first, second) = if leaving { (inner, outer) } else { (outer, inner) };
            (first, second, flat(p.0, p.1, first.0, first.1) + flat(second.0, second.1, q.0, q.1))
        };
        for n in 0..h.passages() {
            let c = h.passage(n);
            if !c.door || c.side < 0 || c.floor != 0 {
                continue;
            }
            let cost = way(&c).2;
            if cost < best {
                best = cost;
                by = Some(c);
            }
        }
        if let Some(w) = wits.as_mut().filter(|w| w.sills) {
            // or a window
            if let Some(c) = by {
                best += world.door_toll(slot, k, &c);
            }
            for n in 0..h.cuts.len() {
                let c = h.cuts[n];
                if c.door || c.side < 0 || c.floor != 0 {
                    continue;
                }
                let cost = way(&c).2;
                if cost >= best {
                    continue;
                }
                if let Some((toll, at)) = world.sill_toll(h, &c, leaving, r, w.scratch) {
                    if cost + toll >= best {
                        continue;
                    }
                    let on = if leaving {
                        // from here to the window,
                        storey_of(h, from[2]) != 0 || w.rooms.joined(h, 0, p, way(&c).0)
                    } else {
                        // or from under it to the quarry or its stair
                        w.rooms.joined(h, 0, to_local(&h.spec, at[0], at[1]), on_the_storey(h, 0, q, to[2]))
                    };
                    if on {
                        best = cost + toll;
                        by = Some(c);
                    }
                }
            }
        }
        let mut go = q;
        if let Some(c) = by {
            let (first, second, _) = way(&c);
            go = if in_doorway(&c, p.0, p.1) || flat(p.0, p.1, first.0, first.1) < 14.0 {
                second
            } else if leaving {
                let found = match wits.as_mut() {
                    Some(w) if w.pathed => round_the_room(w.rooms, h, p, from[2], first, h.floor_z(0)),
                    _ => None,
                };
                match found {
                    Some(v) => v,
                    None => inside_the_house(graphs, graph_tick, h, p, from[2], first, h.floor_z(0)),
                }
            } else {
                round_the_house(h, p, first, r)
            };
        }
        go
    };
    let w = to_world(&h.spec, next.0, next.1);
    (w.0, w.1, true)
}

// ---- a crowd before a house (survival::siege) ------------------------------------------------------------------------------

// A way into a house as it stands now.
#[derive(Clone, Copy)]
struct Entry {
    way: u8,
    cut: Cut,            // the doorway, the window or the hole
    blows: f64,          // what it still bears
    mid: f64,            // its middle along its face (Place::at),
    half: f64,           // and half of how wide it is there
    first: (f64, f64),   // before it, in the house's frame,
    second: (f64, f64),  // and beyond it,
    inside: (f64, f64),  // where one who has come through it stands
    door: Option<usize>, // the shut door in it
    stuff: u8,           // what a length of wall is of
}

// The ways into one house in this step.
struct Ways {
    slot: usize,
    house: usize,
    list: Vec<Entry>,
}

// Whether there is room on both sides of a window or of a column of a house's wall, and where one stands behind it. To find that out costs more than
// all else about the ways in, and it hardly changes, so it is kept for ROOM_KEPT seconds.
struct Behind {
    way: u8,
    lot: (f64, f64),
    side: i32,
    lo: f64,
    at: Option<(f64, f64)>,
}

struct RoomsKept {
    list: Vec<Behind>,
    left: f64, // how much longer they are kept
}

impl RoomsKept {
    fn step(&mut self, dt: f64) {
        if !self.list.is_empty() {
            self.left -= dt;
            if self.left <= 0.0 {
                self.list.clear();
            }
        }
    }

    fn find(&self, way: u8, h: &HouseWalk, c: &Cut) -> Option<Option<(f64, f64)>> {
        let lot = (h.spec.lcx, h.spec.lcy);
        self.list.iter().find(|q| q.way == way && q.lot == lot && q.side == c.side as i32 && q.lo == c.lo).map(|q| q.at)
    }

    fn keep(&mut self, way: u8, h: &HouseWalk, c: &Cut, at: Option<(f64, f64)>) {
        if self.list.is_empty() {
            self.left = ROOM_KEPT;
        }
        self.list.push(Behind { way: way, lot: (h.spec.lcx, h.spec.lcy), side: c.side as i32, lo: c.lo, at: at });
    }

    fn mix(&self, m: &mut Mix) {
        if self.list.is_empty() {
            return;
        }
        m.long(self.left);
        for q in self.list.iter() {
            m.int(q.way as i64);
            m.long(q.lot.0);
            m.long(q.lot.1);
            m.int(q.side as i64);
            m.long(q.lo);
            let at = q.at.unwrap_or((0.0, 0.0));
            m.int(q.at.is_some() as i64);
            m.long(at.0);
            m.long(at.1);
        }
    }
}

const ROOM_KEPT: f64 = 1.0;

// How many have chosen one way, and how many of them are at it.
struct Crowd {
    place: Place,
    there: u32,
    near: u32,
}

// How one stands at the way in that it keeps to.
#[derive(Clone, Copy)]
struct At {
    slot: usize,
    house: usize,
    entry: Entry,
    near: bool,
    rank: u32,   // of those at it, how many are nearer
    behind: u32, // how many of them wait behind the front row
}

// A house that is at a siege, from step to step: what held at it, and whither the crowd is called since something gave way.
struct Watch {
    lot_x: f64,
    lot_y: f64,
    shut: Vec<(u8, u8, f64)>, // the doors and windows that still bore blows
    holes: Vec<(u8, f64)>,
    call: Place,      // what gave way last,
    spot: (f64, f64), // where that is in the world,
    left: f64,        // and for how long yet whoever is at the house goes there
}

pub(crate) struct Siege {
    watch: Vec<Watch>,
    ways: Vec<Ways>,
    room: RoomsKept,
    crowds: Vec<Crowd>,
    rank: Vec<u32>, // of each zombie of the list, at its way in
    orders: Vec<Order>, // and what the course of a siege tells it (survive_course.rs)
    blows: Vec<(WallHit, f64, (f64, f64), (f64, f64))>, // of this step on walls: the piece, how much of it, the way it is pushed in, the house's lot
    fences: Vec<(Obstacle, u8, f64, (f64, f64))>, // and on fences and hedges: which, of what, how much of it, and the way
}

impl Siege {
    fn new() -> Siege {
        Siege { watch: Vec::new(), ways: Vec::new(), room: RoomsKept { list: Vec::new(), left: 0.0 }, crowds: Vec::new(), rank: Vec::new(), orders: Vec::new(), blows: Vec::new(), fences: Vec::new() }
    }

    fn crowd(&mut self, p: &Place) -> usize {
        for c in 0..self.crowds.len() {
            if self.crowds[c].place.same(p) {
                return c;
            }
        }
        self.crowds.push(Crowd { place: *p, there: 0, near: 0 });
        self.crowds.len() - 1
    }

    fn mix(&self, m: &mut Mix) {
        self.room.mix(m);
        for w in self.watch.iter() {
            m.long(w.lot_x);
            m.long(w.lot_y);
            for s in w.shut.iter() {
                m.int(s.0 as i64);
                m.int(s.1 as i64);
                m.long(s.2);
            }
            for h in w.holes.iter() {
                m.int(h.0 as i64);
                m.long(h.1);
            }
            m.long(w.left);
        }
    }
}

// The point `out` from the face `side` of the house (as Cut::side), `at` along it.
fn face_point(h: &HouseWalk, side: u8, at: f64, out: f64) -> (f64, f64) {
    if side == 0 {
        (at, h.f0 - out)
    } else if side == 1 {
        (at, h.f1 + out)
    } else if side == 2 {
        (h.a0 - out, at)
    } else {
        (h.a1 + out, at)
    }
}

// Where (a, f) is from a way in: along its face from the middle, and out from the face.
fn off_way(h: &HouseWalk, e: &Entry, p: (f64, f64)) -> (f64, f64) {
    let side = e.cut.side;
    let along = if side < 2 { p.0 } else { p.1 };
    let out = if side == 0 { h.f0 - p.1 } else if side == 1 { p.1 - h.f1 } else if side == 2 { h.a0 - p.0 } else { p.0 - h.a1 };
    (along - e.mid, out)
}

fn entry_of(way: u8, c: &Cut, blows: f64, door: Option<usize>) -> Entry {
    let (first, second) = door_points(c, wall_radius(foe::WALKER) + 8.0);
    Entry { way: way, cut: *c, blows: blows, mid: (c.lo + c.hi) * 0.5, half: (c.hi - c.lo) * 0.5, first: first, second: second, inside: second, door: door, stuff: 0 }
}

// The doors, the windows that can be climbed and the holes of house `k` in `slot`.
fn openings(world: &World, slot: usize, k: usize, room: &mut RoomsKept, scratch: &mut Vec<Obstacle>, out: &mut Vec<Entry>) {
    let h = &world.slots[slot].open[k];
    for n in 0..h.passages() {
        let c = h.passage(n);
        if c.door && c.side >= 0 && c.floor == 0 {
            let (blows, door) = world.door_bears(slot, k, &c);
            out.push(entry_of(if n < h.cuts.len() { siege::DOOR } else { siege::HOLE }, &c, blows, door));
        }
    }
    for n in 0..h.cuts.len() {
        let c = h.cuts[n];
        if c.door || c.side < 0 || c.floor != 0 {
            continue;
        }
        let inside = match room.find(siege::WINDOW, h, &c) {
            Some(at) => at,
            None => {
                let at = world.sill_toll(h, &c, false, wall_radius(foe::WALKER), scratch).map(|(_toll, at)| to_local(&h.spec, at[0], at[1]));
                room.keep(siege::WINDOW, h, &c, at);
                at
            }
        };
        if let Some(inside) = inside {
            let mut e = entry_of(siege::WINDOW, &c, world.boards_bear(h, &c), None);
            e.inside = inside;
            out.push(e);
        }
    }
}

// The lengths of wall of house `k` in `slot` that a crowd may break through: of each the column that is beaten, the one of which least is left. Only
// where the hole will be a way: the ground outside no more than a step below, and room to stand behind it.
fn walls(world: &World, slot: usize, k: usize, room: &mut RoomsKept, scratch: &mut Vec<Obstacle>, out: &mut Vec<Entry>) {
    let h = &world.slots[slot].open[k];
    let stuff = match breakwall::outer_stuff(&h.spec) {
        Some(s) => s,
        None => return,
    };
    let bears = match siege::wall_bears(stuff, true) {
        Some(b) => b,
        None => return,
    };
    let mut lengths: Vec<Length> = Vec::new();
    h.lengths(siege::LENGTH, &mut lengths);
    let (r, floor) = (wall_radius(foe::WALKER), h.floor_z(0));
    for l in lengths.iter() {
        let mut pick: Option<Entry> = None;
        for n in 0..l.n {
            let col = l.cols[n];
            let left = (world.piece_left(h, &h.column_piece(&col, 0)) + world.piece_left(h, &h.column_piece(&col, 1))) * bears;
            if col.hi - col.lo < breakwall::WAY_WIDE || pick.map_or(false, |e| e.blows <= left) {
                continue;
            }
            let mut e = entry_of(siege::WALL, &col, left, None);
            let at = match room.find(siege::WALL, h, &col) {
                Some(at) => at,
                None => {
                    let out_there = to_world(&h.spec, e.first.0, e.first.1);
                    let (mut x, mut y) = to_world(&h.spec, e.second.0, e.second.1);
                    let fits = floor - world.footing(out_there.0, out_there.1) <= STEP_UP - 1.0 && !world.collide_circle(&mut x, &mut y, r, floor, scratch);
                    let at = if fits { Some(e.second) } else { None };
                    room.keep(siege::WALL, h, &col, at);
                    at
                }
            };
            if at.is_none() {
                continue;
            }
            e.stuff = stuff;
            e.mid = (l.cols[0].lo + l.cols[l.n - 1].hi) * 0.5;
            e.half = (l.cols[l.n - 1].hi - l.cols[0].lo) * 0.5;
            pick = Some(e);
        }
        // (one that is through already is a hole)
        if let Some(e) = pick.filter(|e| e.blows > 0.0) {
            out.push(e);
        }
    }
}

impl Survival {
    // Before the zombies take their steps: who is bound for which way into a house, and who of them is in front.
    fn siege_tally(&mut self, world: &World, dt: f64) {
        self.siege_watch(world, dt);
        let s = &mut self.foes.siege;
        s.orders.clear();
        if let Some(c) = self.course.as_ref().filter(|c| !c.rules.followed) {
            for z in self.foes.list.iter() {
                s.orders.push(match c.member(z.id) {
                    // (none goes after one who slipped out unnoticed: he is still in there for all they know)
                    Some(i) if z.alive() => Order { kind: if c.home { c.members[i].order } else { survive_course::WAIT }, x: c.members[i].post.0, y: c.members[i].post.1, target: c.members[i].target.filter(|_t| c.home) },
                    _ => Order::none(),
                });
            }
        }
        s.crowds.clear();
        s.rank.clear();
        let mut at: Vec<(usize, f64, usize)> = Vec::new();
        for (i, z) in self.foes.list.iter().enumerate() {
            s.rank.push(u32::MAX);
            if !z.alive() || z.siege.way == siege::NONE {
                continue;
            }
            let c = s.crowd(&z.siege);
            s.crowds[c].there += 1;
            if let Some((slot, k)) = open_house(world, z.siege.lot_x, z.siege.lot_y) {
                let h = &world.slots[slot].open[k];
                let p = face_point(h, z.siege.side, z.siege.at, 0.0);
                let q = to_local(&h.spec, z.x, z.y);
                let d = flat(p.0, p.1, q.0, q.1);
                if d <= siege::NEAR {
                    s.crowds[c].near += 1;
                    at.push((c, d, i));
                }
            }
        }
        // the nearest of each way first
        at.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)).then(a.2.cmp(&b.2)));
        let mut rank = 0;
        for n in 0..at.len() {
            rank = if n > 0 && at[n - 1].0 == at[n].0 { rank + 1 } else { 0 };
            s.rank[at[n].2] = rank;
        }
    }

    // What gave way at the houses that are at a siege since the step before: everybody at such a house chooses anew, and those near the breach
    // go there for a while.
    fn siege_watch(&mut self, world: &World, dt: f64) {
        self.foes.siege.ways.clear();
        self.foes.siege.room.step(dt);
        for w in self.foes.siege.watch.iter_mut() {
            w.left = (w.left - dt).max(0.0);
        }
        let mut lots: Vec<(f64, f64)> = Vec::new();
        let called = self.foes.siege.watch.iter().filter(|w| w.left > 0.0).map(|w| (w.lot_x, w.lot_y));
        for lot in self.foes.list.iter().filter(|z| z.alive() && z.siege.way != siege::NONE).map(|z| (z.siege.lot_x, z.siege.lot_y)).chain(called) {
            if !lots.contains(&lot) {
                lots.push(lot);
            }
        }
        self.foes.siege.watch.retain(|w| lots.contains(&(w.lot_x, w.lot_y)));
        for &(lot_x, lot_y) in lots.iter() {
            let (slot, house) = match open_house(world, lot_x, lot_y) {
                Some(v) => v,
                None => continue,
            };
            let n = self.siege_ways(world, slot, house);
            let h = &world.slots[slot].open[house];
            let list = &self.foes.siege.ways[n].list;
            let shut: Vec<(u8, u8, f64)> = list.iter().filter(|e| e.way != siege::WALL && e.blows > 0.0).map(|e| (e.way, e.cut.side as u8, e.mid)).collect();
            let holes: Vec<(u8, f64)> = list.iter().filter(|e| e.way == siege::HOLE).map(|e| (e.cut.side as u8, e.mid)).collect();
            let w = match self.foes.siege.watch.iter().position(|w| w.lot_x == lot_x && w.lot_y == lot_y) {
                Some(w) => w,
                None => {
                    self.foes.siege.watch.push(Watch { lot_x: lot_x, lot_y: lot_y, shut: shut, holes: holes, call: Place::none(), spot: (0.0, 0.0), left: 0.0 });
                    continue;
                }
            };
            let old = &mut self.foes.siege.watch[w];
            let gave = list.iter().find(|e| {
                let (side, mid) = (e.cut.side as u8, e.mid);
                e.way != siege::WALL && e.blows <= 0.0 && old.shut.iter().any(|s| s.0 == e.way && s.1 == side && (s.2 - mid).abs() < 8.0)
                    || e.way == siege::HOLE && !old.holes.iter().any(|o| o.0 == side && (o.1 - mid).abs() < 8.0)
            });
            old.shut = shut;
            old.holes = holes;
            if let Some(e) = gave {
                let p = face_point(h, e.cut.side as u8, e.mid, 0.0);
                old.call = Place { way: e.way, lot_x: lot_x, lot_y: lot_y, side: e.cut.side as u8, at: e.mid, ..Place::none() };
                old.spot = to_world(&h.spec, p.0, p.1);
                old.left = siege::CALL_FOR;
                for z in self.foes.list.iter_mut() {
                    if z.siege.way != siege::NONE && z.siege.same_house(lot_x, lot_y) {
                        z.siege.way = siege::NONE;
                    }
                }
            }
        }
    }

    // The breach that zombie `z` is called to, of ways `w` of the house: the one that gave way there lately, if it is near enough, can get through
    // there and gets on from behind it.
    fn siege_called(&mut self, world: &World, z: &Zombie, w: usize, prey: &Prey) -> Option<Entry> {
        let (slot, house) = (self.foes.siege.ways[w].slot, self.foes.siege.ways[w].house);
        let h = &world.slots[slot].open[house];
        let call = self.foes.siege.watch.iter().find(|c| c.left > 0.0 && c.lot_x == h.spec.lcx && c.lot_y == h.spec.lcy)?;
        if flat(z.x, z.y, call.spot.0, call.spot.1) > siege::CALL_FAR {
            return None;
        }
        let place = call.call;
        let e = self.foes.siege.ways[w].list.iter().find(|e| place.same(&Place { way: e.way, side: e.cut.side as u8, at: e.mid, ..place })).copied()?;
        let goal = on_the_storey(h, 0, to_local(&h.spec, prey.x, prey.y), prey.z);
        if e.way == siege::WINDOW && z.kind == foe::BRUTE || e.way != siege::DOOR && !self.foes.rooms.joined(h, 0, e.inside, goal) {
            return None;
        }
        Some(e)
    }

    // The ways into a house, looked up once a step.
    fn siege_ways(&mut self, world: &World, slot: usize, house: usize) -> usize {
        for n in 0..self.foes.siege.ways.len() {
            let w = &self.foes.siege.ways[n];
            if w.slot == slot && w.house == house {
                return n;
            }
        }
        let mut list: Vec<Entry> = Vec::new();
        openings(world, slot, house, &mut self.foes.siege.room, &mut self.scratch, &mut list);
        walls(world, slot, house, &mut self.foes.siege.room, &mut self.scratch, &mut list);
        self.foes.siege.ways.push(Ways { slot: slot, house: house, list: list });
        self.foes.siege.ways.len() - 1
    }

    // May one that is told this by a siege's course take way `e` of a house: one that tries goes where none has been, and an assault goes for the
    // few ways it has picked, and for whatever is open.
    fn siege_picks(&self, told: u8, z: &Zombie, place: &Place, e: &Entry) -> bool {
        match &self.course {
            // (one that tries goes to what there is something to beat on, and keeps to what it went up to)
            Some(c) if told == survive_course::TRY => e.blows > 0.0 && (z.siege.same(place) || !c.tried.iter().any(|t| t.same(place))),
            Some(c) if told == survive_course::STORM => c.storm.is_empty() || e.way == siege::HOLE || e.blows <= 0.0 || c.storm.iter().any(|t| t.same(place)),
            _ => true,
        }
    }

    // The `n` cheapest ways into the house of a lot for those who come from `from` to one at `to`, as if nobody stood at any.
    pub(crate) fn siege_cheapest(&mut self, world: &World, lot: (f64, f64), from: (f64, f64), to: (f64, f64, f64), n: usize) -> Vec<Place> {
        let (slot, house) = match open_house(world, lot.0, lot.1) {
            Some(v) => v,
            None => return Vec::new(),
        };
        let w = self.siege_ways(world, slot, house);
        let h = &world.slots[slot].open[house];
        let p = to_local(&h.spec, from.0, from.1);
        let q = to_local(&h.spec, to.0, to.1);
        let goal = on_the_storey(h, 0, q, to.2);
        let mut all: Vec<(f64, usize)> = Vec::new();
        for (k, e) in self.foes.siege.ways[w].list.iter().enumerate() {
            if e.way == siege::WALL && siege::wall_bears(e.stuff, false).is_none() {
                continue;
            }
            let walk = flat(p.0, p.1, e.first.0, e.first.1) + flat(e.second.0, e.second.1, q.0, q.1);
            all.push((siege::price(walk, e.blows, e.way, 0), k));
        }
        all.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
        let mut out: Vec<Place> = Vec::new();
        for &(_cost, k) in all.iter() {
            if out.len() >= n {
                break;
            }
            let e = self.foes.siege.ways[w].list[k];
            if e.way == siege::DOOR || self.foes.rooms.joined(h, 0, e.inside, goal) {
                out.push(Place { way: e.way, lot_x: lot.0, lot_y: lot.1, side: e.cut.side as u8, at: e.mid, ..Place::none() });
            }
        }
        out
    }

    // Which way into the house zombie `z` takes now, of ways `w`: the cheapest (survival::siege::price), None if it has none. `told`: what a
    // siege's course tells it; with no way it may take under that, it chooses as ever.
    fn siege_choose(&mut self, world: &World, z: &Zombie, w: usize, prey: &Prey, told: u8) -> Option<Entry> {
        let (slot, house) = (self.foes.siege.ways[w].slot, self.foes.siege.ways[w].house);
        let h = &world.slots[slot].open[house];
        let p = to_local(&h.spec, z.x, z.y);
        let q = to_local(&h.spec, prey.x, prey.y);
        let goal = on_the_storey(h, 0, q, prey.z);
        let brute = z.kind == foe::BRUTE;
        // the doors, windows and holes as they come, then the lengths of wall from the nearest on
        let mut order: Vec<(f64, usize)> = Vec::new();
        for (n, e) in self.foes.siege.ways[w].list.iter().enumerate() {
            if e.way == siege::WALL && siege::wall_bears(e.stuff, brute).is_none() || e.way == siege::WINDOW && brute {
                continue;
            }
            order.push((if e.way == siege::WALL { flat(p.0, p.1, e.first.0, e.first.1) } else { -1.0 }, n));
        }
        order.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
        let mut best = FOREVER;
        let mut pick = None;
        let mut lengths = 0;
        for &(_far, n) in order.iter() {
            let e = self.foes.siege.ways[w].list[n];
            if e.way == siege::WALL && lengths >= siege::LENGTHS {
                break;
            }
            let place = Place { way: e.way, lot_x: h.spec.lcx, lot_y: h.spec.lcy, side: e.cut.side as u8, at: e.mid, ..Place::none() };
            if !self.siege_picks(told, z, &place, &e) {
                continue;
            }
            // (itself it does not count)
            let there = self.foes.siege.crowds.iter().find(|c| c.place.same(&place)).map_or(0, |c| c.there);
            let there = there.saturating_sub(z.siege.same(&place) as u32);
            let walk = flat(p.0, p.1, e.first.0, e.first.1) + flat(e.second.0, e.second.1, q.0, q.1);
            let cost = siege::price(walk, e.blows, e.way, there);
            // (no way on from behind it: nobody takes it, nor breaks into a cupboard. Doors are taken as they come, as ever)
            let dear = cost >= best;
            if e.way == siege::WALL {
                if !self.foes.rooms.joined(h, 0, e.inside, goal) {
                    continue;
                }
                lengths += 1;
            } else if !dear && e.way != siege::DOOR && !self.foes.rooms.joined(h, 0, e.inside, goal) {
                continue;
            }
            if !dear {
                best = cost;
                pick = Some(e);
            }
        }
        if pick.is_none() && told != survive_course::NONE {
            return self.siege_choose(world, z, w, prey, survive_course::NONE);
        }
        pick
    }

    // The way into the house `(slot, house)` of its quarry that zombie `i` (the copy `z`) keeps to, or chooses now, and how it stands there. None:
    // it goes as ever (route), being in a house, or there being no way to take.
    fn siege_step(&mut self, world: &World, i: usize, z: &mut Zombie, prey: &Prey, (slot, house): (usize, usize), dt: f64) -> Option<At> {
        let order = self.foes.siege.orders.get(i).map_or(survive_course::NONE, |o| o.kind);
        let h = &world.slots[slot].open[house];
        let (lot_x, lot_y) = (h.spec.lcx, h.spec.lcy);
        if h.indoors(z.x, z.y, z.z + 30.0) {
            z.siege.way = siege::NONE;
            return None;
        }
        if z.siege.way != siege::NONE && !z.siege.same_house(lot_x, lot_y) {
            z.siege.way = siege::NONE;
        }
        // (who is in another house gets out of that one first)
        if z.siege.way == siege::NONE && house_at(world, z.x, z.y, z.z).is_some() {
            return None;
        }
        let w = self.siege_ways(world, slot, house);
        let p = to_local(&h.spec, z.x, z.y);
        let mut mine = None;
        if z.siege.way != siege::NONE {
            let place = z.siege;
            mine = self.foes.siege.ways[w].list.iter().find(|e| place.same(&Place { way: e.way, side: e.cut.side as u8, at: e.mid, ..place })).copied();
        }
        let mut rank = self.foes.siege.rank.get(i).copied().unwrap_or(u32::MAX);
        let mut behind = 0;
        let mut anew = false; // it chooses again
        // (one that is up to try goes its own way, whoever calls)
        let called = if order == survive_course::TRY { None } else { self.siege_called(world, z, w, prey) };
        if let Some(e) = mine {
            let row = siege::room(e.way);
            behind = self.foes.siege.crowds.iter().find(|c| c.place.same(&z.siege)).map_or(0, |c| c.near.saturating_sub(row));
            let o = face_point(h, e.cut.side as u8, e.mid, 0.0);
            if flat(p.0, p.1, o.0, o.1) > siege::NEAR {
                if z.act == Move::Free && z.siege.held_up(way_round(h, p, e.first, wall_radius(z.kind)).1, dt) {
                    anew = true;
                    z.siege.again = false;
                }
                z.siege.waited = 0.0;
            } else if rank != u32::MAX && rank >= row {
                // behind a full front row, and not needed to push: once more it looks for another
                if behind > siege::NEEDED && !z.siege.again {
                    z.siege.waited += dt;
                    if z.siege.waited >= siege::PATIENCE {
                        anew = true;
                        z.siege.again = true;
                    }
                }
            } else {
                z.siege.waited = 0.0;
            }
        }
        // (a call takes it from what it was at, and holds it there)
        let turns = called.map_or(false, |c| !z.siege.same(&Place { way: c.way, side: c.cut.side as u8, at: c.mid, ..z.siege }));
        if mine.is_none() || anew || turns {
            let chosen = match called.or_else(|| self.siege_choose(world, z, w, prey, order)) {
                Some(e) => e,
                None => {
                    z.siege.way = siege::NONE;
                    return None;
                }
            };
            let place = Place { way: chosen.way, lot_x: lot_x, lot_y: lot_y, side: chosen.cut.side as u8, at: chosen.mid, best: FOREVER, again: z.siege.again && anew, holler: z.siege.holler, ..Place::none() };
            let moved = !z.siege.same(&place);
            if moved && z.siege.way != siege::NONE {
                let c = self.foes.siege.crowd(&z.siege);
                self.foes.siege.crowds[c].there = self.foes.siege.crowds[c].there.saturating_sub(1);
            }
            let c = self.foes.siege.crowd(&place);
            if moved {
                // those who choose after it see it there
                let o = face_point(h, place.side, place.at, 0.0);
                self.foes.siege.crowds[c].there += 1;
                rank = self.foes.siege.crowds[c].near;
                if flat(p.0, p.1, o.0, o.1) <= siege::NEAR {
                    self.foes.siege.crowds[c].near += 1;
                }
                behind = self.foes.siege.crowds[c].near.saturating_sub(siege::room(place.way));
                z.way_t = 0.0;
            }
            z.siege = place;
            mine = Some(chosen);
        }
        let e = mine?;
        let o = face_point(h, e.cut.side as u8, e.mid, 0.0);
        let near = flat(p.0, p.1, o.0, o.1) <= siege::NEAR;
        Some(At { slot: slot, house: house, entry: e, near: near, rank: rank, behind: behind })
    }
}

impl Survival {
    // Zombie `z` at its way in, wanting to go (wx, wy) by `wants` and having got `gone` of it, `d` from its quarry. True if that way is what it is
    // at: it beats on what is in it, or waits behind those who do.
    fn siege_strikes(&mut self, world: &World, z: &mut Zombie, a: &At, (wx, wy, wants, gone): (f64, f64, f64, f64), d: f64, dt: f64) -> bool {
        let h = &world.slots[a.slot].open[a.house];
        let e = &a.entry;
        // (nothing in it: it is walked through, or climbed, as ever)
        if e.blows <= 0.0 {
            return false;
        }
        let r = wall_radius(z.kind);
        // whoever touches what is in the way is in front, whatever the count says
        let held = wants > 0.0 && gone < wants * 0.5;
        let (along, out) = off_way(h, e, to_local(&h.spec, z.x, z.y));
        // (behind a full front row: it pushes, and is no less after somebody for it)
        if a.rank >= siege::room(e.way) {
            door::bash(&mut z.bash, false, z.kind, self.foes.age, dt);
            if d <= door::KEEP_RANGE {
                z.hunt = z.hunt.max(1.0);
            }
            return true;
        }
        let touching = held && match e.door {
            Some(n) => world.door_ahead(z.x, z.y, z.z, r, wx / wants, wy / wants, door::BASH_TOUCH, door::BASH_AHEAD).map_or(false, |at| at.slot == a.slot && at.house == a.house && at.n == n),
            None if e.way == siege::WALL => along.abs() <= e.half && out <= r + door::BASH_TOUCH,
            None => world.fort_ahead(z.x, z.y, z.z, r, wx / wants, wy / wants).is_some(),
        };
        // (the first of them has to touch it; those beside that one reach past its shoulder)
        if !touching && !(held && a.rank > 0 && along.abs() <= e.half + 30.0 && out <= r + 45.0) {
            return false;
        }
        if d <= door::KEEP_RANGE {
            z.hunt = z.hunt.max(1.0);
        }
        // (and harder for those who push from behind)
        let damage = door::bash(&mut z.bash, true, z.kind, self.foes.age, dt) * siege::press(a.behind);
        if damage > 0.0 {
            match e.door {
                Some(n) => self.foes.knocks.push((DoorAt { slot: a.slot, house: a.house, n: n }, damage)),
                None if e.way == siege::WALL => {
                    // the piece at the height of the chest first, then the one under it
                    let upper = h.column_piece(&e.cut, 1);
                    let piece = if world.piece_left(h, &upper) > 0.0 { upper } else { h.column_piece(&e.cut, 0) };
                    let (from, to) = (to_world(&h.spec, e.first.0, e.first.1), to_world(&h.spec, e.second.0, e.second.1));
                    let through = flat(from.0, from.1, to.0, to.1).max(1.0);
                    let way = ((to.0 - from.0) / through, (to.1 - from.1) / through);
                    if let Some(bears) = siege::wall_bears(e.stuff, z.kind == foe::BRUTE) {
                        self.foes.siege.blows.push((WallHit { t: 0.0, slot: a.slot, house: a.house, cut: piece, stuff: e.stuff }, damage / bears, way, (h.spec.lcx, h.spec.lcy)));
                    }
                }
                None => {
                    if let Some(id) = world.boards_at(h, &e.cut, z.x, z.y) {
                        self.fort.bashes.push((id, damage));
                    }
                }
            }
        }
        true
    }
}

impl Survival {
    // The blows of this step's zombies land on walls, fences and hedges.
    pub(crate) fn siege_lands(&mut self, world: &mut World) {
        for n in 0..self.foes.siege.blows.len() {
            let (m, part, way, lot) = self.foes.siege.blows[n];
            // (one blow may have broken it, or brought the house down, before the next lands)
            if world.slots[m.slot].open.get(m.house).map_or(true, |h| (h.spec.lcx, h.spec.lcy) != lot) || world.wall_gone(&m) {
                continue;
            }
            let h = &world.slots[m.slot].open[m.house];
            let mid = (m.cut.lo + m.cut.hi) * 0.5;
            let across = (m.cut.t0 + m.cut.t1) * 0.5;
            let (x, y) = if m.cut.along_i { to_world(&h.spec, mid, across) } else { to_world(&h.spec, across, mid) };
            let at = (m.cut.z0 + m.cut.z1) * 0.5;
            self.foes.noise(x, y, h.floor_z(0), door::THUD);
            self.event(EventKind::Chop, x, y, at, m.stuff as f64);
            let _ = self.harm(world, Harmed::Wall(m, way), part, By::Zombie);
        }
        self.foes.siege.blows.clear();
        for n in 0..self.foes.siege.fences.len() {
            let (o, stuff, part, way) = self.foes.siege.fences[n];
            // (the same: another may have had it down in this very step)
            if !world.has_thing(&o) {
                continue;
            }
            self.foes.noise(o.x, o.y, o.z0, door::THUD);
            self.event(EventKind::Chop, o.x, o.y, (o.z0 + o.top) * 0.5, stuff as f64);
            let _ = self.harm(world, Harmed::Things(vec![(o, stuff, 1.0)], way), part, By::Zombie);
        }
        self.foes.siege.fences.clear();
    }
}

impl World {
    // The fence, hedge or bench that a zombie at `at` is up against on its way (dx, dy), and what it is made of: what blows can take away.
    fn fence_ahead(&self, at: [f64; 3], r: f64, dx: f64, dy: f64, scratch: &mut Vec<Obstacle>) -> Option<(Obstacle, u8)> {
        let mut near = r + door::BASH_TOUCH;
        let mut found = None;
        self.standing_near(at[0], at[1], near, scratch);
        for o in scratch.iter() {
            if o.kind != KIND_FENCE || !(crate::carbox::breaks(o) || crate::carbox::is_mesh(o)) || !o.blocks_at(at[2]) || at[2] + HEAD < o.z0 {
                continue;
            }
            let (gap, gx, gy) = survive_camp::gap_to(o, at[0], at[1]);
            if gap > near || (gap > 1.0e-6 && (gx * dx + gy * dy) / gap < door::BASH_AHEAD) {
                continue;
            }
            if let Some((stuff, _size)) = breakwall::stuff_of(o) {
                near = gap;
                found = Some((*o, stuff));
            }
        }
        found
    }

    // Does this thing of the world still stand?
    fn has_thing(&self, o: &Obstacle) -> bool {
        let (cx, cy) = ((o.x / 1000.0).floor() as i32, (o.y / 1000.0).floor() as i32);
        for j in -1..2 {
            for i in -1..2 {
                if let Some(n) = self.get(cx + i, cy + j) {
                    if self.slots[n].obs.iter().any(|t| t.x == o.x && t.y == o.y && t.kind == o.kind) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

// The next point on the way to a way in and through it, in the world.
fn siege_way(h: &HouseWalk, e: &Entry, p: (f64, f64), r: f64) -> (f64, f64) {
    let (along, out) = off_way(h, e, p);
    // (by a length of wall: straight at it, wherever along it one is)
    let go = if e.way == siege::WALL && along.abs() <= e.half + 20.0 && out >= 0.0 && out <= r + 40.0 {
        let u = e.mid + along.max(8.0 - e.half).min(e.half - 8.0);
        if e.cut.along_i { (u, e.second.1) } else { (e.second.0, u) }
    } else if in_doorway(&e.cut, p.0, p.1) || flat(p.0, p.1, e.first.0, e.first.1) < 14.0 { e.second } else { round_the_house(h, p, e.first, r) };
    to_world(&h.spec, go.0, go.1)
}

// ---- population -----------------------------------------------------------------------------------------------------------

// Is (x, y) within `m` of the footprint of a box?
fn in_footprint(o: &Obstacle, x: f64, y: f64, m: f64) -> bool {
    let dx = x - o.x;
    let dy = y - o.y;
    (dx * o.ux + dy * o.uy).abs() < o.hu + m && (-dx * o.uy + dy * o.ux).abs() < o.hv + m
}

// Are the chunk and the eight round it there?
pub(crate) fn surrounded(world: &World, cx: i32, cy: i32) -> bool {
    for dy in -1..2 {
        for dx in -1..2 {
            if !world.has(cx + dx, cy + dy) {
                return false;
            }
        }
    }
    true
}

// A resident's number says whose it is: its chunk and its place there.
fn resident_id(cx: i32, cy: i32, n: usize) -> u32 {
    0x8000_0000 | (((cx & 0x3FFF) as u32) << 17) | (((cy & 0x3FFF) as u32) << 3) | (n as u32 & 7)
}

impl Survival {
    // How well the player is seen at this hour: a torch gives one away.
    fn seen_by(&self) -> f64 {
        let light = survival::night::sight_scale(self.clock.hour);
        if self.torch && self.player.on_foot { light.max(survival::night::TORCH_SIGHT) } else { light }
    }
}

// What stands in the nine chunks round one and is lived by, outside the settlements: houses with an airfield's buildings, and the posts (foe::LONE_POST).
fn lone_round(world: &World, cx: i32, cy: i32) -> (u32, u32) {
    let (mut houses, mut posts) = (0, 0);
    for dy in -1..2 {
        for dx in -1..2 {
            let (x, y) = (cx + dx, cy + dy);
            let slot = match world.get(x, y) {
                Some(i) => i,
                None => continue,
            };
            for o in world.slots[slot].obs.iter() {
                if o.kind != KIND_BOX || !o.house || o.own_cx != x || o.own_cy != y || crate::barn::is(o.civic) {
                    continue;
                }
                if o.civic >= outposts::NUCLEAR && o.civic <= outposts::WATCH {
                    posts += 1;
                } else if !sites::of_sites(o.civic) || o.civic == sites::CONTROL || o.civic == sites::HANGAR || o.civic == sites::GATEHOUSE || o.civic == sites::STORE {
                    houses += 1;
                }
            }
        }
    }
    (houses, posts)
}

// The size of the largest settlement that the point lies in, 0 outside them.
fn settlement(towns: &[Town], organic: bool, x: f64, y: f64) -> i32 {
    let mut size = 0;
    for k in 0..towns.len() {
        if in_town(&towns[k..k + 1], organic, x, y, 0.0) {
            size = size.max(towns[k].size);
        }
    }
    size
}

// The residents of a chunk: how many by the settlement it lies in (foe.rs, "who lives where"), or with `everywhere` by the numbers of
// population.js, by habitat and biome alone; which kinds, some in the houses, the rest outdoors and clear of them, half of those in a
// built chunk before a front door. Nobody near (sx, sy), where the life began.
// Only what is the same however the chunk was streamed is asked of the world: its houses and its ground. `salt`: 0, or a number that a server
// mixes in and keeps to itself (horde.rs), so that nobody can tell from the seed who lives where.
pub fn plan(world: &World, cx: i32, cy: i32, sx: f64, sy: f64, fast: bool, salt: u32, everywhere: bool, out: &mut Vec<Zombie>) {
    let ox = (cx as f64) * CHUNK;
    let oy = (cy as f64) * CHUNK;
    let mx = ox + CHUNK * 0.5;
    let my = oy + CHUNK * 0.5;
    let mut houses: Vec<HouseSpec> = Vec::new();
    for dy in -1..2 {
        for dx in -1..2 {
            own_houses(world, cx + dx, cy + dy, &mut houses);
        }
    }
    let doors = houses.len() as u32;
    let mut towns = Vec::new();
    towns_near(&world.seed, ox, oy, ox + CHUNK, oy + CHUNK, &mut towns);
    let size = settlement(&towns, world.organic, mx, my);
    let habitat = foe::habitat(size > 0, doors);
    let biome = biome_at(&world.seed, mx, my);
    let mut key = world.seed.key();
    key.word("residents");
    key.int(cx as i64);
    key.int(cy as i64);
    if salt != 0 {
        key.int(salt as i64);
    }
    let mut r = MixRng::from_key(&key);
    let roll = r.next();
    let count = if everywhere {
        foe::resident_count(habitat, biome, roll)
    } else if size > 0 {
        foe::whole(foe::in_settlement(habitat, size, biome), roll)
    } else {
        let (houses, posts) = lone_round(world, cx, cy);
        foe::whole(foe::in_country(houses, posts, biome), roll)
    };
    let count = count.min(if everywhere { 8 } else { SHARED as u32 }) as usize;
    // Where few live, their numbers begin anywhere: a server brings the killed back by them, a third after another (world/areas, graves.rt).
    let shift = if everywhere { 0 } else { (r.next() * SHARED as f64) as usize };
    // (a police station has its two whatever the count says, and some have always been in the bunker, whatever lives on its hill)
    let deep = world.deep.filter(|d| world.houses && chunk_of(d.at.0) == cx && chunk_of(d.at.1) == cy);
    if count == 0 && deep.is_none() && !houses.iter().any(|s| s.civic == worldgen::civic::POLICE) {
        return;
    }
    let slot = match world.get(cx, cy) {
        Some(i) => i,
        None => return,
    };
    let built = habitat != foe::WILD;
    // the chunk's own houses, and of those the ones somebody may live in
    let mut own: Vec<HouseSpec> = Vec::new();
    own_houses(world, cx, cy, &mut own);
    let mut lived: Vec<HouseSpec> = Vec::new();
    for k in 0..own.len() {
        let s = own[k];
        if !world.houses || !housewalk::may_open(&s) {
            continue;
        }
        let mut lot = world.seed.key();
        lot.word("occupied");
        lot.int(s.lcx.floor() as i64);
        lot.int(s.lcy.floor() as i64);
        if salt != 0 {
            lot.int(salt as i64);
        }
        let (hx, hy) = to_world(&s, s.shift, s.front_b - s.d * 0.5);
        if MixRng::from_key(&lot).next() < foe::OCCUPIED_CHANCE && flat(hx, hy, sx, sy) >= foe::START_CLEAR + s.w {
            lived.push(s);
        }
    }
    let first = out.len();
    // a police station is never empty, not even one near the start
    let mut duty: Vec<HouseSpec> = Vec::new();
    for k in 0..own.len() {
        let s = own[k];
        let (hx, hy) = to_world(&s, s.shift, s.front_b - s.d * 0.5);
        if s.civic == worldgen::civic::POLICE && world.houses && housewalk::may_open(&s) && flat(hx, hy, sx, sy) >= foe::DUTY_CLEAR && duty.is_empty() {
            duty.push(s);
        }
    }
    let mut posts: &[foe::FoeKind] = if duty.is_empty() { &[] } else { &foe::ON_DUTY };
    if let Some(d) = deep.filter(|_| own.iter().any(|s| s.civic == worldgen::civic::BUNKER_SHED)) {
        duty = vec![d.house];
        posts = &foe::IN_BUNKER;
    }
    let guards = posts.len();
    for n in 0..guards {
        let s = duty[0];
        let kind = posts[n];
        // the numbers from the top: the others count from below
        let mut z = blank(resident_id(cx, cy, 7 - n), kind, 0.0, 0.0, 0.0, 0.0, foe::pace(kind, fast).0, Mind::Idle, false);
        let (x, y) = to_world(&s, s.door(), s.front_b + 50.0);
        z.x = x;
        z.y = y;
        z.resident = true;
        z.inside = INDOORS_WAITING;
        z.lot_x = s.lcx;
        z.lot_y = s.lcy;
        z.home_x = x;
        z.home_y = y;
        z.goal_x = x;
        z.goal_y = y;
        z.anchor_x = x;
        z.anchor_y = y;
        out.push(z);
    }
    let count = count.min(8 - guards);
    let below = SHARED.min(8 - guards); // the numbers that are left to them
    for n in 0..count {
        let roll = r.next();
        let kind = foe::live_kind(if fast { foe::roll_kind(roll) } else { foe::roll_kind_slow(roll) });
        let def = foe::def(kind);
        let (speed, wide) = foe::pace(kind, fast);
        let spread = if kind == foe::WALKER { (r.next() - 0.5) * wide } else { 0.0 };
        let mut z = blank(resident_id(cx, cy, if everywhere { n } else { (n + shift) % below }), kind, 0.0, 0.0, 0.0, 0.0, speed + spread, Mind::Idle, false);
        z.resident = true;
        let mut placed = false;
        if built && lived.len() > 0 && r.next() < foe::INDOOR_SHARE {
            let s = lived[((r.next() * lived.len() as f64) as usize).min(lived.len() - 1)];
            let mut there = 0;
            for k in first..out.len() {
                if out[k].inside == INDOORS_WAITING && out[k].lot_x == s.lcx && out[k].lot_y == s.lcy {
                    there += 1;
                }
            }
            if there < foe::PER_HOUSE {
                // until the house is opened it stands for itself before its front door
                let (x, y) = to_world(&s, s.door(), s.front_b + 50.0);
                z.x = x;
                z.y = y;
                z.inside = INDOORS_WAITING;
                z.lot_x = s.lcx;
                z.lot_y = s.lcy;
                placed = true;
            }
        }
        let mut tries = 0;
        while !placed && tries < ATTEMPTS {
            tries += 1;
            let (x, y) = if built && own.len() > 0 && r.next() < 0.5 {
                let s = own[((r.next() * own.len() as f64) as usize).min(own.len() - 1)];
                let a = s.door() + (r.next() - 0.5) * 300.0;
                to_world(&s, a, s.front_b + 40.0 + r.next() * 200.0)
            } else {
                let x = ox + r.next() * CHUNK;
                (x, oy + r.next() * CHUNK)
            };
            if chunk_of(x) != cx || chunk_of(y) != cy || flat(x, y, sx, sy) < foe::START_CLEAR || world.footing(x, y) < world.water(x, y) {
                continue;
            }
            let mut clear = true;
            let obs = &world.slots[slot].obs;
            for k in 0..obs.len() {
                if obs[k].kind == KIND_BOX && in_footprint(&obs[k], x, y, def.radius + 4.0) {
                    clear = false;
                    break;
                }
            }
            for k in first..out.len() {
                if flat(x, y, out[k].x, out[k].y) < (def.radius + foe::def(out[k].kind).radius + 6.0).max(65.0) {
                    clear = false;
                }
            }
            if clear {
                z.x = x;
                z.y = y;
                placed = true;
            }
        }
        let yaw = (r.next() as f32) * 2.0 * PI;
        z.yaw = yaw;
        z.face_x = -(sin(yaw) as f64);
        z.face_y = -(cos(yaw) as f64);
        z.timer = senses::idle_time(r.next());
        z.phase = r.next() as f32;
        z.home_x = z.x;
        z.home_y = z.y;
        z.goal_x = z.x;
        z.goal_y = z.y;
        z.anchor_x = z.x;
        z.anchor_y = z.y;
        if placed {
            out.push(z);
        }
    }
}

// A free spot in an open house for one of its residents, the same one for the same resident; upstairs for some. In a block of flats it
// may be on any storey.
fn spot_in_house(h: &HouseWalk, id: u32) -> Option<(f64, f64, f64)> {
    let lot = (h.spec.lcx.floor() as i64 as u32).wrapping_mul(2654435761) ^ (h.spec.lcy.floor() as i64 as u32).wrapping_mul(40503);
    let mut rng = Rng::new((id ^ lot) | 1);
    let block = crate::flats::is(h.spec.civic);
    let up = if block {
        ((rng.next_f32() * h.storeys as f32) as usize).min(h.storeys - 1)
    } else if h.storeys > 1 && rng.next_f32() < UPSTAIRS {
        1
    } else {
        0
    };
    for n in 0..60 {
        let storey = if block || n < 40 { up } else { 0 };
        let z = h.floor_z(storey);
        let a = h.a0 + 24.0 + (rng.next_f32() as f64) * (h.a1 - h.a0 - 48.0);
        let f = h.f0 + 24.0 + (rng.next_f32() as f64) * (h.f1 - h.f0 - 48.0);
        let (mut x, mut y) = to_world(&h.spec, a, f);
        // (upstairs the well of the stair has no floor)
        if !h.push(&mut x, &mut y, 15.0, z) && h.indoors(x, y, z + 30.0) && ((!block && storey == 0) || h.surface(x, y, z).map_or(false, |s| (s.0 - z).abs() < 0.5)) {
            return Some((x, y, z));
        }
    }
    None
}

// Gives a waiting one its place on the ground, in its house if that is where it lives. False: not yet, its chunk or its rooms are not there.
pub fn come_home(world: &World, z: &mut Zombie) -> bool {
    if z.inside == INDOORS_WAITING {
        match open_house(world, z.lot_x, z.lot_y) {
            Some((i, k)) => {
                match spot_in_house(&world.slots[i].open[k], z.id) {
                    Some((x, y, floor)) => {
                        z.x = x;
                        z.y = y;
                        z.z = floor;
                        z.inside = INDOORS;
                    }
                    None => z.inside = OUTDOORS,
                }
                z.home_x = z.x;
                z.home_y = z.y;
                z.goal_x = z.x;
                z.goal_y = z.y;
                z.anchor_x = z.x;
                z.anchor_y = z.y;
            }
            None => {
                // its chunk has its rooms and the house is not among the open ones: it never opens, so this one stays outside
                match drawn_in(world, z.lot_x, z.lot_y) {
                    Some(i) => {
                        if !world.slots[i].inner {
                            return false;
                        }
                        z.inside = OUTDOORS;
                    }
                    None => return false,
                }
            }
        }
    } else if z.inside == INDOORS {
        // put away indoors: wait for the rooms
        match drawn_in(world, z.lot_x, z.lot_y) {
            Some(i) => {
                if !world.slots[i].inner {
                    return false;
                }
            }
            None => return false,
        }
    }
    if !world.has(chunk_of(z.x), chunk_of(z.y)) {
        return false;
    }
    if z.inside != INDOORS {
        z.z = world.footing(z.x, z.y).max(world.water(z.x, z.y) - under(world, z.kind));
    }
    true
}

// ... and out of whatever stands there.
pub(crate) fn step_clear(world: &World, z: &mut Zombie, scratch: &mut Vec<Obstacle>) {
    if z.inside != INDOORS {
        world.collide_circle(&mut z.x, &mut z.y, wall_radius(z.kind), z.z, scratch);
        z.z = world.stand(z.x, z.y, z.z);
    }
}

impl Survival {
    // A life begins: (x, y) is the player. The residents come chunk by chunk, in foes_step.
    pub fn foes_start(&mut self, _world: &World, x: f64, y: f64, _yaw: f32) {
        self.foes.start_x = x;
        self.foes.start_y = y;
    }

    // Everybody who lives on what is loaded, up at once: those out of doors at their places, the others in the record of their chunk until their house
    // has its rooms. `share` of them, 0 to 1. Nobody is put away or added afterwards but these. How many are up, and wait.
    pub fn foes_everywhere(&mut self, world: &World, share: f64) -> (usize, usize) {
        self.foes.all_up = true;
        let mut chunks: Vec<(i32, i32)> = world.slots.iter().filter(|s| s.live).map(|s| (s.cx, s.cy)).collect();
        chunks.sort_by_key(|c| (c.1, c.0));
        let (mut up, mut wait) = (0, 0);
        for (cx, cy) in chunks {
            if !surrounded(world, cx, cy) {
                continue;
            }
            let mut born: Vec<Zombie> = Vec::new();
            plan(world, cx, cy, self.foes.start_x, self.foes.start_y, self.foes.fast, 0, true, &mut born);
            let at = self.foes.record_at(cx, cy);
            self.foes.records[at].planned = true;
            for mut z in born {
                if (z.id.wrapping_mul(0x9e37_79b1) >> 16) as f64 >= share * 65536.0 {
                    continue;
                }
                if z.inside == OUTDOORS && up < ALL_CAP && come_home(world, &mut z) {
                    step_clear(world, &mut z, &mut self.scratch);
                    self.foes.list.push(z);
                    up += 1;
                } else {
                    self.foes.records[at].waiting.push(z);
                    wait += 1;
                }
            }
        }
        (up, wait)
    }

    // Some of those that stand about out of doors set out for the circle (x, y, r) from less than `far` outside it, until `enough` are in it or on their
    // way. Called now and then: `one_in` of them at a time, so that they do not all start as one.
    pub fn foes_follow(&mut self, to: [f64; 3], far: f64, enough: usize, one_in: u32) {
        let mut there = 0;
        for z in self.foes.list.iter() {
            let goes = z.mind == Mind::Investigate && flat(z.goal_x, z.goal_y, to[0], to[1]) < to[2];
            there += (z.alive() && (goes || flat(z.x, z.y, to[0], to[1]) < to[2])) as usize;
        }
        for z in self.foes.list.iter_mut() {
            if there >= enough {
                return;
            }
            let d = flat(z.x, z.y, to[0], to[1]);
            if !z.alive() || z.inside != OUTDOORS || d < to[2] || d > to[2] + far || (z.mind != Mind::Idle && z.mind != Mind::Wander) || self.foes.far_rng.next_u32() % one_in != 0 {
                continue;
            }
            let (a, r) = (self.foes.far_rng.next_f32() * TWO_PI, to[2] * 0.9 * (self.foes.far_rng.next_f32() as f64).sqrt());
            z.goal_x = to[0] + cos(a) as f64 * r;
            z.goal_y = to[1] + sin(a) as f64 * r;
            z.mind = Mind::Investigate;
            z.timer = flat(z.x, z.y, z.goal_x, z.goal_y) / z.speed.max(1.0) * 2.0;
            there += 1;
        }
    }

    // Walkers that already hunt the player, one behind the other where `yaw` looks, so that they come one after another. No part of
    // a life: for checks, and whoever wants somebody to try a weapon on.
    pub fn foes_hunters(&mut self, world: &World, x: f64, y: f64, yaw: f32, count: usize) {
        for i in 0..count {
            let angle = yaw + (((i * 3) % 10) as f32 - 4.5) * 0.09;
            let far = 300.0 + 100.0 * (i as f64);
            let mut zx = x - (sin(angle) as f64) * far;
            let mut zy = y - (cos(angle) as f64) * far;
            let ground = world.footing(zx, zy);
            world.collide_circle(&mut zx, &mut zy, foe::def(foe::WALKER).radius, ground, &mut self.scratch);
            let z = world.footing(zx, zy);
            self.foes.spawn(foe::WALKER, zx, zy, z, angle + PI, Mind::Hunt, false);
        }
    }

    pub fn foes_step(&mut self, s: &Step, world: &mut World, _ch: &mut Character, _boom: &mut Boom) {
        let dt = s.dt;
        self.foes.age += dt;
        self.foes.rooms.now = self.foes.age;
        self.foes.bite_wait = (self.foes.bite_wait - dt).max(0.0);
        let p = self.player;
        // the player's own steps
        self.foes.step_t -= dt;
        if p.moving && p.on_foot && !self.dead && self.foes.step_t <= 0.0 {
            let far = if p.swimming { senses::NOISE_SWIMMING } else if p.lying { senses::NOISE_LYING } else { senses::footstep_radius(p.sneaking, p.sprinting) };
            self.loud(far);
            self.foes.step_t = senses::STEP_EVERY;
        }
        // a bicycle is heard a fifth as far as steps at cruising speed, as far as steps when pedalled hard
        if let Some(r) = self.ride {
            if r.speed > 1.0 && !self.dead && self.foes.step_t <= 0.0 {
                let steps = senses::footstep_radius(false, false);
                self.loud(if r.hard { steps } else { steps * 0.2 });
                self.foes.step_t = senses::STEP_EVERY;
            }
        }
        // and its bell as far as a shout: as far as the cry of a zombie that has noticed somebody
        if self.bell && !self.dead {
            self.loud(senses::NOISE_CRY);
        }
        self.foes_bury(dt);
        self.foes_population(s, world);
        self.foes_run_over(s);
        // a boat's engine, or its oars
        if p.loud > 0.0 && !self.dead && self.foes.step_t <= 0.0 {
            self.foes.noise(p.x, p.y, p.z, p.loud);
            self.foes.step_t = senses::STEP_EVERY;
        }
        let prey = Prey { who: 0, x: p.x, y: p.y, z: p.z, alive: !self.dead && !self.unseen(), in_reach: p.in_reach, girth: if p.on_foot || self.ride.is_some() { 0.0 } else { VEHICLE_GIRTH }, sneaking: p.sneaking, lying: p.lying, mid: p.lowered(p.z + CHEST, lying::CHEST_UP), light: self.seen_by(), house: house_at(world, p.x, p.y, p.z), perch: if p.on_foot { world.a_ladder(p.x, p.y, p.z, !p.climbing) } else { None } };
        let others = self.foes_others(world, dt);
        self.foes_grid();
        self.siege_tally(world, dt);
        for i in 0..self.foes.list.len() {
            if self.foes.list[i].alive() {
                self.foe_step(s, world, i, &prey, &others);
            }
        }
        if self.npcs.on {
            for n in self.foes.noises.iter() {
                self.npcs.heard.push(Heard { x: n.x, y: n.y, z: n.z, radius: n.radius });
            }
        }
        // all have been heard (those of the slices after this one come at the next step)
        self.foes.noises.clear();
        // but the cries of this step at the next one, by everybody alike
        for i in 0..self.foes.cries.len() {
            let n = self.foes.cries[i];
            self.foes.noises.push(n);
        }
        self.foes.cries.clear();
        let mut stored = 0;
        for r in 0..self.foes.records.len() {
            stored += self.foes.records[r].waiting.len();
        }
        self.foes.stored = stored;
    }

    // The people who are not players that the zombies may go for: those alive and awake. None, and nothing is done, without them.
    fn foes_others(&mut self, world: &World, dt: f64) -> Vec<Prey> {
        let mut out: Vec<Prey> = Vec::new();
        if !self.npcs.on {
            return out;
        }
        let light = survival::night::sight_scale(self.clock.hour);
        let (px, py, reach) = (self.player.x, self.player.y, self.npcs.reach);
        for n in self.npcs.list.iter_mut() {
            n.hands.bite_wait = (n.hands.bite_wait - dt).max(0.0);
            let p = n.place();
            if n.dead || (p[0] - px) * (p[0] - px) + (p[1] - py) * (p[1] - py) > reach * reach || !surrounded(world, chunk_of(p[0]), chunk_of(p[1])) {
                continue;
            }
            out.push(Prey { who: n.id, x: p[0], y: p[1], z: p[2], alive: true, in_reach: true, girth: 0.0, sneaking: n.crouch > 0.5, lying: false, mid: n.chest()[2], light: light, house: house_at(world, p[0], p[1], p[2]), perch: None });
        }
        out
    }

    // The dead lie their time out; above the cap the oldest goes first.
    fn foes_bury(&mut self, dt: f64) {
        let mut dead = 0;
        let mut write = 0;
        for read in 0..self.foes.list.len() {
            let mut z = self.foes.list[read];
            if !z.alive() {
                z.down += dt;
                if z.down > foe::BODY_STAYS {
                    continue;
                }
                dead += 1;
            }
            self.foes.list[write] = z;
            write += 1;
        }
        self.foes.list.truncate(write);
        while dead > foe::BODIES_CAP {
            let mut oldest = 0;
            let mut age = -1.0;
            for k in 0..self.foes.list.len() {
                if self.foes.list[k].down > age {
                    age = self.foes.list[k].down;
                    oldest = k;
                }
            }
            self.foes.list.remove(oldest);
            dead -= 1;
        }
    }

    // Residents out of the world far off, chunks planned, and the waiting ones put in where nobody sees it.
    fn foes_population(&mut self, s: &Step, world: &mut World) {
        let p = self.player;
        let pcx = chunk_of(p.x);
        let pcy = chunk_of(p.y);
        let all_up = self.foes.all_up;
        let cap = if all_up { ALL_CAP } else if self.clock.is_night() { NIGHT_CAP } else { DAY_CAP };
        let mut living = 0;
        let mut write = 0;
        for read in 0..self.foes.list.len() {
            let mut z = self.foes.list[read];
            if z.alive() && !self.foes.kept {
                if z.pack {
                    if flat(z.x, z.y, p.x, p.y) > PACK_LOST {
                        continue;
                    }
                } else if if all_up { (chunk_of(z.x) - pcx).abs().max((chunk_of(z.y) - pcy).abs()) >= ROOMS_FAR && house_at(world, z.x, z.y, z.z).is_some() } else { (chunk_of(z.x) - pcx).abs() > POP_OUT || (chunk_of(z.y) - pcy).abs() > POP_OUT } {
                    z.mind = Mind::Idle;
                    z.act = Move::Free;
                    z.sees = false;
                    z.hunt = 0.0;
                    z.stagger = 0.0;
                    z.knock = 0.0;
                    z.after = 0;
                    z.let_go();
                    let at = self.foes.record_at(chunk_of(z.x), chunk_of(z.y));
                    self.foes.records[at].waiting.push(z);
                    continue;
                } else {
                    living += 1;
                }
            }
            self.foes.list[write] = z;
            write += 1;
        }
        self.foes.list.truncate(write);
        if self.foes.nobody {
            return;
        }
        // nothing comes while flying: after landing they are put in out of sight
        if let Some(f) = s.flight {
            if f.aboard {
                return;
            }
        }
        // one too many for the night: the farthest that has noticed nothing goes back
        if living > cap {
            let mut far = SEEN_FAR;
            let mut which: Option<usize> = None;
            for k in 0..self.foes.list.len() {
                let z = self.foes.list[k];
                let d = flat(z.x, z.y, p.x, p.y);
                if z.alive() && !z.pack && (z.mind == Mind::Idle || z.mind == Mind::Wander) && d > far {
                    far = d;
                    which = Some(k);
                }
            }
            if let Some(k) = which {
                self.foes.put_away(k);
                living -= 1;
            }
        }
        let mut planned = 0;
        for k in 0..self.foes.around.len() {
            if planned >= PLAN_PER_STEP {
                break;
            }
            let cx = pcx + self.foes.around[k].0;
            let cy = pcy + self.foes.around[k].1;
            let (found, at) = self.foes.record(cx, cy);
            if (found && self.foes.records[at].planned) || !surrounded(world, cx, cy) {
                continue;
            }
            let at = self.foes.record_at(cx, cy);
            let mut born: Vec<Zombie> = Vec::new();
            plan(world, cx, cy, self.foes.start_x, self.foes.start_y, self.foes.fast, 0, false, &mut born);
            self.foes.records[at].planned = true;
            for n in 0..born.len() {
                self.foes.records[at].waiting.push(born[n]);
            }
            planned += 1;
        }
        let fresh = self.foes.age < FRESH;
        let turns = if fresh { (POP_SIDE * POP_SIDE) as usize } else { PLACE_PER_STEP };
        for _t in 0..turns {
            self.foes.cursor = (self.foes.cursor + 1) % self.foes.around.len();
            let (dx, dy) = self.foes.around[self.foes.cursor];
            let (found, at) = self.foes.record(pcx + dx, pcy + dy);
            if !found {
                continue;
            }
            let mut n = 0;
            let mut write = 0;
            let wlen = self.foes.records[at].waiting.len();
            while n < wlen {
                let mut z = self.foes.records[at].waiting[n];
                // a quarter is held for those who live in houses: the rooms come later than the streets, which would fill all
                if living < cap {
                    let room = if z.inside == OUTDOORS { living < cap - cap / 4 } else { true };
                    if room && self.foes_bring(s, world, &mut z, fresh) {
                        self.foes.list.push(z);
                        living += 1;
                        n += 1;
                        continue;
                    }
                }
                self.foes.records[at].waiting[write] = z;
                write += 1;
                n += 1;
            }
            self.foes.records[at].waiting.truncate(write);
        }
    }

    // May this waiting one come into the world now? Gives it its place on the ground, in its house if that is where it lives.
    fn foes_bring(&mut self, s: &Step, world: &World, z: &mut Zombie, fresh: bool) -> bool {
        if !come_home(world, z) {
            return false;
        }
        // (where it will stand, out of what is in its way there: that is the place to be out of sight)
        let mut at = *z;
        step_clear(world, &mut at, &mut self.scratch);
        if !fresh {
            let d = flat(at.x, at.y, self.player.x, self.player.y);
            if d < NEVER_NEAR {
                return false;
            }
            if d < SEEN_FAR {
                let eye = s.aim.eye;
                let vx = at.x - eye[0];
                let vy = at.y - eye[1];
                let len = ((vx * vx + vy * vy) * (s.aim.look[0] * s.aim.look[0] + s.aim.look[1] * s.aim.look[1])).sqrt();
                let ahead = len < 1.0e-6 || vx * s.aim.look[0] + vy * s.aim.look[1] > VIEW_COS * len;
                if ahead && world.sight_blocked(eye, [at.x, at.y, at.z + 40.0], &mut self.scratch).is_none() {
                    return false;
                }
            }
        }
        *z = at;
        true
    }

    // The driven car against whoever is in its way (sim/vehicles.js runOverZombies). The step only reads the car, so what it loses
    // is left in foes.car_drag. Where they go is their bodies' business (foes_dolls), dead or not.
    fn foes_run_over(&mut self, s: &Step) {
        self.foes.car_drag = 1.0;
        self.foes.car_cost = 0.0;
        let cars = match s.cars {
            Some(c) => c,
            None => return,
        };
        let d = match cars.driven {
            Some(d) => d,
            None => return,
        };
        let speed = d.state.speed;
        if speed.abs() < foe::CAR_MIN_HIT {
            return;
        }
        let ahead = world_point(&d.state, 1.0, 0.0);
        let fx = ahead.0 - d.state.x;
        let fy = ahead.1 - d.state.y;
        self.foes_struck((d.state.x, d.state.y, d.z), (fx, fy), speed);
        if self.npcs.on {
            self.npc_run_over(d.state.x, d.state.y, d.z, fx, fy, speed.abs());
        }
    }

    // A car at `at` that points the way (fx, fy) against the zombies in its way (a scene's too: stage.rs).
    pub(crate) fn foes_struck(&mut self, at: (f64, f64, f64), (fx, fy): (f64, f64), speed: f64) {
        let way = if speed > 0.0 { 1.0 } else { -1.0 };
        for i in 0..self.foes.list.len() {
            let mut z = self.foes.list[i];
            if !z.alive() || z.car_wait > 0.0 || (z.z - at.2).abs() > 60.0 {
                continue;
            }
            let r = foe::def(z.kind).radius;
            let dx = z.x - at.0;
            let dy = z.y - at.1;
            let along = dx * fx + dy * fy;
            let side = -dx * fy + dy * fx;
            if along.abs() > HALF_LENGTH + r || side.abs() > HALF_WIDTH + r {
                continue;
            }
            z.car_wait = foe::CAR_HIT_COOLDOWN;
            if z.in_window() {
                z.let_go();
            }
            self.foes.car_drag *= foe::CAR_SLOWING;
            self.foes.car_cost += if z.kind == foe::BRUTE { survival::crash::BRUTE } else { survival::crash::WALKER };
            let damage = foe::car_damage(speed);
            z.hp -= damage;
            self.event(EventKind::Hit, z.x, z.y, z.z, damage);
            let killed = z.hp <= 1.0e-6;
            // off the bumper, a little away from the car's middle line: the legs are taken from under it and the head comes after
            let turn = (side / (HALF_WIDTH + r)) as f32 * 0.5;
            let c = cos(turn) as f64;
            let sn = sin(turn) as f64;
            let v = speed.abs() as f32;
            let spin = side.max(-40.0).min(40.0) as f32 * 0.06 * way as f32;
            let kick = Kick { dx: way * (fx * c - fy * sn), dy: way * (fx * sn + fy * c), low: v * 1.05, high: v * 0.55, up: 25.0 + v * 0.22, spin: spin };
            let figure = self.foes.plain_figure(&self.foes.list[i]);
            let shown = self.foes.figure(&self.foes.list[i]);
            self.foes.flings.push(Fling { figure: figure, shown: shown, kick: kick });
            z.act = Move::Free;
            if killed {
                z.down = 0.0;
                self.kills += 1;
                self.event(EventKind::ZombieDied, z.x, z.y, z.z, z.kind as f64);
            } else {
                z.knock = foe::DOWN_SECONDS + foe::GET_UP_SECONDS;
                z.mind = Mind::Hunt;
                z.hunt = z.hunt.max(senses::HUNT_MEMORY);
                z.after = 0;
            }
            self.foes.list[i] = z;
        }
    }

    // Every zombie that is up goes for number `who` of the people, or (0) to a place (a scene's order: stage.rs).
    pub(crate) fn foes_hunt(&mut self, who: u32, at: [f64; 3]) {
        for z in self.foes.list.iter_mut() {
            if !z.alive() {
                continue;
            }
            z.goal_x = at[0];
            z.goal_y = at[1];
            z.after = who;
            if who != 0 {
                z.mind = Mind::Hunt;
                z.hunt = 30.0;
            } else {
                z.mind = Mind::Investigate;
                z.timer = flat(z.x, z.y, at[0], at[1]) / z.speed.max(1.0) * 2.0;
            }
        }
    }

    // The living into the cells of a square round the player, sorted by cell.
    fn foes_grid(&mut self) {
        let gx0 = self.player.x - CELL * (GRID as f64) * 0.5;
        let gy0 = self.player.y - CELL * (GRID as f64) * 0.5;
        for c in 0..(GRID * GRID + 1) {
            self.foes.cell_start[c] = 0;
        }
        self.foes.cell_of.clear();
        for i in 0..self.foes.list.len() {
            let fx = ((self.foes.list[i].x - gx0) / CELL).floor();
            let fy = ((self.foes.list[i].y - gy0) / CELL).floor();
            let mut cell = NO_CELL;
            if self.foes.list[i].alive() && fx >= 0.0 && fy >= 0.0 && fx < (GRID as f64) && fy < (GRID as f64) {
                cell = (fy as u32) * (GRID as u32) + (fx as u32);
                self.foes.cell_start[(cell as usize) + 1] += 1;
            }
            self.foes.cell_of.push(cell);
        }
        for c in 0..(GRID * GRID) {
            self.foes.cell_start[c + 1] += self.foes.cell_start[c];
            self.foes.cell_pos[c] = self.foes.cell_start[c];
        }
        let placed = self.foes.cell_start[GRID * GRID] as usize;
        self.foes.cell_items.clear();
        for _k in 0..placed {
            self.foes.cell_items.push(0);
        }
        for i in 0..self.foes.cell_of.len() {
            let cell = self.foes.cell_of[i];
            if cell != NO_CELL {
                let p = self.foes.cell_pos[cell as usize];
                self.foes.cell_items[p as usize] = i as u32;
                self.foes.cell_pos[cell as usize] = p + 1;
            }
        }
    }

    // How far zombie `i` (a copy `z`) is pushed off its neighbours in a step (sim/zombie-grid.js).
    fn foes_apart(&self, i: usize, z: &Zombie, dt: f64) -> (f64, f64) {
        let cell = if i < self.foes.cell_of.len() { self.foes.cell_of[i] } else { NO_CELL };
        if cell == NO_CELL {
            return (0.0, 0.0);
        }
        let gxi = (cell as usize) % GRID;
        let gyi = (cell as usize) / GRID;
        let x0 = if gxi > 0 { gxi - 1 } else { 0 };
        let y0 = if gyi > 0 { gyi - 1 } else { 0 };
        let r = foe::def(z.kind).radius;
        let mut sx = 0.0;
        let mut sy = 0.0;
        for gy in y0..(gyi + 2).min(GRID) {
            for gx in x0..(gxi + 2).min(GRID) {
                let c = gy * GRID + gx;
                let from = self.foes.cell_start[c] as usize;
                let to = self.foes.cell_start[c + 1] as usize;
                for k in from..to {
                    let j = self.foes.cell_items[k] as usize;
                    if j == i || j >= self.foes.list.len() {
                        continue;
                    }
                    let o = &self.foes.list[j];
                    let need = r + foe::def(o.kind).radius - 5.0;
                    let dx = z.x - o.x;
                    let dy = z.y - o.y;
                    let d2 = dx * dx + dy * dy;
                    if d2 >= need * need || (z.z - o.z).abs() > RISE_LIMIT {
                        continue;
                    }
                    let d = d2.sqrt();
                    let push = (need - d) * (3.0 * dt).min(0.5);
                    if d > 0.001 {
                        sx += dx / d * push;
                        sy += dy / d * push;
                    } else {
                        sx += if i < j { push } else { -push };
                    }
                }
            }
        }
        (sx, sy)
    }

    // Does it see the player: near enough, in its view, and nothing in between?
    fn foes_sees(&mut self, world: &World, z: &Zombie, prey: &Prey) -> bool {
        if !self.foes_in_view(z, prey) {
            return false;
        }
        let eye = [z.x, z.y, z.z + EYE * foe::def(z.kind).scale];
        world.sight_blocked(eye, [prey.x, prey.y, prey.mid], &mut self.scratch).is_none()
    }

    // The same but for what may be in between.
    fn foes_in_view(&self, z: &Zombie, prey: &Prey) -> bool {
        if (prey.z - z.z).abs() > SEE_RISE {
            return false;
        }
        // one that is already after the player does not lose him for his lying down
        let flat = prey.lying && z.mind != Mind::Chase && z.mind != Mind::Hunt;
        let range = if flat { senses::sight_range_lying(prey.light * self.senses.0) } else { senses::sight_range(prey.sneaking, prey.light * self.senses.0) };
        senses::in_view(prey.x - z.x, prey.y - z.y, -(sin(z.yaw) as f64), -(cos(z.yaw) as f64), range)
    }

    // At a look of a zombie that is after `cur`, with people about: whether it turns to another, who has to be seen. One that knows nobody takes the
    // nearest it sees; one that knows somebody turns only to one much nearer, unless its own is dead or out of reach. Sets `after` and `sees`, with
    // one line of sight more than without them at most.
    fn foes_turns(&mut self, world: &World, z: &mut Zombie, cur: Prey, player: &Prey, others: &[Prey]) -> Prey {
        let knows = z.sees || z.mind == Mind::Chase || z.mind == Mind::Hunt;
        let lost = !cur.alive || (!cur.in_reach && !z.pack);
        let mine = flat(z.x, z.y, cur.x, cur.y);
        let mut near = if !knows || lost { FOREVER } else { TURNS_AT * mine };
        let mut best: Option<Prey> = None;
        for k in 0..others.len() + 1 {
            let p = if k == 0 { *player } else { others[k - 1] };
            let d = flat(z.x, z.y, p.x, p.y);
            if p.who != cur.who && p.alive && (p.in_reach || z.pack) && d < near && self.foes_in_view(z, &p) {
                near = d;
                best = Some(p);
            }
        }
        // (its own first, if that one is nearer still)
        let own = !knows && !lost && best.is_some() && mine <= near;
        if own && self.foes_sees(world, z, &cur) {
            z.sees = true;
            return cur;
        }
        if let Some(p) = best {
            if self.foes_sees(world, z, &p) {
                z.after = p.who;
                z.sees = true;
                return p;
            }
        }
        z.sees = !own && cur.alive && self.foes_sees(world, z, &cur);
        cur
    }

    // May zombie `z` land a bite now, on whom it is after?
    fn foe_may_bite(&self, z: &Zombie) -> bool {
        if z.after == 0 {
            return self.foes.bite_wait <= 0.0 && !(self.fight.coming > 0.0 && self.fight.warded == z.id);
        }
        self.npcs.at(z.after).map_or(false, |i| !self.npcs.list[i].dead && self.npcs.list[i].hands.bite_wait <= 0.0)
    }

    // Is nothing between the two bodies, so that a blow can land?
    fn foes_clear(&mut self, world: &World, z: &Zombie, prey: &Prey) -> bool {
        let chest = [z.x, z.y, z.z + CHEST * foe::def(z.kind).scale];
        world.sight_blocked(chest, [prey.x, prey.y, prey.mid], &mut self.scratch).is_none()
    }

    // The newest of the new noises it can hear: where it was.
    fn foes_hears(&mut self, world: &World, z: &Zombie) -> Option<(f64, f64)> {
        let mut n = self.foes.noises.len();
        while n > 0 {
            n -= 1;
            let noise = self.foes.noises[n];
            let d = flat(z.x, z.y, noise.x, noise.y);
            let radius = noise.radius * noise.carries;
            if d > radius {
                continue;
            }
            // the ray only where it decides
            let ear = [z.x, z.y, z.z + EYE * foe::def(z.kind).scale];
            let wall = d > radius * self.senses.1 * senses::WALL_HEARING && world.sight_blocked(ear, [noise.x, noise.y, noise.z + 40.0], &mut self.scratch).is_some();
            if senses::hears(d, radius, self.senses.1, wall) {
                return Some((noise.x, noise.y));
            }
        }
        None
    }

    // The step of one too far off to notice anything: it stands about and strolls as the near ones do (senses::think), so that a town
    // seen from outside is alive. Those in houses stay where they are: their rooms may not be there.
    fn foe_far(&mut self, s: &Step, world: &World, z: &mut Zombie) {
        let dt = s.dt;
        if z.mind != Mind::Idle && z.mind != Mind::Wander {
            z.mind = Mind::Idle;
            z.timer = senses::idle_time(self.foes.far_rng.next_f32() as f64);
        }
        let mut gone = 0.0;
        if z.inside == OUTDOORS && z.rung == GROUNDED && world.has(chunk_of(z.x), chunk_of(z.y)) {
            let mut brain = Brain { mind: z.mind, goal_x: z.goal_x, goal_y: z.goal_y, timer: z.timer, hunt: 0.0, face_x: z.face_x, face_y: z.face_y };
            let roll1 = self.foes.far_rng.next_f32() as f64;
            let roll2 = self.foes.far_rng.next_f32() as f64;
            let (mx, my) = senses::think(&mut brain, z.x, z.y, None, None, None, z.speed, dt, roll1, roll2);
            z.mind = brain.mind;
            z.timer = brain.timer;
            z.face_x = brain.face_x;
            z.face_y = brain.face_y;
            if mx != 0.0 || my != 0.0 {
                let mut x = z.x + mx;
                let mut y = z.y + my;
                world.collide_circle(&mut x, &mut y, wall_radius(z.kind), z.z, &mut self.scratch);
                if world.has(chunk_of(x), chunk_of(y)) && world.footing(x, y) >= world.water(x, y) - 2.0 {
                    gone = flat(z.x, z.y, x, y) / dt.max(1.0e-6);
                    z.x = x;
                    z.y = y;
                    z.z = world.stand(x, y, z.z);
                }
                z.yaw = turned(z.yaw, atan2(-(z.face_x as f32), -(z.face_y as f32)), TURN * dt as f32);
            }
        }
        z.legs(dt as f32, if gone > 5.0 { foe_cycles(s.crowd, z.kind, gone.min(z.speed)) } else { 0.0 });
    }

    // The lit pipe bomb that has this one's ear: where it lies. It leaves what it is at for it, unless whom it is after is at its hand (`d` away). One
    // near enough hears it at one of its looks, and keeps at it until it goes up.
    fn foe_lured(&mut self, world: &World, z: &Zombie, prey: &Prey, d: f64) -> Option<(f64, f64)> {
        // (at its hand: near, on its floor, and nothing between)
        if self.blasts.lit.iter().all(|l| l.kind != blast::PIPE_BOMB) || (prey.alive && d < LURE_KEEPS && (prey.z - z.z).abs() < RISE_LIMIT && self.foes_clear(world, z, prey)) {
            return None;
        }
        let ear = [z.x, z.y, z.z + EYE * foe::def(z.kind).scale];
        let mut best: Option<(f64, f64, f64)> = None;
        for k in 0..self.blasts.lit.len() {
            let l = self.blasts.lit[k];
            if l.kind != blast::PIPE_BOMB || l.age < LURES_AFTER {
                continue;
            }
            let to = flat(z.x, z.y, l.at[0], l.at[1]);
            if to >= LURES || best.map_or(false, |b| to >= b.2) {
                continue;
            }
            // (one that makes for it already need not hear it again; it may still be rolling)
            let at_it = z.mind == Mind::Investigate && flat(z.goal_x, z.goal_y, l.at[0], l.at[1]) < 30.0;
            if !at_it && (z.look_t > 0.0 || (to > LURES * 0.5 && world.sight_blocked(ear, [l.at[0], l.at[1], l.at[2] + 8.0], &mut self.scratch).is_some())) {
                continue;
            }
            best = Some((l.at[0], l.at[1], to));
        }
        best.map(|b| (b.0, b.1))
    }

    // Propagate an alert when a zombie spots the player or begins an attack, waking nearby idle/wandering zombies.
    fn foes_alert(&mut self, world: &World, src: usize, x: f64, y: f64, z_h: f64, tx: f64, ty: f64, radius: f64) {
        let ear_src = [x, y, z_h + EYE];
        for j in 0..self.foes.list.len() {
            if j == src {
                continue;
            }
            let o = self.foes.list[j];
            if !o.alive() || o.rest > 0.0 || (o.mind != Mind::Idle && o.mind != Mind::Wander) || (o.z - z_h).abs() > RISE_LIMIT {
                continue;
            }
            let dist = flat(x, y, o.x, o.y);
            if dist > radius {
                continue;
            }
            let wall = dist > radius * senses::WALL_HEARING
                && world.sight_blocked(ear_src, [o.x, o.y, o.z + EYE * foe::def(o.kind).scale], &mut self.scratch).is_some();
            if senses::hears(dist, radius, 1.0, wall) {
                let mut w = self.foes.list[j];
                w.mind = Mind::Investigate;
                w.goal_x = tx;
                w.goal_y = ty;
                w.timer = senses::INVESTIGATE_NOISE;
                self.foes.list[j] = w;
            }
        }
    }

    // Whether another chasing/hunting zombie is nearby (triggers crowd flanking spread).
    fn foes_crowd_nearby(&self, i: usize, z: &Zombie) -> bool {
        let cell = if i < self.foes.cell_of.len() { self.foes.cell_of[i] } else { NO_CELL };
        if cell == NO_CELL {
            return false;
        }
        let gxi = (cell as usize) % GRID;
        let gyi = (cell as usize) / GRID;
        let span = 3usize;
        let x0 = gxi.saturating_sub(span);
        let y0 = gyi.saturating_sub(span);
        let r2 = CROWD_FLANK_DIST * CROWD_FLANK_DIST;
        for gy in y0..(gyi + span + 1).min(GRID) {
            for gx in x0..(gxi + span + 1).min(GRID) {
                let c = gy * GRID + gx;
                let from = self.foes.cell_start[c] as usize;
                let to = self.foes.cell_start[c + 1] as usize;
                for k in from..to {
                    let j = self.foes.cell_items[k] as usize;
                    if j == i || j >= self.foes.list.len() {
                        continue;
                    }
                    let o = &self.foes.list[j];
                    if o.alive() && (o.mind == Mind::Chase || o.mind == Mind::Hunt) && (z.z - o.z).abs() <= RISE_LIMIT {
                        let dx = z.x - o.x;
                        let dy = z.y - o.y;
                        if dx * dx + dy * dy <= r2 {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    // One living zombie's step: senses, mind, attack, walking.
    fn foe_step(&mut self, s: &Step, world: &World, i: usize, player: &Prey, others: &[Prey]) {
        let dt = s.dt;
        let mut z = self.foes.list[i];
        let def = foe::def(z.kind);
        // whom it is after: the player, unless there are people who are not
        let mut prey = *player;
        if z.after != 0 {
            match others.iter().find(|o| o.who == z.after) {
                Some(o) => prey = *o,
                None => {
                    // dead or gone: it knows nobody, and looks at once
                    z.after = 0;
                    z.sees = false;
                    z.hunt = 0.0;
                    z.look_t = 0.0;
                    if z.mind == Mind::Chase || z.mind == Mind::Hunt {
                        z.mind = Mind::Idle;
                        z.timer = senses::IDLE_MIN;
                    }
                }
            }
        }
        // one of a siege knows where the player is, and does what its course says (survive_course.rs)
        let order = self.foes.siege.orders.get(i).copied().unwrap_or(Order::none());
        let waits = order.kind == survive_course::WAIT;
        if order.kind != survive_course::NONE {
            prey = *player;
            z.after = 0;
            z.rest = 0.0;
        }
        let mut dx = prey.x - z.x;
        let mut dy = prey.y - z.y;
        let mut d = (dx * dx + dy * dy).sqrt();
        z.ready -= dt;
        z.car_wait -= dt;
        z.rest -= dt;
        z.way_t -= dt;
        // (far from the player is not far from everybody)
        let by_somebody = others.len() > 0 && (flat(z.x, z.y, player.x, player.y) <= self.foes.notice || others.iter().any(|o| flat(z.x, z.y, o.x, o.y) <= self.foes.notice));
        if d > self.foes.notice && !by_somebody && !z.pack && z.mind != Mind::Hunt && !(self.foes.all_up && z.mind == Mind::Investigate) && !z.climbs() && !z.in_window() {
            z.act = Move::Free;
            z.sees = false;
            z.after = 0;
            z.siege.way = siege::NONE;
            self.foe_far(s, world, &mut z);
            self.foes.list[i] = z;
            return;
        }
        if z.knock > 0.0 {
            z.knock -= dt;
            self.foes.list[i] = z;
            return;
        }
        if z.stagger > 0.0 {
            // reeling: no senses, no steps, and a wind-up or lunge that can be stopped is
            if def.attack.interruptible && (z.act == Move::Windup || z.act == Move::Lunge) {
                z.act = Move::Free;
                z.ready = z.stagger + foe::INTERRUPT_DELAY;
            }
            z.stagger -= dt;
            self.foes.list[i] = z;
            return;
        }
        if z.in_window() {
            self.foe_through(s, world, &mut z);
            self.foes.list[i] = z;
            return;
        }
        if z.climbs() {
            self.foe_climbs(s, world, i, &mut z, &prey);
            self.foes.list[i] = z;
            return;
        }
        if z.rung == ALOFT && world.a_ladder(z.x, z.y, z.z, true).is_none() {
            if world.ladder_waits(z.x, z.y) {
                // its roof is not there yet
                self.foes.list[i] = z;
                return;
            }
            z.rung = GROUNDED;
        }
        // ---- senses: eyes in turns, ears whenever there is something to hear
        z.look_t -= dt;
        let mut heard: Option<(f64, f64)> = None;
        // (a pipe bomb that beeps takes both)
        let lure = self.foe_lured(world, &z, &prey, d);
        if lure.is_some() {
            z.sees = false;
            if z.look_t <= 0.0 {
                z.look_t += LOOK_EVERY;
            }
        } else if z.rest > 0.0 {
            z.sees = false;
        } else {
            if z.look_t <= 0.0 {
                z.look_t += LOOK_EVERY;
                if others.len() > 0 && z.act == Move::Free && order.kind == survive_course::NONE {
                    prey = self.foes_turns(world, &mut z, prey, player, others);
                    dx = prey.x - z.x;
                    dy = prey.y - z.y;
                    d = (dx * dx + dy * dy).sqrt();
                } else {
                    z.sees = prey.alive && self.foes_sees(world, &z, &prey);
                }
            }
            if !z.sees && z.mind != Mind::Hunt && z.mind != Mind::Chase {
                heard = self.foes_hears(world, &z);
            }
        }
        let level = (prey.z - z.z).abs() < RISE_LIMIT;
        let bites = prey.alive && prey.in_reach;
        // ---- a brute that sees the player from some way off charges, and is out of breath after it
        if z.kind == foe::BRUTE {
            z.rush -= dt;
            if z.rush <= -RUSH_REST && z.sees && level && z.act == Move::Free && d > RUSH_FROM && d < RUSH_TO && prey.alive {
                z.rush = RUSH_LASTS;
                self.event(EventKind::Charge, z.x, z.y, z.z, 0.0);
            }
            z.speed = if z.rush > 0.0 { RUSH } else if z.rush > -RUSH_WINDED { def.speed * 0.25 } else { def.speed };
        }
        // ---- mind
        // (dawn ends the pack: what it knew for ever it now forgets like anyone)
        if !z.pack && order.kind == survive_course::NONE && z.hunt > LONGEST_HUNT {
            z.hunt = senses::HUNT_MEMORY;
        }
        if (z.pack || order.kind != survive_course::NONE) && prey.alive && z.mind != Mind::Chase && lure.is_none() {
            z.mind = Mind::Hunt;
            z.hunt = FOREVER;
        }
        let was = z.mind;
        let seen = if z.sees && prey.alive { Some((prey.x, prey.y)) } else { None };
        let quarry = if prey.alive && (prey.in_reach || z.pack) && z.rest <= 0.0 { Some((prey.x, prey.y)) } else { None };
        let mut brain = Brain { mind: z.mind, goal_x: z.goal_x, goal_y: z.goal_y, timer: z.timer, hunt: z.hunt, face_x: z.face_x, face_y: z.face_y };
        let roll1 = self.foes.rng.next_f32() as f64;
        let roll2 = self.foes.rng.next_f32() as f64;
        let (mut mx, mut my) = match lure {
            None => senses::think(&mut brain, z.x, z.y, seen, heard, quarry, z.speed, dt, roll1, roll2),
            Some(at) => {
                brain = Brain { mind: Mind::Investigate, goal_x: at.0, goal_y: at.1, timer: senses::INVESTIGATE_NOISE, hunt: 0.0, face_x: z.face_x, face_y: z.face_y };
                let to = flat(z.x, z.y, at.0, at.1);
                if to > 1.0e-6 {
                    brain.face_x = (at.0 - z.x) / to;
                    brain.face_y = (at.1 - z.y) / to;
                }
                // (not all at one distance: they make a ring)
                if to > LURE_STANDS + 12.0 * (z.id % 3) as f64 {
                    (brain.face_x * z.speed * dt, brain.face_y * z.speed * dt)
                } else {
                    (0.0, 0.0)
                }
            }
        };
        z.mind = brain.mind;
        z.goal_x = brain.goal_x;
        z.goal_y = brain.goal_y;
        z.timer = brain.timer;
        if let Some(h) = heard.filter(|_| self.foes.all_up && z.mind == Mind::Investigate) {
            // (as long as the way to where that was takes it: a shot is heard from far off here)
            z.timer = z.timer.max(flat(z.x, z.y, h.0, h.1) / z.speed.max(1.0) * 1.5);
        }
        z.hunt = brain.hunt;
        if self.foes.all_up && z.mind == Mind::Investigate && flat(z.x, z.y, z.goal_x, z.goal_y) < SIEGE_FROM && self.foes.shots.contains(&(z.goal_x, z.goal_y)) {
            // it has come for a shot, and who fired it is still in that house: it breaks in
            let near = |p: &Prey| p.alive && p.in_reach && p.house.is_some() && flat(p.x, p.y, z.goal_x, z.goal_y) < SIEGE_NEAR;
            if let Some(p) = std::iter::once(player).chain(others.iter()).find(|p| near(p)) {
                z.after = p.who;
                z.mind = Mind::Hunt;
                z.hunt = SIEGE;
                z.goal_x = p.x;
                z.goal_y = p.y;
            }
        }
        z.face_x = brain.face_x;
        z.face_y = brain.face_y;
        if z.mind == Mind::Chase && (was == Mind::Idle || was == Mind::Wander || was == Mind::Investigate) {
            self.event(EventKind::Noticed, z.x, z.y, z.z, z.kind as f64);
            // its cry brings those near by to look
            let carries = if z.kind == foe::FERAL { senses::NOISE_SHRIEK } else { senses::NOISE_CRY };
            self.foes.cries.push(Noise { x: z.x, y: z.y, z: z.z, radius: carries, carries: 1.0 });
            self.foes_alert(world, i, z.x, z.y, z.z, prey.x, prey.y, ALERT_NOTICE);
        }
        // ---- it waits its turn: to its post, and there it faces the house
        if waits && lure.is_none() {
            z.goal_x = order.x;
            z.goal_y = order.y;
            let to = flat(z.x, z.y, order.x, order.y);
            let (ux, uy) = if to > POST_NEAR { ((order.x - z.x) / to, (order.y - z.y) / to) } else { (0.0, 0.0) };
            mx = ux * to.min(z.speed * dt);
            my = uy * to.min(z.speed * dt);
            if to <= POST_NEAR {
                if let Some(c) = &self.course {
                    let far = flat(z.x, z.y, c.mid.0, c.mid.1).max(1.0);
                    z.face_x = (c.mid.0 - z.x) / far;
                    z.face_y = (c.mid.1 - z.y) / far;
                }
            } else {
                z.face_x = ux;
                z.face_y = uy;
            }
        }
        // (who falls back does not stay to fight)
        if waits && z.act != Move::Free {
            z.ready = z.ready.max(WAIT_BITE);
        }
        // ---- the ladder it makes for, if any
        let by = if waits { None } else { self.foe_ladder(world, &z, &prey) };
        if let Some((h, _, _, up)) = by {
            if z.act == Move::Free && self.foe_takes_hold(world, i, &z, &h, up) {
                z.rung = if up { GOES_UP } else { GOES_DOWN };
                z.way_t = 0.0;
                self.foes.list[i] = z;
                return;
            }
        }
        // ---- attack
        let reach = foe::PLAYER_RADIUS + def.radius + prey.girth;
        let mut lunge = 0.0;
        if z.act == Move::Free {
            // (who falls back does not go out of its way: it bites what it brushes against)
            if z.ready <= 0.0 && bites && level && (d < reach || (!waits && d <= def.attack.start_range && z.sees)) && self.foes_clear(world, &z, &prey) {
                z.act = Move::Windup;
                z.act_t = 0.0;
                z.moved = 0.0;
                z.bitten = false;
                z.dir_x = if d > 0.001 { dx / d } else { z.face_x };
                z.dir_y = if d > 0.001 { dy / d } else { z.face_y };
                self.event(EventKind::Attack, z.x, z.y, z.z, z.kind as f64);
                self.foes_alert(world, i, z.x, z.y, z.z, prey.x, prey.y, ALERT_ATTACK);
            }
        } else {
            z.act_t += dt;
            let speed = def.attack.lunge_distance / def.attack.lunge_time;
            if z.act == Move::Windup {
                if z.act_t >= def.attack.windup {
                    z.act = Move::Lunge;
                    z.act_t = 0.0;
                    lunge = (speed * dt).min(def.attack.lunge_distance);
                }
            } else if z.act == Move::Lunge {
                lunge = (speed * dt).min((def.attack.lunge_distance - z.moved).max(0.0));
            } else if z.act_t >= z.recover {
                z.act = Move::Free;
            }
        }
        // ---- the way into the house of its quarry that it has chosen, if it hunts somebody indoors (a pipe bomb goes before that, and a ladder)
        let sieging = (z.mind == Mind::Chase || z.mind == Mind::Hunt) && quarry.is_some() && lure.is_none() && by.is_none() && z.rung == GROUNDED && !waits;
        let at = match prey.house.filter(|_| sieging) {
            Some(house) => self.siege_step(world, i, &mut z, &prey, house, dt),
            None => {
                z.siege.way = siege::NONE;
                None
            }
        };
        // ---- the way it wants to go
        let mut wading = false;
        let mut strikes = None; // an open doorway that it beats down, as that holds up the floor of whom it is after
        let mut held = (0.0, 0.0); // the step it does not take because the player is that near (or behind the door it is at)
        if z.act == Move::Free {
            // one that hunts somebody on another floor has not arrived by standing beneath them
            let storey_off = by.is_some() || (!waits && z.mind == Mind::Hunt && (prey.z - z.z).abs() > RISE_LIMIT && prey.house.is_some()) || (!waits && (z.mind == Mind::Hunt || z.mind == Mind::Chase) && (prey.z - z.z).abs() > RISE_LIMIT && world.blocks.roofed);
            if mx * mx + my * my > 0.0 || storey_off {
                wading = world.footing(z.x, z.y) < world.water(z.x, z.y) - 2.0 && world.house_surface(z.x, z.y, z.z).is_none();
                let pace = if wading { WADE } else { 1.0 };
                let pace = pace * world.logs.pace(world, z.x, z.y, z.z);
                if z.mind == Mind::Wander {
                    mx *= pace;
                    my *= pace;
                } else {
                    let looking = z.mind == Mind::Investigate;
                    let urgency = if lure.is_some() {
                        LURE_HASTE
                    } else if looking {
                        0.85
                    } else if z.mind == Mind::Chase && z.sees && z.kind == foe::FERAL {
                        1.05
                    } else {
                        1.0
                    };
                    let tz = if looking { z.z } else if waits { world.footing(z.goal_x, z.goal_y) } else { prey.z };
                    let goal = if looking { house_at(world, z.goal_x, z.goal_y, z.z) } else if waits { None } else { prey.house };
                    // (round the besieged house, not through it)
                    let round = match &self.course {
                        Some(c) if waits && house_at(world, z.x, z.y, z.z).is_none() => open_house(world, c.lot().0, c.lot().1),
                        _ => None,
                    };
                    // by a house a way point is kept for a moment: finding it takes a few lines of sight
                    let (mut wx, mut wy) = (z.way_x, z.way_y);
                    let routed;
                    if let Some(a) = &at {
                        let h = &world.slots[a.slot].open[a.house];
                        let go = siege_way(h, &a.entry, to_local(&h.spec, z.x, z.y), wall_radius(z.kind));
                        wx = go.0;
                        wy = go.1;
                        routed = true;
                        z.way_t = 0.0;
                    } else if let Some((slot, house)) = round {
                        let h = &world.slots[slot].open[house];
                        let next = round_the_house(h, to_local(&h.spec, z.x, z.y), to_local(&h.spec, z.goal_x, z.goal_y), wall_radius(z.kind));
                        let go = to_world(&h.spec, next.0, next.1);
                        wx = go.0;
                        wy = go.1;
                        routed = true;
                        z.way_t = 0.0;
                    } else if let Some(t) = order.target.filter(|_t| !looking && lure.is_none() && by.is_none() && z.rung == GROUNDED) {
                        // (a house the player has built: to the piece that is its to beat on, survive_ownsiege.rs)
                        let r = wall_radius(z.kind);
                        let go = self.own_way(world, &mut z, &t, r);
                        wx = go.0;
                        wy = go.1;
                        strikes = go.2;
                        routed = true;
                    } else if z.way_t <= 0.0 || flat(z.x, z.y, wx, wy) < 8.0 {
                        let way = match by {
                            Some(l) => ladder_way(&mut self.foes.graphs, &mut self.foes.graph_tick, world, &z, &l),
                            // (on a roof there is nothing to go round)
                            None if z.rung == ALOFT => (z.goal_x, z.goal_y, true),
                            None => route(&mut self.foes.graphs, &mut self.foes.graph_tick, world, [z.x, z.y, z.z], [z.goal_x, z.goal_y, tz], wall_radius(z.kind), goal, if looking { None } else { Some(Wits { sills: z.kind != foe::BRUTE, pathed: z.pathed, rooms: &mut self.foes.rooms, scratch: &mut self.scratch }) }),
                        };
                        // (what the player has built outdoors: through its open doors, or round it, or to what gives soonest, and that is beaten at once)
                        let round = if way.2 { None } else { self.foes.cells.way(world, [z.x, z.y, z.z], [z.goal_x, z.goal_y, tz], wall_radius(z.kind), &mut self.scratch) };
                        strikes = round.filter(|p| flat(z.x, z.y, p.0, p.1) < 12.0).and_then(|p| p.3);
                        if round.map(|p| p.2).unwrap_or(false) {
                            z.kept = z.kept.max(building::TRIES + 1.0);
                        }
                        let way = round.map(|p| (p.0, p.1, true)).unwrap_or(way);
                        wx = way.0;
                        wy = way.1;
                        routed = way.2;
                        z.way_x = wx;
                        z.way_y = wy;
                        z.way_t = if way.2 { WAY_KEEP } else { 0.0 };
                    } else {
                        routed = z.way_t > 0.0;
                    }
                    let to = flat(z.x, z.y, wx, wy);
                    let step = to.min(z.speed * dt * pace * urgency);
                    mx = if to > 0.001 { (wx - z.x) / to * step } else { 0.0 };
                    my = if to > 0.001 { (wy - z.y) / to * step } else { 0.0 };
                    // crowd flanking: fan groups out laterally when approaching outdoors together
                    if !routed && !looking && !waits && (z.mind == Mind::Chase || z.mind == Mind::Hunt) && d > reach * 1.8 && d < 340.0 && self.foes_crowd_nearby(i, &z) {
                        let mut ang = FLANK_ANGLES[(z.id as usize) % FLANK_ANGLES.len()];
                        if z.kind == foe::FERAL {
                            ang *= 1.25;
                        }
                        let taper = ((d - reach * 1.8) / 140.0).min(1.0) as f32;
                        let a = ang * taper;
                        let ca = cos(a) as f64;
                        let sa = sin(a) as f64;
                        let rmx = mx * ca - my * sa;
                        let rmy = mx * sa + my * ca;
                        mx = rmx;
                        my = rmy;
                    }
                }
            }
            // near enough to the player: no further
            if bites && level && !waits && d <= reach - foe::PLAYER_OVERLAP && mx * dx + my * dy > 0.0 {
                held = (mx, my);
                mx = 0.0;
                my = 0.0;
            }
        } else {
            mx = z.dir_x * lunge;
            my = z.dir_y * lunge;
        }
        let (ax, ay) = self.foes_apart(i, &z, dt);
        let intended = (mx * mx + my * my).sqrt();
        let ox = z.x;
        let oy = z.y;
        let r = wall_radius(z.kind);
        let mut x = z.x + mx + ax;
        let mut y = z.y + my + ay;
        // never deep inside the player
        if prey.in_reach && level {
            let least = reach - foe::PLAYER_OVERLAP;
            let e = flat(prey.x, prey.y, x, y);
            if e < least {
                let ux = if e > 1.0e-6 { (x - prey.x) / e } else { -z.face_x };
                let uy = if e > 1.0e-6 { (y - prey.y) / e } else { -z.face_y };
                x = prey.x + ux * least;
                y = prey.y + uy * least;
            }
        }
        // nor inside the player, on its way to somebody else
        if z.after != 0 && player.alive && player.in_reach && (player.z - z.z).abs() < RISE_LIMIT {
            let least = foe::PLAYER_RADIUS + def.radius + player.girth - foe::PLAYER_OVERLAP;
            let e = flat(player.x, player.y, x, y);
            if e < least {
                let ux = if e > 1.0e-6 { (x - player.x) / e } else { -z.face_x };
                let uy = if e > 1.0e-6 { (y - player.y) / e } else { -z.face_y };
                x = player.x + ux * least;
                y = player.y + uy * least;
            }
        }
        let mut shored = false; // the water is in its way
        if world.sea && z.act == Move::Free && world.water_over(ox, oy) > most_deep(z.kind) {
            let out = wade_out(world, ox, oy, z.speed * dt * WADE);
            x = ox + out.0;
            y = oy + out.1;
        }
        if x != z.x || y != z.y {
            if let Some(p) = world.blocks.hold((ox, oy), (x, y), z.z) {
                x = p.0;
                y = p.1;
            }
            world.collide_circle(&mut x, &mut y, r, z.z, &mut self.scratch);
            let to = ashore(world, z.kind, (ox, oy), (x, y));
            shored = to.2;
            z.x = to.0;
            z.y = to.1;
        }
        if z.act == Move::Lunge {
            z.moved += intended;
            // ---- the bite
            let near = flat(z.x, z.y, prey.x, prey.y);
            if !z.bitten && z.act_t >= def.attack.hit_delay && near < reach && bites && level && self.foe_may_bite(&z) && self.foes_clear(world, &z, &prey) {
                z.bitten = true;
                z.act = Move::Recover;
                z.act_t = 0.0;
                z.recover = def.attack.recover_hit;
                z.ready = def.attack.recover_hit;
                let bleed = (self.foes.rng.next_f32() as f64) < def.bleed;
                if z.after == 0 {
                    self.foes.bite_wait = foe::BITE_GAP;
                    self.hurt_player(def.damage, z.x, z.y, z.z, bleed);
                    if z.burn > 0.0 {
                        self.ignite_player(3.0);
                    }
                    self.royale_bitten();
                } else if let Some(k) = self.npcs.at(z.after) {
                    self.npcs.list[k].hands.bite_wait = foe::BITE_GAP;
                    if z.burn > 0.0 {
                        self.npcs.list[k].burn = self.npcs.list[k].burn.max(3.0);
                    }
                    self.npc_wounded(z.after, def.damage, bleed, 0, [z.x, z.y, z.z]);
                }
            } else if z.act_t >= def.attack.lunge_time || z.moved >= def.attack.lunge_distance - 1.0e-6 {
                z.act = Move::Recover;
                z.act_t = 0.0;
                z.recover = def.attack.recover_miss;
                // what it threw itself against instead takes the blow: a crate, a barrel or a bench
                if world.blocks.camp.len() > 0 {
                    if let Some(id) = world.camp_ahead([z.x, z.y, z.z], r, z.dir_x, z.dir_y) {
                        self.camp.thumps.push((id, door::blow(z.kind).0));
                    }
                }
            }
        } else if z.act == Move::Free {
            // a shut door between it and its quarry: beat it down
            let gone = if intended > 0.0 { ((z.x - ox) * mx + (z.y - oy) * my) / intended } else { 0.0 };
            let (wx, wy) = if intended > 0.0 { (mx, my) } else { held };
            let wants = (wx * wx + wy * wy).sqrt();
            let mut at_door = false;
            if let Some(i) = strikes {
                at_door = true;
                let damage = door::bash(&mut z.bash, true, z.kind, self.foes.age, dt);
                let b = &world.blocks.list[i];
                if damage > 0.0 {
                    self.building.thumps.push(([b.x, b.y, b.z], damage));
                }
                if order.kind == survive_course::TRY && z.bash.beating() {
                    if let Some(c) = self.course.as_mut() {
                        c.beats.push((z.id, z.siege, b.holds() / door::blow(foe::WALKER).0));
                    }
                }
            }
            // (who waits out of doors beats on nothing, not on a fence either; inside it breaks out)
            let after = (z.mind == Mind::Hunt || z.mind == Mind::Chase) && !(waits && house_at(world, z.x, z.y, z.z).is_none() && !world.blocks.indoors(z.x, z.y, z.z + 30.0));
            // at the way in it has chosen: the front row beats on what is in it, those behind push and wait
            if let Some(a) = at.filter(|a| a.near) {
                at_door = self.siege_strikes(world, &mut z, &a, (wx, wy, wants, gone), d, dt);
                if at_door && order.kind == survive_course::TRY && z.bash.beating() {
                    if let Some(c) = self.course.as_mut() {
                        c.beats.push((z.id, z.siege, a.entry.blows));
                    }
                }
            }
            if !at_door && wants > 0.0 && gone < wants * 0.5 && after {
                if let Some(at) = world.door_ahead(z.x, z.y, z.z, r, wx / wants, wy / wants, door::BASH_TOUCH, door::BASH_AHEAD) {
                    at_door = true;
                    if d <= door::KEEP_RANGE {
                        z.hunt = z.hunt.max(1.0);
                    }
                    let damage = door::bash(&mut z.bash, true, z.kind, self.foes.age, dt);
                    if damage > 0.0 {
                        self.foes.knocks.push((at, damage));
                    }
                }
            }
            if !at_door && wants > 0.0 && gone < wants * 0.5 && world.blocks.any() && after {
                // the same with what the player has built, once there was no way round it
                let met = world.blocks.ahead(z.x, z.y, z.z, r, wx / wants, wy / wants);
                if met.is_some() {
                    z.kept += dt;
                }
                if let Some(i) = met.filter(|_i| z.kept > building::TRIES) {
                    at_door = true;
                    if d <= door::KEEP_RANGE {
                        z.hunt = z.hunt.max(1.0);
                    }
                    let damage = door::bash(&mut z.bash, true, z.kind, self.foes.age, dt);
                    if damage > 0.0 {
                        let b = &world.blocks.list[i];
                        self.building.thumps.push(([b.x, b.y, b.z], damage));
                    }
                }
            }
            if !at_door && wants > 0.0 && gone < wants * 0.5 && world.doors.forts.len() > 0 && after {
                // and with a patch in a wall or the boards over a window, at once: that is where the way led, as to a door
                if let Some(id) = world.fort_ahead(z.x, z.y, z.z, r, wx / wants, wy / wants) {
                    at_door = true;
                    if d <= door::KEEP_RANGE {
                        z.hunt = z.hunt.max(1.0);
                    }
                    let damage = door::bash(&mut z.bash, true, z.kind, self.foes.age, dt);
                    if damage > 0.0 {
                        self.fort.bashes.push((id, damage));
                    }
                }
            }
            if !at_door && wants > 0.0 && gone < wants * 0.5 && world.blocks.camp.len() > 0 && after {
                // and with a crate, a barrel or a bench, once there was no way round it
                let met = world.camp_ahead([z.x, z.y, z.z], r, wx / wants, wy / wants);
                if met.is_some() {
                    z.kept += dt;
                }
                if let Some(id) = met.filter(|_i| z.kept > building::TRIES) {
                    at_door = true;
                    if d <= door::KEEP_RANGE {
                        z.hunt = z.hunt.max(1.0);
                    }
                    let damage = door::bash(&mut z.bash, true, z.kind, self.foes.age, dt);
                    if damage > 0.0 {
                        self.camp.thumps.push((id, damage));
                    }
                }
            }
            if !at_door && wants > 0.0 && gone < wants * 0.5 && after {
                // and with a garden's fence or hedge (as long as the world takes changes: fire needs them too)
                let met = world.fence_ahead([z.x, z.y, z.z], r, wx / wants, wy / wants, &mut self.scratch);
                if met.is_some() {
                    z.kept += dt;
                }
                if let Some((o, stuff)) = met.filter(|_o| z.kept > building::TRIES && world.changes_left() > blaze::SPARE) {
                    at_door = true;
                    if d <= door::KEEP_RANGE {
                        z.hunt = z.hunt.max(1.0);
                    }
                    let damage = door::bash(&mut z.bash, true, z.kind, self.foes.age, dt);
                    if let Some(bears) = siege::wall_bears(stuff, z.kind == foe::BRUTE).filter(|_b| damage > 0.0) {
                        self.foes.siege.fences.push((o, stuff, damage / bears, (wx / wants, wy / wants)));
                    }
                }
            }
            if !at_door && wants > 0.0 && gone < wants * 0.5 && z.kind != foe::BRUTE && after {
                // and under a window it climbs, or waits its turn
                if let Some(l) = world.sill_ahead([z.x, z.y, z.z], r, wx / wants, wy / wants, prey.house, &mut self.scratch) {
                    at_door = true;
                    self.foe_takes_sill(i, &mut z, l);
                }
            }
            // who beats on something at its way into a house calls those about who have nothing better to do
            if z.siege.holler > 0.0 {
                z.siege.holler -= dt;
            }
            if at_door && at.map_or(false, |a| a.near) && z.bash.beating() && z.siege.holler <= 0.0 && (z.mind == Mind::Hunt || z.mind == Mind::Chase) {
                self.foes.cries.push(Noise { x: z.x, y: z.y, z: z.z, radius: siege::HOLLER, carries: 1.0 });
                z.siege.holler = siege::HOLLER_EVERY;
            }
            if !at_door && z.kept > 0.0 {
                z.kept = (z.kept - dt * 0.4).max(0.0);
            }
            if !at_door && z.bash.pressed > 0.0 {
                door::bash(&mut z.bash, false, z.kind, self.foes.age, dt);
            }
            if shored && !at_door {
                // what it wants is out in the water: it stands at the shore for a while, then loses interest (seen or not)
                z.stuck = 0.0;
                z.idle += dt;
                if z.idle > GIVE_UP && !z.pack && order.kind == survive_course::NONE {
                    if z.mind != Mind::Wander {
                        z.rest = REST;
                        z.timer = REST;
                    }
                    z.mind = Mind::Idle;
                    z.sees = false;
                    z.idle = 0.0;
                }
            } else if intended > 0.0 && !wading && !at_door {
            // pressed against something else: step round it, and give up if that leads nowhere
                if gone < intended * 0.5 {
                    z.stuck += dt;
                    if z.stuck > STUCK_AFTER {
                        if z.stuck > STUCK_FLIP {
                            z.side = -z.side;
                            z.stuck = STUCK_AFTER;
                        }
                        let mut sx = z.x - my * z.side * 1.5;
                        let mut sy = z.y + mx * z.side * 1.5;
                        world.collide_circle(&mut sx, &mut sy, r, z.z, &mut self.scratch);
                        let to = ashore(world, z.kind, (z.x, z.y), (sx, sy));
                        z.x = to.0;
                        z.y = to.1;
                    }
                } else {
                    z.stuck = 0.0;
                }
                if flat(z.x, z.y, z.anchor_x, z.anchor_y) > ANCHOR {
                    z.anchor_x = z.x;
                    z.anchor_y = z.y;
                    z.idle = 0.0;
                } else {
                    z.idle += dt;
                    if z.idle > LOST && !z.pathed && (z.mind == Mind::Hunt || z.mind == Mind::Chase) && house_at(world, z.x, z.y, z.z).is_some() {
                        z.pathed = true;
                    }
                    // (never while it sees the player: those in a crowd stand a long while)
                    if z.idle > GIVE_UP && !z.pack && !z.sees && order.kind == survive_course::NONE {
                        if z.mind != Mind::Wander {
                            z.rest = REST;
                            z.timer = REST;
                        }
                        z.mind = Mind::Idle;
                        z.sees = false;
                        z.idle = 0.0;
                    }
                }
            } else {
                z.anchor_x = z.x;
                z.anchor_y = z.y;
                z.idle = 0.0;
                z.stuck = 0.0;
            }
        }
        // ---- feet and face
        let mut cycles = 0.0;
        if z.x != ox || z.y != oy || world.blocks.roofed {
            // (a floor of one's own may go from under it while it stands)
            let target = world.stand(z.x, z.y, z.z).max(world.water(z.x, z.y) - under(world, z.kind));
            z.z += (target - z.z) * (30.0 * dt).min(1.0);
            let pace = flat(ox, oy, z.x, z.y) / dt.max(1.0e-6);
            if pace > 5.0 {
                cycles = foe_cycles(s.crowd, z.kind, pace.min(z.speed));
            }
        }
        z.legs(dt as f32, cycles);
        let mut fx = z.face_x;
        let mut fy = z.face_y;
        if z.act != Move::Free {
            fx = z.dir_x;
            fy = z.dir_y;
        } else if intended > 0.0 {
            fx = mx;
            fy = my;
        } else if z.sees {
            fx = dx;
            fy = dy;
        }
        if fx * fx + fy * fy > 1.0e-12 {
            let mut want = atan2(-(fx as f32), -(fy as f32));
            // active look-around scan when investigating near the goal or about to give up
            if z.act == Move::Free && z.mind == Mind::Investigate && (flat(z.x, z.y, z.goal_x, z.goal_y) < 60.0 || z.timer < 1.5) {
                want += 0.85 * sin((z.timer * 2.6 + (z.id as f64) * 1.1) as f32);
            }
            z.yaw = turned(z.yaw, want, TURN * dt as f32);
        }
        let want = foe_back(world, &z);
        let ease = if z.act == Move::Free { DOOR_EASE } else { DOOR_EASE * 3.0 } * dt;
        z.back += (want - z.back).max(-ease).min(ease);
        self.foes.list[i] = z;
    }

    // The ladder zombie `z` makes for, its house, and whether it goes up it: to somebody it is after on a roof or a loft, or down again.
    fn foe_ladder(&self, world: &World, z: &Zombie, prey: &Prey) -> Option<(Hold, usize, usize, bool)> {
        let after = z.mind == Mind::Chase || z.mind == Mind::Hunt;
        if z.kind == foe::BRUTE || !(after || z.mind == Mind::Investigate) {
            return None;
        }
        let off = (prey.z - z.z).abs() > RISE_LIMIT;
        if after && prey.alive && world.under(prey.x, prey.y, prey.z) && !world.under(z.x, z.y, z.z) {
            // down the shaft of the bunker, from the hut over it, unless the trap door is shut
            return world.a_ladder(z.x, z.y, z.z, true).filter(|l| l.0.well > 0.0 && !l.0.shut).map(|l| (l.0, l.1, l.2, false));
        }
        if z.rung == ALOFT {
            let (h, slot, k) = world.a_ladder(z.x, z.y, z.z, true)?;
            let leaves = if after {
                off || prey.perch.map_or(true, |p| !p.0.is(&h))
            } else {
                world.a_ladder(z.goal_x, z.goal_y, z.z, true).map_or(true, |g| !g.0.is(&h))
            };
            return if leaves { Some((h, slot, k, false)) } else { None };
        }
        if !after || !prey.alive || prey.z - z.z <= RISE_LIMIT {
            return None;
        }
        prey.perch.filter(|p| p.0.well <= 0.0 || !p.0.shut && world.under(z.x, z.y, z.z)).map(|p| (p.0, p.1, p.2, true))
    }

    // Is zombie `z` at that end of the ladder, and the ladder free there?
    fn foe_takes_hold(&self, world: &World, i: usize, z: &Zombie, h: &Hold, up: bool) -> bool {
        let (side, out) = h.from(z.x, z.y);
        let there = if up { out < 8.5 && out > -10.0 && (z.z - h.foot).abs() < RISE_LIMIT } else { out < 8.0 - h.over && (z.z - h.deck).abs() < 8.0 };
        if side.abs() > 11.0 || !there || world.ladder_by(z.x, z.y, z.z).map_or(true, |l| !l.is(h)) {
            return false;
        }
        let me = h.along([z.x, z.y, z.z]);
        for j in 0..self.foes.list.len() {
            let o = &self.foes.list[j];
            if j == i || !o.alive() || !o.climbs() || flat(o.x, o.y, h.x, h.y) > h.over + 16.0 {
                continue;
            }
            // (nobody sets out against one that comes the other way)
            if (o.rung == GOES_UP) != up || (h.along([o.x, o.y, o.z]) - me).abs() < CLIMB_APART {
                return false;
            }
        }
        true
    }

    // The step of one on a ladder. It keeps its distance from the next one on it, turns round when its quarry does, and grabs at a climber
    // just over or under it.
    fn foe_climbs(&mut self, s: &Step, world: &World, i: usize, z: &mut Zombie, prey: &Prey) {
        let dt = s.dt;
        let h = match world.ladder_by(z.x, z.y, z.z) {
            Some(h) => h,
            None => {
                if !world.ladder_waits(z.x, z.y) {
                    z.rung = GROUNDED;
                    z.z = world.stand(z.x, z.y, z.z);
                }
                return;
            }
        };
        z.sees = false;
        z.stuck = 0.0;
        z.idle = 0.0;
        z.yaw = turned(z.yaw, h.facing(), TURN * dt as f32);
        z.legs(dt as f32, 0.0);
        let mine = prey.perch.map_or(false, |p| p.0.is(&h));
        let p = [z.x, z.y, z.z];
        let me = h.along(p);
        if prey.alive && (z.mind == Mind::Hunt || z.mind == Mind::Chase) {
            z.goal_x = prey.x;
            z.goal_y = prey.y;
            // (over the parapet it is higher than who stands on the roof)
            z.rung = if mine && (!self.player.climbing || h.along([prey.x, prey.y, prey.z]) >= me) { GOES_UP } else { GOES_DOWN };
        }
        let up = z.rung == GOES_UP;
        // how far there is to the next
        let mut room = FOREVER;
        for j in 0..self.foes.list.len() {
            let o = &self.foes.list[j];
            if j != i && o.alive() && o.climbs() && flat(o.x, o.y, h.x, h.y) < h.over + 16.0 {
                let ahead = (h.along([o.x, o.y, o.z]) - me) * if up { 1.0 } else { -1.0 };
                if ahead > 0.0 || (ahead == 0.0 && j < i) {
                    room = room.min(ahead - CLIMB_APART);
                }
            }
        }
        let on_it = self.player.climbing && mine;
        if on_it && prey.alive {
            let ahead = (h.along([prey.x, prey.y, prey.z]) - me) * if up { 1.0 } else { -1.0 };
            if ahead > 0.0 {
                room = room.min(ahead - CLIMB_APART);
            }
        }
        // ---- a grab
        let def = foe::def(z.kind);
        let near = on_it && prey.alive && prey.in_reach && (prey.z - z.z).abs() < CLIMB_GRAB && flat(z.x, z.y, prey.x, prey.y) < 30.0;
        if z.act == Move::Free {
            if near && z.ready <= 0.0 {
                z.act = Move::Windup;
                z.act_t = 0.0;
                self.event(EventKind::Attack, z.x, z.y, z.z, z.kind as f64);
            }
        } else {
            z.act_t += dt;
            if z.act_t >= def.attack.windup + def.attack.hit_delay {
                z.act = Move::Free;
                z.ready = def.attack.recover_hit;
                if near && self.foes.bite_wait <= 0.0 {
                    self.foes.bite_wait = foe::BITE_GAP;
                    let bleed = (self.foes.rng.next_f32() as f64) < def.bleed;
                    self.hurt_player(def.damage, z.x, z.y, z.z, bleed);
                    if z.burn > 0.0 {
                        self.ignite_player(3.0);
                    }
                    self.royale_bitten();
                }
            }
        }
        // ---- the step
        let pace = if h.crossing(p) { CLIMB_ACROSS } else { CLIMB * (z.speed / CLIMB_WALK).max(0.8).min(1.6) };
        let go = if z.act == Move::Free { (pace * dt).min(room).max(0.0) } else { 0.0 };
        let (q, done) = h.step(p, if go <= 0.0 { 0.0 } else if up { 1.0 } else { -1.0 }, go, 60.0 * dt);
        z.x = q[0];
        z.y = q[1];
        z.z = q[2];
        if done {
            z.rung = if h.well > 0.0 { GROUNDED } else { ALOFT }; // (out of a trap door one is on the ground)
            z.z = h.deck;
        } else if !up && !h.crossing(q) && z.z <= world.stand(z.x, z.y, z.z) {
            z.rung = GROUNDED;
            z.z = world.stand(z.x, z.y, z.z);
        }
        if !z.climbs() {
            z.act = Move::Free;
            z.anchor_x = z.x;
            z.anchor_y = z.y;
        }
    }

    // Moves zombie `i` straight away from (from_x, from_y), as far as there is room.
    pub fn push_zombie(&mut self, world: &World, i: usize, from_x: f64, from_y: f64, push: f64) {
        let mut z = self.foes.list[i];
        if z.in_window() {
            z.let_go(); // out again, the way it came
        }
        let dx = z.x - from_x;
        let dy = z.y - from_y;
        let d = (dx * dx + dy * dy).sqrt();
        if d > 0.001 && !z.climbs() {
            let (ox, oy) = (z.x, z.y);
            z.x += dx / d * push;
            z.y += dy / d * push;
            if let Some(p) = world.blocks.hold((ox, oy), (z.x, z.y), z.z) {
                z.x = p.0;
                z.y = p.1;
            }
            world.collide_circle(&mut z.x, &mut z.y, wall_radius(z.kind), z.z, &mut self.scratch);
            z.z = world.stand(z.x, z.y, z.z);
        }
        self.foes.list[i] = z;
    }

    // Zombie `i` falls over backwards, away from (from_x, from_y), and gets up again.
    pub fn topple(&mut self, i: usize, from_x: f64, from_y: f64) {
        let mut z = self.foes.list[i];
        let figure = self.foes.plain_figure(&z);
        let shown = self.foes.figure(&z);
        let dx = z.x - from_x;
        let dy = z.y - from_y;
        let d = (dx * dx + dy * dy).sqrt().max(0.001);
        self.foes.flings.push(Fling { figure: figure, shown: shown, kick: Kick { dx: dx / d, dy: dy / d, low: 40.0, high: 190.0, up: 20.0, spin: 0.6 } });
        z.act = Move::Free;
        z.let_go();
        z.knock = foe::DOWN_SECONDS + foe::GET_UP_SECONDS;
        self.foes.list[i] = z;
    }

    // Is one of them within arm's reach?
    pub fn crowded(&mut self, world: &World) -> bool {
        let from = [self.player.x, self.player.y, self.player.z + 45.0];
        for i in 0..self.foes.list.len() {
            let z = self.foes.list[i];
            if z.alive() && z.knock <= 0.0 && (z.x - self.player.x).abs() < 62.0 && (z.y - self.player.y).abs() < 62.0 && (z.z - self.player.z).abs() < 40.0 && world.sight_blocked(from, [z.x, z.y, z.z + 45.0], &mut self.scratch).is_none() {
                return true;
            }
        }
        false
    }

    // A blow or a bullet lands on zombie `i` (foes.list), from (from_x, from_y): damage, the reel, the push. True if that killed it.
    pub fn hurt_zombie(&mut self, world: &World, i: usize, damage: f64, bullet: bool, from_x: f64, from_y: f64, stagger: f64, push: f64) -> bool {
        self.hurt_zombie_by(world, i, damage, bullet, from_x, from_y, stagger, push, PLAYER)
    }

    // The same by `by`: PLAYER, or the number of one who is no player, whose hits and kills give the player nothing and tell him nothing.
    pub(crate) fn hurt_zombie_by(&mut self, world: &World, i: usize, damage: f64, bullet: bool, from_x: f64, from_y: f64, stagger: f64, push: f64, by: u32) -> bool {
        if i >= self.foes.list.len() || !self.foes.list[i].alive() {
            return false;
        }
        let mut z = self.foes.list[i];
        let figure = self.foes.plain_figure(&z);
        let shown = self.foes.figure(&z);
        let def = foe::def(z.kind);
        let done = if bullet { damage * def.bullet_factor } else { damage };
        z.hp -= done;
        z.stagger = z.stagger.max(if z.kind == foe::BRUTE { stagger * BRUTE_REELS } else { stagger });
        // it knows who did that
        z.after = if by == PLAYER { 0 } else { by };
        z.mind = Mind::Hunt;
        z.hunt = z.hunt.max(senses::HUNT_MEMORY);
        z.rest = 0.0;
        let dx = z.x - from_x;
        let dy = z.y - from_y;
        let d = (dx * dx + dy * dy).sqrt();
        if d > 0.001 {
            z.face_x = -dx / d;
            z.face_y = -dy / d;
        }
        // (one on a ladder or in a window holds on, until it dies)
        if d > 0.001 && !z.climbs() && !z.in_window() {
            let (ox, oy) = (z.x, z.y);
            z.x += dx / d * push;
            z.y += dy / d * push;
            if let Some(p) = world.blocks.hold((ox, oy), (z.x, z.y), z.z) {
                z.x = p.0;
                z.y = p.1;
            }
            world.collide_circle(&mut z.x, &mut z.y, wall_radius(z.kind), z.z, &mut self.scratch);
            z.z = world.stand(z.x, z.y, z.z);
        }
        if d > 0.001 {
            // which way it is thrown, in its own frame
            let (ux, uy) = ((dx / d) as f32, (dy / d) as f32);
            z.anim.hit(-ux * cos(z.yaw) + uy * sin(z.yaw), -ux * sin(z.yaw) - uy * cos(z.yaw));
        }
        if by == PLAYER {
            self.event(EventKind::Hit, z.x, z.y, z.z, done);
        }
        let killed = z.hp <= 1.0e-6; // three fists of 0.7 are a walker's 2.1, whatever the rounding says
        if killed {
            z.down = 0.0;
            if by == PLAYER {
                self.kills += 1;
                if self.mode.rewards {
                    self.needs.stamina = (self.needs.stamina + survival::needs::KILL_STAMINA).min(survival::needs::MAX);
                }
                self.event(EventKind::ZombieDied, z.x, z.y, z.z, z.kind as f64);
            }
            // it goes down the way the blow went, the head first
            let v = 50.0 + 6.0 * push.max(0.0) as f32;
            let (ux, uy) = if d > 0.001 { (dx / d, dy / d) } else { (-z.face_x, -z.face_y) };
            let spin = if z.id & 1 == 0 { 1.2 } else { -1.2 };
            self.foes.flings.push(Fling { figure: figure, shown: shown, kick: Kick { dx: ux, dy: uy, low: v * 0.2, high: v, up: 0.0, spin: spin } });
        }
        self.foes.list[i] = z;
        killed
    }

    // The body of the one who was killed last is not only knocked over: it flies, `speed` units a second the way it goes down and `up` upwards.
    pub(crate) fn fling_far(&mut self, speed: f32, up: f32) {
        if let Some(f) = self.foes.flings.last_mut() {
            f.kick.low = speed * 0.8;
            f.kick.high = speed;
            f.kick.up = up;
        }
    }

    // The bodies of those who fell: made for who was hit in this step, moved, and followed by the zombie they belong to, dead (it is
    // searched where it lies) or alive (it gets up there).
    pub fn foes_dolls(&mut self, s: &Step, world: &World) {
        self.foes.rebuild_list_map();
        let mut write = 0;
        let dlen = self.foes.dolls.len();
        for read in 0..dlen {
            let id = self.foes.dolls[read].id;
            let needed = match self.foes.list_index(id) {
                Some(i) => {
                    let z = &self.foes.list[i];
                    !z.alive() || z.knock > 0.0
                }
                None => false,
            };
            if needed {
                if write != read {
                    self.foes.dolls.swap(write, read);
                }
                write += 1;
            }
        }
        self.foes.dolls.truncate(write);
        self.foes.rebuild_doll_map();
        self.foes.bones_scratch.clear();
        for n in 0..self.foes.flings.len() {
            let f = self.foes.flings[n].figure;
            let kick = self.foes.flings[n].kick;
            let size = match self.foes.list_index(f.id) {
                Some(i) => foe::def(self.foes.list[i].kind).scale as f32,
                None => 1.0,
            };
            if let Some(have) = self.foes.doll_index(f.id) {
                // hit again: from how it lies, or from how far up it was
                let old = &self.foes.dolls[have];
                if old.rising {
                    if s.crowd.rich() {
                        let shown = if old.drawn.is_empty() { &old.bones } else { &old.drawn };
                        let mut from = Vec::new();
                        for b in 0..shown.len() {
                            from.push(shown[b]);
                        }
                        self.foes.eases.push(Ease { id: f.id, x: old.x, y: old.y, z: old.z, from: from, t: 0.0 });
                    }
                    let again = Doll::new(f.id, old.slot, old.x, old.y, old.z, &old.bones, size);
                    self.foes.dolls[have] = again;
                }
                self.foes.dolls[have].kick(&kick);
                continue;
            }
            let slot = match self.foes.free_slot() {
                Some(slot) => slot,
                None => continue,
            };
            s.crowd.figure_bones(&f, &mut self.foes.bones_scratch);
            let mut doll = Doll::new(f.id, slot, f.x, f.y, f.z, &self.foes.bones_scratch, size);
            if s.crowd.rich() {
                let shown = self.foes.flings[n].shown;
                let mut from = Vec::new();
                self.foes.bones_of(s.crowd, &shown, &mut from);
                self.foes.eases.push(Ease { id: f.id, x: shown.x, y: shown.y, z: shown.z, from: from, t: 0.0 });
            }
            doll.kick(&kick);
            let idx = self.foes.dolls.len();
            self.foes.dolls.push(doll);
            self.foes.doll_map_insert(f.id, idx);
        }
        self.foes.flings.clear();
        if self.foes.dolls.is_empty() {
            self.foes_motion(s);
            return;
        }
        let mut car: Option<Bumper> = None;
        if let Some(cars) = s.cars {
            if let Some(d) = &cars.driven {
                let nose = world_point(&d.state, 1.0, 0.0);
                car = Some(Bumper { x: d.state.x, y: d.state.y, z: d.z, fx: nose.0 - d.state.x, fy: nose.1 - d.state.y, speed: d.state.speed });
            }
        }
        for k in 0..self.foes.dolls.len() {
            // those made just now are drawn as they were hit, and move from the next step on
            if self.foes.dolls[k].age > 0.0 {
                self.foes.dolls[k].step(s.dt as f32, world, car, &mut self.scratch);
            } else {
                self.foes.dolls[k].age = 1.0e-6;
            }
            let id = self.foes.dolls[k].id;
            if let Some(i) = self.foes.list_index(id) {
                self.foe_lies(s, world, i, k);
                if s.crowd.rich() {
                    self.foe_drawn(s, i, k);
                }
            }
        }
        self.foes_motion(s);
    }

    // The richer look: every zombie's Anim moved on, and the near ones posed. After the bodies: one that falls in a step starts from
    // what was shown before it.
    fn foes_motion(&mut self, s: &Step) {
        let me = (self.player.x, self.player.y);
        self.foes.motion(s.crowd, s.dt as f32, me, true, s.aim.eye, s.aim.look);
    }

    // The near zombies' own bones, for Onslaught::set_own.
    pub fn own_poses(&self) -> &[Slot] {
        &self.foes.own
    }

    // Zombie `i` is where its body `k` is; when its time on the ground is over it gets up.
    fn foe_lies(&mut self, s: &Step, world: &World, i: usize, k: usize) {
        let mut z = self.foes.list[i];
        if !self.foes.dolls[k].rising {
            let d = &self.foes.dolls[k];
            if d.awake {
                z.x = d.x;
                z.y = d.y;
                z.z = world.stand(d.x, d.y, d.z).max(world.water(d.x, d.y) - under(world, z.kind));
            }
            if z.alive() && z.knock <= foe::GET_UP_SECONDS {
                if d.awake && d.age < DOWN_MOST {
                    z.knock = foe::GET_UP_SECONDS + s.dt; // still rolling
                } else {
                    let (fx, fy) = d.facing();
                    if fx * fx + fy * fy > 1.0e-6 {
                        z.yaw = atan2(-(fx as f32), -(fy as f32));
                    }
                    world.collide_circle(&mut z.x, &mut z.y, wall_radius(z.kind), z.z, &mut self.scratch);
                    z.z = world.stand(z.x, z.y, z.z).max(world.water(z.x, z.y) - under(world, z.kind));
                    z.standing = true;
                    z.stagger = 0.0;
                    self.foes.dolls[k].begin_rise(z.x, z.y, z.z);
                }
            }
        }
        if self.foes.dolls[k].rising {
            let mut up = z;
            up.knock = 0.0;
            self.foes.goal_scratch.clear();
            let plain = self.foes.plain_figure(&up);
            s.crowd.figure_bones(&plain, &mut self.foes.goal_scratch);
            self.foes.dolls[k].rise((1.0 - z.knock / foe::GET_UP_SECONDS) as f32, &self.foes.goal_scratch);
        }
        self.foes.list[i] = z;
    }

    // The richer look: what body `k` of zombie `i` is drawn as. A fall eases from the bones that were shown, a getting up towards the
    // ones that will be; in between it is drawn as it is.
    fn foe_drawn(&mut self, s: &Step, i: usize, k: usize) {
        let z = self.foes.list[i];
        let mut n = 0;
        while n < self.foes.eases.len() && self.foes.eases[n].id != z.id {
            n += 1;
        }
        if n < self.foes.eases.len() {
            let e = &self.foes.eases[n];
            let d = &self.foes.dolls[k];
            // (about the body's place as it is now; the renderer's axes: x, up, y)
            let off = Vec3::new((e.x - d.x) as f32, (e.z - d.z) as f32, (e.y - d.y) as f32);
            self.foes.from_scratch.clear();
            for b in 0..e.from.len() {
                let mut m = e.from[b];
                m.m[12] += off.x;
                m.m[13] += off.y;
                m.m[14] += off.z;
                self.foes.from_scratch.push(m);
            }
            self.foes.drawn_scratch.clear();
            ragdoll::blend(&self.foes.from_scratch, &d.bones, zombie_pose::smooth(e.t / FALL_EASE), &mut self.foes.drawn_scratch);
            self.foes.dolls[k].drawn.clear();
            for b in 0..self.foes.drawn_scratch.len() {
                self.foes.dolls[k].drawn.push(self.foes.drawn_scratch[b]);
            }
            self.foes.eases[n].t += s.dt as f32;
            if self.foes.eases[n].t >= FALL_EASE {
                self.foes.eases.remove(n);
            }
        } else if self.foes.dolls[k].rising {
            let mut up = z;
            up.knock = 0.0;
            self.foes.goal_scratch.clear();
            let shown = self.foes.figure(&up);
            if shown.own > 0 {
                let bones = &self.foes.own[shown.own as usize - 1].bones;
                for b in 0..bones.len() {
                    self.foes.goal_scratch.push(bones[b]);
                }
                s.crowd.body_bones(&shown, &mut self.foes.goal_scratch);
            } else {
                s.crowd.shared_bones(&shown, &mut self.foes.goal_scratch);
            }
            let u = (1.0 - z.knock / foe::GET_UP_SECONDS) as f32;
            self.foes.drawn_scratch.clear();
            ragdoll::blend(&self.foes.dolls[k].bones, &self.foes.goal_scratch, zombie_pose::smooth(u), &mut self.foes.drawn_scratch);
            self.foes.dolls[k].drawn.clear();
            for b in 0..self.foes.drawn_scratch.len() {
                self.foes.dolls[k].drawn.push(self.foes.drawn_scratch[b]);
            }
        } else {
            self.foes.dolls[k].drawn.clear();
        }
    }

    pub fn foes_figures(&self, out: &mut Vec<Figure>) {
        for i in 0..self.foes.list.len() {
            let mut f = self.foes.figure(&self.foes.list[i]);
            if !self.foes.list[i].alive() {
                f.taken = self.body_lacks(f.id, self.foes.list[i].kind);
            }
            if let Some(k) = self.foes.doll_index(f.id) {
                let d = &self.foes.dolls[k];
                f.doll = (d.slot + 1) as u8;
                f.x = d.x;
                f.y = d.y;
                f.z = d.z;
            }
            out.push(f);
        }
    }
}

// What zombie `id` has on that can be taken off its body (people.rs, dead_gear).
pub fn gear_of(id: u32, kind: FoeKind, out: &mut Vec<(u8, ItemId)>) {
    let figure = foe::def(kind).figure as usize;
    people::dead_gear(id, figure == onslaught::BRUTE, figure == onslaught::RUNNER, dress_of(kind), out);
}

// What the richer look dresses a zombie of a kind in (people.rs).
fn dress_of(kind: FoeKind) -> u8 {
    if kind == foe::POLICE {
        people::DRESS_POLICE
    } else if kind == foe::SOLDIER {
        people::DRESS_SOLDIER
    } else {
        people::DRESS_ANY
    }
}

const BRUTE_REELS: f64 = 0.3; // of the time another would
const RUSH: f64 = 205.0; // game units a second a brute makes in its charge,
const RUSH_LASTS: f64 = 2.6; // for so many seconds,
const RUSH_WINDED: f64 = 2.2; // after which it stands about for so many
const RUSH_REST: f64 = 7.0; // and does not charge again before so many
const RUSH_FROM: f64 = 190.0; // it begins one from as far as this
const RUSH_TO: f64 = 640.0; // to this
const LONGEST_HUNT: f64 = 120.0; // seconds: whom the director sends knows for so long at most
const DOOR_BACK: f64 = 17.0; // game units
const ARMS: f64 = 50.0; // so far before it one reaches as it strikes,
const ARMS_BITE: f64 = 64.0; // and as it bites,
const HANDS: f64 = 6.0; // so far to either side
const DOOR_EASE: f64 = 50.0; // units a second

impl Foes {
    // The richer look: every zombie's Anim moved on, and the near ones posed; `me` is where the player is, whom it is after when `at_me`.
    pub(crate) fn motion(&mut self, crowd: &Onslaught, dt: f32, me: (f64, f64), at_me: bool, eye: [f64; 3], look: [f64; 3]) {
        self.rich = crowd.rich();
        if !self.rich {
            return;
        }
        for i in 0..self.list.len() {
            let mut z = self.list[i];
            if !z.alive() {
                continue;
            }
            let def = foe::def(z.kind);
            let act = match z.act {
                Move::Free => zombie_pose::ACT_FREE,
                Move::Windup => zombie_pose::ACT_WINDUP,
                Move::Lunge => zombie_pose::ACT_LUNGE,
                Move::Recover => zombie_pose::ACT_RECOVER,
            };
            let mut door = -1.0;
            if z.act == Move::Free && z.bash.beating() && z.bash.next - self.age < BLOW {
                door = (1.0 - (z.bash.next - self.age) / BLOW).max(0.0).min(1.0) as f32;
            }
            let after = z.mind == Mind::Chase || z.mind == Mind::Hunt;
            // (the way to whom it is after: the player, or ahead of itself where that is not known)
            let to = if at_me { ((me.0 - z.x) as f32, (me.1 - z.y) as f32) } else { (-sin(z.yaw), -cos(z.yaw)) };
            let seen = Seen { dt: dt, id: z.id, x: z.x, y: z.y, yaw: z.yaw, run: def.figure == foe::FIGURE_RUNNER, brute: def.figure == foe::FIGURE_BRUTE, upm: crowd.stride_units(z.id, def.figure), after: after, act: act, act_t: z.act_t as f32, windup: def.attack.windup as f32, hit_delay: def.attack.hit_delay as f32, recover: z.recover as f32, door: door, to_x: to.0, to_y: to.1, age: self.age as f32, climb: if z.climbs() || z.in_window() { Some(z.z) } else { None } };
            zombie_pose::advance(&mut z.anim, &seen);
            self.list[i] = z;
        }
        let look = self.pose_view.unwrap_or(look);
        self.pose_near(crowd, me.0, me.1, eye, look, dt);
    }

    // The slot with the bones of zombie `id`.
    fn slot_of(&self, id: u32) -> Option<usize> {
        for k in 0..self.own.len() {
            if self.own[k].used && self.own[k].id == id {
                return Some(k);
            }
        }
        None
    }

    // The bones of figure `f` as the richer look shows it: what the easing of a fall starts from, and of a getting up ends at.
    pub(crate) fn bones_of(&self, crowd: &Onslaught, f: &Figure, out: &mut Vec<Mat4>) {
        if f.own > 0 {
            let bones = &self.own[f.own as usize - 1].bones;
            out.clear();
            for b in 0..bones.len() {
                out.push(bones[b]);
            }
            crowd.body_bones(f, out);
        } else {
            crowd.shared_bones(f, out);
        }
    }

    // Gives the `own_most` nearest to (px, py) bones of their own, those the camera looks at first (one that has them keeps them a
    // little longer), and poses them. One that loses them eases back to its shared pose before its slot is free.
    fn pose_near(&mut self, crowd: &Onslaught, px: f64, py: f64, eye: [f64; 3], look: [f64; 3], dt: f32) {
        let (rig, skel, clips) = crowd.posing();
        while self.own.len() < zombie_pose::OWN_MAX {
            self.own.push(Slot::new(skel));
        }
        self.near.clear();
        for i in 0..self.list.len() {
            let z = &self.list[i];
            if !z.alive() {
                continue;
            }
            let mut d = flat(px, py, z.x, z.y);
            if let Some(k) = self.slot_of(z.id) {
                if self.own[k].going <= 0.0 {
                    d -= zombie_pose::OWN_KEEP;
                }
            }
            if d >= zombie_pose::OWN_DIST {
                continue;
            }
            // one the camera has its back to is as good as farther off
            if (z.x - eye[0]) * look[0] + (z.y - eye[1]) * look[1] < 0.0 {
                d += zombie_pose::OWN_DIST;
            }
            // into its place among the nearest
            let most = self.own_most.min(zombie_pose::OWN_MAX);
            let mut at = self.near.len();
            while at > 0 && self.near[at - 1].0 > d {
                at -= 1;
            }
            if at < most {
                self.near.insert(at, (d, i));
                self.near.truncate(most);
            }
        }
        if self.want_pose.is_none() {
            self.want_pose = Some(skel.rest_pose());
            self.tmp_pose = Some(skel.rest_pose());
        }
        let mut want = match self.want_pose.take() {
            Some(p) => p,
            None => skel.rest_pose(),
        };
        let mut tmp = match self.tmp_pose.take() {
            Some(p) => p,
            None => skel.rest_pose(),
        };
        // those that are no longer among them go back to their shared poses, and then let go
        for k in 0..self.own.len() {
            if !self.own[k].used {
                continue;
            }
            let mut kept = false;
            for n in 0..self.near.len() {
                if self.list[self.near[n].1].id == self.own[k].id {
                    kept = true;
                }
            }
            if kept {
                self.own[k].going = 0.0;
                continue;
            }
            let mut at = self.list.len();
            for i in 0..self.list.len() {
                if self.list[i].id == self.own[k].id && self.list[i].alive() {
                    at = i;
                }
            }
            if at == self.list.len() {
                self.own[k].used = false;
                continue;
            }
            let z = self.list[at];
            let (a, variant) = zombie_pose::shared_anim(zombie_pose::shared_index(&z.anim, z.id));
            zombie_pose::pose(rig, skel, clips, &a, variant, &mut want, &mut tmp);
            let slot = &mut self.own[k];
            slot.going += dt;
            let left = zombie_pose::follow(&mut slot.shown, &want, &z.anim, dt, 0.3);
            skel.world(&slot.shown, &mut slot.bones);
            if left < 0.08 || slot.going > 0.6 {
                slot.used = false;
            }
        }
        for n in 0..self.near.len() {
            let z = self.list[self.near[n].1];
            let k = match self.slot_of(z.id) {
                Some(k) => k,
                None => {
                    let mut free = 0;
                    while free < self.own.len() && self.own[free].used {
                        free += 1;
                    }
                    if free == self.own.len() {
                        // none free: one that is on its way out gives way
                        free = 0;
                        while free < self.own.len() && self.own[free].going <= 0.0 {
                            free += 1;
                        }
                        if free == self.own.len() {
                            continue;
                        }
                    }
                    // from the shared pose it was drawn with until now
                    let (a, variant) = zombie_pose::shared_anim(zombie_pose::shared_index(&z.anim, z.id));
                    zombie_pose::pose(rig, skel, clips, &a, variant, &mut self.own[free].shown, &mut tmp);
                    self.own[free].id = z.id;
                    self.own[free].used = true;
                    self.own[free].since = 0.0;
                    self.own[free].going = 0.0;
                    free
                }
            };
            zombie_pose::pose(rig, skel, clips, &z.anim, zombie_pose::variant_of(z.id), &mut want, &mut tmp);
            let slot = &mut self.own[k];
            slot.since += dt;
            // (a newcomer eases over, unless it is at a blow or has just taken one)
            let busy = z.anim.cock > 0.0 || z.anim.strike > 0.0 || z.anim.hit_age < 0.25;
            zombie_pose::follow(&mut slot.shown, &want, &z.anim, dt, if slot.since < 0.4 && !busy { 0.3 } else { 1.0 });
            skel.world(&slot.shown, &mut slot.bones);
        }
        self.want_pose = Some(want);
        self.tmp_pose = Some(tmp);
    }

    // How a zombie is drawn when it has no ragdoll.
    pub fn figure(&self, z: &Zombie) -> Figure {
        let kind = foe::def(z.kind).figure;
        let mut lean = 0.0f32;
        if self.rich {
            // the richer look: its own poses have the lean in them
            let mut own = 0u8;
            let mut pose = zombie_pose::shared_index(&z.anim, z.id);
            if !z.alive() || z.knock > 0.0 {
                pose = zombie_pose::SHARED_DEATH + (z.id as usize) % 3;
                if !z.alive() {
                    lean = onslaught::death_lean((z.down / FALL) as f32);
                } else {
                    let fallen = foe::DOWN_SECONDS + foe::GET_UP_SECONDS - z.knock;
                    let u = if z.knock > foe::GET_UP_SECONDS { fallen / FALL } else { z.knock / foe::GET_UP_SECONDS };
                    lean = onslaught::death_lean(u as f32);
                }
            } else {
                if z.in_window() {
                    lean = z.sill.lean();
                }
                if let Some(k) = self.slot_of(z.id) {
                    own = (k + 1) as u8;
                }
            }
            let back = z.set_back();
            return Figure { x: z.x + back.0, y: z.y + back.1, z: z.z, yaw: z.yaw, lean: lean, kind: kind, variant: (z.id % 4) as u8, pose: pose as u16, id: z.id, doll: 0, own: own, dress: dress_of(z.kind), taken: 0 };
        }
        self.plain_figure(z)
    }

    // The same without the richer look: what is drawn then, and in either case what a falling body starts from and gets up to (where it
    // comes to lie is part of the rules).
    fn plain_figure(&self, z: &Zombie) -> Figure {
        let def = foe::def(z.kind);
        let kind = def.figure;
        let jog = kind == foe::FIGURE_RUNNER;
        let mut pose = onslaught::walk_pose(jog, z.phase);
        let mut lean = 0.0f32;
        if z.alive() && z.knock <= 0.0 && (z.climbs() || z.in_window()) {
            // hand over hand: the arms up, and down a rung
            let u = (z.z / zombie_pose::CLIMB_CYCLE).fract() as f32;
            let kind = if u < 0.5 { 2.0 * u } else { 2.0 - 2.0 * u };
            return Figure { x: z.x, y: z.y, z: z.z, yaw: z.yaw, lean: if z.in_window() { z.sill.lean() } else { 0.0 }, kind: def.figure, variant: (z.id % 4) as u8, pose: onslaught::attack_pose(0.2 + 0.4 * kind), id: z.id, doll: 0, own: 0, dress: dress_of(z.kind), taken: 0 };
        }
        if !z.alive() {
            pose = onslaught::death_pose(z.id);
            lean = onslaught::death_lean((z.down / FALL) as f32);
        } else if z.knock > 0.0 {
            // knocked down by a car: falls, lies, and comes up again
            pose = onslaught::death_pose(z.id);
            let fallen = foe::DOWN_SECONDS + foe::GET_UP_SECONDS - z.knock;
            let u = if z.knock > foe::GET_UP_SECONDS { fallen / FALL } else { z.knock / foe::GET_UP_SECONDS };
            lean = onslaught::death_lean(u as f32);
        } else if z.stagger > 0.0 {
            lean = -0.4 * (z.stagger / 0.35).min(1.0) as f32;
        } else if z.act == Move::Windup || z.act == Move::Lunge {
            let whole = def.attack.windup + def.attack.lunge_time;
            let t = if z.act == Move::Windup { z.act_t } else { def.attack.windup + z.act_t };
            let phase = ((t / whole) as f32).min(0.999);
            pose = onslaught::attack_pose(phase);
            lean = onslaught::attack_lean(phase);
        } else if z.bash.beating() && z.bash.next - self.age < BLOW {
            // the arms come down on the door as the blow lands
            let phase = (1.0 - (z.bash.next - self.age) / BLOW).max(0.0).min(0.999) as f32;
            pose = onslaught::attack_pose(phase);
            lean = onslaught::attack_lean(phase);
        } else if z.standing {
            // each at its own point of the breath and of the sway
            let own = (z.id % 64) as f64;
            let breath = self.age * IDLE_RATE + own * 0.377;
            let sway = self.age * 0.21 + own * 0.619;
            pose = onslaught::idle_pose((breath - breath.floor()) as f32);
            lean = SWAY * sin((sway - sway.floor()) as f32 * TWO_PI);
        } else {
            // on the move: a chase leans forward, a search a little, and all sway with the step
            if z.mind == Mind::Chase {
                lean = if z.kind == foe::FERAL { 0.20 } else { 0.14 };
            } else if z.mind == Mind::Investigate {
                lean = 0.06;
            }
            if z.mind != Mind::Idle {
                lean += 0.04 * sin(z.phase * TWO_PI);
            }
        }
        // at a shut door it is drawn a little back, so that the head and the arms strike it and do not come through
        if z.back > 0.0 && z.alive() && z.knock <= 0.0 {
            lean *= 0.5;
        }
        let (bx, by) = z.set_back();
        Figure { x: z.x + bx, y: z.y + by, z: z.z, yaw: z.yaw, lean: lean, kind: kind, variant: (z.id % 4) as u8, pose: pose, id: z.id, doll: 0, own: 0, dress: dress_of(z.kind), taken: 0 }
    }

    // A place for one more ragdoll: a free one, else that of the dead who has lain longest (who then lies as the dead did before
    // there were any).
    fn free_slot(&mut self) -> Option<usize> {
        let mut used = [false; onslaught::DOLLS];
        for k in 0..self.dolls.len() {
            let s = self.dolls[k].slot;
            if s < onslaught::DOLLS {
                used[s] = true;
            }
        }
        for slot in 0..onslaught::DOLLS {
            if !used[slot] {
                return Some(slot);
            }
        }
        let mut oldest = 0.0;
        let mut which: Option<usize> = None;
        for i in 0..self.list.len() {
            if let Some(k) = self.doll_index(self.list[i].id) {
                if self.list[i].down > oldest {
                    oldest = self.list[i].down;
                    which = Some(k);
                }
            }
        }
        match which {
            Some(k) => {
                let slot = self.dolls[k].slot;
                self.dolls.remove(k);
                self.rebuild_doll_map();
                Some(slot)
            }
            None => None,
        }
    }
}
