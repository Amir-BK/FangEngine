// survive_sounds - what is heard once and is over: footsteps, and in survival (survive.rs) shots, blows, doors, what hands do and the
// zombies' voices. It hangs on Survival::events, on the feet of the figures as they are drawn and on a timer for every zombie near by.
// It reads the game and changes nothing in it, and its dice are its own. sounding.rs puts what it finds into the frame's list.

use fang::math::{cos, sin, Vec3};
use fang::rng::Rng;
use survival::ballistics;
use survival::blast;
use survival::breaking;
use survival::building;
use survival::collapse;
use survival::fit;
use survival::foe;
use survival::item::{self, ItemId, Kind};
use survival::senses::Mind;
use survival::timber;
use survival::weapon;
use worldgen::edits::chunk_of;
use worldgen::hash::mixed;

use crate::boatmodel::ROW;
use crate::boats::Driven;
use crate::fleet::WRECK;
use crate::fleetair;
use crate::flight::GU;
use crate::game::Game;
use crate::housechange;
use crate::ladders::RUNG;
use crate::mob::Mob;
use crate::obstacle::Obstacle;
use crate::sounding::{ground, Emitter};
use crate::survive::{Blow, Event, EventKind, Survival, CHEST};
use crate::survive_blaze::What;
use crate::survive_fight::Sent;
use crate::survive_foes::{Foes, Zombie};

const PLANTS: f32 = 0.02; // the phase of the walk, the jog and the sprint at which the left foot lands; the right one half a cycle later
const STEP_GAP: f32 = 0.16; // seconds: no two steps of one figure are nearer (a change of clip can pass a landing twice)
const FEET_FAR: f64 = 500.0; // game units: a zombie's steps are heard this near,
const FEET_FAR_BRUTE: f64 = 280.0; // a brute's from five times this,
const FEET_MOST: usize = 4; // of so many of them, the nearest
const VOICE_FAR: f64 = 2000.0; // and its voice this near
const MOANS_MOST: usize = 3; // so many moan at once,
const CALLS_MOST: usize = 4; // and beside them so many call out
const OARS_FAR: f64 = 4000.0; // game units (120 m): another's oars are not heard from farther off
const KEEP: f32 = 3.2; // seconds a sound is kept in the list: longer than any patch is, but for a felled tree's and a house's
const TREE_KEEP: f32 = 5.4; // which lasts as long as the tallest takes to fall (timber.patch's `once`)
const HOUSE_KEEP: f32 = 5.6; // house.patch's `once`
const HEAD: f64 = 52.0; // game units above the feet of a full-sized figure
const HEART_FROM: f64 = 35.0; // health below which one hears it
const FIRST_KEY: u32 = 0x10000;
const SMALL_TREE: f32 = 100.0; // game units: the heights of timber.patch's size 0 (3 m)
const TALL_TREE: f32 = 833.0; // and 1 (25 m)
const LOW_HOUSE: f32 = 100.0; // game units: the heights of house.patch's size 0, one storey,
const HIGH_HOUSE: f32 = 300.0; // and 1, three
const CRASH_NEAR: f32 = 40.0; // metres within which an aircraft's crash is as loud as its patch
const FLEW: f32 = 3.0; // seconds after it was last in the air that a wreck of it is heard to come down
const AT_ONCE: f64 = 2000.0; // game units within which what is loud is heard as it happens (60 m); beyond, as late as sound takes (Once::from_afar)
const SOUND: f64 = 11400.0; // game units a second
const BLAST_REACH: f32 = 5000.0; // metres to which one hears what goes up,
const PAST_REACH: f64 = 1.4; // times its reach: from there on nothing is heard (fangsynth's mix::carry)
const HUSHED_REACH: f32 = 400.0; // and a shot through a suppressor
const REPORT_FROM: f64 = 6000.0; // game units (180 m): from here on a shot is no longer the gun's own sound but its report (report.patch)
const REPORT_FAR: f64 = 44000.0; // and so much farther on nothing of its crack is left
const REPORT_KEEP: f32 = 3.2; // report.patch's `once`
const REPORTS_MOST: usize = 10; // so many ring at once: in a long burst the oldest makes way, whose roll is lost among the others'
pub const CRACK_KEEP: f32 = 0.5; // crack.patch's `once`: a round that goes past
pub const CRACK_NEAR: f32 = 3.0; // metres beside the ear within which it is as loud as that,
pub const CRACK_REACH: f32 = 150.0; // and to which it carries
const CRACKS_MOST: usize = 8;
const GROUND_LOOKS: usize = 80; // places on its way where the ground is looked for
const CRACK_GONE: f64 = 12000.0; // game units beyond AT_ONCE over which the crack goes out of a blast and the low part is left
const BLAST_KEEP: f32 = 7.0; // blast.patch's `once`
const FIRE_KEY: u32 = 0x6000_0000; // and a number from the place: the loops of what burns
const FIRE_HEARD: f32 = 150.0; // metres: no fire is heard from farther off
const GROUP: f64 = 400.0; // game units: what burns out of doors nearer than this to each other is heard as one
const BURST: f64 = 30.0; // seconds after which a house alight is open to the air, its windows out
const BLASTS: [(&str, f32); 6] = [("grenade", 28.0), ("pipe", 34.0), ("charge", 70.0), ("gas", 42.0), ("fuel", 46.0), ("crash", 60.0)]; // by survival::blast's kinds: preset, and metres within which it is as loud as that

// Why a sound may end before it is over.
#[derive(Clone, Copy, PartialEq)]
enum Until {
    Over,
    ReloadStops,
    SearchStops,
}

// One sound that rings.
#[derive(Clone)]
pub struct Ring {
    pub key: u32,
    pub patch: &'static str,
    pub preset: &'static str,
    pub x: f64, // game units
    pub y: f64,
    pub z: f64,
    pub near: f32, // metres
    pub gain: f32,
    pub reach: f32, // metres: something so loud that it carries as far as this (fangsynth's mix::carry); 0: it is like the rest
    pub inside: Option<bool>, // made in a house, or not; None: in a doorway, where no wall is in the way
    pub age: f32,     // seconds; below 0: it has yet to begin
    keep: f32,        // the age at which it leaves the list
    pub inputs: Vec<(&'static str, f32)>,
    who: u32, // the zombie whose voice it is, and which it follows; 0: nobody's
    until: Until,
}

// A zombie near by: its next moan, and its feet.
struct Near {
    id: u32,
    wait: f32,
    foot: bool,
    since: f32, // its last step
    kept: bool,
}

// What a shared world's server says is heard once (Once::told).
#[derive(Clone, Copy, PartialEq)]
pub enum Told {
    Bell,
    Fall,
    Crash,
    Thud,  // a car hits a zombie
    Breaks(u8), // and something that cars knock down, of this stuff (survival::breaking)
}

pub struct Once {
    pub rings: Vec<Ring>,
    near: Vec<Near>,
    rng: Rng,
    next: u32,
    foot: bool, // which half of the cycle the player's feet are in
    since: f32, // the player's last step
    was_air: bool,
    was_vault: bool,
    beat: f32, // until the next beat of a heart near death
    swam: bool, // the player was swimming a frame ago
    strokes: u32, // the rowing boat's strokes a frame ago (boats.rs)
    rowed: (u32, u32), // a shared world: the nearest of the others' rowing boats and its strokes then
    bells: u32,   // the bicycle's bell and falls a frame ago (bikes.rs)
    spills: u32,
    bumped: bool, // a shared world: one's own car was running into something a frame ago
    flew: Vec<(u32, f32)>, // and the aircraft that were in the air or rolling lately: record, and seconds since
    gripped: bool,          // a grenade was in the player's fist a frame ago
    stunned: f64,           // Blasts::dazed a frame ago
    fuses: Vec<(u32, u32)>, // the pipe bombs that are heard to burn: which, and the sound's key
    lived: f64, // Survival::seconds a frame ago
    pub quiet: Vec<(EventKind, &'static str)>, // what happened since the frame before and is not heard, and why
    pub scratch: Vec<Obstacle>, // for World::sight_blocked
    pub bare: Vec<Bare>, // this frame's sounds near by, as they were with nothing between (sounding.rs)
}

// A sound that rings as it would be heard with nothing between it and the ear, for whoever knows its way better than sounding.rs, which only looks whether a wall
// is there (worldvk's echoes.rs). `to`: where it is, or the point `share` of the way there, up to which walls are looked for.
pub struct Bare {
    pub key: u32,
    pub to: [f64; 3],
    pub share: f32,
    pub gain: f32,
    pub passes: f32,
}

fn half(phase: f32) -> bool {
    let p = phase - PLANTS;
    p - p.floor() < 0.5
}

fn shot_of(w: u8) -> &'static str {
    shot_name(w).unwrap_or("rifle")
}

// The shot a gun has of its own: a preset of sounds/gun.presets (survivalcheck walks them all).
pub fn shot_name(w: u8) -> Option<&'static str> {
    Some(match w {
        weapon::PISTOL => "pistol",
        weapon::SHOTGUN => "shotgun",
        weapon::SMG => "smg",
        weapon::MOSIN => "mosin",
        weapon::GARAND => "garand",
        weapon::WINCHESTER => "winchester",
        weapon::RIFLE => "rifle",
        weapon::AK => "ak",
        weapon::CARBINE => "carbine",
        weapon::REVOLVER => "revolver",
        weapon::SAWN_OFF => "sawn_off",
        weapon::CROSSBOW => "crossbow",
        _ => return None,
    })
}

