// mode - the ways to play survival, chosen when a game or a server is started (docs/design/modes.md). Arcade: somebody is sent after the player all the
// time, and there is much to win by it. Hardcore: slow and quiet. The zombies live where they live and come only for what they see and hear;
// nobody is sent, nothing falls from the sky, and nothing is made easier. What each has is told here and nowhere else.

#[derive(Clone, Copy, PartialEq)]
pub struct Mode {
    pub number: u8,         // what a server tells its players; a number once given stays
    pub key: &'static str,  // in a settings file, and what a server is started with
    pub name: &'static str, // on the screen
    pub hunts: bool,   // somebody is sent after the player: bands, hordes and brutes, the night's pack, the one that follows, the one in an empty house
    pub crates: bool,  // supply crates
    pub beacon: bool,  // the radio tower's switch works: full power calls the whole night's pack there, and who holds out gets an answer and its crate (survive_signal.rs)
    pub rewards: bool, // kills give breath and health back, and rounds for a row of them; the screen counts them
    pub mercy: bool,   // softer bites at the start and when nearly dead, and a gun, a bat and bandages for the life after a death
    pub guides: bool,  // the screen says where the nearest door, car and crowd are
    pub ballistics: bool, // bullets take time, drop and drift (ballistics.rs); a player may choose otherwise
    pub fast: bool,    // zombies are faster than ZombieGame's, and more of them are ferals (foe.rs)
    pub sway: f64,     // how much a gun wanders in the hands (survive_steady.rs), times ballistics::sway's
    pub appetite: f64, // how fast food and water run down, beside ZombieGame's (needs.rs): at 1 water lasts half a day, at a half a whole one
    pub voxel_build: bool, // Voxel Build Mode: the player can build with cubes (building.rs); the switch FANG_VOXEL_BUILD=0 or 1 says otherwise
    pub strangers: f64, // how many people live on the island (survive_npccome.rs), 1: as designed; with FANG_NPCS
    pub company: f64,  // seconds without anybody near the player until somebody comes by; 0: never
    pub raids: bool,   // bands of bandits are sent after the player
    pub flesh: f64,    // the health that one point of a weapon's damage takes from a person (npc.rs: harm)
    pub markers: bool, // the map's markers stand in the world too (worldvk's markdraw.rs); a player may choose otherwise
    pub blueprint_build: bool, // and with world blueprints (structure.rs); the switch FANG_BLUEPRINT_BUILD=0 or 1 says otherwise
    pub round: bool,  // a round of last one standing (royale.rs): no building, whatever a switch or a setting says, and nothing is kept
    pub leans: bool,  // Q and E lean out to the sides (worldlib's survive_peek.rs)
    pub residents: f64, // of the zombies that live in a place, how many do: 1 all, 0 none. (In a round those of the whole island are up from the start)
    pub gunfire: f64, // how much farther a shot is heard by them than senses::NOISE_SHOT says
    pub explosives: f64, // how many grenades, charges and gas bottles lie about, 1: as designed (blast.rs)
    pub pipe_bombs: bool, // the player can make them
    pub tanks: bool,  // a car that burns goes up after a while
    pub arc: bool,    // while G is held the picture shows where the thing will go
    pub spreads: bool, // fire goes from thing to thing (blaze.rs)
    pub sieges: bool, // a crowd that comes for somebody in a house gathers, tries the doors and assaults in waves (siege.rs)
    pub decay: u8, // how far the buildings have gone down, from 0 (kept) to 100 (left for years): worldlib's upkeep.rs. Only the picture; FANG_DECAY says otherwise
}

