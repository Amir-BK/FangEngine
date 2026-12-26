// npc - people who are not players (docs/design/npcs.md): how good one is (Skill, a row of numbers for each level), how it takes to others (Nature), what it does
// with its day (Role), how levels are mixed in a group (Mix), what it carries, and what a weapon does to a person. Numbers and pure rules: who there
// is, and what they do in the world, is worldlib's survive_npcs.rs. Every number of a Skill has a name (NAMES), by which the console, the arena and
// FANG_NPC_TUNE set it, so that a balance can be tried without building again.

use crate::item::{self, ItemId};
use crate::weapon;

pub const LEVELS: usize = 4;

#[derive(Clone, Copy, PartialEq)]
pub enum Level {
    Rookie,
    Regular,
    Veteran,
    Elite,
}

pub const ALL_LEVELS: [Level; LEVELS] = [Level::Rookie, Level::Regular, Level::Veteran, Level::Elite];

impl Level {
    pub fn index(self) -> usize {
        match self {
            Level::Rookie => 0,
            Level::Regular => 1,
            Level::Veteran => 2,
            Level::Elite => 3,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Level::Rookie => "rookie",
            Level::Regular => "regular",
            Level::Veteran => "veteran",
            Level::Elite => "elite",
        }
    }

    pub fn find(word: &str) -> Option<Level> {
        for l in ALL_LEVELS {
            if l.name() == word {
                return Some(l);
            }
        }
        None
    }

    // One better, if there is one.
    pub fn up(self) -> Level {
        ALL_LEVELS[(self.index() + 1).min(LEVELS - 1)]
    }
}

// How it meets the player, and anybody else it does not belong to.
#[derive(Clone, Copy, PartialEq)]
pub enum Nature {
    Friendly, // never shoots first
    Wary,     // keeps away and warns; shoots who comes on all the same, or lays a gun on it
    Hostile,  // shoots on sight, if it thinks it can win
}

pub const NATURES: [Nature; 3] = [Nature::Friendly, Nature::Wary, Nature::Hostile];

impl Nature {
    pub fn name(self) -> &'static str {
        match self {
            Nature::Friendly => "friendly",
            Nature::Wary => "wary",
            Nature::Hostile => "hostile",
        }
    }

    pub fn find(word: &str) -> Option<Nature> {
        for n in NATURES {
            if n.name() == word {
                return Some(n);
            }
        }
        None
    }
}

// What it does with its day when nobody is after it.
#[derive(Clone, Copy, PartialEq)]
pub enum Role {
    Scavenger, // from house to house, and takes what is useful
    Builder,   // boards up a house and lives in it
    Bandit,    // with a band: its leader goes, the others keep near
    Fighter,   // only looks for somebody to fight: for the arena
}

pub const ROLES: [Role; 4] = [Role::Scavenger, Role::Builder, Role::Bandit, Role::Fighter];

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Role::Scavenger => "scavenger",
            Role::Builder => "builder",
            Role::Bandit => "bandit",
            Role::Fighter => "fighter",
        }
    }

    pub fn find(word: &str) -> Option<Role> {
        for r in ROLES {
            if r.name() == word {
                return Some(r);
            }
        }
        None
    }

    // The nature it has if nothing else is said.
    pub fn usual(self) -> Nature {
        match self {
            Role::Scavenger => Nature::Wary,
            Role::Builder => Nature::Friendly,
            Role::Bandit => Nature::Hostile,
            Role::Fighter => Nature::Hostile,
        }
    }
}

// How good one is. The senses belong to the body (whoever drives it sees no more than this); the rest is the scripted driver's (npcmind.rs, npcaim.rs).
#[derive(Clone, Copy, PartialEq)]
pub struct Skill {
    // ---- senses
    pub sight: f64,   // game units: how far it makes out somebody who stands in the open by day
    pub view: f64,    // half the angle it sees in, radians
    pub notice: f64,  // seconds until it is sure of somebody at half that distance; nearer it is quicker, farther slower
    pub hearing: f64, // times the radius of a noise
    pub memory: f64,  // seconds it goes on looking for somebody out of sight
    pub night: f64,   // the share of its sight that is left in the dark
    // ---- laying the gun
    pub reaction: f64, // seconds from being sure of a foe to the first move of the gun
    pub swing: f64,    // radians a second at most
    pub first: f64,    // radians: how far off the first lay may be
    pub settle: f64,   // seconds in which two thirds of that go
    pub steady: f64,   // radians: what stays, and wanders
    pub track: f64,    // seconds it is behind one who moves
    pub patience: f64, // the chance of a hit at which it fires, 0..1
    pub head: f64,     // the share of its lays that go for the head
    // ---- and with rounds that take time (ballistics.rs)
    pub lead: f64,    // how much of the lead that is needed it gives, 0..1
    pub range: f64,   // by what share it may misjudge a distance
    pub windage: f64, // how much of the wind it allows for, 0..1
    pub correct: f64, // how much of a miss it has seen it takes out at the next shot, 0..1
    // ---- the trigger
    pub burst: f64, // rounds one after the other from an automatic weapon
    pub pause: f64, // seconds between two bursts, or two aimed shots
    // ---- nerve
    pub courage: f64, // 0..1: how bad the odds may be and it still fights
    pub caution: f64, // 0..1: how much it uses cover, and how long it stays there
    pub press: f64,   // 0..1: whether it closes in or stays where its gun is best
    pub flank: f64,   // 0..1: whether it goes round
    pub heal: f64,    // health at which it looks after its wounds,
    pub flee: f64,    // and at which it runs
}