// How far something is from the ear, which is where the camera is, game units.
fn from_ear(game: &Game, at: (f64, f64, f64)) -> f64 {
    let (dx, dy, dz) = (at.0 - game.cam.x, at.1 - game.cam.y, at.2 - game.cam.alt);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

// What is left of a gun's shot far off: a preset of sounds/report.presets, and the metres to which it carries. A bow has none.
pub fn report_of(w: u8) -> (&'static str, f32) {
    match w {
        weapon::RIFLE | weapon::MOSIN | weapon::GARAND | weapon::WINCHESTER => ("rifle", 2500.0),
        weapon::AK | weapon::CARBINE => ("carbine", 2200.0),
        weapon::SHOTGUN | weapon::SAWN_OFF => ("shotgun", 1600.0),
        weapon::PISTOL | weapon::SMG | weapon::REVOLVER => ("pistol", 1100.0),
        _ => ("pistol", 0.0),
    }
}

// How a round of gun `w` sounds that goes past so fast: a preset of sounds/crack.presets.
pub fn crack_of(w: u8, mach: f64) -> &'static str {
    match report_of(w).0 {
        _ if mach <= ballistics::CRACKS => "hum",
        "rifle" | "carbine" => "rifle",
        _ => "pistol",
    }
}

// How a shot of gun `w` is heard from `d` game units away: which sound it is, within how many metres it is as loud as that, how far it carries
// and how much of its crack the way has taken (`far`). None: it is too far off.
pub struct Shot {
    pub patch: &'static str,
    pub preset: &'static str,
    pub near: f32,
    pub gain: f32,
    pub reach: f32,
    pub far: f32,
}

pub fn shot_at(w: u8, d: f64, hushed: bool) -> Option<Shot> {
    let (report, carries) = report_of(w);
    let reach = if hushed || carries <= 0.0 { HUSHED_REACH } else { carries };
    if d > reach as f64 * PAST_REACH * GU {
        return None;
    }
    if d > REPORT_FROM && reach > HUSHED_REACH {
        return Some(Shot { patch: "report", preset: report, near: 8.0, gain: 1.0, reach: reach, far: ((d - REPORT_FROM) / REPORT_FAR).min(1.0) as f32 });
    }
    if hushed {
        return Some(Shot { patch: "gun", preset: "hushed", near: 4.0, gain: 0.6, reach: reach, far: 0.0 });
    }
    Some(Shot { patch: "gun", preset: shot_of(w), near: 8.0, gain: 1.0, reach: reach, far: (d / REPORT_FROM).min(1.0) as f32 })
}

// The same for what goes up, by survival::blast's kinds.
pub fn blast_at(kind: usize, d: f64) -> Option<Shot> {
    if d > BLAST_REACH as f64 * PAST_REACH * GU {
        return None;
    }
    let (preset, near) = BLASTS[kind.min(5)];
    Some(Shot { patch: "blast", preset: preset, near: near, gain: 1.0, reach: BLAST_REACH, far: ((d - AT_ONCE) / CRACK_GONE).max(0.0).min(1.0) as f32 })
}

// And the swing of what one strikes with: a preset of sounds/blow.presets.
pub fn swing_name(w: u8) -> Option<&'static str> {
    Some(match w {
        weapon::FISTS | weapon::NAIL_BAT | weapon::SPEAR => "swing_fists",
        weapon::BAT => "swing_bat",
        weapon::KNIFE | weapon::HATCHET | weapon::MACHETE => "swing_blade",
        weapon::FIRE_AXE | weapon::CROWBAR | weapon::SLEDGE => "swing_heavy",
        _ => return None,
    })
}

fn blade(w: u8) -> bool {
    w == weapon::KNIFE || w == weapon::HATCHET || w == weapon::MACHETE || w == weapon::FIRE_AXE
}

fn flat(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    ((ax - bx) * (ax - bx) + (ay - by) * (ay - by)).sqrt()
}

// Is the player in the house whose footprint holds (x, y): in one that stands, or in the rubble of one that has just given way?
fn in_that_house(game: &Game, x: f64, y: f64) -> bool {
    let c = &game.ch;
    if game.world.ruins.list.iter().any(|r| r.over(c.x, c.y, 0.0) && r.over(x, y, 0.0)) {
        return true;
    }
    let (cx, cy) = (chunk_of(c.x), chunk_of(c.y));
    for dy in -1..2 {
        for dx in -1..2 {
            if let Some(i) = game.world.get(cx + dx, cy + dy) {
                if game.world.slots[i].open.iter().any(|h| h.indoors(c.x, c.y, c.z + 30.0) && housechange::over(&h.spec, x, y, 0.0)) {
                    return true;
                }
            }
        }
    }
    false
}

// A zombie's voice goes where the zombie goes. True: it is over, for that one is gone, or dead and this is not its last breath.
fn carried(r: &mut Ring, foes: &Foes) -> bool {
    let mut gone = true;
    for z in &foes.list {
        if z.id == r.who {
            // the dying one still has its last breath
            gone = !z.alive() && r.preset != voice_of(z.kind, 3);
            r.x = z.x;
            r.y = z.y;
            r.z = z.z + HEAD * foe::def(z.kind).scale;
        }
    }
    gone
}

// What a zombie says: 0 by itself, 1 it has noticed somebody, 2 it attacks, 3 it dies.
fn voice_of(kind: foe::FoeKind, what: usize) -> &'static str {
    const WALKER: [&str; 4] = ["walker_moan", "walker_alert", "walker_attack", "walker_death"];
    const FERAL: [&str; 4] = ["feral_moan", "feral_alert", "feral_attack", "feral_death"];
    const BRUTE: [&str; 4] = ["brute_moan", "brute_alert", "brute_attack", "brute_death"];
    if kind == foe::BRUTE {
        BRUTE[what]
    } else if kind == foe::FERAL {
        FERAL[what]
    } else {
        WALKER[what]
    }
}

pub fn name_of(kind: EventKind) -> &'static str {
    match kind {
        EventKind::Shot => "shot",
        EventKind::Swing => "swing",
        EventKind::Dry => "dry",
        EventKind::Reload => "reload",
        EventKind::Reloaded => "reloaded",
        EventKind::Hit => "hit",
        EventKind::Hurt => "hurt",
        EventKind::Noticed => "noticed",
        EventKind::Attack => "attack",
        EventKind::ZombieDied => "zombie died",
        EventKind::Headshot => "headshot",
        EventKind::Door => "door",
        EventKind::DoorHit => "door hit",
        EventKind::DoorBroken => "door broken",
        EventKind::Barred => "barred",
        EventKind::Crash => "crash",
        EventKind::CarDies => "car dies",
        EventKind::CarBurns => "car burns",
        EventKind::Torch => "torch",
        EventKind::CrateComes => "crate comes",
        EventKind::CrateLanded => "crate landed",
        EventKind::Smash => "smash",
        EventKind::Climbs => "climbs",
        EventKind::Shove => "shove",
        EventKind::Chop => "chop",
        EventKind::Breaks => "breaks",
        EventKind::TreeCreaks => "tree creaks",
        EventKind::TreeFalls => "tree falls",
        EventKind::TreeDown => "tree down",
        EventKind::HouseGroans => "house groans",
        EventKind::HouseCracks => "house cracks",
        EventKind::HouseFalls => "house falls",
        EventKind::TreeSnaps => "tree snaps",
        EventKind::Placed => "placed",
        EventKind::TakenBack => "taken back",
        EventKind::CraftPlaced => "craft placed",
        EventKind::CraftPart => "craft part",
        EventKind::CraftTick => "craft tick",
        EventKind::CraftDone => "craft done",
        EventKind::CraftRefund => "craft refund",
        EventKind::Rises => "rises",
        EventKind::Siren => "siren",
        EventKind::FullPower => "full power",
        EventKind::Reward => "reward",
        EventKind::Horde => "horde",
        EventKind::Brute => "brute",
        EventKind::BruteDown => "brute down",
        EventKind::Opening => "opening",
        EventKind::HordeBroken => "horde broken",
        EventKind::SecondWind => "second wind",
        EventKind::Moans => "moans",
        EventKind::Charge => "charge",
        EventKind::Throws => "throws",
        EventKind::Bursts => "bursts",
        EventKind::Lays => "lays",
        EventKind::Bounces => "bounces",
        EventKind::Beeps => "beeps",
        EventKind::Explodes => "explodes",
        EventKind::Catches => "catches",
        EventKind::Hisses => "hisses",
        EventKind::Decoy => "decoy",
        EventKind::Stalker => "stalker",
        EventKind::StalkerComes => "stalker comes",
        EventKind::StalkerDied => "stalker died",
        EventKind::Lands => "lands",
        EventKind::TooFast => "too fast",
        EventKind::Spoils => "spoils",
        EventKind::Hides => "hides",
        EventKind::Smelt => "smelt",
        EventKind::Dragged => "dragged",
        EventKind::Prowls => "prowls",
        EventKind::Creak => "creak",
        EventKind::Stirs => "stirs",
        EventKind::SearchStarted => "search started",
        EventKind::SearchDone => "search done",
        EventKind::Opened => "opened",
        EventKind::PickedUp => "picked up",
        EventKind::Used => "used",
        EventKind::Dropped => "dropped",
        EventKind::NoRoom => "no room",
        EventKind::PartOn => "part on",
        EventKind::PartOff => "part off",
        EventKind::NoFit => "no fit",
        EventKind::NightWarning => "night warning",
        EventKind::NightFalls => "night falls",
        EventKind::Pack => "pack",
        EventKind::Band => "band",
        EventKind::Dawn => "dawn",
        EventKind::PlayerDied => "player died",
        EventKind::NpcShot => "npc shot",
        EventKind::NpcSwing => "npc swing",
        EventKind::NpcHurt => "npc hurt",
        EventKind::NpcDied => "npc died",
        EventKind::NpcSays => "npc says",
        EventKind::NpcRaid => "npc raid",
        EventKind::SiegeBegins => "siege begins",
        EventKind::SiegeGroan => "siege groan",
        EventKind::SiegeAssault => "siege assault",
        EventKind::SiegeLull => "siege lull",
        EventKind::SiegeOver => "siege over",
        EventKind::AnimalCall => "animal call",
        EventKind::AnimalHit => "animal hit",
        EventKind::AnimalDied => "animal died",
        EventKind::AnimalDressed => "animal dressed",
        EventKind::MeatCooked => "meat cooked",
        EventKind::SnareSprung => "snare sprung",
    }
}

