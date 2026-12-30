// survive - the survival game in the world (docs/design/survival.md), FANG_SURVIVAL=1: its state (Survival) and the step that moves
// it on. The rules are in the crate `survival` (no world there); this file and survive_foes, survive_fight, survive_loot and
// survive_night ask the world questions and call them. Each of those four is one `impl Survival` block with its own part of the
// state. Nothing here runs with the switch off. A run is decided by the seed and the input: no clock, no hashed order.
//
// One step (Game::update_horde, after the figure has moved): the screen's queued actions, the keys, the clock, the needs, then
// foes, fight, loot, night, and death. `events` holds what happened in that step, for the screen, sound and checks.

use fang::batch::Batch;
use fang::host::{Input, BUTTON_LEFT, BUTTON_RIGHT, KEY_1, KEY_2, KEY_3, KEY_4, KEY_5, KEY_6, KEY_7, KEY_8, KEY_9, KEY_A, KEY_B, KEY_BRAKE, KEY_C, KEY_CTRL, KEY_D, KEY_DOWN, KEY_E, KEY_F, KEY_G, KEY_I, KEY_PAGE_DOWN, KEY_PAGE_UP, KEY_Q, KEY_R, KEY_THRUST, KEY_UP, KEY_V, KEY_Z};
use fang::math::{cos, sin};
use survival::bag::{Bag, Cell};
use survival::fit::Fitted;
use survival::item;
use survival::mode::{self, Mode};
use survival::needs::{End, Exertion, Needs};
use survival::senses;
use survival::weapon;
use worldgen::edits::Edits;

use crate::bikes::{self, Riding};
use crate::boats::Boats;
use crate::cam::Cam;
use crate::cars::Cars;
use crate::character::{Boom, Character, SWIM_IN};
use crate::clock::Clock;
use crate::flight::Flight;
use crate::housechange::HouseChange;
use crate::lying;
use crate::obstacle::Obstacle;
use crate::onslaught::{Figure, Onslaught, Tracer};
use crate::peek::Peek;
use crate::ragdoll::Doll;
use crate::survive_crate::Drops;
use crate::survive_break::Breaking;
use crate::survive_collapse::Collapses;
use crate::survive_build::Building;
use crate::survive_craft::Craft;
use crate::survive_camp::Camp;
use crate::survive_fortify::Fortify;
use crate::survive_raise::Raise;
use crate::survive_debris::Debris;
use crate::survive_director::Director;
use crate::survive_course::Course;
use crate::survive_haunt::Haunt;
use crate::survive_blast::Blasts;
use crate::survive_blaze::Blaze;
use crate::survive_fire::Fires;
use crate::survive_stalk::Stalk;
use crate::survive_window::Leap;
use crate::survive_hide::Hide;
use crate::survive_held::Overlay;
use crate::doorways::DoorUse;
use crate::survive_doors::{Barring, Slip};
use crate::survive_fight::Fight;
use crate::survive_foes::Foes;
use crate::survive_loot::Loot;
use crate::survive_night::Night;
use crate::survive_peek::Leaning;
use crate::royale::Round;
use crate::survive_npcs::Npcs;
use crate::survive_sights::Sights;
use crate::survive_steady::Steady;
use crate::survive_signal::Signal;
use crate::world::World;

pub const CHEST: f64 = 42.0; // game units above the feet: where blows and shots come from and go to
pub const AIM_RANGE: f64 = 2800.0; // as far as the ray through the middle of the frame is followed
pub(crate) const MAX_DT: f64 = 0.1;
pub const STREAK: f64 = 6.0; // seconds after a kill in which the next one counts with it
const STREAK_DRIVING: f64 = 9.0; // and at the wheel
const CRATE_EVERY: u32 = 10; // kills in a row that bring a crate
const SPOILS: u16 = 15; // rounds for as many from a car, and every other time a bandage
pub(crate) const CAR_SHELTER: f64 = 0.45; // of a bite gets through to who sits in a car
const FIRST_MINUTE: f64 = 60.0; // seconds of a first life in which
const NEARLY: f64 = 32.0; // health below which bites do less,
const NEARLY_BITES: f64 = 0.7;
const GASP: f64 = 2.2; // and the first that takes one below it is not followed by another for so many seconds:
const GASP_AGAIN: f64 = 40.0; // time to get away, once in so many
const FIRST_BITES: f64 = 0.6; // a bite does only so much
const HEARD_TOLD: f64 = 1.6; // seconds
const SIREN_EVERY: f64 = 2.35; // seconds from one wail to the next
const SIREN_ALONE: f64 = 25.0; // seconds it goes on in a car the player has left
const SIREN_HEARD: f64 = 2600.0;
const WIND_EVERY: u32 = 3;
const WIND_HEALTH: f64 = 8.0;
const HOTBAR_KEYS: [u64; 9] = [KEY_1, KEY_2, KEY_3, KEY_4, KEY_5, KEY_6, KEY_7, KEY_8, KEY_9];

pub const BY_ANOTHER: f64 = 2.0; // the amount of a door or a cupboard that somebody other than the player has opened: their figure keeps still
pub const SHUT_BY_ANOTHER: f64 = -1.0; // and of a door that such a one has shut

// What happened. `x, y, z` is where, `amount` what it says below.
#[derive(Clone, Copy, PartialEq)]
pub enum EventKind {
    Shot,         // amount: the weapon
    Swing,        // the weapon
    Dry,          // the trigger on an empty gun: the weapon
    Reload,       // a reload began: the weapon
    Reloaded,     // rounds that went in
    Hit,          // a zombie was hit: the damage
    Hurt,         // the player was hurt, x y z is who did it: the damage
    Noticed,      // a zombie noticed the player: its kind
    Attack,       // a zombie began a wind-up: its kind
    ZombieDied,   // its kind
    Headshot,     // and of a bullet in the head: its kind
    Door,         // a door opened or closed: 1 open, 0 closed, BY_ANOTHER open and not by the player, SHUT_BY_ANOTHER closed so
    DoorHit,      // a zombie struck a door: the damage
    DoorBroken,   // and broke it down
    CrateComes,   // supply crate number `amount` is on its way down
    CrateLanded,  // and is down
    Opening,      // the first morning: `amount` have seen the player, from (x, y)
    Brute,        // one comes with them, from (x, y)
    BruteDown,    // it is dead, and has dropped the item `amount`
    Horde,        // many at once, from (x, y); `amount` of them
    HordeBroken,  // and most of them are down
    Moans,        // one of Onslaught's horde: its kind (survival::foe)
    SecondWind,   // for `amount` kills one soon after the other
    Hides,        // the player gets into a wardrobe (amount 1) or out of it (0)
    Smelt,        // somebody smells the player in it
    Dragged,      // and drags them out
    Throws,       // the player throws the item `amount` (survive_blast.rs, survive_fire.rs)
    Bursts,       // a fire bottle breaks and burns there
    Lays,         // the player lays down the item `amount`: a charge, a gas bottle
    Bounces,      // something thrown strikes a wall or the ground: how fast it came
    Beeps,        // a charge or a pipe bomb burns down: seconds left
    Explodes,     // something goes up: what (survival::blast's kinds)
    Catches,      // something catches fire: what it is made of (survival::breaking's kinds), x y z is its middle
    Hisses,       // something that burnt is put out with water; x y z is its middle
    TooFast,      // F in a car that rolls
    Spoils,       // so many rounds from the bonnet, for a row of road kills
    Stalker,      // the player sees the one that follows, for the `amount`-th time
    StalkerComes, // it comes for the player
    StalkerDied,
    Lands,        // out of a window, on the ground: what it cost
    Decoy,        // the player has got out of the police car with its siren on
    Charge,       // a brute runs at the player
    Prowls,       // somebody goes round the house the player is in; amount: how many times it was heard before
    Climbs,       // a zombie begins to climb through a window: its kind
    Creak,        // somebody shifts his feet in the house
    Rises,        // what lay there like a dead one gets up
    Siren,        // one wail of the police car's
    FullPower,    // the radio tower's switch: 2 up for the first time, 1 up, 0 down
    Reward,       // a crate for `amount` kills one soon after the other
    Shove,        // `amount` zombies pushed back
    Chop,         // a blow met a thing or a wall: what it is made of (survival::breaking)
    Breaks,       // and that gave way
    TreeCreaks,   // a tree is nearly cut through: how high it is (game units), here and below
    TreeFalls,    // it begins to fall, x y z is its foot
    TreeDown,     // and has come down, x y z is the middle of its trunk
    HouseGroans,  // so much of a house's walls is out that it will not take much more: how high it is (game units), below 0 if it is of wood, here and below
    HouseCracks,  // it is about to come down (survival::collapse::CRACKS), x y z is the middle of its footprint
    HouseFalls,   // and gives way
    TreeSnaps,    // its trunk breaks there
    Placed,       // the player put a block there: its kind (survival::building)
    TakenBack,    // and took one away again
    CraftPlaced,  // placed a crafting blueprint: recipe id (a plan for a house: survive_fortify::EVENT and its kind, here and below)
    CraftPart,    // fed a component into a blueprint: item id
    CraftTick,    // assembly hammer/noise pulse: recipe id
    CraftDone,    // finished assembling a recipe: recipe id
    CraftRefund,  // cleared/refunded a blueprint: recipe id
    Smash,        // the car went through a fence; `amount`: what it is made of (survival::breaking)
    Stirs,        // the one that waited in the house knocks something over and comes
    Torch,        // the player's torch, on or off
    Crash,        // the player's car ran into something, at `amount` units a second (or lost so much of its speed in it)
    Barred,       // a hammer blow of barring a door: 1, or its bars taken off: 0
    SearchStarted,
    SearchDone,   // how many things were found
    Opened,       // a piece of furniture was opened or shut, x y z is its front: 1 open, 0 shut, BY_ANOTHER as with a door
    PickedUp,     // the item, x y z is where it lay
    Used,         // the item eaten, drunk or used
    Dropped,      // the item
    NoRoom,       // there was none for the item, which stays where it is
    PartOn,       // a part was put on the gun in the hands: the item
    PartOff,      // and taken off again: the item
    NoFit,        // a part does not go on the gun in the hands: the weapon
    NightWarning, // dusk: the night's number
    NightFalls,   // the night's number
    Pack,         // part of the night's pack arrived: how many
    Band,         // a band has caught the player's scent (survive_director.rs): how many
    Dawn,         // nights lived through
    PlayerDied,   // zombies killed
    NpcShot,      // one who is no player shoots (survive_npcs.rs): the weapon
    NpcSwing,     // or strikes
    NpcHurt,      // or is hurt: the health it cost
    NpcDied,      // or dies: its number
    NpcSays,      // or says something: survival::npcio::WARN ...
    NpcRaid,      // a band sets out to look for the player: how many
    SiegeBegins,  // a crowd gathers round the house the player is in (survive_course.rs): how many; x y z is the house's middle, as below
    SiegeGroan,   // one of those who gather groans, from (x, y)
    SiegeAssault, // they assault, from (x, y): the which-th time
    SiegeLull,    // and fall back
    SiegeOver,    // it is over: 0 beaten off, 1 broken, 2 dawn, 3 they lost the player, 4 he left them; 10 more if none got into the house
    CarDies,      // a car's engine died of what it has been through; `amount`: 1 if it is the one the player sits in
    CarBurns,     // and the player sits in it while it burns
    AnimalCall,   // species kind (survival::fauna)
    AnimalHit,    // damage
    AnimalDied,   // species kind
    AnimalDressed,// species kind
    MeatCooked,   // 1.0
    SnareSprung,  // 1.0
}