const NUMBERS: usize = 26;
pub const NAMES: [&str; NUMBERS] = [
    "sight", "view", "notice", "hearing", "memory", "night", "reaction", "swing", "first", "settle", "steady", "track", "patience", "head", "lead", "range", "windage", "correct", "burst", "pause", "courage", "caution", "press", "flank", "heal",
    "flee",
];

// By level, in the order of NAMES. First settings, then moved until tools/npc-arena.sh showed what docs/design/npcs.md asks for.
const TABLE: [[f64; NUMBERS]; LEVELS] = [
    // sight view notice hearing memory night | reaction swing first settle steady track patience head | lead range windage correct | burst pause | courage caution press flank heal flee
    [1700.0, 0.90, 1.10, 0.8, 8.0, 0.38, 0.75, 2.2, 0.140, 0.90, 0.030, 0.28, 0.15, 0.00, 0.20, 0.35, 0.00, 0.15, 6.0, 0.90, 0.40, 0.20, 0.50, 0.00, 25.0, 35.0],
    [2300.0, 1.05, 0.70, 1.0, 14.0, 0.44, 0.45, 3.2, 0.080, 0.60, 0.016, 0.18, 0.28, 0.04, 0.65, 0.20, 0.30, 0.35, 4.0, 0.55, 0.55, 0.45, 0.50, 0.20, 40.0, 25.0],
    [3000.0, 1.20, 0.40, 1.3, 22.0, 0.50, 0.28, 4.5, 0.045, 0.40, 0.008, 0.10, 0.42, 0.12, 0.80, 0.10, 0.65, 0.55, 4.0, 0.50, 0.70, 0.70, 0.55, 0.50, 55.0, 18.0],
    [3800.0, 1.30, 0.22, 1.6, 35.0, 0.58, 0.18, 6.0, 0.025, 0.25, 0.004, 0.05, 0.52, 0.25, 0.95, 0.05, 0.90, 0.75, 4.0, 0.45, 0.80, 0.85, 0.60, 0.80, 65.0, 12.0],
];

impl Skill {
    pub fn of(level: Level) -> Skill {
        let mut s = Skill { sight: 0.0, view: 0.0, notice: 0.0, hearing: 0.0, memory: 0.0, night: 0.0, reaction: 0.0, swing: 0.0, first: 0.0, settle: 0.0, steady: 0.0, track: 0.0, patience: 0.0, head: 0.0, lead: 0.0, range: 0.0, windage: 0.0, correct: 0.0, burst: 0.0, pause: 0.0, courage: 0.0, caution: 0.0, press: 0.0, flank: 0.0, heal: 0.0, flee: 0.0 };
        for k in 0..NUMBERS {
            *s.number(k) = TABLE[level.index()][k];
        }
        s
    }

    // Number `k` of NAMES.
    fn number(&mut self, k: usize) -> &mut f64 {
        match k {
            0 => &mut self.sight,
            1 => &mut self.view,
            2 => &mut self.notice,
            3 => &mut self.hearing,
            4 => &mut self.memory,
            5 => &mut self.night,
            6 => &mut self.reaction,
            7 => &mut self.swing,
            8 => &mut self.first,
            9 => &mut self.settle,
            10 => &mut self.steady,
            11 => &mut self.track,
            12 => &mut self.patience,
            13 => &mut self.head,
            14 => &mut self.lead,
            15 => &mut self.range,
            16 => &mut self.windage,
            17 => &mut self.correct,
            18 => &mut self.burst,
            19 => &mut self.pause,
            20 => &mut self.courage,
            21 => &mut self.caution,
            22 => &mut self.press,
            23 => &mut self.flank,
            24 => &mut self.heal,
            _ => &mut self.flee,
        }
    }