impl Survival {
    // The console's `shot GUN METRES`: the sound of one so far off where one looks. Nobody shoots, and nobody but the player hears it.
    pub fn shot_word(&mut self, arg: &str, eye: [f64; 3], dir: [f64; 3]) -> String {
        let usage = "shot GUN METRES [ASIDE]: with ASIDE its round comes past, so many metres to the right of you; rifle, mosin, garand, winchester, ak, carbine, shotgun, sawn_off, pistol, revolver, smg";
        let words: Vec<&str> = arg.split_whitespace().collect();
        let aside = if words.len() == 3 { words[2].parse::<f64>().ok().filter(|a| a.abs() <= 1000.0) } else { None };
        let far = match words.get(1).and_then(|w| w.parse::<f64>().ok()) {
            Some(m) if (words.len() == 2 || aside.is_some()) && m >= 0.0 && m <= 10000.0 => m * GU,
            _ => return usage.to_string(),
        };
        let flat = (dir[0] * dir[0] + dir[1] * dir[1]).sqrt().max(1.0e-6);
        for w in 0..=weapon::SLEDGE {
            if shot_name(w) == Some(words[0]) {
                let (ux, uy) = (dir[0] / flat, dir[1] / flat);
                let by = [eye[0] + ux * far, eye[1] + uy * far, eye[2] - CHEST];
                self.event(EventKind::NpcShot, by[0], by[1], by[2], w as f64);
                if let Some(a) = aside {
                    let d = [-uy * a * GU - ux * far, ux * a * GU - uy * far, 0.0];
                    let long = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1.0e-6);
                    self.fight.sent.push(Sent { weapon: w, by: by, from: [by[0], by[1], eye[2]], dir: [d[0] / long, d[1] / long, 0.0], sure: true });
                }
                return format!("{} at {} m", words[0], words[1]);
            }
        }
        usage.to_string()
    }
}

impl Once {
    pub fn new() -> Once {
        Once { rings: Vec::new(), near: Vec::new(), rng: Rng::new(0x50c4d), next: FIRST_KEY, foot: false, since: 1.0, was_air: false, was_vault: false, beat: 0.0, swam: false, strokes: 0, rowed: (0, 0), bells: 0, spills: 0, bumped: false, flew: Vec::new(), gripped: false, stunned: 0.0, fuses: Vec::new(), lived: 0.0, quiet: Vec::new(), scratch: Vec::new(), bare: Vec::new() }
    }

    // One frame of dt seconds: what is over goes, and what the last step of the game brought begins. Once a frame, or an event is heard twice.
    pub fn step(&mut self, game: &Game, dt: f32) {
        self.quiet.clear();
        let mut k = 0;
        while k < self.rings.len() {
            let r = &mut self.rings[k];
            let before = r.age;
            r.age += dt;
            if before < 0.0 && r.age >= 0.0 {
                r.age = 0.0;
            }
            if r.age > r.keep {
                self.rings.remove(k);
            } else {
                k += 1;
            }
        }
        let mut reports = 0;
        for k in (0..self.rings.len()).rev() {
            // (the later ones began later, but for those that had farther to come)
            if self.rings[k].patch == "report" && self.rings[k].age >= 0.0 {
                reports += 1;
                if reports > REPORTS_MOST {
                    self.rings.remove(k);
                }
            }
        }
        self.oars(game);
        self.others_oars(game);
        self.parachute(game);
        self.bicycle(game);
        self.bumps(game);
        self.wrecks(game, dt);
        if let Some(s) = &game.survival {
            if s.seconds < self.lived {
                // a new life
                self.rings.clear();
                self.near.clear();
                self.fuses.clear();
                self.stunned = 0.0;
            }
            self.lived = s.seconds;
            self.stop(s);
            for i in 0..s.events.len() {
                self.event(game, s, s.events[i], i);
            }
            self.zombies(game, &s.foes, (s.player.x, s.player.y), dt);
            self.heart(game, s, dt);
            self.explosives(game, s);
        }
        if let Some(m) = &game.mob {
            self.shared(game, m, dt);
        }
        self.feet(game, dt);
    }

    fn ring(&mut self, game: &Game, patch: &'static str, preset: &'static str, at: (f64, f64, f64), near: f32, gain: f32) -> usize {
        let inside = game.world.indoors(at.0, at.1, at.2 + 5.0);
        self.next = if self.next == u32::MAX { FIRST_KEY } else { self.next + 1 };
        self.rings.push(Ring { key: self.next, patch: patch, preset: preset, x: at.0, y: at.1, z: at.2, near: near, gain: gain, reach: 0.0, inside: Some(inside), age: 0.0, keep: KEEP, inputs: Vec::new(), who: 0, until: Until::Over });
        self.rings.len() - 1
    }

    // Ring `i` is loud: it carries `reach` metres, and is heard as late as sound takes from `d` game units away.
    fn from_afar(&mut self, i: usize, d: f64, reach: f32) {
        let r = &mut self.rings[i];
        r.reach = reach;
        if d > AT_ONCE {
            r.age = -(d / SOUND) as f32;
        }
    }

    // A shot of gun `w`, from near by or from far off.
    fn shot(&mut self, game: &Game, kind: EventKind, w: u8, at: (f64, f64, f64), hushed: bool) {
        let d = from_ear(game, at);
        let s = match shot_at(w, d, hushed) {
            Some(s) => s,
            None => {
                self.quiet.push((kind, "too far off"));
                return;
            }
        };
        let i = self.ring(game, s.patch, s.preset, at, s.near, s.gain);
        self.from_afar(i, d, s.reach);
        self.rings[i].inputs.push(("answered", 1.0));
        self.rings[i].inputs.push(("far", s.far));
        if s.patch == "report" {
            self.rings[i].keep = REPORT_KEEP;
            return;
        }
        let inside = if self.rings[i].inside == Some(true) { 1.0 } else { 0.0 };
        self.rings[i].inputs.push(("indoors", inside));
    }

    // A round that goes by the ear: it cracks, or hums if it is slower than sound. False: it does not come by, or something is in its way.
    fn goes_past(&mut self, game: &Game, o: &Sent) -> bool {
        let p = match ballistics::past(o.weapon, o.from, o.dir, [game.cam.x, game.cam.y, game.cam.alt]) {
            Some(p) => p,
            None => return false,
        };
        if !o.sure && self.stopped(game, o.from, p.at) {
            return false;
        }
        let mut cracks = 0;
        for k in (0..self.rings.len()).rev() {
            if self.rings[k].patch == "crack" {
                cracks += 1;
                if cracks >= CRACKS_MOST {
                    return false; // (in a storm of rounds one more is not missed)
                }
            }
        }
        let i = self.ring(game, "crack", crack_of(o.weapon, p.mach), (p.at[0], p.at[1], p.at[2]), CRACK_NEAR, 1.0);
        let r = &mut self.rings[i];
        r.reach = CRACK_REACH;
        r.keep = CRACK_KEEP;
        r.age = -(p.late as f32);
        r.inputs.push(("off", (p.miss / 60.0) as f32));
        true
    }

    // Something stands between two places, or the ground does.
    fn stopped(&mut self, game: &Game, a: [f64; 3], b: [f64; 3]) -> bool {
        if game.world.sight_blocked(a, b, &mut self.scratch).is_some() {
            return true;
        }
        for i in 1..GROUND_LOOKS {
            let s = (i as f64) / (GROUND_LOOKS as f64);
            if game.world.in_earth(a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s, a[2] + (b[2] - a[2]) * s) {
                return true;
            }
        }
        false
    }

    // What ends early: a reload or a search that was broken off, the voice of one that is dead or gone.
    fn stop(&mut self, s: &Survival) {
        let loaded = s.events.iter().any(|e| e.kind == EventKind::Reloaded);
        let mut k = 0;
        while k < self.rings.len() {
            let r = &mut self.rings[k];
            if r.patch == "siren" {
                r.x = s.siren_at.0; // it rides along
                r.y = s.siren_at.1;
            }
            if loaded && r.until == Until::ReloadStops {
                r.until = Until::Over; // it went through
            }
            let mut gone = match r.until {
                Until::ReloadStops => s.fight.reload_left <= 0.0,
                Until::SearchStops => s.loot.search.is_none(),
                Until::Over => false,
            };
            if r.who != 0 {
                gone = carried(r, &s.foes);
            }
            if gone {
                if r.who != 0 && r.age < 0.0 {
                    self.quiet.push((EventKind::Noticed, "it died first"));
                }
                self.rings.remove(k);
            } else {
                k += 1;
            }
        }
    }

    // The zombies of a shared world (mob.rs): their voices and feet, and the call of one that has caught sight of somebody.
    fn shared(&mut self, game: &Game, m: &Mob, dt: f32) {
        let mut k = 0;
        while k < self.rings.len() {
            let r = &mut self.rings[k];
            if r.who != 0 && carried(r, &m.foes) {
                self.rings.remove(k);
            } else {
                k += 1;
            }
        }
        for id in &m.noticed {
            for z in &m.foes.list {
                if z.id == *id {
                    // several that notice at once do not answer in chorus
                    let later = 0.5 * self.rng.next_f32();
                    self.say(game, z, 1, later);
                }
            }
        }
        // (the stand-in for fights, as `event` has it for one)
        for z in &m.foes.list {
            if m.attacks.contains(&z.id) {
                self.say(game, z, 2, 0.0);
            }
            if m.fell.contains(&z.id) {
                self.ring(game, "blow", "hit_blunt", (z.x, z.y, z.z + CHEST), 4.0, 1.0);
                self.say(game, z, 3, 0.05);
                let i = self.ring(game, "blow", "falls", (z.x, z.y, z.z), 4.0, 1.0);
                self.rings[i].age = -0.5;
            }
        }
        for p in &m.swings {
            self.ring(game, "blow", "swing_fists", (p[0], p[1], p[2] + CHEST), 5.0, 1.0);
        }
        self.zombies(game, &m.foes, (game.ch.x, game.ch.y), dt);
    }