// What a blow to the player came from.
#[derive(Clone, Copy, PartialEq)]
pub enum Blow {
    Zombies,
    Person,
    Tree,
    House,
    Fire,
    Fall,
    Blast,
    Crash, // the car they sat in stopped too fast
    Animal,
}

#[derive(Clone, Copy)]
pub struct Event {
    pub kind: EventKind,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub amount: f64,
}

// What the bag and container windows ask for (Survival::act): applied at the start of the next step.
// A thing is named by its cell (survival::bag): a place on the body, a cell of a worn garment's grid, or of the grid of a garment that is
// shown where it lies (place LYING + its slot).
#[derive(Clone, Copy)]
pub enum Action {
    Select(Cell),       // the marked cell of the bag window (X drops what is in it)
    Use(Cell),          // eat, drink, wear or take in hand
    Hold(Cell),         // take in hand
    Move { from: Cell, to: Cell, turned: bool, count: u16 }, // move, merge or split; onto what is worn or held: change with it
    Drop(Cell),         // with all that is in it
    Bind(usize, Cell),  // key 1 is 0: it names that kind of thing from now on
    Open(u32),          // a garment that lies near (Ground::id) is to be shown with its grid
    Take(usize),        // one thing of the open container
    TakeAll,            // all of the open container,
    TakeLying(u32),     // or of a shown garment (Ground::id)
    Close,              // the windows
    // what lies within reach, by its Ground::id: into any room; `count` of it to a cell (one's own, or of a shown garment); into any
    // room and onto a key
    PickUp(u32),
    TakeGround { id: u32, to: Cell, turned: bool, count: u16 },
    KeyGround { id: u32, key: usize },
    // the same for thing `index` of the open container
    TakeFound { index: usize, to: Cell, turned: bool, count: u16 },
    KeyFound { index: usize, key: usize },
    DropPart(Cell, u16), // so many of a stack (all of it: as Drop)
    CraftPlace(u8),      // place a crafting blueprint (recipe id) on the best nearby surface
    CraftFeedCell(u32, Cell), // move matching items from a bag/lying cell into blueprint id
    CraftFeedLoose(u32), // pull matching loose ground items into blueprint id
    CraftAssemble(u32),  // start assembling a filled blueprint
    CraftRefund(u32),    // clear blueprint and return all deposited items
    CraftFocus(Option<u32>), // focus/unfocus an active blueprint in the HUD
    FortPlan(u8),        // plan this kind of piece (survival::structure) at the opening before the player, or take the plan back
}

// The player as the rules see it this step.
#[derive(Clone, Copy)]
pub struct Player {
    pub x: f64,
    pub y: f64,
    pub z: f64, // the feet
    pub aside: [f64; 2], // how far the head and the chest are from over them, leaning out (peek.rs)
    pub yaw: f32,
    pub moving: bool,
    pub sprinting: bool,
    pub sneaking: bool,
    pub lying: bool, // flat on the ground, not on the way there or up (docs/design/arms.md): so it hides, and a bipod stands
    pub low: f64,    // and how far down it is, 0..1,
    pub rise: f64,   // and how much higher the ground is under its head than under its middle
    pub aiming: bool,
    pub on_foot: bool, // false in a car or the plane: no blows, shots or searching
    pub indoors: bool,
    pub in_reach: bool, // can be bitten: on foot, or in a car or a plane that stands or only crawls
    pub swimming: bool, // in deep water (World::sea): on foot, but with the hands busy
    pub climbing: bool, // on a ladder (ladders.rs): the same
    pub loud: f64,      // the radius a boat's engine or oars are heard in; 0 on land
}

// The keys of this step by what they mean (the windows, when open, take the mouse).
#[derive(Clone, Copy)]
pub struct Keys {
    pub attack: bool,     // the left button held
    pub attack_now: bool, // pressed this step
    pub aim: bool,        // the right button held
    pub reload: bool,     // R pressed this step
    pub interact: bool,   // E pressed this step
    pub interact_held: bool,
    pub wheel: i32,       // notches, + away from the user
}

// The ray through the middle of the frame, for blows and shots.
#[derive(Clone, Copy)]
pub struct Aim {
    pub chest: [f64; 3],  // the figure's chest: where they come from
    pub dir: [f64; 3],    // unit, from the chest to `target`
    pub eye: [f64; 3],    // the camera
    pub look: [f64; 3],   // unit, the camera's forward
    pub target: [f64; 3], // what the camera's ray first meets (world only, not zombies), else AIM_RANGE along it
}

impl Aim {
    // The camera alone, for one who only looks: no figure, and nothing asked of what the ray meets.
    pub fn from_eye(cam: &Cam) -> Aim {
        let cp = cos(cam.pitch) as f64;
        let look = [-(sin(cam.yaw) as f64) * cp, -(cos(cam.yaw) as f64) * cp, sin(cam.pitch) as f64];
        let eye = [cam.x, cam.y, cam.alt];
        Aim { chest: eye, dir: look, eye: eye, look: look, target: eye }
    }
}

// What a slice's step is given to read. What it may change comes beside it, as arguments: the world, the figure and the camera's boom.
pub struct Step<'a> {
    pub dt: f64,
    pub keys: Keys,
    pub aim: Aim,
    pub crowd: &'a Onslaught, // the drawer: cycle_rate, for the figures' phases
    pub cars: Option<&'a Cars>,
    pub flight: Option<&'a Flight>,
}

// How Game::update moves the figure and the camera this frame.
#[derive(Clone, Copy)]
pub struct Gait {
    pub walk: bool,        // Character::step's walk and sprint
    pub sprint: bool,
    pub sneak: bool,       // crouch / stealth animation
    pub strafe_keys: bool, // Q and E strafe (in survival E is "use"; A and D always strafe)
    pub look: bool,        // the mouse turns the camera
    pub inspect: bool,     // the close camera
    pub face_camera: bool, // the figure faces where the camera looks
    pub halt: bool,        // it does not move
    pub lean: f32,         // out to a side: -1 left, 1 right (peek.rs)
    pub sights: bool,      // the camera goes to the eye, down the gun's sights (survive_sights.rs)
}

impl Gait {
    // The world without survival.
    pub fn plain(input: &Input) -> Gait {
        let ctrl = input.has(KEY_CTRL);
        Gait { walk: input.thrust() || ctrl, sprint: input.fire(), sneak: ctrl, strafe_keys: true, look: true, inspect: input.brake(), face_camera: false, halt: false, sights: false, lean: 0.0 }
    }
}

