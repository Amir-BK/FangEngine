// squad - Squad (docs/design/squad.md): the numbers of a fight in turns. Who the four are and who guards the place, what everything costs, how likely a shot is to hit, and
// what they say. Pure rules: the ground, the turns and the pictures are worldlib's squad*.rs and worldvk's squaddraw.rs.

use crate::fit;
use crate::item::{self, ItemId};
use crate::weapon;

pub const METRE: f64 = 33.33; // game units

// ---- what things cost, in action points (AP)
pub const LOW: i32 = 2; // to crouch down or stand up
pub const AIM: i32 = 2; // one step of aiming,
pub const AIMS: i32 = 3; // and so many at most
pub const BURST: i32 = 5; // three rounds instead of one
pub const ROUNDS: u8 = 3;
pub const RELOAD: i32 = 6;
pub const BANDAGE: i32 = 8;
pub const THROW: i32 = 9;
pub const FREE: i32 = 6; // to cut somebody loose
pub const LOW_PACE: f64 = 1.5; // a metre crouched costs so much more
pub const BLOOD: f64 = 4.0; // health that an open wound takes in a turn
pub const MENDS: f64 = 32.0; // and what a bandage gives back, times the hands that lay it on

pub const SEES: f64 = 55.0; // metres: somebody who stands is seen from there,
pub const SEES_LOW: f64 = 30.0; // and who crouches
pub const HEARS: f64 = 70.0; // a shot,
pub const HEARS_MUFFLED: f64 = 18.0; // and one through a suppressor
pub const THROWS: f64 = 24.0;
pub const CLOSE: f64 = 1.6; // metres: near enough for a bandage or a rope
pub const QUIET: u32 = 2; // rounds without anybody in sight until one walks freely again

pub fn cost(w: u8) -> i32 {
    match w {
        weapon::PISTOL => 6,
        weapon::REVOLVER | weapon::SMG => 7,
        weapon::SHOTGUN | weapon::AK | weapon::CARBINE | weapon::GARAND => 8,
        weapon::MOSIN | weapon::RIFLE => 10,
        _ => 9,
    }
}

pub fn bursts(w: u8) -> bool {
    w == weapon::SMG || w == weapon::AK || w == weapon::CARBINE
}

// Metres at which it is worth about half of what it is worth close by.
pub fn good_to(w: u8) -> f64 {
    match w {
        weapon::PISTOL | weapon::REVOLVER => 24.0,
        weapon::SMG => 26.0,
        weapon::SHOTGUN => 15.0,
        weapon::AK => 40.0,
        weapon::CARBINE => 46.0,
        weapon::MOSIN | weapon::RIFLE => 90.0,
        _ => 30.0,
    }
}

// The price of a shot, a burst or an aimed one.
pub fn shot(w: u8, aims: i32, burst: bool) -> i32 {
    cost(w) + AIM * aims.max(0).min(AIMS) + if burst { BURST } else { 0 }
}

// The price of a walk of so many metres.
pub fn walk(metres: f64, low: bool) -> i32 {
    ((metres * if low { LOW_PACE } else { 1.0 }).max(0.0).min(9000.0) - 0.05).ceil().max(0.0) as i32
}

// What is fitted to a gun, by its places (fit.rs).
pub type Parts = [Option<ItemId>; fit::SLOTS];

pub fn muffled(on: &Parts) -> bool {
    on[fit::MUZZLE] == Some(item::SUPPRESSOR) || on[fit::MUZZLE] == Some(item::MUFFLER)
}

// What its sight adds to a shot at so many metres: a scope helps far off and hinders close by, a red dot helps everywhere a little.
pub fn sight(on: &Parts, metres: f64) -> f64 {
    match on[fit::SIGHT] {
        Some(item::SCOPE) if metres < 8.0 => -0.06,
        Some(item::SCOPE) => 0.14 * ((metres - 8.0) / 12.0).min(1.0),
        Some(item::RED_DOT) => 0.07,
        _ => 0.0,
    }
}

// How likely the `nth` round (0, 1, 2) meets who stands there. `skill` 0..1, `on`: what is fitted, `exposed`: the share of the target that nothing hides, 0..1.
pub fn chance(skill: f64, w: u8, on: &Parts, metres: f64, aims: i32, low: bool, exposed: f64, nth: u8) -> f64 {
    if exposed <= 0.0 {
        return 0.0;
    }
    let far = metres / good_to(w);
    let steady = aims.max(0).min(AIMS) as f64 * if weapon::def(w).magazine <= 5 { 0.12 } else { 0.08 } + if low { 0.05 } else { 0.0 };
    let base = (skill + steady + sight(on, metres)) / (1.0 + 0.8 * far * far);
    let kick = if on[fit::RAIL].is_some() { 0.06 } else { 0.11 };
    (base * (0.25 + 0.75 * exposed.min(1.0)) - kick * nth as f64).max(0.02).min(0.95)
}