    // How many moan, or how many call out.
    fn voices(&self, moans: bool) -> usize {
        let mut n = 0;
        for r in &self.rings {
            let moan = r.preset == "walker_moan" || r.preset == "feral_moan";
            if r.who != 0 && r.age < 1.5 && moan == moans {
                n += 1;
            }
        }
        n
    }

    // Zombie `z` says something; whatever it was saying it leaves off.
    fn say(&mut self, game: &Game, z: &Zombie, what: usize, later: f32) {
        let mut k = 0;
        while k < self.rings.len() {
            if self.rings[k].who == z.id {
                if self.rings[k].age < 0.0 {
                    // only a call at the sight of somebody is late
                    self.quiet.push((EventKind::Noticed, "it attacks already"));
                }
                self.rings.remove(k);
            } else {
                k += 1;
            }
        }
        if what > 0 && what < 3 && self.voices(false) >= CALLS_MOST {
            self.quiet.push((if what == 1 { EventKind::Noticed } else { EventKind::Attack }, "enough of them call out"));
            return;
        }
        let near = if z.kind == foe::BRUTE { 9.0 } else if what == 0 { 3.0 } else { 4.5 };
        let i = self.ring(game, "voice", voice_of(z.kind, what), (z.x, z.y, z.z + HEAD * foe::def(z.kind).scale), near, 1.0);
        self.rings[i].who = z.id;
        self.rings[i].age = -later;
        for n in self.near.iter_mut() {
            if n.id == z.id {
                n.wait = n.wait.max(2.5);
            }
        }
    }