// Riding (bikes.rs): the breath hard pedalling takes a second, a little less than running; and coming off.
const RIDE_DRAIN: f64 = 15.0;
const FALL_HARM: f64 = 4.0;
const FALL_HARD_HARM: f64 = 10.0;

pub struct Survival {
    pub ride: Option<Riding>, // on a bicycle (bikes.rs), set before each step
    pub thrown: f64,          // the speed one came off it at, this step, else 0
    pub bell: bool,           // its bell rang, this step
    pub mode: Mode, // arcade or hardcore (set_mode)
    pub ballistics: bool, // rounds fly (survive_rounds.rs): as the mode has it, or Game::ballistics,
    pub wind: [f64; 2],   // in this wind, units a second
    pub arms: bool, // Game::arms_on: Z lies down, guns wander, and the newer weapons lie about (docs/design/arms.md)
    pub fitted: Fitted, // what is on each kind of gun (survive_fit.rs)
    pub needs: Needs,
    pub bag: Bag,
    pub hand_from: Option<Cell>, // where what is in the hands came from: it goes back there
    pub selected: Cell,  // the cell marked in the bag window
    pub bag_open: bool,
    pub map: bool, // has a map to look at (worldvk's map.rs). To be an item one day; for now everybody has one ...
    pub gps: bool, // ... and a GPS, which shows on it where one is
    pub sneaking: bool,
    pub lying: bool,       // arms: wants to lie (survive_lying.rs; Character::prone says how far the figure is)
    pub lie_between: bool, // on the way down or up: no shooting, no sights
    pub lie_click: bool,   // the left button that got the player up is still held
    pub lie_no: u8,        // why there was no lying down (survive_lying.rs),
    pub lie_told: f64,     // and how long the screen still says it
    pub dead: bool,
    pub seconds: f64, // lived
    pub dead_for: f64, // since the death: the screen says so only when the figure has fallen
    pub kills: u32,
    pub clock: Clock,
    pub clock_at_start: Clock, // what a new life starts with
    pub player: Player,
    pub events: Vec<Event>, // of the last step
    pub foes: Foes,
    pub fight: Fight,
    pub sights: Sights,
    pub steady: Steady, // the breath, with ballistics (survive_steady.rs)
    pub loot: Loot,
    pub wildlife: crate::wildlife::Wildlife,
    pub dress: Option<(u32, f64, f64)>, // (animal id, done, need) while field-dressing a carcass
    pub carcass_target: Option<u32>,    // undressed carcass id in front of the player
    pub door: Option<DoorUse>, // the door E would work
    pub barring: Option<Barring>, // the one being barred
    pub newcomer: bool, // the first life since the game was started
    pub hide: Option<Hide>,    // the wardrobe the player is in,
    pub hid: bool,             // in this step or the one before
    pub hide_at: Option<Hide>, // or could get into with B
    pub window_at: Option<[f64; 3]>, // whom a shot out of the car would go for
    pub slip: Option<Slip>,       // the step out of the doorway before it is shut
    pub gaze: f32, // which way the camera looks
    pub torch: bool, // Q: it shines by night, and is seen
    pub door_left: f64, // what the door last struck near by still bears, 0 to 1,
    pub door_at: (f64, f64, f64), // where it is,
    pub door_told: f64, // and for how many seconds the screen says so
    pub night: Night,
    pub director: Director,
    pub course: Option<Course>, // the siege that is on (survive_course.rs),
    pub siege_asked: usize,     // and how many the console has called to one
    pub stalk: Stalk,
    gasped: f64,          // when the player last got a moment to get away
    pub blow: Blow,       // what the last blow to the player came from (for the screen: it says what killed one)
    pub leap: Option<Leap>,    // out of a window,
    pub leap_at: Option<Leap>, // the one E, held, would take
    pub(crate) leaning: Leaning, // Q and E (survive_peek.rs)
    pub leap_hold: Option<f64>, // the seconds it has been held for that
    pub use_late: bool,        // E was only a tap: what else it does is done in this step
    pub drops: Drops, // supply crates
    pub debris: Debris,
    pub breaking: Breaking,
    pub collapse: Collapses, // houses that give way (survive_collapse.rs)
    pub building: Building,
    pub craft: Craft,
    pub fort: Fortify,
    pub raise: Raise, // and building one's own
    pub camp: Camp, // what was crafted to stand in the world: what is in it, and what is done at it
    pub rain: f64, // how hard it rains, 0 to 1 (skies.rs); 0 without weather
    pub shove_wait: f64, // seconds until the next shove
    pub guide_from: (f64, f64), // where the player was a step ago (door_guide)
    pub beset: bool,     // one of them is within arm's reach
    pub heard: f64,      // how far off the player was just heard, game units,
    heard_left: f64,     // and for how long that is told
    pub police: bool,    // the player drives a police car,
    pub siren: bool,     // its siren is on: it goes on for a while when the player has got out,
    pub siren_aboard: bool, // with the player in the car
    pub diving: bool,       // the player is out of an aircraft and not down (skydive.rs): the game says so before each step
    pub siren_at: (f64, f64, f64), // where that is
    pub siren_yaw: f64,  // and how the car stands
    siren_left: f64,
    pub fires: Fires,
    pub blasts: Blasts,
    pub blaze: Blaze,
    pub toss: crate::survive_held::Toss,
    pub signal: Signal, // the radio tower's (survive_signal.rs)
    siren_t: f64,        // seconds until it wails again
    pub streak: u32,     // kills one soon after the other,
    streak_left: f64,    // and seconds until that ends
    streak_kills: u32,   // the kills counted so far
    pub haunt: Haunt, // who is in a house that looked empty
    pub npcs: Npcs,   // people who are not players (docs/design/npcs.md)
    pub round: Option<Round>, // of last one standing (royale.rs)
    pub rush: Option<crate::survive_rush::RushGun>, // Onslaught's gun and horde (survive_rush.rs, rush.rs)
    pub seed: u32, // from the world's seed: what loot and the rest are drawn from
    pub senses: (f64, f64), // how far zombies see and hear in the weather of now, as shares (skies.rs); (1, 1) in a dry one
    pub scratch: Vec<Obstacle>,
    pub(crate) actions: Vec<Action>,
    prev_keys: u64,
    prev_buttons: u8,
    // the houses as this life has taken them in: World::edits_stamp then and the edits, and the stamp whose changes have ended
    // the searches (follow_houses)
    houses_seen: u32,
    houses_looked: u32,
    caught_in: bool, // the player was indoors when they changed
    edits_seen: Edits,
    pieces_seen: u32, // World::pieces_changed whose furniture the zombies have been moved out of
}

pub(crate) fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

impl Survival {
    // A new life in this world. Call start() next.
    pub fn new(world: &World) -> Survival {
        Survival::again(world, 0)
    }

    // The so-many-th life in this world: other things lie about in it.
    pub fn again(world: &World, life: u32) -> Survival {
        let mut key = world.seed.key();
        key.word("survival");
        let seed = key.hash() ^ life.wrapping_mul(0x9e3779b1);
        Survival {
            mode: mode::ARCADE,
            ballistics: mode::ARCADE.ballistics,
            wind: [0.0, 0.0],
            arms: false,
            fitted: Fitted::new(),
            needs: Needs::new(),
            bag: Bag::new(),
            hand_from: None,
            selected: Cell::on(survival::bag::HANDS),
            bag_open: false,
            map: true,
            gps: true,
            sneaking: false,
            lying: false,
            lie_between: false,
            lie_click: false,
            lie_no: 0,
            lie_told: 0.0,
            dead: false,
            seconds: 0.0,
            dead_for: 0.0,
            kills: 0,
            clock: Clock::new(),
            clock_at_start: Clock::new(),
            player: Player { x: 0.0, y: 0.0, z: 0.0, aside: [0.0; 2], yaw: 0.0, moving: false, sprinting: false, sneaking: false, lying: false, low: 0.0, rise: 0.0, aiming: false, on_foot: true, climbing: false, indoors: false, in_reach: true, swimming: false, loud: 0.0 },
            events: Vec::new(),
            foes: Foes::new(seed ^ 0x2f0e5),
            fight: Fight::new(seed ^ 0xf1647),
            sights: Sights::new(),
            steady: Steady::new(),
            loot: Loot::new(seed),
            wildlife: crate::wildlife::Wildlife::new(),
            dress: None,
            carcass_target: None,
            door: None,
            barring: None,
            slip: None,
            window_at: None,
            hide: None,
            hide_at: None,
            hid: false,
            newcomer: false,
            gaze: 0.0,
            torch: true,
            door_left: 1.0,
            door_at: (0.0, 0.0, 0.0),
            door_told: 0.0,
            night: Night::new(seed ^ 0x2167),
            director: Director::new(seed ^ 0xd12ec),
            course: None,
            siege_asked: 0,
            stalk: Stalk::new(seed ^ 0x57a1c),
            gasped: -1.0e9,
            blow: Blow::Zombies,
            leap: None,
            leap_at: None,
            leaning: Leaning::new(),
            leap_hold: None,
            use_late: false,
            drops: Drops::new(seed ^ 0xc4a7e),
            debris: Debris::new(seed ^ 0xdeb),
            breaking: Breaking::new(),
            collapse: Collapses::new(),
            building: Building::new(),
            craft: Craft::new(),
            fort: Fortify::new(),
            raise: Raise::new(),
            camp: Camp::new(),
            rain: 0.0,
            shove_wait: 0.0,
            guide_from: (0.0, 0.0),
            beset: false,
            heard: 0.0,
            heard_left: 0.0,
            police: false,
            ride: None,
            thrown: 0.0,
            bell: false,
            siren: false,
            siren_aboard: false,
            diving: false,
            siren_at: (0.0, 0.0, 0.0),
            siren_yaw: 0.0,
            siren_left: 0.0,
            fires: Fires::new(),
            blasts: Blasts::new(),
            blaze: Blaze::new(),
            toss: crate::survive_held::Toss::none(),
            signal: Signal::new(),
            siren_t: 0.0,
            streak: 0,
            streak_left: 0.0,
            streak_kills: 0,
            haunt: Haunt::new(seed ^ 0x4a0f7),
            npcs: Npcs::new(seed ^ 0x9bc5),
            round: None,
            rush: None,
            seed: seed,
            senses: (1.0, 1.0),
            scratch: Vec::new(),
            actions: Vec::new(),
            prev_keys: 0,
            prev_buttons: 0,
            houses_seen: world.edits_stamp,
            houses_looked: world.edits_stamp,
            caught_in: false,
            edits_seen: world.cache.edits.clone(),
            pieces_seen: world.pieces_changed,
        }
    }

