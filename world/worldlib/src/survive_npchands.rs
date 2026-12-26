// survive_npchands - what an NPC does with a weapon: draws, shoots, strikes and loads by the player's own rules (survival::weapon, ballistics), and is hurt itself
// (docs/design/npcs.md). Owner: the NPC slice.

use survival::item;
use survival::npc;
use survival::npcio::{Arm, Controls, Fall, LONG_AGO};
use survival::weapon;

use crate::fingerprint::Mix;
use crate::survive::{EventKind, Survival};
use crate::survive_npcs::{Npc, STEP};
use crate::world::World;

pub struct Hands {
    pub weapon: u8, // weapon::*
    pub loaded: [u16; weapon::COUNT],
    pub wait: f64,   // seconds until the next shot or blow
    pub reload: f64, // seconds until it is loaded; 0: it is not being loaded
    pub bloom: f64,
    pub shot: f64,  // seconds since the last shot,
    pub swung: f64, // and since the last blow
    pub fall: Fall, // where the last round went, as the NPC sees it
}

impl Hands {
    pub fn new() -> Hands {
        Hands { weapon: weapon::FISTS, loaded: [0; weapon::COUNT], wait: 0.0, reload: 0.0, bloom: weapon::BLOOM_BASE, shot: 10.0, swung: 10.0, fall: Fall { age: LONG_AGO, hit: false, aside: 0.0, over: 0.0 } }
    }

    pub(crate) fn mix(&self, m: &mut Mix) {
        m.int(self.weapon as i64);
        m.int(self.loaded[self.weapon as usize] as i64);
        m.long(self.wait);
        m.long(self.reload);
    }
}

impl Survival {
    // One that has just come takes its best gun in hand, loaded.
    pub(crate) fn npc_ready(&mut self, n: &mut Npc) {
        for k in 0..n.bag.list.len() {
            let w = item::def(n.bag.list[k].item).weapon;
            if weapon::def(w).gun {
                n.hands.weapon = w;
                n.hands.loaded[w as usize] = weapon::def(w).magazine;
            }
        }
    }

    // What its View says of its weapon.
    pub(crate) fn npc_arm(&self, n: &Npc) -> Arm {
        let w = n.hands.weapon;
        let d = weapon::def(w);
        Arm { weapon: w, gun: d.gun, loaded: n.hands.loaded[w as usize], magazine: d.magazine, spare: if d.gun { n.bag.count(d.ammo).min(999) as u16 } else { 0 }, reload: n.hands.reload as f32, wait: n.hands.wait as f32, cone: 0.0, has_gun: d.gun, has_blade: true }
    }

    // Once a step, after it has moved: the trigger, the magazine, and what it takes in hand.
    pub(crate) fn npc_hands(&mut self, _world: &mut World, n: &mut Npc, _c: &Controls) {
        n.hands.wait = (n.hands.wait - STEP).max(0.0);
        n.hands.shot += STEP;
        n.hands.swung += STEP;
        n.hands.fall.age += STEP as f32;
    }

    // NPC number `id` loses `harm` health (npc::harm) to `by` (PLAYER, another's number, 0: nobody), who was at `from`.
    pub fn npc_hurt(&mut self, id: u32, harm: f64, by: u32, from: [f64; 3]) {
        let i = match self.npcs.at(id) {
            Some(i) => i,
            None => return,
        };
        let mut n = std::mem::replace(&mut self.npcs.list[i], Npc::nobody());
        if !n.dead {
            n.needs.hurt(harm);
            if harm >= npc::BLEEDS_FROM {
                n.needs.bleed();
            }
            n.eyes.was_struck(by, from);
            let p = n.place();
            self.event(EventKind::NpcHurt, p[0], p[1], p[2], harm);
            if n.needs.dead() {
                self.npc_dies(&mut n, by);
            }
        }
        self.npcs.list[i] = n;
    }
}