    fn event(&mut self, game: &Game, s: &Survival, e: Event, number: usize) {
        let at = (e.x, e.y, e.z);
        let chest = (e.x, e.y, e.z + CHEST);
        let driving = game.driving() || game.boating();
        let of = |kind: EventKind| -> Option<Event> {
            for o in &s.events {
                if o.kind == kind {
                    return Some(*o);
                }
            }
            None
        };
        // the zombie it is about: the one that stands there
        let mut who: Option<Zombie> = None;
        if e.kind == EventKind::Noticed || e.kind == EventKind::Attack || e.kind == EventKind::ZombieDied {
            let mut best = 90.0;
            for z in &s.foes.list {
                let d = flat(z.x, z.y, e.x, e.y);
                let dead = e.kind == EventKind::ZombieDied;
                if d < best && z.alive() != dead && (z.kind as f64) == e.amount && (!dead || z.down < 0.2) {
                    best = d;
                    who = Some(*z);
                }
            }
            if who.is_none() {
                self.quiet.push((e.kind, "no zombie there"));
            }
        }
        match e.kind {
            EventKind::Shot => {
                // through a suppressor: duller, quieter, and heard less far
                let w = e.amount as u8;
                let hushed = s.fitted.on(w)[fit::MUZZLE].is_some();
                self.shot(game, e.kind, w, chest, hushed);
            }
            EventKind::Swing => {
                let w = e.amount as u8;
                let preset = swing_name(w).unwrap_or("swing_fists");
                self.ring(game, "blow", preset, chest, 5.0, 1.0);
            }
            EventKind::Dry => {
                self.ring(game, "handling", "dry", chest, 5.0, 1.0);
            }
            EventKind::Reload => {
                let w = e.amount as u8;
                let one_by_one = w == weapon::SHOTGUN || w == weapon::WINCHESTER || w == weapon::MOSIN || w == weapon::REVOLVER || w == weapon::SAWN_OFF;
                let preset = if w == weapon::CROSSBOW { "cock" } else if one_by_one { "rounds" } else { "magazine" };
                let i = self.ring(game, "handling", preset, chest, 5.0, 1.0);
                self.rings[i].until = Until::ReloadStops;
            }
            EventKind::Reloaded => {
                self.ring(game, "handling", "ready", chest, 5.0, 1.0);
            }
            EventKind::Hit => {
                // a blast of shot hits one body several times: that is one sound
                for k in 0..number {
                    let o = s.events[k];
                    if o.kind == EventKind::Hit && flat(o.x, o.y, e.x, e.y) < 40.0 {
                        self.quiet.push((e.kind, "the same blow"));
                        return;
                    }
                }
                let preset = if of(EventKind::Shot).is_some() {
                    "hit_bullet"
                } else {
                    match of(EventKind::Swing) {
                        Some(w) if blade(w.amount as u8) => "hit_blade",
                        Some(_) => "hit_blunt",
                        None if driving => "hit_car",
                        // a heavy weapon's lands some steps after its swing began
                        None if blade(s.weapon()) => "hit_blade",
                        None => "hit_blunt",
                    }
                };
                self.ring(game, "blow", preset, chest, if driving { 8.0 } else { 4.0 }, 1.0);
            }
            // hunger, thirst and bleeding hurt a little in every step: only a blow or fire is heard
            EventKind::Hurt if e.x != s.player.x || e.y != s.player.y => {
                let me = (s.player.x, s.player.y, s.player.z + CHEST);
                let bitten_here = s.foes.list.iter().any(|z| z.alive() && z.bitten && z.act_t < 0.05 && flat(z.x, z.y, e.x, e.y) < 15.0);
                if s.blow == Blow::Fire && !bitten_here {
                    if !s.dead && !self.rings.iter().any(|r| r.patch == "voice" && r.preset == "player_hurt" && r.age < 0.85) {
                        self.ring(game, "voice", "player_hurt", me, 5.0, 0.75);
                    } else {
                        self.quiet.push((e.kind, "burns"));
                    }
                } else {
                    // (no zombie there: somebody's round, or his blow)
                    let person = s.npcs.on && !s.foes.list.iter().any(|z| z.alive() && flat(z.x, z.y, e.x, e.y) < 40.0);
                    self.ring(game, "blow", if person { "hit_bullet" } else { "bitten" }, me, 5.0, 1.0);
                    if !s.dead {
                        self.ring(game, "voice", "player_hurt", me, 5.0, 1.0);
                    }
                }
            }
            EventKind::Hurt if s.blow == Blow::Fire && !s.dead => {
                let me = (s.player.x, s.player.y, s.player.z + CHEST);
                if !self.rings.iter().any(|r| r.patch == "voice" && r.preset == "player_hurt" && r.age < 0.9) {
                    self.ring(game, "voice", "player_hurt", me, 5.0, 0.7);
                }
            }
            EventKind::NpcShot => {
                let w = e.amount as u8;
                let rung = self.rings.len();
                self.shot(game, e.kind, w, chest, false);
                let sent = s.fight.sent.iter().find(|o| o.weapon == w && o.by[0] == e.x && o.by[1] == e.y);
                if sent.map_or(false, |o| self.goes_past(game, o)) && self.rings.len() > rung + 1 {
                    // the crack and then the shot, also from near by: how far apart they are says how far off the gun is
                    self.rings[rung].age = -(from_ear(game, chest) / SOUND) as f32;
                }
            }
            EventKind::NpcSwing => {
                self.ring(game, "blow", swing_name(e.amount as u8).unwrap_or("swing_fists"), chest, 5.0, 0.8);
            }
            // (hunger and the circle cost it a little in every step: only a blow is heard)
            EventKind::NpcHurt => {
                let same = |o: &Event| flat(o.x, o.y, e.x, e.y) < 40.0;
                if s.events[..number].iter().any(|o| o.kind == EventKind::NpcHurt && same(o)) {
                    self.quiet.push((e.kind, "the same blow"));
                    return;
                }
                // (the player's own has been heard as his hit)
                if !s.events.iter().any(|o| o.kind == EventKind::Hit && same(o)) {
                    self.ring(game, "blow", "hit_bullet", chest, 4.0, 0.8);
                }
                self.ring(game, "voice", "player_hurt", chest, 5.0, 0.8);
            }
            EventKind::NpcDied => {
                self.ring(game, "voice", "player_death", chest, 5.0, 0.8);
                let i = self.ring(game, "blow", "falls", at, 4.0, 1.0);
                self.rings[i].age = -0.45;
            }
            EventKind::NpcSays => self.quiet.push((e.kind, "the words stand over its head")),
            EventKind::AnimalCall => {
                let kind = e.amount as u8;
                let (preset, near, gain, reach) = match kind {
                    survival::fauna::DEER => ("stag", 10.0, 0.9, 140.0),
                    survival::fauna::FOX => ("fox", 8.0, 0.8, 110.0),
                    survival::fauna::WOLF => ("wolf", 18.0, 1.0, 260.0),
                    survival::fauna::BOAR => ("boar", 9.0, 0.95, 110.0),
                    survival::fauna::CROW => ("crow", 9.0, 0.75, 120.0),
                    _ => ("fox", 6.0, 0.6, 90.0),
                };
                let i = self.ring(game, "fauna", preset, at, near, gain);
                self.rings[i].reach = reach;
            }
            EventKind::AnimalHit => {
                self.ring(game, "blow", "hit_bullet", at, 4.0, 0.85);
            }
            EventKind::AnimalDied => {
                self.ring(game, "blow", "falls", at, 4.0, 0.8);
            }
            EventKind::AnimalDressed => {
                self.ring(game, "handling", "search", at, 4.0, 0.9);
            }
            EventKind::MeatCooked => {
                self.ring(game, "fauna", "sizzle", at, 4.0, 0.8);
            }
            EventKind::SnareSprung => {
                self.ring(game, "handling", "put_down", at, 5.0, 0.9);
            }
            EventKind::NpcRaid => self.quiet.push((e.kind, "the screen says it")),
            EventKind::PlayerDied => {
                self.ring(game, "voice", "player_death", chest, 5.0, 1.0);
                let i = self.ring(game, "blow", "falls", at, 5.0, 1.0);
                self.rings[i].age = -0.45;
            }
            EventKind::Noticed => {
                if let Some(z) = who {
                    // several that notice at once do not answer in chorus
                    let later = 0.5 * self.rng.next_f32();
                    self.say(game, &z, 1, later);
                }
            }
            EventKind::Attack => {
                if let Some(z) = who {
                    self.say(game, &z, 2, 0.0);
                }
            }
            EventKind::ZombieDied => {
                if let Some(z) = who {
                    self.say(game, &z, 3, 0.05);
                }
                let i = self.ring(game, "blow", "falls", at, 4.0, 1.0);
                self.rings[i].age = -0.5; // it takes that long to go down
            }
            EventKind::Headshot => {
                self.ring(game, "blow", "hit_blade", chest, 7.0, 1.0);
            }
            EventKind::Door => {
                let i = self.ring(game, "door", if e.amount > 0.0 { "open" } else { "close" }, chest, 5.0, 1.0);
                self.rings[i].inside = None;
            }
            EventKind::CrateLanded => {
                self.ring(game, "blow", "hit_car", at, 60.0, 1.0);
            }
            EventKind::CrateComes => {}
            EventKind::Opening => {
                self.ring(game, "voice", "walker_alert", (e.x, e.y, e.z + HEAD), 24.0, 1.0);
            }
            EventKind::Horde => {
                // three howls side by side, heard from far
                self.ring(game, "voice", "howl", (e.x, e.y, e.z + HEAD), 34.0, 1.0);
                self.ring(game, "voice", "howl", (e.x + 260.0, e.y, e.z + HEAD), 22.0, 1.0);
                self.ring(game, "voice", "walker_alert", (e.x, e.y + 260.0, e.z + HEAD), 26.0, 1.0);
            }
            // one of those who gather round the house: a moan that carries
            EventKind::SiegeGroan => {
                self.ring(game, "voice", "walker_moan", (e.x, e.y, e.z + HEAD), 16.0, 1.0);
            }
            // the assault begins: a howl from where they come, and a runner's cry
            EventKind::SiegeAssault => {
                self.ring(game, "voice", "howl", (e.x, e.y, e.z + HEAD), 30.0, 1.0);
                self.ring(game, "voice", "feral_alert", (e.x, e.y, e.z + HEAD), 18.0, 1.0);
            }
            EventKind::SiegeBegins | EventKind::SiegeLull => self.quiet.push((e.kind, "it is heard of its zombies")),
            EventKind::SiegeOver => self.quiet.push((e.kind, "the screen says it")),
            EventKind::Brute | EventKind::Charge => {
                self.ring(game, "voice", "brute_alert", (e.x, e.y, e.z + HEAD), 30.0, 1.0);
            }
            EventKind::Rises => {
                self.ring(game, "voice", "walker_alert", (e.x, e.y, e.z + 20.0), 16.0, 1.0);
            }
            EventKind::FullPower => {
                // the handle goes over
                self.ring(game, "handling", "ready", chest, 5.0, 1.0);
            }
            EventKind::Siren => {
                self.ring(game, "siren", "wail", chest, 14.0, 0.8);
            }
            EventKind::Moans => {
                // (one of Onslaught's horde, which is not in foes.list: rush.rs says when)
                if self.rings.iter().filter(|r| r.patch == "voice" && r.age < 1.5).count() < 6 {
                    let what = if self.rng.next_f32() < 0.6 { 1 } else { 2 };
                    let kind = e.amount as foe::FoeKind;
                    // (nobody's, so it stays where it began: `who` is for those in foes.list, and without one there it would be cut off)
                    self.ring(game, "voice", voice_of(kind, what), (e.x, e.y, e.z + HEAD * foe::def(kind).scale), if kind == foe::BRUTE { 9.0 } else { 4.0 }, 0.8);
                }
            }
            EventKind::Reward | EventKind::HordeBroken | EventKind::SecondWind | EventKind::BruteDown => self.quiet.push((e.kind, "the screen says it")),
            EventKind::Throws => {
                self.ring(game, "blow", "swing_bat", chest, 5.0, 0.8);
            }
            EventKind::Bursts => {
                self.ring(game, "fire", "bottle", chest, 12.0, 1.0);
            }
            EventKind::Catches => {
                // a room or a tree goes up louder than a plank; many at once are one noise
                let large = e.amount as u8 == breaking::PARTITION || e.amount as u8 == breaking::TREE;
                if self.rings.iter().filter(|r| r.patch == "fire" && r.preset != "bottle" && r.age < 0.5).count() < 2 {
                    let (preset, near) = if large { ("room", 12.0) } else { ("catches", 6.0) };
                    self.ring(game, "fire", preset, at, near, 1.0);
                }
            }
            EventKind::Hisses => {
                self.ring(game, "fire", "hiss", at, 5.0, 1.0);
            }
            EventKind::Explodes => self.blast(game, e),
            EventKind::Lays => {
                self.ring(game, "blast", "lay", chest, 4.0, 1.0);
            }
            EventKind::Bounces => {
                // by how fast it came
                let hard = ((e.amount as f32 - 40.0) / 300.0).max(0.0).min(1.0);
                let i = self.ring(game, "blast", "bounce", (e.x, e.y, e.z), 6.0, 0.35 + 0.65 * hard);
                self.rings[i].inputs.push(("hard", hard));
            }
            EventKind::Beeps => {
                // (a charge counts aloud; a pipe bomb only hisses)
                if s.blasts.lit.iter().any(|l| l.kind == blast::CHARGE && l.at[0] == e.x && l.at[1] == e.y) {
                    self.ring(game, "blast", "beep", (e.x, e.y, e.z), 9.0, 1.0);
                } else {
                    self.quiet.push((e.kind, "the fuse hisses"));
                }
            }
            EventKind::Stalker => {
                // a breath, low and near
                let i = self.ring(game, "voice", "feral_moan", (e.x, e.y, e.z + 38.0), 16.0, 1.0);
                self.rings[i].inside = None;
            }
            EventKind::StalkerComes => {
                let i = self.ring(game, "voice", "feral_alert", (e.x, e.y, e.z + 38.0), 16.0, 1.0);
                self.rings[i].inside = None;
            }
            EventKind::Lands => {
                self.ring(game, "blow", "hit_blunt", (e.x, e.y, e.z + 4.0), 6.0, 1.0);
            }
            EventKind::PartOn | EventKind::PartOff => {
                self.ring(game, "handling", "ready", chest, 5.0, 1.0);
            }
            EventKind::StalkerDied | EventKind::Decoy | EventKind::TooFast | EventKind::Spoils | EventKind::NoRoom | EventKind::NoFit => self.quiet.push((e.kind, "the screen says it")),
            EventKind::CarDies | EventKind::CarBurns => self.quiet.push((e.kind, "no sound yet")),
            EventKind::Hides => {
                let i = self.ring(game, "door", if e.amount > 0.0 { "close" } else { "open" }, chest, 3.0, 0.6);
                self.rings[i].inside = None;
            }
            EventKind::Smelt | EventKind::Dragged => {
                let i = self.ring(game, "voice", "walker_alert", chest, 12.0, 1.0);
                self.rings[i].inside = None;
            }
            EventKind::Prowls => {
                // feet in the grass, a hand along the wall, and it tries what it finds
                let i = self.ring(game, "step", "walker", (e.x, e.y, e.z + 2.0), 13.0, 1.0);
                self.rings[i].inside = None;
                if e.amount > 0.0 {
                    let i = self.ring(game, "door", "struck", chest, 4.0, 0.5);
                    self.rings[i].inside = None;
                }
                if e.amount > 2.0 {
                    let i = self.ring(game, "voice", "walker_alert", (e.x, e.y, e.z + HEAD), 9.0, 0.8);
                    self.rings[i].inside = None;
                }
            }
            EventKind::Creak => {
                let i = self.ring(game, "step", "walker", (e.x, e.y, e.z + 2.0), 11.0, 1.0);
                self.rings[i].inside = None;
            }
            EventKind::Shove => {
                self.ring(game, "blow", if e.amount > 0.0 { "hit_blunt" } else { "swing_fists" }, chest, 5.0, 1.0);
            }
            // (the blow that breaks it is one sound, not two)
            EventKind::Chop if of(EventKind::Breaks).is_none() => {
                let metal = breaking::is_metal(e.amount as u8);
                self.ring(game, if metal { "blow" } else { "door" }, if metal { "hit_car" } else { "struck" }, at, 7.0, 0.8);
            }
            EventKind::Chop => self.quiet.push((e.kind, "it breaks")),
            EventKind::Breaks | EventKind::Smash => self.breaks(game, e.amount as u8, chest),
            EventKind::Placed => {
                let metal = e.amount == building::METAL as f64;
                self.ring(game, if metal { "blow" } else { "door" }, if metal { "hit_car" } else { "struck" }, at, 4.0, 0.5);
            }
            EventKind::TakenBack => {
                self.ring(game, "door", "open", at, 4.0, 0.5);
            }
            EventKind::CraftPlaced => {
                self.ring(game, "handling", "put_down", at, 4.0, 0.4);
            }
            EventKind::CraftPart => {
                let metal = e.amount == item::NAILS as f64 || e.amount == item::SCRAP as f64;
                self.ring(game, if metal { "blow" } else { "handling" }, if metal { "hit_car" } else { "put_down" }, at, 4.0, 0.55);
            }
            EventKind::CraftTick => {
                self.ring(game, "blow", "hit_blunt", at, 5.0, 0.65);
            }
            EventKind::CraftDone => {
                self.ring(game, "door", "struck", at, 6.0, 0.85);
            }
            EventKind::CraftRefund => {
                self.ring(game, "handling", "pick_up", at, 4.0, 0.6);
            }
            EventKind::Stirs => {
                // muffled by nothing: it is meant to be heard all over the house
                let i = self.ring(game, "door", "struck", chest, 14.0, 1.0);
                self.rings[i].inside = None;
            }
            EventKind::Climbs => {
                // its hands on the frame: heard in every room, it is the warning
                let i = self.ring(game, "door", "struck", chest, 9.0, 1.0);
                self.rings[i].inside = None;
            }
            EventKind::Torch => {
                self.ring(game, "handling", "dry", chest, 5.0, 0.5);
            }
            EventKind::Crash => {
                self.ring(game, "blow", "hit_car", chest, 8.0, 1.0);
            }
            EventKind::Barred => {
                self.ring(game, "blow", "hit_blunt", chest, 5.0, 1.0);
            }
            // the blow that breaks it is one sound, not two
            EventKind::DoorHit if of(EventKind::DoorBroken).is_none() => {
                let i = self.ring(game, "door", "struck", chest, 7.0, 1.0);
                self.rings[i].inside = None;
            }
            EventKind::DoorBroken => {
                let i = self.ring(game, "door", "broken", chest, 8.0, 1.0);
                self.rings[i].inside = None;
            }
            EventKind::SearchStarted => {
                let i = self.ring(game, "handling", "search", chest, 5.0, 0.8);
                self.rings[i].until = Until::SearchStops;
            }
            EventKind::Opened => {
                self.ring(game, "door", if e.amount > 0.0 { "open" } else { "close" }, at, 3.0, 0.5);
            }
            EventKind::PickedUp => {
                self.ring(game, "handling", "pick_up", at, 5.0, 1.0);
            }
            EventKind::Used => {
                // a bandage is cloth, not food
                let heals = item::def(e.amount as ItemId).kind == Kind::Heal;
                self.ring(game, "handling", if heals { "search" } else { "eat" }, chest, 5.0, 1.0);
            }
            EventKind::Dropped => {
                self.ring(game, "handling", "put_down", at, 5.0, 1.0);
            }
            EventKind::DoorHit => self.quiet.push((e.kind, "the door breaks")),
            EventKind::Hurt => {}
            EventKind::SearchDone => self.quiet.push((e.kind, "the window shows it")),
            EventKind::Pack => self.quiet.push((e.kind, "its zombies are heard")),
            // a howl from where they come, loud enough to turn the head
            EventKind::Band => {
                self.ring(game, "voice", "howl", (e.x, e.y, e.z + HEAD), 16.0, 1.0);
            }
            EventKind::NightWarning | EventKind::NightFalls | EventKind::Dawn => self.quiet.push((e.kind, "the screen says it")),
            // a tree that is felled: it is outside, and the taller the deeper, the longer and the farther heard (amount: its height)
            EventKind::TreeCreaks => self.tree(game, "creak", chest, 8.0, e.amount),
            EventKind::TreeFalls => self.tree(game, "falls", chest, 14.0, e.amount),
            EventKind::TreeDown => self.tree(game, "down", chest, 13.0, e.amount),
            // a house that will not stand: the taller the deeper and farther heard (amount: how high it is, below 0 if it is of wood)
            EventKind::HouseGroans => self.house(game, "groan", e, 14.0),
            EventKind::HouseCracks => self.house(game, "cracks", e, 18.0),
            EventKind::HouseFalls => self.house(game, "falls", e, 60.0),
            EventKind::TreeSnaps => self.tree(game, "snap", chest, 13.0, e.amount),
        }
    }