    // Arcade, which a new one is, or hardcore. Before start(): the zombies that live here follow from it.
    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.foes.fast = mode.fast;
        self.ballistics = mode.ballistics;
    }

    // The player stands at (x, y, z) looking along `yaw`, in a world that is streamed round it.
    pub fn start(&mut self, world: &World, x: f64, y: f64, z: f64, yaw: f32) {
        self.player.x = x;
        self.player.y = y;
        self.player.z = z;
        self.player.yaw = yaw;
        self.foes_start(world, x, y, yaw);
    }

    // FANG_TIME and FANG_DAY, as the binaries read them.
    pub fn set_clock(&mut self, time: Option<String>, day: Option<String>) {
        if let Some(v) = time {
            if !self.clock.set(&v) {
                eprintln!("survival: ignoring FANG_TIME={} (want HH:MM)", v);
            }
        }
        if let Some(v) = day {
            match v.trim().parse::<f64>() {
                Ok(minutes) if minutes > 0.0 => self.clock.set_day_minutes(minutes),
                _ => eprintln!("survival: ignoring FANG_DAY={} (want minutes, above zero)", v),
            }
        }
        self.clock_at_start = self.clock;
    }

    // One step. `cars`, `boats` and `flight` say whether the player is in one (zombies get at it only while that stands or crawls); the cars
    // and the plane are obstacles of their own.
    pub fn step(&mut self, input: &Input, world: &mut World, cars: Option<&Cars>, boats: Option<&Boats>, flight: Option<&Flight>, crowd: &Onslaught, ch: &mut Character, boom: &mut Boom, cam: &Cam) {
        let dt = (input.dt as f64).max(0.0).min(MAX_DT);
        self.events.clear();
        self.fight.sent.clear();
        self.bag.round = self.mode.round;
        self.leaning.air = ch.airborne() || ch.vaulting();
        let input = &self.lean_keys(input, dt);
        let pressed = input.keys & !self.prev_keys;
        let clicked = input.buttons & !self.prev_buttons;
        self.prev_keys = input.keys;
        self.prev_buttons = input.buttons;
        // (who falls or hangs under a canopy is as far from everything as who flies)
        let aboard = self.diving || match flight {
            Some(f) => f.aboard,
            None => false,
        };
        let driving = match cars {
            Some(c) => c.driving(),
            None => false,
        };
        let boating = match boats {
            Some(b) => b.driving(),
            None => false,
        };
        let riding = self.ride.is_some();
        let on_foot = !aboard && !driving && !boating && !riding;
        // E and the bag work on a bicycle that stands
        let stands = self.ride.map_or(false, |r| r.speed < bikes::REST);
        let was_in = self.player.indoors && self.player.on_foot; // (before this frame, in which its house may be another)
        let before = (self.player.x, self.player.y, self.player.z);
        self.player.x = ch.x;
        self.player.y = ch.y;
        self.player.z = ch.z;
        self.player.yaw = ch.yaw;
        self.player.on_foot = on_foot;
        if !on_foot {
            ch.peek = Peek::none();
        }
        self.player.aside = ch.peek.aside();
        self.player.swimming = on_foot && ch.swimming;
        let swimming = self.player.swimming;
        self.player.climbing = on_foot && ch.climbing;
        let climbing = self.player.climbing;
        let busy = swimming || climbing; // the hands
        let lay = self.loot.ground.len(); // what is dropped in this step comes after it
        let mut slow = true;
        if let Some(c) = cars {
            if let Some(d) = c.driven {
                slow = d.state.speed.abs() < survival::foe::CAR_MIN_HIT;
                if d.bump > 0.0 {
                    self.event(EventKind::Crash, ch.x, ch.y, ch.z, d.bump);
                    self.foes.noise(ch.x, ch.y, ch.z, survival::senses::NOISE_SHRIEK);
                }
            }
            self.car_step(world, c, dt);
        }
        self.player.loud = 0.0;
        if let Some(b) = boats {
            if let Some(d) = &b.driven {
                // a boat is got at only where one could wade to it: slow, and aground or in water no deeper than that
                slow = d.state.speed() < survival::foe::CAR_MIN_HIT && (d.aground || world.water_over(d.state.x, d.state.y) <= SWIM_IN);
                self.player.loud = b.noise() * senses::NOISE_MOTOR;
            }
        }
        if aboard {
            slow = match flight {
                Some(f) => !self.diving && (f.can_leave() || f.plane.crashed()),
                None => !self.diving,
            };
        }
        self.player.in_reach = on_foot || slow;
        self.player.indoors = world.indoors(ch.x, ch.y, ch.z + 30.0);
        self.player.moving = on_foot && ch.speed > 1.0;
        self.use_late = false;
        if !on_foot || self.dead || climbing {
            self.leap_hold = None;
        }
        if on_foot && !self.dead && !climbing {
            self.door_guide(world, ch, dt);
            self.slip_step(world, ch, dt);
            self.player.x = ch.x;
            self.player.y = ch.y;
            let away = pressed & (KEY_E | KEY_UP | KEY_DOWN | KEY_A | KEY_D | KEY_V) != 0;
            let was_hidden = self.hide.is_some();
            self.hide_step(world, ch, pressed & KEY_B != 0, away, dt);
            self.hid = was_hidden || self.hide.is_some();
            self.window_step(world, ch, pressed & KEY_E != 0, input.keys & KEY_E != 0, dt);
            self.hid = self.hid || self.leap.is_some();
        }
        let pressed = self.lie_step(input, pressed, clicked, world, ch, busy, dt);
        if !self.dead {
            self.apply_actions(ch);
            if on_foot || stands {
                self.own_keys(pressed, ch);
            } else {
                self.bind_aboard(pressed);
                if riding && (self.bag_open || self.loot.container.is_some()) {
                    self.close_container();
                    self.bag_open = false;
                }
            }
            self.fit_let_go();
            self.siren_step(cars, pressed, dt);
            if let Some(d) = cars.and_then(|c| c.driven) {
                if pressed & KEY_F != 0 && d.state.speed.abs() >= crate::cars::EXIT_SPEED {
                    self.event(EventKind::TooFast, ch.x, ch.y, ch.z, d.state.speed.abs());
                }
            }
        }
        self.build_keys(pressed, input.wheel, on_foot && !busy && !self.hid);
        self.fort_keys(pressed, on_foot && !busy && !self.hid);
        let zooming = self.sights_step(input, clicked, world, cam, ch, boom, dt);
        self.steady_step(input.keys & KEY_THRUST != 0, ch.crouch as f64, ch.lain() as f64, boom, dt);
        if on_foot && !self.dead && !busy && !self.ui_open() {
            // with arms Z lies down and the page keys set the sights
            if !self.arms {
                if pressed & KEY_Z != 0 {
                    self.next_zero();
                }
            } else {
                if pressed & KEY_PAGE_UP != 0 {
                    self.step_zero(1);
                }
                if pressed & KEY_PAGE_DOWN != 0 {
                    self.step_zero(-1);
                }
            }
        }
        let held = self.gait(input);
        self.player.sneaking = self.sneaking && !busy;
        self.player.sprinting = self.player.moving && held.sprint;
        self.player.aiming = on_foot && !busy && !self.ui_open() && !self.building.on && !self.blasts.busy() && (input.buttons & BUTTON_RIGHT != 0 || self.sights.up);
        if swimming || (boating && world.water_over(ch.x, ch.y) > 0.0) {
            self.drop_ashore(world, lay);
        }
        if climbing && self.loot.ground.len() > lay {
            // what is let go of on a ladder falls to its foot
            if let Some(h) = world.ladder_by(ch.x, ch.y, ch.z) {
                let (x, y) = h.at(0.0, 6.0);
                for k in lay..self.loot.ground.len() {
                    self.loot.ground[k].x = x;
                    self.loot.ground[k].y = y;
                    self.loot.ground[k].z = h.foot;
                }
            }
        }
        let turn = self.clock.advance(dt);
        if !self.dead {
            let mut water = 0.0;
            if swimming {
                water = self.needs.swim(dt, self.player.sprinting);
            } else if world.sea {
                self.needs.drown_tick = 0.0;
            }
            if water > 0.0 {
                self.event(EventKind::Hurt, ch.x, ch.y, ch.z, water);
            }
            let e = Exertion { sprinting: self.player.sprinting && !swimming, moving: self.player.moving };
            self.needs.pace = self.mode.appetite;
            let damage = self.needs.tick(dt, e);
            if damage > 0.0 {
                self.event(EventKind::Hurt, ch.x, ch.y, ch.z, damage);
            }
            // a bicycle: pedalling hard costs breath as running does, a little less; coming off it hurts
            if let Some(r) = self.ride {
                if r.hard && r.speed >= bikes::REST {
                    self.needs.spend(RIDE_DRAIN * dt);
                }
            }
            if self.thrown > 0.0 {
                let harm = if self.thrown > bikes::FALLS_HARD { FALL_HARD_HARM } else { FALL_HARM };
                self.thrown = 0.0;
                self.needs.hurt(harm);
                if self.needs.dead() {
                    self.needs.end = End::Killed;
                    self.blow = Blow::Fall;
                }
                self.event(EventKind::Hurt, ch.x, ch.y, ch.z, harm);
            }
        }
        let free = !self.ui_open() && !self.building.on && !self.blasts.busy(); // (the buttons and the wheel are the builder's, or the arm's that will throw)
        if self.dead || aboard || boating || riding || busy {
            self.fight_rest(ch);
        } else if driving {
            ch.arms = Overlay::none();
            self.fight.held = None;
            self.fight.drop_swing();
        }
        // on the way down or up, and after the click that got one up, nothing is fired
        let shoots = !self.lie_between && !self.lie_click;
        let keys = Keys {
            attack: free && !busy && shoots && input.buttons & BUTTON_LEFT != 0,
            attack_now: free && !busy && shoots && clicked & BUTTON_LEFT != 0,
            aim: self.player.aiming,
            reload: pressed & KEY_R != 0 && !busy && free && !self.lie_between, // (in a window R turns a thing)
            // with only the bag open E is the window's (survhud.rs); with a container open it is loot's
            // (at a window it waits for whether it is held: survive_window.rs)
            interact: ((pressed & KEY_E != 0 && self.leap_hold.is_none()) || self.use_late) && (!climbing || self.door.map_or(false, |d| d.hatch)) && (!riding || stands) && !(self.bag_open && self.loot.container.is_none() && self.crate_open().is_none()),
            interact_held: input.keys & KEY_E != 0 && !climbing && (!riding || stands),
            wheel: if free && !zooming { input.wheel } else { 0 },
        };
        let mut keys = keys;
        let mut aim = self.aim(world, cam, ch);
        keys.attack = self.rush_aim(&mut aim, keys.attack);
        let s = Step { dt: dt, keys: keys, aim: aim, crowd: crowd, cars: cars, flight: flight };
        world.step_doors(dt);
        self.collapse_falls(world, ch, before);
        self.follow_houses(world, ch, was_in);
        self.follow_furniture(world);
        self.stalk_step(&s, world);
        self.foes_step(&s, world, ch, boom);
        self.knock_doors(world);
        self.thump_blocks(world);
        self.bash_forts(world);
        self.thump_camp(world);
        self.siege_lands(world);
        self.npcs_step(&s, world);
        self.royale_step(s.dt, world);
        self.hide_dragged(ch);
        self.debris_step(&s, world);
        self.break_step(dt);
        self.timber_step(world);
        let arm = on_foot && !climbing && !self.hid && !self.ui_open() && !self.player.lying && !self.lie_between;
        let out = self.arm_step(&s, world, arm, input.keys & KEY_G != 0, clicked & BUTTON_RIGHT != 0, input.wheel);
        self.fire_step(&s, world, out == Some(survival::item::FIRE_BOTTLE));
        self.blast_step(&s, world, out);
        self.blaze_step(&s, world);
        self.warn_step(s.dt, world);
        self.toss.unseen();
        self.door = None;
        self.loot_keep(world, dt);
        if !self.dead {
            if on_foot && self.hide.is_some() {
                ch.arms = Overlay::none();
                self.fight.held = None;
                self.fight.drop_swing();
            } else if on_foot {
                if !busy {
                    self.shove_wait = (self.shove_wait - dt).max(0.0);
                    if pressed & KEY_V != 0 && !self.ui_open() && !self.player.lying && !self.lie_between {
                        self.shove(world, boom.yaw);
                    }
                    self.fight_step(&s, world, ch, boom);
                    self.build_step(world, &s.aim, s.flight, ch, input, clicked, dt);
                    self.toss_step(&s, ch, boom); // (the arm that throws: its pose goes over the weapon's)
                }
                self.loot_step(&s, world, ch, boom);
                if !busy && self.hide.is_none() {
                    self.craft_step(&s, world);
                }
            } else if driving {
                self.drive_fight(&s, world);
            } else if stands {
                // (loot's steps ask for one on foot)
                self.player.on_foot = true;
                self.loot_step(&s, world, ch, boom);
                self.craft_step(&s, world);
                self.player.on_foot = false;
            }
            // (NPCs' tracers and marks age also where the player's hands do nothing)
            if self.npcs.on && (stands || (on_foot && self.hide.is_some())) {
                self.fight.age(dt);
            }
            self.fort_step(&s, world, on_foot && !busy && self.hide.is_none(), input.keys & KEY_B != 0);
            self.raise_step(&s, world, ch, on_foot && !busy && self.hide.is_none(), input.buttons & BUTTON_RIGHT != 0);
            self.camp_step(&s, world, on_foot && !busy && self.hide.is_none(), input.keys & KEY_B != 0);
            let bar = on_foot && !climbing && !self.hid && pressed & KEY_B != 0;
            let bar = bar && !self.fort_bar_key(world, &s.aim) && !self.raise_bar() && !self.camp_key();
            self.bar_step(world, bar, dt);
            let shot = self.events.iter().any(|e| e.kind == EventKind::Shot);
            let shot_at = self.events.iter().find(|e| e.kind == EventKind::Shot).map(|e| [e.x, e.y, e.z]).unwrap_or([self.player.x, self.player.y, self.player.z]);
            let mut eco_zombies = Vec::new();
            let mut eco_bodies = Vec::new();
            let mut eco_fires = Vec::new();
            if self.wildlife.is_on() {
                for z in self.foes.list.iter() {
                    if (z.x - self.player.x).abs() > 2400.0 || (z.y - self.player.y).abs() > 2400.0 {
                        continue;
                    }
                    if z.alive() {
                        eco_zombies.push(crate::wildlife::Threat { x: z.x, y: z.y, z: z.z, kind: z.kind });
                    } else if eco_bodies.len() < 16 {
                        eco_bodies.push([z.x, z.y, z.z]);
                    }
                }
                for p in self.craft.props.iter() {
                    if p.kind == survival::craft::PROP_CAMPFIRE && p.on {
                        eco_fires.push(crate::wildlife::FireSpot { x: p.x, y: p.y, z: p.z });
                    }
                }
            }
            let eco_ctx = crate::wildlife::EcoContext {
                hour: self.clock.hour,
                rain: self.rain,
                shot: shot,
                shot_at: shot_at,
                zombies: &eco_zombies,
                zombie_bodies: &eco_bodies,
                fires: &eco_fires,
            };
            let mut eco_events = crate::wildlife::EcoEvents::new();
            let mut eco_player = self.player;
            if self.npcs.ghost {
                eco_player.in_reach = false;
            }
            self.wildlife.step_eco(world, &eco_player, self.seed, dt, &eco_ctx, &mut self.loot, &mut eco_events);
            for (at, radius) in eco_events.noises.iter() {
                self.foes.noise(at[0], at[1], at[2], *radius);
            }
            for (at, kind) in eco_events.calls.iter() {
                self.event(EventKind::AnimalCall, at[0], at[1], at[2], *kind as f64);
            }
            for h in eco_events.player_hits.iter() {
                self.hurt_player_by(Blow::Animal, h.damage, h.at, h.bleed);
            }
            if self.wildlife.is_on() && !self.wildlife.animals.is_empty() {
                self.foes.notice_wildlife(&mut self.wildlife.animals, dt);
            }
            self.dress_step(world, on_foot && !busy && self.hide.is_none(), input.keys & KEY_E != 0, dt);
            self.night_step(&s, world, ch, boom, turn);
            self.director_step(&s, world);
            self.course_step(&s, world);
            self.crate_step(&s, world);
            self.signal_step(world, cars, pressed, dt);
            self.haunt_step(&s, world);
            self.streak_step(dt, world);
            self.heard_left -= dt;
            if self.heard_left <= 0.0 {
                self.heard = 0.0;
            }
            self.beset = on_foot && self.hide.is_none() && self.crowded(world);
            self.crate_solid(ch);
            self.seconds += dt;
            if self.needs.dead() {
                self.dead = true;
                self.fires.player_burn = self.fires.player_burn.min(2.5);
                self.bag_open = false;
                self.close_container();
                self.craft.assembling = None;
                self.craft.by_key = false;
                let (x, y, z) = (self.player.x, self.player.y, self.player.z);
                let kills = self.kills as f64;
                self.event(EventKind::PlayerDied, x, y, z, kills);
                self.course = None;
            }
        }
        self.rounds_step(dt, world);
        // (after all that may have moved, taken or let fall something: the garments that the window shows with their grids)
        self.show_lying();
        self.collapse_ask(world); // after all the step's blows
        // the figure wears what is worn (what was chosen for it gives the colours)
        ch.wear(crate::clothes::worn(&self.bag.list, &ch.chosen));
        // last, so that whoever was hit in this step is already falling in this frame's picture
        self.foes_dolls(&s, world);
        // what the figure is seen to do about it (motion.rs)
        ch.notice(&self.events, self.player.x, self.player.y, on_foot);
        if self.dead {
            self.dead_for += dt;
        }
    }

    // An edit file's houses may be placed, changed and removed while this life goes on (World::change_edits). What is kept by a changed
    // house's name goes at once: the searches of its furniture, what its cupboards held, the ways through it, and its residents are out
    // of doors. The rest waits until the chunks in view are built again, since what stands where is read from them. Then: nobody and
    // nothing is left in a new house's way; and what was on a floor that is gone is on the ground. Residents already drawn for a chunk stay as drawn; a chunk drawn later counts
    // the houses that are there then. The player too is on the floor that is there now, not on the roof of a lower house (`was_in`: indoors
    // until now).
    fn follow_houses(&mut self, world: &mut World, ch: &mut Character, was_in: bool) {
        if world.edits_stamp == self.houses_seen {
            return;
        }
        let regions = world.houses_changed_since(self.houses_seen);
        if regions.len() == 0 {
            // no line of a house changed: the edits as they are now are what the next change is measured from
            self.houses_seen = world.edits_stamp;
            self.houses_looked = world.edits_stamp;
            self.edits_seen = world.cache.edits.clone();
            return;
        }
        let mut change = HouseChange::new(self.edits_seen.clone(), regions);
        if world.edits_stamp != self.houses_looked {
            self.houses_looked = world.edits_stamp;
            self.caught_in = was_in;
            self.loot_forget_houses(world, &mut change);
            self.foes.turn_out(world, &mut change);
        }
        if world.rebuilding() {
            // (a way found now may be through an old house that still stands)
            self.foes.forget_ways();
            return;
        }
        self.foes.follow_houses(world, &mut change);
        self.loot_follow_houses(world, &mut change);
        // (on the rubble of a house that came down one falls to it, as on any: game.rs)
        if self.caught_in && self.player.on_foot && !world.ruins.over(ch.x, ch.y) && change.over(world, ch.x, ch.y, 0.0, false).is_some() {
            ch.z = world.floor_under(ch.x, ch.y, ch.z);
            ch.drop = 0.0;
            self.player.z = ch.z;
        }
        self.caught_in = false;
        self.houses_seen = world.edits_stamp;
        self.edits_seen = world.cache.edits.clone();
    }

    // Furniture lines too may change while this life goes on: a house's pieces change in the step that builds its chunk again. A
    // search or a window on a piece that went ends with it; then, when the chunks in view are built, nobody is left standing in one.
    // What was taken stays taken, and what is on a floor, or lies dead, stays where it is.
    fn follow_furniture(&mut self, world: &mut World) {
        if world.pieces_changed == self.pieces_seen {
            return;
        }
        if world.rebuilding() {
            // (a way found now may be round a piece that is gone)
            self.foes.forget_ways();
            return;
        }
        self.foes.follow_furniture(world);
        self.pieces_seen = world.pieces_changed;
    }

    // Q in a police car: its siren. Everybody hears it, and the director sends whom it called.
    fn siren_step(&mut self, cars: Option<&Cars>, pressed: u64, dt: f64) {
        self.police = match cars.and_then(|c| c.driven) {
            Some(d) => d.style == crate::carmodel::POLICE,
            None => false,
        };
        if self.police && pressed & KEY_Q != 0 {
            self.siren = !(self.siren && self.siren_aboard);
            self.siren_t = 0.0;
        }
        if let Some(d) = cars.and_then(|c| c.driven) {
            if self.police {
                self.siren_at = (d.state.x, d.state.y, d.z);
                self.siren_yaw = d.state.angle;
                self.siren_left = SIREN_ALONE;
            }
        }
        if self.siren && self.siren_aboard && !self.police {
            let (x, y, z) = self.siren_at;
            self.event(EventKind::Decoy, x, y, z, 0.0);
        }
        if !self.police {
            self.siren_left -= dt;
            self.siren = self.siren && self.siren_left > 0.0;
        }
        self.siren_aboard = self.siren && self.police;
        self.siren_t -= dt;
        if self.siren && self.siren_t <= 0.0 {
            self.siren_t = SIREN_EVERY;
            let (x, y, z) = self.siren_at;
            self.foes.noise(x, y, z, SIREN_HEARD);
            self.event(EventKind::Siren, x, y, z, 0.0);
        }
    }

    // In a car, a boat or an aircraft 1 to 9 still eat, drink and bandage as on foot, and take a gun in hand.
    fn bind_aboard(&mut self, pressed: u64) {
        for n in 0..HOTBAR_KEYS.len() {
            if pressed & HOTBAR_KEYS[n] != 0 {
                self.press_key(n, true);
            }
        }
    }

    // A noise the player makes. The loudest of the last seconds is told on the screen.
    pub fn loud(&mut self, radius: f64) {
        self.loud_by(radius, 1.0);
    }

    // The same of a shot, which carries as far as the mode has it.
    pub(crate) fn loud_shot(&mut self, radius: f64) {
        self.loud_by(radius, self.mode.gunfire);
    }

    fn loud_by(&mut self, radius: f64, carries: f64) {
        let (x, y, z) = (self.player.x, self.player.y, self.player.z);
        self.foes.shot(x, y, z, radius, carries);
        let radius = radius * carries;
        if radius >= self.heard || self.heard_left <= 0.0 {
            self.heard = radius;
            self.heard_left = HEARD_TOLD;
        }
    }

    // Every third kill of a row gives the breath back, and a little health; every tenth brings a crate.
    fn streak_step(&mut self, dt: f64, world: &World) {
        if !self.mode.rewards {
            return;
        }
        self.streak_left -= dt;
        if self.streak_left <= 0.0 {
            self.streak = 0;
        }
        let before = self.streak;
        if self.kills > self.streak_kills {
            self.streak += self.kills - self.streak_kills;
            self.streak_left = if self.player.on_foot { STREAK } else { STREAK_DRIVING };
        }
        self.streak_kills = self.kills;
        if self.streak / WIND_EVERY > before / WIND_EVERY {
            self.needs.stamina = survival::needs::MAX;
            self.needs.health = (self.needs.health + WIND_HEALTH).min(survival::needs::MAX);
            let (x, y, z) = (self.player.x, self.player.y, self.player.z);
            let n = self.streak as f64;
            self.event(EventKind::SecondWind, x, y, z, n);
        }
        if self.streak / CRATE_EVERY > before / CRATE_EVERY && !self.player.on_foot {
            // whoever does it in a car has something of it there
            self.bag.add(item::AMMO_9, SPOILS);
            if self.streak / CRATE_EVERY % 2 == 1 {
                self.bag.add(item::BANDAGE, 1);
            }
            let (x, y, z) = (self.player.x, self.player.y, self.player.z);
            self.event(EventKind::Spoils, x, y, z, SPOILS as f64);
        }
        if self.streak / CRATE_EVERY > before / CRATE_EVERY && self.director.on && self.crate_free() && self.send_crate(world) {
            let (x, y, z) = (self.player.x, self.player.y, self.player.z);
            let n = self.streak as f64;
            self.event(EventKind::Reward, x, y, z, n);
        }
    }

    // The keys this file answers: C sneak, I bag, X drop, 1 to 9 the hotbar.
    fn own_keys(&mut self, pressed: u64, _ch: &mut Character) {
        if pressed & KEY_C != 0 {
            self.sneaking = !self.sneaking;
        }
        if pressed & KEY_Q != 0 {
            self.torch = !self.torch;
            let (x, y, z) = (self.player.x, self.player.y, self.player.z);
            self.event(EventKind::Torch, x, y, z, 0.0);
        }
        if pressed & KEY_I != 0 {
            if self.loot.container.is_some() {
                self.close_container();
                self.bag_open = false;
            } else {
                self.bag_open = !self.bag_open;
            }
        }
        if pressed & KEY_BRAKE != 0 && self.bag_open {
            self.drop_cell(self.selected);
        }
        for n in 0..HOTBAR_KEYS.len() {
            if pressed & HOTBAR_KEYS[n] != 0 {
                self.building.on = false; // (something is taken in hand)
                self.press_key(n, false);
            }
        }
    }

    pub(crate) fn used(&mut self, what: item::ItemId) {
        let (x, y, z) = (self.player.x, self.player.y, self.player.z);
        self.event(EventKind::Used, x, y, z, what as f64);
    }

    // What a swimmer let go of in this step (from `from` on of the things on the ground) is put on the nearest dry ground of the chunks
    // there are; with none within 100 m it floats where it is.
    fn drop_ashore(&mut self, world: &World, from: usize) {
        for k in from..self.loot.ground.len() {
            let (x, y) = (self.loot.ground[k].x, self.loot.ground[k].y);
            let mut best: Option<(f64, f64)> = None;
            let mut ring = 1;
            while ring <= 70 && best.is_none() {
                let n = 16 + ring;
                for a in 0..n {
                    let turn = (a as f32) * fang::math::TWO_PI / (n as f32);
                    let px = x + 50.0 * (ring as f64) * (cos(turn) as f64);
                    let py = y + 50.0 * (ring as f64) * (sin(turn) as f64);
                    if world.has((px / 1000.0).floor() as i32, (py / 1000.0).floor() as i32) && world.water_over(px, py) <= 0.0 {
                        best = Some((px, py));
                        break;
                    }
                }
                ring += 1;
            }
            match best {
                Some((px, py)) => {
                    self.loot.ground[k].x = px;
                    self.loot.ground[k].y = py;
                    self.loot.ground[k].z = world.footing(px, py);
                }
                None => self.loot.ground[k].z = world.water(x, y),
            }
        }
    }

    // Asked by the windows; done at the start of the next step.
    pub fn act(&mut self, a: Action) {
        self.actions.push(a);
    }

    // Is the bag or a container open (the mouse belongs to it)?
    pub fn ui_open(&self) -> bool {
        self.bag_open || self.loot.container.is_some()
    }

    pub fn event(&mut self, kind: EventKind, x: f64, y: f64, z: f64, amount: f64) {
        self.events.push(Event { kind: kind, x: x, y: y, z: z, amount: amount });
    }

    // A blow of a zombie's from (from_x, from_y, from_z); `bleed`: it leaves a bleeding stack.
    pub fn hurt_player(&mut self, damage: f64, from_x: f64, from_y: f64, from_z: f64, bleed: bool) {
        self.hurt_player_by(Blow::Zombies, damage, [from_x, from_y, from_z], bleed);
    }

    // The same, of `what`.
    pub fn hurt_player_by(&mut self, what: Blow, damage: f64, from: [f64; 3], bleed: bool) {
        if self.dead {
            return;
        }
        if self.rush.is_some() && (what == Blow::Blast || what == Blow::Fire || what == Blow::Tree) {
            return; // (in Onslaught what one throws by itself, and what comes of it, is the horde's trouble)
        }
        if !self.needs.dead() {
            self.blow = what;
        }
        // a blow gets one up (hunger, thirst and the like do not come this way)
        self.lying = false;
        // through a car window they get at less of one
        let damage = if self.player.on_foot || self.ride.is_some() { damage } else { damage * CAR_SHELTER };
        // who has only just begun is reading what the keys do
        let mercy = self.mode.mercy;
        let damage = if mercy && self.newcomer && self.seconds < FIRST_MINUTE { damage * FIRST_BITES } else { damage };
        // nearly dead one gets a chance to run
        let damage = if mercy && self.needs.health < NEARLY { damage * NEARLY_BITES } else { damage };
        if mercy && self.needs.health - damage < NEARLY && self.seconds - self.gasped > GASP_AGAIN {
            self.gasped = self.seconds;
            self.foes.bite_wait = GASP;
        }
        self.needs.hurt(damage);
        if self.needs.dead() {
            self.needs.end = End::Killed;
        }
        if bleed {
            self.needs.bleed();
        }
        self.event(EventKind::Hurt, from[0], from[1], from[2], damage);
    }

    pub fn has_blade(&self) -> bool {
        self.bag.count(item::KNIFE) > 0 || self.bag.count(item::HATCHET) > 0 || self.bag.count(item::MACHETE) > 0
    }

    pub fn dress_start(&mut self, id: u32) {
        self.dress = Some((id, 0.0, survival::fauna::dress_seconds(self.has_blade())));
    }

    fn dress_step(&mut self, world: &World, able: bool, held: bool, dt: f64) {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let (fx, fy) = (-(sin(self.gaze) as f64), -(cos(self.gaze) as f64));
        self.carcass_target = if able && !self.dead && !self.ui_open() && self.wildlife.is_on() {
            self.wildlife.carcass_near(px, py, pz, fx, fy).map(|i| self.wildlife.animals[i].id)
        } else {
            None
        };
        let (cid, done, need) = match self.dress {
            Some(d) => d,
            None => return,
        };
        let struck = self.events.iter().any(|e| e.kind == EventKind::Hurt && (e.x != px || e.y != py));
        if !able || !held || struck || self.dead || self.ui_open() {
            self.dress = None;
            return;
        }
        let idx = match self.wildlife.animals.iter().position(|a| a.id == cid && !a.alive() && !a.dressed) {
            Some(i) => i,
            None => {
                self.dress = None;
                return;
            }
        };
        let a = self.wildlife.animals[idx];
        let d = ((a.x - px) * (a.x - px) + (a.y - py) * (a.y - py)).sqrt();
        if d > 125.0 || (a.z - pz).abs() > 50.0 {
            self.dress = None;
            return;
        }
        let next = done + dt;
        if next < need - 1.0e-9 {
            self.dress = Some((cid, next, need));
            return;
        }
        self.wildlife.animals[idx].dressed = true;
        self.wildlife.animals[idx].dead_age = 0.0;
        let def = survival::fauna::def(a.kind);
        if def.meat > 0 {
            let left = self.bag.add(item::RAW_MEAT, def.meat);
            if left > 0 {
                let z = world.stand(a.x, a.y, a.z);
                let _ = self.loot.lay(a.x, a.y, z, survival::bag::Stack { item: item::RAW_MEAT, count: left }, Vec::new());
            }
        }
        if def.pelt > 0 {
            let left = self.bag.add(item::PELT, def.pelt);
            if left > 0 {
                let z = world.stand(a.x, a.y, a.z);
                let _ = self.loot.lay(a.x, a.y, z, survival::bag::Stack { item: item::PELT, count: left }, Vec::new());
            }
        }
        self.foes.noise(a.x, a.y, a.z, 180.0);
        self.event(EventKind::AnimalDressed, a.x, a.y, a.z, a.kind as f64);
        self.dress = None;
    }

    // The weapon in hand (weapon::*).
    pub fn weapon(&self) -> u8 {
        match self.bag.hand() {
            Some(s) => weapon::of_item(Some(s.item)),
            None => weapon::FISTS,
        }
    }

    pub fn gait(&self, input: &Input) -> Gait {
        if self.dead || self.hide.is_some() {
            return Gait { walk: false, sprint: false, sneak: false, strafe_keys: false, look: true, inspect: false, face_camera: false, halt: true, sights: false, lean: 0.0 };
        }
        let free = !self.ui_open(); // with a window open the figure stands: the arrows are the window's
        // down the sights one aims without a button, and walks
        let up = self.sights.up;
        let aim = free && !self.building.on && !self.blasts.busy() && (input.buttons & BUTTON_RIGHT != 0 || up);
        let attack = free && !self.blasts.busy() && input.buttons & BUTTON_LEFT != 0;
        if self.player.swimming || self.player.climbing {
            // the sprint key swims, or climbs, fast; no sneaking, aiming or facing where one looks
            let fast = input.keys & KEY_THRUST != 0 && self.needs.can_sprint();
            return Gait { walk: false, sprint: fast, sneak: false, strafe_keys: false, look: free, inspect: false, face_camera: false, halt: !free, sights: false, lean: 0.0 };
        }
        // (arms: a step with the key held since one stood aiming does not run)
        let sprint = !up && !self.sneaking && !(self.arms && self.steady.key) && input.keys & KEY_THRUST != 0 && self.needs.can_sprint();
        // lying (or on the way): no sprint, no sneaking, and the sights wait until one is flat
        let lies = self.lying || self.lie_between;
        let sprint = sprint && !lies;
        let sneak = self.sneaking && !lies;
        let lean = self.lean_wanted(input, sprint);
        Gait { walk: self.sneaking || up || lies || lean != 0.0, sprint: sprint, sneak: sneak, strafe_keys: false, look: free, inspect: aim, face_camera: aim || attack || lean != 0.0 || (self.fight.ready > 0.0 && !sprint), halt: !free, sights: up && self.fight.reload_left <= 0.0 && !self.lie_between, lean: lean }
    }

    pub(crate) fn aim(&mut self, world: &World, cam: &Cam, ch: &Character) -> Aim {
        let Aim { eye, look, .. } = Aim::from_eye(cam);
        let chest = ch.aloft(ch.z + CHEST - 10.0 * (ch.crouch as f64), lying::CHEST_UP);
        // the ray counts from abreast of the figure: what is between the camera and the figure is not aimed at
        let along = ((chest[0] - eye[0]) * look[0] + (chest[1] - eye[1]) * look[1] + (chest[2] - eye[2]) * look[2]).max(0.0);
        let from = [eye[0] + look[0] * along, eye[1] + look[1] * along, eye[2] + look[2] * along];
        let far = [from[0] + look[0] * AIM_RANGE, from[1] + look[1] * AIM_RANGE, from[2] + look[2] * AIM_RANGE];
        let mut t = match world.sight_blocked(from, far, &mut self.scratch) {
            Some(t) => t,
            None => 1.0,
        };
        // the ground
        let steps = 64;
        for i in 1..steps {
            let s = t * (i as f64) / (steps as f64);
            let x = from[0] + (far[0] - from[0]) * s;
            let y = from[1] + (far[1] - from[1]) * s;
            let z = from[2] + (far[2] - from[2]) * s;
            if world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) && world.in_earth(x, y, z) {
                t = s;
                break;
            }
        }
        let target = [from[0] + (far[0] - from[0]) * t, from[1] + (far[1] - from[1]) * t, from[2] + (far[2] - from[2]) * t];
        let len = distance(chest, target);
        let dir = if len > 1.0 { [(target[0] - chest[0]) / len, (target[1] - chest[1]) / len, (target[2] - chest[2]) / len] } else { look };
        Aim { chest: chest, dir: dir, eye: eye, look: look, target: target }
    }

    // ---- for the drawing ----------------------------------------------------------------------------------------------

    // The zombies, for Onslaught::prepare_figures.
    pub fn figures(&self, out: &mut Vec<Figure>) {
        out.clear();
        self.foes_figures(out);
    }

    // The ragdolls among them.
    pub fn dolls(&self) -> &[Doll] {
        &self.foes.dolls
    }

    pub fn tracers(&self) -> &[Tracer] {
        &self.fight.tracers
    }

    // What survival draws that is neither a figure nor the weapon in hand (things on the ground ...), as triangles in renderer
    // units about the origin (ox, oy). Both renderers draw it.
    pub fn props(&self, ox: f64, oy: f64, out: &mut Batch) {
        self.wildlife.draw(ox, oy, out);
        self.loot_props(ox, oy, out);
        self.fight_props(ox, oy, out);
        self.crate_props(ox, oy, out);
        self.debris_props(ox, oy, out);
        self.fire_props(ox, oy, out);
        self.blast_props(ox, oy, out);
        self.toss_props(ox, oy, out);
        self.build_props(ox, oy, out);
        self.craft_solid_props(ox, oy, out);
        self.camp_props(ox, oy, out);
    }

    // ---- words ----------------------------------------------------------------------------------------------------------

    // The console's words for survival (give, fit, heal, night, band); None if `word` is none of them.
    pub fn command(&mut self, word: &str, arg: &str) -> Option<String> {
        if word == "give" {
            // the item's name may be several words: "red dot sight 2"
            let parts: Vec<&str> = arg.split_whitespace().collect();
            let mut what = item::find(&parts.join(" "));
            let mut count = None;
            if what.is_none() && parts.len() > 1 {
                what = item::find(&parts[..(parts.len() - 1)].join(" "));
                count = match parts[parts.len() - 1].parse::<u16>() {
                    Ok(n) => Some(n),
                    Err(_) => return Some("give ITEM COUNT".to_string()),
                };
            }
            let what = match what {
                Some(w) => w,
                None => return Some("give ITEM COUNT (beans, water, pistol, ammo9 ...; help give lists them)".to_string()),
            };
            let count = count.unwrap_or(item::def(what).pickup);
            let got = self.bag.add(what, count);
            if got == 0 && count > 0 {
                return Some(format!("no room in the bag for {}", item::def(what).name));
            }
            let mut said = "given ".to_string();
            said.push_str(&got.to_string());
            said.push(' ');
            said.push_str(item::def(what).name);
            return Some(said);
        }
        if word == "fit" {
            return Some(self.fit_command(arg));
        }
        if word == "craft" {
            return Some(self.craft_command(arg));
        }
        if word == "fort" {
            return Some(self.fort_command(arg));
        }
        if word == "npc" {
            return Some(self.npc_command(arg));
        }
        if word == "animals" {
            let on = match arg {
                "on" => true,
                "off" => false,
                _ => return Some("animals on|off".to_string()),
            };
            self.wildlife.set_on(on);
            return Some(if on { "animals live here" } else { "no animals" }.to_string());
        }
        if word == "heal" {
            self.needs = Needs::new();
            return Some("healed".to_string());
        }
        if word == "siege" {
            return Some(if self.mode.sieges { self.siege_command(arg) } else { self.not_here().to_string() });
        }
        if word == "night" {
            // just before dark, so that night falls in the next step as it would
            self.clock.hour = survival::night::NIGHT_FROM - 0.0001;
            return Some("night falls".to_string());
        }
        if word == "tower" {
            let full = match arg {
                "on" => true,
                "off" => false,
                _ => return Some("tower on|off".to_string()),
            };
            if self.signal.station.is_none() {
                return Some("no radio tower here".to_string());
            }
            if !self.mode.beacon {
                return Some(self.not_here().to_string());
            }
            if full != self.signal.full() {
                self.throw_switch();
            }
            return Some(if full { "the tower is at full power" } else { "the tower hums" }.to_string());
        }
        let sent = word == "band" || word == "brute" || word == "horde" || word == "stalker";
        if (sent && !self.mode.hunts) || (word == "crate" && !self.mode.crates) {
            return Some(self.not_here().to_string());
        }
        if word == "crate" {
            self.drops.called = true;
            return Some("a crate is on its way".to_string());
        }
        if word == "stalker" {
            self.stalk.wait = 0.0;
            return Some("something follows you".to_string());
        }
        if word == "band" || word == "brute" || word == "horde" {
            self.director_calls(word);
            return Some("they are coming".to_string());
        }
        None
    }

    // What the console says to a word that this way to play does without.
    fn not_here(&self) -> &'static str {
        if self.foes.nobody { "not on the test map (zombies 6 brings some)" } else { "not in hardcore survival" }
    }

    // The parts of the state, in the order report() shows them.
    fn report_fields(&self) -> Vec<String> {
        let (loaded, reserve) = self.rounds();
        let place = if !self.player.on_foot { "aboard" } else if self.player.indoors { "indoors" } else { "outside" };
        let mut f: Vec<String> = Vec::new();
        f.push(format!("day {} {}", self.clock.day, self.clock.label()));
        f.push(format!("hp {}", self.needs.health.ceil() as i64));
        f.push(format!("food {}", self.needs.food.ceil() as i64));
        f.push(format!("water {}", self.needs.water.ceil() as i64));
        f.push(format!("stamina {}", self.needs.stamina.ceil() as i64));
        f.push(format!("weapon {}", weapon::def(self.weapon()).name));
        f.push(format!("rounds {}+{}", loaded, reserve));
        f.push(format!("zombies {}/{}", self.foes.awake(), self.foes.alive()));
        f.push(format!("kills {}", self.kills));
        f.push(format!("at {} {} {}", self.player.x.floor() as i64, self.player.y.floor() as i64, place));
        if self.dead {
            f.push("DEAD".to_string());
        }
        f
    }

    // The state as one line, for checks and the screen.
    pub fn report(&self) -> String {
        self.report_lines(usize::MAX)[0].clone()
    }

    // report() broken between its parts into lines of at most `chars` characters, for a screen narrower than the whole.
    pub fn report_lines(&self, chars: usize) -> Vec<String> {
        let fields = self.report_fields();
        let mut lines: Vec<String> = Vec::new();
        let mut line = String::new();
        for i in 0..fields.len() {
            if !line.is_empty() && line.len() + 2 + fields[i].len() > chars {
                lines.push(line);
                line = String::new();
            }
            if !line.is_empty() {
                line.push_str("  ");
            }
            line.push_str(&fields[i]);
        }
        lines.push(line);
        lines
    }
}