    // By its name. False: there is no such number, or this is no value for one.
    pub fn set(&mut self, name: &str, value: f64) -> bool {
        if !value.is_finite() || value < 0.0 {
            return false;
        }
        for k in 0..NUMBERS {
            if NAMES[k] == name {
                *self.number(k) = value;
                return true;
            }
        }
        false
    }

    pub fn get(&self, name: &str) -> Option<f64> {
        let mut s = *self;
        for k in 0..NUMBERS {
            if NAMES[k] == name {
                return Some(*s.number(k));
            }
        }
        None
    }
}

// The four levels as they are now: from the table, and what has been set since.
#[derive(Clone, Copy)]
pub struct Skills {
    pub of: [Skill; LEVELS],
}

impl Skills {
    pub fn new() -> Skills {
        Skills { of: [Skill::of(Level::Rookie), Skill::of(Level::Regular), Skill::of(Level::Veteran), Skill::of(Level::Elite)] }
    }

    // "veteran reaction 0.3", or "all sight 2000"; several with commas between. The answer is what was not understood.
    pub fn tune(&mut self, text: &str) -> Vec<String> {
        let mut wrong: Vec<String> = Vec::new();
        for part in text.split(',') {
            // (with colons instead of spaces too: an argument on the way to WSL cannot hold a space)
            let spaced = part.replace(':', " ");
            let words: Vec<&str> = spaced.split_whitespace().collect();
            if words.len() == 0 {
                continue;
            }
            let mut good = false;
            if words.len() == 3 {
                if let Ok(value) = words[2].parse::<f64>() {
                    for l in ALL_LEVELS {
                        if words[0] == "all" || words[0] == l.name() {
                            good = self.of[l.index()].set(words[1], value);
                        }
                    }
                }
            }
            if !good {
                wrong.push(part.trim().to_string());
            }
        }
        wrong
    }
}

// How many of each level there are in a group, as shares (they need not come to 1).
#[derive(Clone, Copy, PartialEq)]
pub struct Mix {
    pub shares: [f64; LEVELS],
}

impl Mix {
    pub fn only(level: Level) -> Mix {
        let mut shares = [0.0; LEVELS];
        shares[level.index()] = 1.0;
        Mix { shares: shares }
    }

    // Whom one meets after so many nights lived through: mostly rookies at first, and from the first week on hardly any.
    pub fn after(nights: u32) -> Mix {
        let t = (nights as f64 / 7.0).min(1.0);
        Mix { shares: [0.60 - 0.50 * t, 0.32 + 0.08 * t, 0.07 + 0.28 * t, 0.01 + 0.14 * t] }
    }

    // `roll` in 0..1 draws one.
    pub fn draw(&self, roll: f64) -> Level {
        let mut all = 0.0;
        for k in 0..LEVELS {
            all += self.shares[k].max(0.0);
        }
        let mut left = roll * all;
        for k in 0..LEVELS {
            left -= self.shares[k].max(0.0);
            if left < 0.0 {
                return ALL_LEVELS[k];
            }
        }
        for k in 0..LEVELS {
            if self.shares[LEVELS - 1 - k] > 0.0 {
                return ALL_LEVELS[LEVELS - 1 - k];
            }
        }
        Level::Regular
    }

    // "regular", or shares by level: "rookie:3,elite:1".
    pub fn parse(text: &str) -> Option<Mix> {
        if let Some(l) = Level::find(text) {
            return Some(Mix::only(l));
        }
        let mut shares = [0.0; LEVELS];
        for part in text.split(',') {
            let words: Vec<&str> = part.split(':').collect();
            if words.len() != 2 {
                return None;
            }
            let l = Level::find(words[0].trim())?;
            let n = words[1].trim().parse::<f64>().ok()?;
            if !n.is_finite() || n < 0.0 {
                return None;
            }
            shares[l.index()] = n;
        }
        if shares[0] + shares[1] + shares[2] + shares[3] > 0.0 { Some(Mix { shares: shares }) } else { None }
    }
}

// ---- what a weapon does to a person --------------------------------------------------------------------------------------------------

// The damage of weapons is made for zombies (a walker has 2.1); a person has 100 health. `flesh` (Mode::flesh) is what one point of it takes from a person. The
// same for everybody: the player, an NPC, and one day two players.
pub fn harm(damage: f64, head: bool, flesh: f64) -> f64 {
    damage * flesh * if head { weapon::HEADSHOT_MULT } else { 1.0 }
}

pub const BLEEDS_FROM: f64 = 12.0; // a wound that takes this much bleeds