    fn tree(&mut self, game: &Game, preset: &'static str, at: (f64, f64, f64), near: f32, high: f64) {
        let size = ((high as f32 - SMALL_TREE) / (TALL_TREE - SMALL_TREE)).max(0.0).min(1.0);
        let i = self.ring(game, "timber", preset, at, near * (0.8 + 0.4 * size), 1.0);
        let r = &mut self.rings[i];
        r.keep = TREE_KEEP;
        r.inputs.push(("size", size));
        r.inputs.push(("falls_for", timber::falls_in(high) as f32));
    }

    // At the middle of its footprint. In it one hears it all round and undulled; from another house it comes through the walls.
    fn house(&mut self, game: &Game, preset: &'static str, e: Event, near: f32) {
        let size = ((e.amount.abs() as f32 - LOW_HOUSE) / (HIGH_HOUSE - LOW_HOUSE)).max(0.0).min(1.0);
        let i = self.ring(game, "house", preset, (e.x, e.y, e.z + CHEST), near * (0.8 + 0.4 * size), 1.0);
        let r = &mut self.rings[i];
        r.inside = if in_that_house(game, e.x, e.y) { None } else { Some(false) };
        r.keep = HOUSE_KEEP;
        r.inputs.push(("size", size));
        r.inputs.push(("wood", if e.amount < 0.0 { 1.0 } else { 0.0 }));
        r.inputs.push(("warn_for", collapse::CRACKS as f32));
        r.inputs.push(("falls_for", collapse::TAKES as f32));
    }

    // What goes up (`e.amount`: survival::blast's kind). Far off it comes as late as sound takes and without its crack; in a house or between
    // walls it is shorter and more comes rattling down.
    fn blast(&mut self, game: &Game, e: Event) {
        let d = from_ear(game, (e.x, e.y, e.z));
        let s = match blast_at(e.amount as usize, d) {
            Some(s) => s,
            None => {
                self.quiet.push((e.kind, "too far off"));
                return;
            }
        };
        let walls = self.walls_round(game, (e.x, e.y, e.z));
        let i = self.ring(game, "blast", s.preset, (e.x, e.y, e.z + 30.0), s.near, 1.0);
        self.from_afar(i, d, s.reach);
        let r = &mut self.rings[i];
        r.keep = BLAST_KEEP;
        r.inputs.push(("far", s.far));
        r.inputs.push(("walls", walls));
    }

    // How much is round a place to throw a blast back: all in a house; in the open by how many of eight ways meet a wall within 12 m.
    fn walls_round(&mut self, game: &Game, at: (f64, f64, f64)) -> f32 {
        if game.world.indoors(at.0, at.1, at.2 + 5.0) {
            return 1.0;
        }
        let from = [at.0, at.1, at.2 + 40.0];
        let mut hit = 0;
        for i in 0..8 {
            let a = i as f32 * 0.785398;
            let to = [from[0] + cos(a) as f64 * 400.0, from[1] + sin(a) as f64 * 400.0, from[2]];
            if game.world.sight_blocked(from, to, &mut self.scratch).is_some() {
                hit += 1;
            }
        }
        (hit as f32 / 5.0).min(1.0)
    }

    // What of the explosives is heard without an event: the pin as a grenade is taken in the fist, the fuse of every pipe bomb as long as it
    // burns, from where it is, and the tone in the ears of who has just been dazed.
    fn explosives(&mut self, game: &Game, s: &Survival) {
        let gripped = s.blasts.held > 0.0 && s.blasts.chosen == item::GRENADE;
        if gripped && !self.gripped {
            self.ring(game, "blast", "pin", (s.player.x, s.player.y, s.player.z + CHEST), 3.0, 1.0);
        }
        self.gripped = gripped;
        if s.blasts.dazed > self.stunned + 0.02 && !s.dead {
            let i = self.ring(game, "blast", "ears", (s.player.x, s.player.y, s.player.z + CHEST), 5.0, (s.blasts.dazed as f32).max(0.3));
            let r = &mut self.rings[i];
            r.keep = BLAST_KEEP;
            r.inside = None;
        }
        self.stunned = s.blasts.dazed;
        for l in &s.blasts.lit {
            if l.kind == blast::PIPE_BOMB && !self.fuses.iter().any(|f| f.0 == l.id) {
                let i = self.ring(game, "blast", "fuse", (l.at[0], l.at[1], l.at[2]), 10.0, 1.0);
                self.rings[i].keep = BLAST_KEEP;
                self.fuses.push((l.id, self.rings[i].key));
            }
        }
        let mut k = 0;
        while k < self.fuses.len() {
            let (id, key) = self.fuses[k];
            let lit = s.blasts.lit.iter().find(|l| l.id == id);
            match lit {
                Some(l) => {
                    for r in self.rings.iter_mut() {
                        if r.key == key {
                            r.x = l.at[0];
                            r.y = l.at[1];
                            r.z = l.at[2];
                        }
                    }
                    k += 1;
                }
                None => {
                    // it has gone up, or was taken
                    self.rings.retain(|r| r.key != key);
                    self.fuses.remove(k);
                }
            }
        }
    }

    // The zombies near by: they moan now and then, more often when they are after somebody, and one hears them walk.
    // Near death one hears one's own heart, the faster the nearer.
    fn heart(&mut self, game: &Game, s: &Survival, dt: f32) {
        let left = (s.needs.health / HEART_FROM) as f32;
        if s.dead || left >= 1.0 {
            self.beat = 0.0;
            return;
        }
        self.beat -= dt;
        if self.beat <= 0.0 {
            self.beat = 0.5 + 0.5 * left;
            self.ring(game, "blow", "heart", (s.player.x, s.player.y, s.player.z + 30.0), 5.0, 1.0);
        }
    }

