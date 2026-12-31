// survive_swing - what one strikes with stays out of what is solid (docs/design/arms.md, "A swing meets a wall"): walls, doors, furniture,
// cars, trunks. At rest, and while a blow comes round, it is drawn in towards the shoulder as far as it has to be; a blow that is out and
// comes against something stops there and bounces back, as in Dark Souls III and Mordhau. What is asked is the very pose that would be drawn.
// Drawing only: whom and what a blow hits is Survival::strike's, by reach and by what is between. Only the player's; not fists, and not
// lying. Ours, not ZombieGame's.

use survival::{breaking, building};

use crate::character::Character;
use crate::obstacle::Obstacle;
use crate::strikes;
use crate::survive::{EventKind, Survival};
use crate::survive_held::{self, Holding};
use crate::survive_room;
use crate::world::World;

const STEPS: i32 = 6; // how finely it is tried how far it has to be drawn in
const SLACK: f32 = 2.5; // game units more than it takes, before it is let out again at rest
const IN_REST: f32 = 0.12; // seconds to draw it in from full length, at rest,
const OUT_REST: f32 = 0.3; // and to let it out;
const IN_BLOW: f32 = 0.05; // in a blow,
const OUT_BLOW: f32 = 0.15; // and when that finds room

pub struct Swing {
    owed: Option<([f64; 3], u8)>, // it was stopped in this step: where and by what, to be heard if the rules' own blow is not
    pub caught: f32, // seconds since the blow was stopped; below 0: it was not
    pub at: f32,     // and where in its way (strikes::clock)
}

impl Swing {
    pub fn new() -> Swing {
        Swing { owed: None, caught: -1.0, at: 0.0 }
    }
}

// From the chest over the fist to the end of the weapon, held as `h`, with so much `more` at its end. None: nothing is held.
fn line(ch: &mut Character, h: Holding, look: (f32, f32), more: f32) -> Option<[[f64; 3]; 3]> {
    let mut blend = survive_held::StanceBlend::new();
    let (_h, stance) = survive_held::arms_now(&mut blend, h, look.0, look.1, 0.0, true);
    let (fist, haft) = ch.haft_as(stance.arms)?;
    let d = haft * (strikes::long(h.weapon) * h.upm + more);
    let end = [fist[0] + d.x as f64, fist[1] + d.z as f64, fist[2] + d.y as f64];
    Some([[ch.x, ch.y, fist[2].max(ch.z + 20.0)], fist, end])
}

// What the first solid thing from a to b is made of (survival::breaking), and where it is met: for the sound of it.
fn stuff_met(world: &World, a: [f64; 3], b: [f64; 3], feet: f64, scratch: &mut Vec<Obstacle>) -> (u8, f64) {
    let mut best = (breaking::PLANKS, 1.0);
    let mut take = |stuff: u8, t: f64| {
        if t < best.1 {
            best = (stuff, t);
        }
    };
    if world.blocks.any() {
        let (t, i) = world.blocks.struck(a, b);
        if t <= 1.0 {
            take(building::def(world.blocks.list[i].kind).stuff, t);
        }
    }
    if let Some(m) = world.wall_met(a, b, false) {
        take(m.stuff, m.t);
    }
    if let Some(m) = world.furniture_met(a, b) {
        take(crate::wreck::made_of(m.piece.kind).map_or(breaking::JOINERY, |k| k.1), m.t);
    }
    if let Some((t, _o, stuff, _size)) = world.thing_met(a, b, feet, scratch) {
        take(stuff, t);
    }
    best
}

impl Survival {
    // Before the hands are posed: how far the weapon has to be drawn in (Fight::close), and whether the blow is stopped.
    pub(crate) fn swing_step(&mut self, world: &World, ch: &mut Character, look: (f32, f32), w: u8, dt: f32) {
        if self.fight.swing.caught >= 0.0 {
            self.fight.swing.caught += dt;
        }
        if ch.prone > 0.0 || ch.vault.active.is_some() {
            self.fight.close = survive_held::drawn_in(self.fight.close, self.fight.near, dt);
            return;
        }
        let mut near = Vec::new();
        world.obstacles_near(ch.x, ch.y, 70.0, &mut near);
        let mut scratch = Vec::new();
        let mut h = self.holding(ch, w);
        let blow = survive_held::striking(&h);
        let was = self.fight.close;
        // the least that will do
        let mut need = 1.0;
        for i in 0..STEPS {
            h.close = i as f32 / STEPS as f32;
            let more = if !blow && h.close < was - 0.01 { SLACK } else { 0.0 };
            if line(ch, h, look, more).map_or(true, |l| survive_room::wanting(world, &l, &near, &mut scratch) <= 0.0) {
                need = h.close;
                break;
            }
        }
        if !blow {
            let to = if self.fight.near { 1.0 } else { need };
            self.fight.close = if to > was { (was + dt / IN_REST).min(to) } else { (was - dt / OUT_REST).max(to) };
            return;
        }
        self.fight.close = need.min(was + dt / IN_BLOW).max(was - dt / OUT_BLOW);
        let t = strikes::clock(w, h.swung, h.met);
        if need > 0.0 && self.fight.swing.caught < 0.0 && self.fight.coming <= 0.0 && t > strikes::MEET && t < strikes::PAST {
            self.fight.swing.caught = 0.0;
            self.fight.swing.at = t;
            if !self.fight.met {
                // the rules had it meet nothing, as it was out of its reach or to the side: it is heard all the same
                h.close = 0.0;
                if let Some(l) = line(ch, h, look, 0.0) {
                    let (stuff, far) = stuff_met(world, l[0], l[2], ch.z, &mut scratch);
                    let at = [l[0][0] + (l[2][0] - l[0][0]) * far, l[0][1] + (l[2][1] - l[0][1]) * far, l[0][2] + (l[2][2] - l[0][2]) * far];
                    self.fight.swing.owed = Some((at, stuff));
                }
            }
        }
    }

    // After the rules have had their say in this step (Survival::strike comes after the arms are posed): a blow that met nothing by them, but was
    // stopped, is heard. One that did meet something has had its sound.
    pub(crate) fn swing_heard(&mut self) {
        if let Some((at, stuff)) = self.fight.swing.owed.take() {
            if !self.fight.met {
                self.fight.met = true;
                self.fight.mark(at, false);
                self.event(EventKind::Chop, at[0], at[1], at[2], stuff as f64);
            }
        }
    }
}