pub const ARCADE: Mode = Mode { number: 0, key: "arcade", name: "Survival Arcade", hunts: true, crates: true, beacon: true, rewards: true, mercy: true, guides: true, ballistics: false, fast: true, sway: 0.6, appetite: 1.0, voxel_build: true, strangers: 1.0, company: 240.0, raids: true, flesh: 18.0, markers: true, blueprint_build: true, round: false, leans: false, residents: 1.0, gunfire: 1.0, explosives: 1.0, pipe_bombs: true, tanks: true, arc: true, spreads: true, sieges: true, decay: 100 };
pub const HARDCORE: Mode = Mode { number: 1, key: "hardcore", name: "Hardcore Survival", hunts: false, crates: false, beacon: false, rewards: false, mercy: false, guides: false, ballistics: true, fast: false, sway: 1.0, appetite: 0.5, voxel_build: false, strangers: 0.6, company: 0.0, raids: false, flesh: 26.0, markers: true, blueprint_build: true, round: false, leans: false, residents: 1.0, gunfire: 1.0, explosives: 0.5, pipe_bombs: false, tanks: false, arc: false, spreads: true, sieges: false, decay: 100 };
// Battle Royale, alone against bots: arcade's numbers for the body and the guns, and nothing else is sent. Food and water do not run down (appetite 0).
// Not in ALL: a server looks its `--mode` up there, and cannot play this one yet.
// The people of its island left not long ago, so its buildings are less far gone than those of the others.
pub const ROYALE: Mode = Mode { number: 2, key: "royale", name: "Battle Royale", hunts: false, crates: false, beacon: false, rewards: false, mercy: false, guides: false, ballistics: false, fast: true, sway: 0.6, appetite: 0.0, voxel_build: false, strangers: 0.0, company: 0.0, raids: false, flesh: 18.0, markers: true, blueprint_build: false, round: true, leans: true, residents: 0.0, gunfire: 1.0, explosives: 1.0, pipe_bombs: false, tanks: true, arc: true, spreads: false, sieges: false, decay: 60 };

// The same with the dead still about: they live all over the island (by ZombieGame's numbers: Survival::foes_everywhere), a shot brings those within 85 m of it, and they beat down doors and climb through
// windows as anywhere. Nobody is sent after anybody.
pub const ZOMBIE_ROYALE: Mode = Mode { number: 3, key: "zombie-royale", name: "Zombie Royale", hunts: false, crates: false, beacon: false, rewards: false, mercy: false, guides: false, ballistics: false, fast: true, sway: 0.6, appetite: 0.0, voxel_build: false, strangers: 0.0, company: 0.0, raids: false, flesh: 18.0, markers: true, blueprint_build: false, round: true, leans: true, residents: 0.5, gunfire: 3.0, explosives: 1.0, pipe_bombs: false, tanks: true, arc: true, spreads: false, sieges: false, decay: 100 };

// Onslaught (rush.rs): the same body, guns, blasts, fires and houses that break; nobody lives there and nobody is sent by the rules of survival, since the horde is another
// (worldlib's onslaught.rs). Nothing is built, kept, eaten or drunk. Not in ALL: no server plays it.
pub const ONSLAUGHT: Mode = Mode { number: 4, key: "onslaught", name: "Onslaught", leans: false, residents: 0.0, tanks: true, arc: false, spreads: true, markers: false, decay: 60, sway: 0.0, ..ROYALE };

// Airlift (airlift.rs): supplies between the colonies by helicopter. Nobody is met on foot. Also only started by itself.
pub const AIRLIFT: Mode = Mode { number: 5, key: "airlift", name: "Airlift", leans: false, residents: 0.0, tanks: true, arc: false, spreads: true, markers: false, decay: 60, sway: 0.0, ..ROYALE };

// Squad (squad.rs): four hired hands against a garrison, in turns. The dead are elsewhere.
pub const SQUAD: Mode = Mode { number: 6, key: "squad", name: "Squad", residents: 0.0, tanks: true, arc: false, spreads: true, markers: false, decay: 80, sway: 0.0, ..ROYALE };

// Where the number stands in the options that a server tells (wire's Here and Welcome): bits 1 to 3. Bit 0 says that a password is asked for.
pub fn to_options(m: Mode) -> u16 {
    ((m.number & 7) as u16) << 1
}

pub fn from_options(options: u16) -> Option<Mode> {
    numbered(((options >> 1) & 7) as u8)
}

pub const ALL: [Mode; 2] = [ARCADE, HARDCORE];

impl Mode {
    // The same with Voxel Build Mode on or off, if somebody asked for that (`asked`: what the switch says).
    pub fn with_voxel_build(self, asked: Option<bool>) -> Mode {
        let mut m = self;
        m.voxel_build = !self.round && asked.unwrap_or(self.voxel_build);
        m
    }

    // Does what the player builds stay (keep.rs)?
    pub fn builds(self) -> bool {
        self.voxel_build || self.blueprint_build
    }

    // The same of building with blueprints.
    pub fn with_blueprint_build(self, asked: Option<bool>) -> Mode {
        let mut m = self;
        m.blueprint_build = !self.round && asked.unwrap_or(self.blueprint_build);
        m
    }
}

// The mode with this key or this number; None for one that this program does not know.
pub fn find(key: &str) -> Option<Mode> {
    for m in ALL {
        if m.key == key {
            return Some(m);
        }
    }
    None
}

pub fn numbered(number: u8) -> Option<Mode> {
    for m in ALL {
        if m.number == number {
            return Some(m);
        }
    }
    None
}