    fn zombies(&mut self, game: &Game, foes: &Foes, ear: (f64, f64), dt: f32) {
        for n in self.near.iter_mut() {
            n.kept = false;
        }
        let (px, py) = ear;
        // (in the lull of a siege those who have fallen back are quiet)
        let hush = game.survival.as_ref().and_then(|s| s.course.as_ref()).filter(|c| c.rules.phase == survival::siege::LULL);
        let mut walkers: Vec<(f64, usize)> = Vec::new(); // those whose steps are heard, the nearest first
        for i in 0..foes.list.len() {
            let z = foes.list[i];
            let d = flat(z.x, z.y, px, py);
            if !z.alive() || d > VOICE_FAR {
                continue;
            }
            let after = z.mind == Mind::Chase || z.mind == Mind::Hunt;
            let mut at = self.near.len();
            for k in 0..self.near.len() {
                if self.near[k].id == z.id {
                    at = k;
                }
            }
            if at == self.near.len() {
                let wait = 24.0 * self.rng.next_f32();
                self.near.push(Near { id: z.id, wait: wait, foot: half(z.phase), since: 1.0, kept: true });
            }
            self.near[at].kept = true;
            self.near[at].since += dt;
            // one that has begun to hunt does not wait out a stroller's pause
            let wait = self.near[at].wait - dt;
            self.near[at].wait = if after { wait.min(6.0) } else { wait };
            if self.near[at].wait <= 0.0 {
                let r = self.rng.next_f32();
                self.near[at].wait = if after { 3.0 + 4.0 * r } else { 18.0 + 24.0 * r }; // a moan ought to mean something
                if z.knock <= 0.0 && !hush.map_or(false, |c| c.member(z.id).is_some()) && self.voices(true) < MOANS_MOST {
                    self.say(game, &z, 0, 0.0);
                }
            }
            // a brute's steps are heard from far, and before anyone else's
            let far = if z.kind == foe::BRUTE { FEET_FAR_BRUTE } else { FEET_FAR };
            let d = if z.kind == foe::BRUTE { d * 0.2 } else { d };
            if d < far && !z.standing && z.knock <= 0.0 {
                let mut k = 0;
                while k < walkers.len() && walkers[k].0 <= d {
                    k += 1;
                }
                walkers.insert(k, (d, i));
                walkers.truncate(FEET_MOST);
            }
        }
        let mut k = 0;
        while k < self.near.len() {
            if self.near[k].kept {
                k += 1;
            } else {
                self.near.remove(k);
            }
        }
        for w in &walkers {
            let z = foes.list[w.1];
            let mut lands = false;
            for n in self.near.iter_mut() {
                if n.id == z.id && n.foot != half(z.phase) {
                    n.foot = !n.foot;
                    lands = n.since > STEP_GAP;
                    if lands {
                        n.since = 0.0;
                    }
                }
            }
            if lands {
                if z.kind == foe::BRUTE {
                    self.tread(game, "brute", (z.x, z.y, z.z), 1.0, 12.0, false);
                    continue;
                }
                let feral = z.kind == foe::FERAL;
                let hurry = ((z.speed / 150.0) as f32).max(0.3).min(1.0);
                let force = if z.mind == Mind::Chase || z.mind == Mind::Hunt { hurry } else { 0.3 };
                self.tread(game, if feral { "feral" } else { "walker" }, (z.x, z.y, z.z), force, 2.0, false);
            }
        }
    }

    // The player's own feet, on foot in any game.
    fn feet(&mut self, game: &Game, dt: f32) {
        self.since += dt;
        let dead = match &game.survival {
            Some(s) => s.dead,
            None => false,
        };
        if !game.char_mode || game.aboard() || game.driving() || game.boating() || game.riding() || dead {
            return;
        }
        let c = &game.ch;
        let now_air = c.airborne();
        let now_vault = c.vaulting();
        if !self.was_air && now_air {
            self.tread(game, "player", (c.x, c.y, c.z), 0.55, 5.0, c.wading);
        } else if !self.was_vault && now_vault {
            self.tread(game, "player", (c.x, c.y, c.z), 0.45, 5.0, false);
            self.ring(game, "blow", "hit_blunt", (c.x, c.y, c.z + 30.0), 4.0, 0.30);
        } else if (self.was_air || self.was_vault) && !now_air && !now_vault && !c.swimming {
            self.tread(game, "player", (c.x, c.y, c.z), 0.85, 6.0, c.wading);
        }
        self.was_air = now_air;
        self.was_vault = now_vault;
        if c.swimming {
            self.strokes(game);
            return;
        }
        self.swam = false;
        if c.climbing {
            // a hand and a foot onto the next rung
            let rung = ((c.z / RUNG).floor() as i64) & 1 == 0;
            if rung != self.foot && self.since >= STEP_GAP {
                self.since = 0.0;
                self.tread(game, "player", (c.x, c.y, c.z), 0.12, 5.0, false);
            }
            self.foot = rung;
            return;
        }
        let foot = match c.stride() {
            Some(p) => half(p),
            None => return,
        };
        if foot == self.foot {
            return;
        }
        self.foot = foot;
        if self.since < STEP_GAP {
            return;
        }
        self.since = 0.0;
        let sneaks = match &game.survival {
            Some(s) => s.sneaking || s.player.lying,
            None => false,
        };
        let force = if sneaks { 0.15 } else { (0.25 + c.speed / 380.0).min(1.0) };
        self.tread(game, "player", (c.x, c.y, c.z), force, 5.0, c.wading);
    }

    // The pull, the canopy's crack as it is full, and the landing under it (skydive.rs).
    fn parachute(&mut self, game: &Game) {
        if let Some(d) = &game.dive {
            if d.pulled {
                self.ring(game, "chute", "pull", (game.ch.x, game.ch.y, game.ch.z + 60.0), 9.0, 1.0);
            }
            if d.opened {
                let at = (game.ch.x, game.ch.y, game.ch.z + 150.0);
                self.ring(game, "chute", "crack", at, 9.0, 1.0);
            }
        }
        if let Some((l, since)) = &game.landed {
            if *since == 0.0 {
                let i = self.ring(game, "chute", "thump", (l.x, l.y, l.z + 10.0), 8.0, 1.0);
                self.rings[i].inputs.push(("hard", ((l.speed as f32 - 1.0) / 7.0).max(0.0).min(1.0)));
            }
        }
    }

    // Something of this stuff breaks: leaves rustle, wire and signs clang and clatter down, wood cracks.
    fn breaks(&mut self, game: &Game, stuff: u8, at: (f64, f64, f64)) {
        if stuff == breaking::LEAVES {
            self.ring(game, "timber", "leaves", at, 9.0, 1.0);
        } else if breaking::is_metal(stuff) {
            self.ring(game, "blow", "hit_car", at, 10.0, 1.0);
            if stuff == breaking::MESH || stuff == breaking::POST {
                self.ring(game, "bell", "clatter", at, 12.0, 1.0);
            }
        } else {
            self.ring(game, "door", "broken", at, 11.0, 1.0);
        }
    }

    // What the server says is heard once in a shared world, at its place: another's bell, another who comes off his bicycle, another's
    // car that runs into something. The sounds are the ones that one's own make.
    pub fn told(&mut self, game: &Game, what: Told, at: [f64; 3]) {
        match what {
            Told::Bell => {
                self.ring(game, "bell", "bell", (at[0], at[1], at[2] + 35.0), 9.0, 1.0);
            }
            Told::Fall => {
                self.ring(game, "bell", "clatter", (at[0], at[1], at[2] + 10.0), 9.0, 1.0);
            }
            Told::Crash => {
                self.ring(game, "blow", "hit_car", (at[0], at[1], at[2] + 30.0), 8.0, 1.0);
            }
            Told::Thud => {
                self.ring(game, "blow", "hit_blunt", (at[0], at[1], at[2] + 30.0), 9.0, 1.0);
            }
            Told::Breaks(stuff) => self.breaks(game, stuff, (at[0], at[1], at[2] + 20.0)),
        }
    }

    // One's own car runs into something in a shared world, where no survival counts it (and so says it is heard).
    fn bumps(&mut self, game: &Game) {
        let at = match game.cars.as_ref().and_then(|c| c.driven) {
            Some(d) if game.led.is_some() && d.bump > 0.0 => Some((d.state.x, d.state.y, d.z + 30.0)),
            _ => None,
        };
        if let Some(at) = at {
            if !self.bumped {
                self.ring(game, "blow", "hit_car", at, 8.0, 1.0);
            }
        }
        self.bumped = at.is_some();
    }

    // In a shared world, an aircraft that was in the air or rolling and now lies as a wreck: the blow, for whoever is near.
    fn wrecks(&mut self, game: &Game, dt: f32) {
        let led = match &game.led {
            Some(l) => l,
            None => return,
        };
        for f in self.flew.iter_mut() {
            f.1 += dt;
        }
        // (one's own is not among the rolling ones)
        let own = match (led.convoy.mine, &game.flight) {
            (Some(m), Some(f)) if f.aboard => Some(m.id),
            _ => None,
        };
        let rolling = led.convoy.rolling.iter().filter(|r| fleetair::is_aircraft(r.kind)).map(|r| r.id);
        for id in rolling.chain(own.into_iter()) {
            match self.flew.iter().position(|f| f.0 == id) {
                Some(k) => self.flew[k].1 = 0.0,
                None => self.flew.push((id, 0.0)),
            }
        }
        self.flew.retain(|f| f.1 < FLEW);
        if self.flew.len() == 0 {
            return;
        }
        let wrecks: Vec<(u32, [f64; 3])> = game
            .world
            .fleet_aircraft()
            .filter(|r| r.1.how == WRECK && self.flew.iter().any(|f| f.0 == r.0))
            .map(|r| (r.0, [f64::from_bits(r.1.x), f64::from_bits(r.1.y), (r.1.z as f64 - 2147483648.0) / 256.0]))
            .collect();
        for (id, at) in wrecks {
            self.flew.retain(|f| f.0 != id);
            self.ring(game, "blow", "hit_car", (at[0], at[1], at[2]), CRASH_NEAR, 1.0);
        }
    }

