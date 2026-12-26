// npcmind - the scripted driver of an NPC (docs/design/npcs.md): from its View to its Controls. Pure: it has its skill, its nature and role, its own dice and
// what it remembers, and knows nothing of the world but the View. Owner: the NPC slice.

use fang::rng::Rng;

use crate::npc::{Nature, Role, Skill};
use crate::npcaim::Aimer;
use crate::npcio::{Controls, View, NOWHERE, POST};

pub struct Script {
    pub skill: Skill,
    pub role: Role,
    pub nature: Nature,
    pub rng: Rng,
    pub aimer: Aimer,
}

impl Script {
    pub fn new(skill: Skill, role: Role, nature: Nature, seed: u32) -> Script {
        Script { skill: skill, role: role, nature: nature, rng: Rng::new(seed | 1), aimer: Aimer::new(seed ^ 0x51ab) }
    }

    // One step of a 30th of a second.
    pub fn think(&mut self, v: &View) -> Controls {
        let mut c = Controls::still();
        if v.way.what == NOWHERE || v.way.there || !v.way.on {
            for k in 0..v.places.len() {
                if v.places[k].what == POST {
                    c.goal = k as u8;
                }
            }
        }
        if v.way.on && !v.way.there {
            c.turn = v.way.bearing.max(-0.15).min(0.15);
            c.walk(v.way.bearing, 1.0);
        }
        c
    }
}