// How high a person is to hit, as a share of one who stands (weapon::Target's scale): sneaking `crouch` 0..1, lying `low` 0..1.
pub fn stature(crouch: f64, low: f64) -> f64 {
    let up = 1.0 - 0.28 * crouch.max(0.0).min(1.0);
    up + (0.3 - up) * low.max(0.0).min(1.0)
}

pub const GIRTH: f64 = 13.0; // half the width of one, for rounds and blows (Character's BODY_RADIUS is 12)

// ---- what it carries ----------------------------------------------------------------------------------------------------------------------

// What one of this role and level sets out with, `rolls` in 0..1: a weapon, rounds for it, and what one needs.
pub fn kit(role: Role, level: Level, newer: bool, rolls: [f64; 3]) -> Vec<(ItemId, u16)> {
    let armed = match role {
        Role::Scavenger => [0.35, 0.60, 0.85, 1.0][level.index()],
        Role::Builder => [0.25, 0.50, 0.80, 1.0][level.index()],
        Role::Bandit => [0.70, 1.0, 1.0, 1.0][level.index()],
        Role::Fighter => 1.0,
    };
    let mut out: Vec<(ItemId, u16)> = Vec::new();
    if rolls[0] < armed {
        let guns: &[ItemId] = match level {
            Level::Rookie => &[item::PISTOL, item::PISTOL, item::SHOTGUN],
            Level::Regular => &[item::PISTOL, item::SHOTGUN, item::SMG, item::RIFLE],
            Level::Veteran => &[item::SMG, item::MOSIN, item::AK, item::CARBINE],
            Level::Elite => &[item::RIFLE, item::MOSIN, item::AK, item::CARBINE],
        };
        let mut gun = guns[((rolls[1] * guns.len() as f64) as usize).min(guns.len() - 1)];
        if !newer && (gun == item::AK || gun == item::CARBINE) {
            gun = item::RIFLE; // (Survival::arms: without it the newer weapons are not in the world)
        }
        let d = weapon::def(item::def(gun).weapon);
        out.push((gun, 1));
        out.push((d.ammo, d.magazine * (2 + level.index() as u16)));
    }
    let blades: [ItemId; 3] = [item::BAT, item::KNIFE, item::HATCHET];
    out.push((blades[((rolls[2] * 3.0) as usize).min(2)], 1));
    out.push((item::BANDAGE, 1 + level.index() as u16 / 2));
    if role == Role::Builder {
        out.push((item::WOOD, 12));
        out.push((item::NAILS, 24));
    }
    out
}

// ---- groups ---------------------------------------------------------------------------------------------------------------------------------------

// How many come in a raid after so many nights lived through: two at first, four or five from the sixth night on.
pub fn raiders(nights: u32, roll: f64) -> usize {
    2 + (nights as usize / 3).min(2) + if nights > 0 && roll < 0.4 { 1 } else { 0 }
}

// The level of number `k` of a group of `count` then, drawn by `roll`. Those of a band get better a third as fast as one who is alone: several guns at once
// are what kills (docs/design/npcs.md, "What they are worth"). Whoever leads one is better by one, but for the very first ones.
pub fn of_group(nights: u32, k: usize, count: usize, roll: f64) -> Level {
    if count < 2 {
        return Mix::after(nights).draw(roll);
    }
    let drawn = Mix::after(nights / 3).draw(roll);
    if k == 0 && nights > 0 { drawn.up() } else { drawn }
}

// What one wears in place of the jacket, the cargo pants and the daypack everybody has, and something on its head.
pub fn clothes(role: Role, rolls: [f64; 3]) -> Vec<ItemId> {
    let mut out: Vec<ItemId> = Vec::new();
    if role != Role::Bandit && rolls[0] < 0.40 {
        out.push(item::HOODIE);
    }
    if role != Role::Bandit && rolls[1] < 0.45 {
        out.push(item::JEANS);
    }
    // half of all go with a bare head, but no bandit does
    let hats: [ItemId; 3] = [item::CAP, item::BEANIE, item::BOONIE];
    if role == Role::Bandit {
        out.push(hats[((rolls[2] * 2.0) as usize).min(1)]);
    } else if rolls[2] < 0.5 {
        out.push(hats[((rolls[2] * 6.0) as usize).min(2)]);
    }
    out
}

pub const GIVEN: [&str; 24] = [
    "Anton", "Vera", "Pavel", "Lida", "Gleb", "Nina", "Yuri", "Sonya", "Maks", "Olga", "Taras", "Irina", "Boris", "Dasha", "Fedor", "Katya", "Lev", "Marta", "Oleg", "Rita", "Stas", "Zoya", "Ilya", "Tanya",
];