    // The bicycle's bell, and the clatter as its rider comes off (bikes.rs).
    fn bicycle(&mut self, game: &Game) {
        let b = match &game.bikes {
            Some(b) => b,
            None => return,
        };
        let (rang, spilt) = (b.rings != self.bells, b.spills != self.spills);
        self.bells = b.rings;
        self.spills = b.spills;
        if rang {
            if let Some(s) = b.shown() {
                self.ring(game, "bell", "bell", (s.x, s.y, s.z + 35.0), 9.0, 1.0);
            }
        }
        if spilt {
            let at = (b.spill_at.0, b.spill_at.1, b.spill_at.2 + 10.0);
            self.ring(game, "bell", "clatter", at, 9.0, 1.0);
        }
    }

    // The oars of the rowing boat the player is in: one sound as each stroke begins, the harder the harder he pulls.
    fn oars(&mut self, game: &Game) {
        let d = match &game.boats {
            Some(b) => match &b.driven {
                Some(d) => *d,
                None => {
                    self.strokes = 0;
                    return;
                }
            },
            None => return,
        };
        if d.kind != ROW || d.state.strokes == self.strokes {
            return;
        }
        self.strokes = d.state.strokes;
        if d.state.engine != 0.0 {
            let at = (d.state.x, d.state.y, d.pose.z + 10.0);
            let i = self.ring(game, "oar", "oars", at, 6.0, 1.0);
            self.rings[i].inputs.push(("force", (0.6 * d.state.engine.abs()) as f32));
        }
    }

    // In a shared world, the oars of the nearest of the others' rowing boats: one sound as each of its strokes begins.
    fn others_oars(&mut self, game: &Game) {
        let boats = match &game.boats {
            Some(b) => b,
            None => return,
        };
        let mut best: Option<(f64, u32, Driven)> = None;
        for (id, d) in boats.sailing() {
            let (dx, dy) = (d.state.x - game.cam.x, d.state.y - game.cam.y);
            let far = dx * dx + dy * dy;
            if d.kind == ROW && far < OARS_FAR * OARS_FAR && best.as_ref().map_or(true, |b| far < b.0) {
                best = Some((far, id, d));
            }
        }
        let (id, d) = match best {
            Some(b) => (b.1, b.2),
            None => {
                self.rowed = (0, 0);
                return;
            }
        };
        let was = self.rowed;
        self.rowed = (id, d.state.strokes);
        if was.0 == id && was.1 != d.state.strokes && d.state.engine != 0.0 {
            let at = (d.state.x, d.state.y, d.pose.z + 10.0);
            let i = self.ring(game, "oar", "oars", at, 6.0, 1.0);
            self.rings[i].inputs.push(("force", (0.6 * d.state.engine.abs()) as f32));
        }
    }

    // One who swims: the splash of going in, and then the arms, twice in each cycle of the clip. All are step.patch with nothing but
    // its water.
    fn strokes(&mut self, game: &Game) {
        let c = &game.ch;
        let at = (c.x, c.y, game.world.water(c.x, c.y));
        if !self.swam {
            self.swam = true;
            self.since = 0.0;
            self.water_sound(game, "splash", at, 1.0);
        }
        let foot = match c.stroke() {
            Some(p) => half(p),
            None => return,
        };
        if foot == self.foot || c.limp {
            return;
        }
        self.foot = foot;
        if self.since < STEP_GAP {
            return;
        }
        self.since = 0.0;
        let force = if c.speed > 8.0 { (0.15 + c.speed / 150.0).min(0.8) } else { 0.05 };
        self.water_sound(game, "stroke", at, force);
    }

    fn water_sound(&mut self, game: &Game, preset: &'static str, at: (f64, f64, f64), force: f32) {
        let i = self.ring(game, "step", preset, at, 5.0, 1.0);
        let r = &mut self.rings[i];
        r.inputs.push(("force", force));
        r.inputs.push(("water", 1.0));
    }

    fn tread(&mut self, game: &Game, preset: &'static str, at: (f64, f64, f64), force: f32, near: f32, wades: bool) {
        let i = self.ring(game, "step", preset, at, near, 1.0);
        let r = &mut self.rings[i];
        r.inputs.push(("force", force));
        if wades {
            r.inputs.push(("water", 1.0));
        } else if r.inside == Some(true) {
            r.inputs.push(("wood", 1.0));
        } else {
            let g = ground(&game.world, at.0, at.1);
            let snow = game.skies.as_ref().map_or(0.0, |s| s.cover as f32);
            if snow > 0.05 {
                let keep = 1.0 - 0.85 * snow;
                r.inputs.push(("road", g.0 * keep));
                r.inputs.push(("sand", g.1 * keep));
                r.inputs.push(("mud", g.2 * keep));
                r.inputs.push(("snow", snow));
            } else {
                r.inputs.push(("road", g.0));
                r.inputs.push(("sand", g.1));
                r.inputs.push(("mud", g.2));
            }
        }
    }
}

// What burns is heard as long as it does: the nearest three of the houses alight and of the fires out of doors (those near each other are one),
// each a loop of sounds/blaze.patch, the fainter the farther, and dull through walls (`walls`, Hz, and the share `keeps` of the loudness)
// while they stand. `from_camera`: a point of the world as the mixer hears it.
pub fn fires<F: Fn(f64, f64, f64) -> Vec3>(game: &Game, from_camera: &F, indoors: bool, passes: f32, walls: f32, keeps: f32, out: &mut Vec<Emitter>) {
    let s = match &game.survival {
        Some(s) => s,
        None => return,
    };
    if !s.blaze.any() && s.fires.player_burn <= 0.0 {
        return;
    }
    if s.fires.player_burn > 0.0 {
        let size = (0.14 * (s.fires.player_burn / 1.5).min(1.0)) as f32;
        out.push(Emitter { key: FIRE_KEY | 0xFF_FFFE, patch: "blaze", preset: "open", at: from_camera(game.ch.x, game.ch.y, game.ch.z + 35.0), motion: Vec3::ZERO, near: 2.5, gain: 0.55, reach: 0.0, passes: passes, side: None, once: None, inputs: vec![("size", size)] });
    }
    if !s.blaze.any() {
        return;
    }
    // (where, how big from 0 to 1, a house's and whether it is still closed up, and what names the loop)
    let mut all: Vec<([f64; 3], f32, bool, bool, u32)> = Vec::new();
    for house in s.blaze.houses.iter() {
        let lot = (house.spec.lcx, house.spec.lcy);
        let (mut at, mut n, mut oldest) = ([0.0; 3], 0, 0.0f64);
        for p in s.blaze.parts.iter() {
            if let What::Room { lot_x, lot_y, .. } = p.what {
                if (lot_x, lot_y) == lot && p.alight() {
                    for k in 0..3 {
                        at[k] += p.at[k];
                    }
                    n += 1;
                    oldest = oldest.max(p.age);
                }
            }
        }
        if n > 0 {
            for k in 0..3 {
                at[k] /= n as f64;
            }
            let size = (0.25 + n as f32 / 16.0).min(1.0);
            all.push((at, size, true, oldest < BURST, named(lot.0, lot.1)));
        }
    }
    // (by the squares of a grid, so that a loop keeps its name: the middle of what burns in the square, and how hard)
    let mut groups: Vec<((f64, f64), [f64; 3], f64)> = Vec::new();
    for p in s.blaze.parts.iter() {
        if matches!(p.what, What::Room { .. }) || !p.alight() {
            continue;
        }
        let square = ((p.at[0] / GROUP).floor(), (p.at[1] / GROUP).floor());
        let v = p.vigour().max(0.01);
        let at = [p.at[0] * v, p.at[1] * v, p.at[2] * v];
        match groups.iter_mut().find(|g| g.0 == square) {
            Some(g) => {
                for k in 0..3 {
                    g.1[k] += at[k];
                }
                g.2 += v;
            }
            None => groups.push((square, at, v)),
        }
    }
    for g in groups.iter() {
        let at = [g.1[0] / g.2, g.1[1] / g.2, g.1[2] / g.2];
        all.push((at, (0.08 + g.2 as f32 * 0.12).min(0.6), false, false, named(g.0 .0, g.0 .1)));
    }
    let mut near: Vec<(f32, usize)> = all.iter().enumerate().map(|(k, f)| (from_camera(f.0[0], f.0[1], f.0[2]).length(), k)).filter(|f| f.0 < FIRE_HEARD).collect();
    near.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut scratch: Vec<Obstacle> = Vec::new();
    let head = [game.ch.x, game.ch.y, game.ch.z + 50.0];
    for &(_, k) in near.iter().take(3) {
        let (at, size, house, closed, key) = all[k];
        // (who is in the house that burns has no wall between)
        let same = house && indoors && (at[0] - game.ch.x).abs() < GROUP && (at[1] - game.ch.y).abs() < GROUP;
        let through = !same && (indoors || closed) && game.world.sight_blocked(head, [at[0], at[1], at[2].max(game.ch.z + 5.0)], &mut scratch).is_some();
        let metres = if house { 6.0 + 8.0 * size } else { 2.0 + 6.0 * size };
        out.push(Emitter { key: key, patch: "blaze", preset: if house { "house" } else { "open" }, at: from_camera(at[0], at[1], at[2]), motion: Vec3::ZERO, near: metres, gain: if through { keeps } else { 1.0 }, reach: 0.0, passes: if through { walls } else { passes }, side: None, once: None, inputs: vec![("size", size)] });
    }
}

// The key of the loop of a fire at a place.
fn named(x: f64, y: f64) -> u32 {
    FIRE_KEY | (mixed(x.floor(), y.floor(), 7750) * 16_777_215.0) as u32
}
