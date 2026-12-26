// survive_npccome - who comes and goes of the NPCs (docs/design/npcs.md, "In the game"): the strangers that live on the island, the bands of bandits that are sent
// after the player where the mode has it so, and the console's `npc`. Owner: the NPC slice.

use fang::math::{cos, sin};
use fang::rng::Rng;
use survival::npc::{Level, Mix, Nature, Role, GIVEN};

use crate::fingerprint::Mix as Print;
use crate::survive::{Step, Survival};
use crate::survive_npcs::{Newcomer, Npc};
use crate::world::World;

pub struct Comings {
    pub on: bool, // strangers and raids come by themselves (Npcs::on alone: only whom somebody puts there)
    asked: Vec<Newcomer>, // by the console, to be placed at the next step before the player
    rng: Rng,
}

impl Comings {
    pub fn new(seed: u32) -> Comings {
        Comings { on: true, asked: Vec::new(), rng: Rng::new(seed | 1) }
    }

    pub(crate) fn mix(&self, m: &mut Print) {
        m.word(self.rng.state as u64);
    }
}

pub const SHAPES: &str = "npc scavenger|builder|bandit|fighter [LEVEL] [NATURE] [COUNT]; npc list, clear, tune LEVEL NAME VALUE";

impl Survival {
    // Once a frame.
    pub(crate) fn npcs_come(&mut self, s: &Step, world: &World) {
        let asked = std::mem::replace(&mut self.npcs.comes.asked, Vec::new());
        let ahead = [-(sin(self.gaze) as f64), -(cos(self.gaze) as f64)];
        for k in 0..asked.len() {
            let mut c = asked[k];
            // a few steps before the player, side by side
            let out = 60.0 * (k as f64 - (asked.len() as f64 - 1.0) * 0.5);
            let far = if c.nature == Nature::Hostile { 900.0 } else { 220.0 };
            c.at = [self.player.x + ahead[0] * far - ahead[1] * out, self.player.y + ahead[1] * far + ahead[0] * out, self.player.z];
            c.yaw = self.gaze + 3.1415927;
            self.npc_spawn(world, c);
        }
        let _ = s;
    }

    // `npc ...` of the console.
    pub(crate) fn npc_command(&mut self, arg: &str) -> String {
        if !self.npcs.on {
            return "no NPCs in this game (FANG_NPCS=1)".to_string();
        }
        let words: Vec<&str> = arg.split_whitespace().collect();
        if words.len() == 0 {
            return SHAPES.to_string();
        }
        if words[0] == "clear" {
            self.npcs.list.clear();
            return "all gone".to_string();
        }
        if words[0] == "list" {
            return self.npc_list();
        }
        if words[0] == "tune" {
            let wrong = self.npcs.skills.tune(&words[1..].join(" "));
            return if wrong.len() == 0 && words.len() > 1 { "from the next one on".to_string() } else { "npc tune LEVEL NAME VALUE".to_string() };
        }
        let role = match Role::find(words[0]) {
            Some(r) => r,
            None => return SHAPES.to_string(),
        };
        let mut nature = role.usual();
        let mut mix = Mix::after(self.night.lived);
        let mut count = 1;
        for w in words[1..].iter() {
            if let Some(m) = Mix::parse(w) {
                mix = m;
            } else if let Some(n) = Nature::find(w) {
                nature = n;
            } else if let Ok(n) = w.parse::<usize>() {
                count = n.max(1).min(16);
            } else {
                return SHAPES.to_string();
            }
        }
        let band = if count > 1 || role == Role::Bandit { self.npcs.next_band } else { 0 };
        if band != 0 {
            self.npcs.next_band += 1;
        }
        for k in 0..count {
            let drawn = mix.draw(self.npcs.comes.rng.next_f32() as f64);
            let level = if k == 0 && count > 1 { drawn.up() } else { drawn };
            self.npcs.comes.asked.push(Newcomer { role: role, nature: nature, level: level, band: band, number: k as u8, at: [0.0; 3], indoors: false, yaw: 0.0, kit: true });
        }
        format!("{} {} {}", count, nature.name(), role.name())
    }

    fn npc_list(&self) -> String {
        let mut all: Vec<String> = Vec::new();
        for n in self.npcs.list.iter() {
            all.push(self.npc_told(n));
        }
        if all.len() == 0 { "nobody".to_string() } else { all.join("; ") }
    }

    // One of them in a few words.
    pub fn npc_told(&self, n: &Npc) -> String {
        let p = n.place();
        let far = ((p[0] - self.player.x) * (p[0] - self.player.x) + (p[1] - self.player.y) * (p[1] - self.player.y)).sqrt() * 0.03;
        let state = if n.dead { "dead".to_string() } else { format!("hp {}", n.needs.health.ceil() as i64) };
        format!("{} ({} {} {}) {} m, {}, {}", GIVEN[n.name as usize], n.nature.name(), n.level.name(), n.role.name(), far.round() as i64, state, survival::weapon::def(n.hands.weapon).name)
    }
}

// A level's name, for who asks without the types at hand.
pub fn level_named(word: &str) -> Option<Level> {
    Level::find(word)
}