// Whoever has points left may act when somebody of the others comes into sight: how likely.
pub fn interrupts(mine: i32, theirs: i32) -> f64 {
    (0.62 + (mine - theirs) as f64 * 0.012).max(0.15).min(0.95)
}

// ---- who they are

#[derive(Clone, Copy)]
pub struct Fighter {
    pub name: &'static str,
    pub trade: &'static str,
    pub aim: f64,     // 0..1
    pub agility: i32, // 0..100
    pub medic: f64,   // 0..1
    pub health: f64,
    pub gun: Option<ItemId>,
    pub rounds: (ItemId, u16), // beside those in the gun
    pub grenades: u8,
    pub bandages: u8,
}

impl Fighter {
    pub fn points(&self) -> i32 {
        15 + self.agility / 9
    }
}

pub const BRICK: usize = 0;
pub const MAGPIE: usize = 1;
pub const DEACON: usize = 2;
pub const STITCH: usize = 3;
pub const CAPTIVE: usize = 4;

pub const SQUAD: [Fighter; 5] = [
    Fighter { name: "Brick", trade: "Demolition", aim: 0.66, agility: 58, medic: 0.2, health: 100.0, gun: Some(item::AK), rounds: (item::AMMO_762, 60), grenades: 3, bandages: 1 },
    Fighter { name: "Magpie", trade: "Scout", aim: 0.70, agility: 92, medic: 0.3, health: 80.0, gun: Some(item::SMG), rounds: (item::AMMO_9, 90), grenades: 1, bandages: 1 },
    Fighter { name: "Deacon", trade: "Marksman", aim: 0.88, agility: 62, medic: 0.3, health: 85.0, gun: Some(item::MOSIN), rounds: (item::AMMO_308, 25), grenades: 0, bandages: 1 },
    Fighter { name: "Stitch", trade: "Medic", aim: 0.68, agility: 74, medic: 1.0, health: 85.0, gun: Some(item::CARBINE), rounds: (item::AMMO_556, 60), grenades: 1, bandages: 5 },
    Fighter { name: "Linnet", trade: "Radio engineer", aim: 0.2, agility: 60, medic: 0.4, health: 60.0, gun: None, rounds: (item::BANDAGE, 0), grenades: 0, bandages: 0 },
];

// Those who hold the base.
pub const GUARD: usize = 0;
pub const RAIDER: usize = 1;
pub const GUNNER: usize = 2;
pub const SHARP: usize = 3;
pub const MAJOR: usize = 4;

pub const FOES: [Fighter; 5] = [
    Fighter { name: "Guard", trade: "", aim: 0.40, agility: 48, medic: 0.0, health: 62.0, gun: Some(item::PISTOL), rounds: (item::AMMO_9, 24), grenades: 0, bandages: 0 },
    Fighter { name: "Raider", trade: "", aim: 0.41, agility: 62, medic: 0.0, health: 68.0, gun: Some(item::SMG), rounds: (item::AMMO_9, 60), grenades: 0, bandages: 0 },
    Fighter { name: "Gunner", trade: "", aim: 0.45, agility: 50, medic: 0.0, health: 75.0, gun: Some(item::AK), rounds: (item::AMMO_762, 60), grenades: 1, bandages: 0 },
    Fighter { name: "Sharpshooter", trade: "", aim: 0.55, agility: 45, medic: 0.0, health: 60.0, gun: Some(item::MOSIN), rounds: (item::AMMO_308, 15), grenades: 0, bandages: 0 },
    Fighter { name: "Major Krol", trade: "", aim: 0.66, agility: 66, medic: 0.0, health: 100.0, gun: Some(item::AK), rounds: (item::AMMO_762, 90), grenades: 1, bandages: 0 },
];

// ---- what they say

#[derive(Clone, Copy, PartialEq)]
pub enum Say {
    Picked,
    Goes,
    Contact,
    Kills,
    Misses,
    Hurt,
    Mended,
    Dry,    // the magazine is empty
    Tired,  // no points left for it
    Loss,   // one of them is dead
    Freed,
    Home,
}

pub fn says(who: usize, what: Say, dice: u32) -> &'static str {
    let ways: [&'static str; 3] = match (who, what) {
        (BRICK, Say::Picked) => ["Yeah.", "What needs knocking down?", "I'm listening."],
        (BRICK, Say::Goes) => ["Going.", "Walking.", "Fine."],
        (BRICK, Say::Contact) => ["There's one.", "Company.", "I see somebody I don't like."],
        (BRICK, Say::Kills) => ["Down.", "That's him sorted.", "Next."],
        (BRICK, Say::Misses) => ["Hold still, will you.", "The wall had it coming.", "Hm."],
        (BRICK, Say::Hurt) => ["Ow. Rude.", "I felt that one.", "That was my good shirt."],
        (BRICK, Say::Mended) => ["Ta.", "Good as old.", "It barely tickled."],
        (BRICK, Say::Loss) => ["No. No, no.", "They'll pay for that.", "Get up. Come on, get up."],
        (BRICK, Say::Home) => ["Who's buying?", "Told you. Easy.", "My ears are still ringing."],
        (MAGPIE, Say::Picked) => ["Me? Good choice.", "Say the word.", "Ooh, what are we taking?"],
        (MAGPIE, Say::Goes) => ["Already gone.", "Watch this.", "On tiptoe."],
        (MAGPIE, Say::Contact) => ["Eyes on one. Ugly hat.", "Peekaboo.", "Somebody's awake."],
        (MAGPIE, Say::Kills) => ["Dibs on his watch.", "And he's done.", "Did you see that? Tell me you saw that."],
        (MAGPIE, Say::Misses) => ["The sights are off. I swear.", "Warning shot!", "Oh, come on."],
        (MAGPIE, Say::Hurt) => ["Hey! I need that arm!", "Ow, ow, ow.", "That's coming out of my share?"],
        (MAGPIE, Say::Mended) => ["You're an angel.", "Will it scar? Say yes.", "Much better."],
        (MAGPIE, Say::Loss) => ["That isn't funny. Get up.", "Oh no.", "We're not leaving them here."],
        (MAGPIE, Say::Home) => ["I may have borrowed a few things.", "Again! Again!", "Nobody count my pockets."],
        (DEACON, Say::Picked) => ["I am here.", "Speak.", "Patience, then thunder."],
        (DEACON, Say::Goes) => ["In good time.", "I walk.", "As you ask."],
        (DEACON, Say::Contact) => ["A lost one, straight ahead.", "I have him.", "He has not seen us."],
        (DEACON, Say::Kills) => ["Rest now.", "It is finished.", "One less to worry about."],
        (DEACON, Say::Misses) => ["The wind had an opinion.", "I was hasty.", "Forgive me."],
        (DEACON, Say::Hurt) => ["I have had worse sermons.", "A sting. No more.", "Careful, friends. They can aim."],
        (DEACON, Say::Mended) => ["Bless your hands.", "I am in your debt.", "That will hold."],
        (DEACON, Say::Loss) => ["Go gently.", "I will say the words later.", "We finish this for them."],
        (DEACON, Say::Home) => ["Everyone who could come home has.", "Quiet. At last.", "Let us not do this on a Sunday."],
        (STITCH, Say::Picked) => ["Who's bleeding?", "Ready.", "Make it quick."],
        (STITCH, Say::Goes) => ["Moving.", "On my way.", "Keep your heads down."],
        (STITCH, Say::Contact) => ["Contact. One of theirs.", "Patient ahead.", "I count one."],
        (STITCH, Say::Kills) => ["Time of death: now.", "I can't help him.", "He should have stayed in bed."],
        (STITCH, Say::Misses) => ["Missed. Noted.", "I'm better with a needle.", "Damn."],
        (STITCH, Say::Hurt) => ["I'm hit. I'll do it myself.", "Not the hands!", "Through and through. Fine."],
        (STITCH, Say::Mended) => ["Textbook.", "I do nice work.", "Don't pull on it."],
        (STITCH, Say::Loss) => ["There's nothing I can do.", "No pulse.", "We lost one."],
        (STITCH, Say::Home) => ["Everybody sit down and take your shirts off.", "I'm billing for this.", "Next time, bring more bandages."],
        (CAPTIVE, Say::Picked) => ["Which way?", "I'm right behind you.", "Please say we're leaving."],
        (CAPTIVE, Say::Goes) => ["Going, going.", "My legs are asleep.", "All right."],
        (CAPTIVE, Say::Hurt) => ["I'm a radio engineer!", "Aah!", "They shot me!"],
        (CAPTIVE, Say::Freed) => ["You took your time. Thank you.", "Is that... are you here for me?", "My glasses are somewhere. Never mind. Go!"],
        (CAPTIVE, Say::Loss) => ["Oh, God.", "Because of me...", "Don't stop. Please."],
        (_, Say::Freed) => ["You're coming with us.", "Easy. We've got you.", "On your feet. Time to go."],
        (_, Say::Dry) => ["Empty!", "I have to load.", "Click. Lovely."],
        (_, Say::Tired) => ["I can't, not this turn.", "Give me a moment.", "Too much at once."],
        _ => ["All right.", "Yes.", "Here."],
    };
    ways[(dice % 3) as usize]
}

// Those who hold the base, when they see somebody, and when they are left alone again.
pub fn shouts(alarm: bool, dice: u32) -> &'static str {
    let ways = if alarm { ["Intruders!", "Over there! Shoot!", "Wake up, all of you!", "Who the hell are they?"] } else { ["Where did they go?", "Find them!", "Did you hear that?", "Over by the wall, I think."] };
    ways[(dice % 4) as usize]
}
