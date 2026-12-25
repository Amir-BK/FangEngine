// mob - the zombies of a shared world as they are drawn and heard (docs/design/multiplayer.md, "Slice 4"): the server says where they are and what
// they do (throng.rs), and here each of those is one of single player's zombies (survive_foes.rs), with its walk, its bones and its voice. They are
// moved by the server alone: nothing here thinks or walks.

use survival::foe;
use survival::senses::Mind;

use crate::game::Cam;
use crate::onslaught::{Figure, Onslaught};
use crate::survive::Aim;
use crate::survive_foes::{blank, flat, foe_cycles, Foes, Move, Zombie};
use crate::throng::{self, One, Throng};
use crate::zombie_pose::Slot;

const WALKS: f32 = 5.0; // game units a second: slower than this it stands, as in single player
const NAMED: usize = 3; // so many of them are in the log's line, the nearest
const LIES: f64 = 60.0; // seconds that one lies there that has been killed: the server tells of it only while it falls

pub struct Mob {
    pub foes: Foes,        // only `list` and what drawing keeps of it
    pub noticed: Vec<u32>, // those that have caught sight of somebody in this frame,
    pub attacks: Vec<u32>, // those that have drawn back for a lunge,
    pub fell: Vec<u32>,    // and those that have been killed
    pub swings: Vec<[f64; 3]>, // where somebody has struck out with the fists in this frame (online.rs, which knows all the figures)
}

fn mind_of(state: u8) -> Mind {
    if state == throng::STROLLS {
        Mind::Wander
    } else if state == throng::LOOKS {
        Mind::Investigate
    } else if state >= throng::SEES && state != throng::HUNTS {
        Mind::Chase
    } else if state == throng::HUNTS {
        Mind::Hunt
    } else {
        Mind::Idle
    }
}

fn state_of(z: &Zombie) -> u8 {
    let mind = z.mind;
    if !z.alive() {
        throng::DOWN
    } else if z.act == Move::Windup {
        throng::WINDS
    } else if z.act == Move::Lunge {
        throng::LUNGES
    } else if z.act == Move::Recover {
        throng::RESTS
    } else if mind == Mind::Wander {
        throng::STROLLS
    } else if mind == Mind::Investigate {
        throng::LOOKS
    } else if mind == Mind::Chase {
        throng::SEES
    } else if mind == Mind::Hunt {
        throng::HUNTS
    } else {
        throng::STANDS
    }
}

// One that lies there, and is not told of any more.
fn lies(z: &Zombie) -> bool {
    !z.alive() && z.down < LIES
}

// One that has not been here before.
fn born(o: &One, fast: bool) -> Zombie {
    let kind = if (o.kind as usize) < foe::COUNT { o.kind } else { foe::WALKER };
    let mut z = blank(o.id, kind, o.x, o.y, o.z, o.yaw, foe::pace(kind, fast).0, mind_of(o.state), false);
    z.phase = ((o.id.wrapping_mul(0x9E3779B1) >> 16) as f32) / 65536.0; // not all on the same foot
    z
}

impl Mob {
    pub fn new() -> Mob {
        Mob { foes: Foes::new(1), noticed: Vec::new(), attacks: Vec::new(), fell: Vec::new(), swings: Vec::new() } // (its dice are never thrown)
    }

    // One frame of dt seconds: the zombies are those of the throng that are to be drawn, each where it is now. `me` is where the player is and
    // `cam` what looks, for who gets bones of its own.
    pub fn follow(&mut self, throng: &Throng, dt: f32, crowd: &Onslaught, me: (f64, f64), cam: &Cam) {
        self.noticed.clear();
        self.attacks.clear();
        self.fell.clear();
        self.swings.clear();
        self.foes.age += dt as f64;
        for z in self.foes.list.iter_mut() {
            if !z.alive() {
                z.down += dt as f64;
            }
        }
        // both lists are in the order of the numbers
        let mut n = 0;
        for o in throng.list.iter() {
            if !o.here {
                continue;
            }
            while n < self.foes.list.len() && self.foes.list[n].id < o.id {
                if lies(&self.foes.list[n]) {
                    n += 1;
                } else {
                    self.foes.list.remove(n);
                }
            }
            if n == self.foes.list.len() || self.foes.list[n].id != o.id {
                self.foes.list.insert(n, born(o, self.foes.fast));
            } else {
                let was = self.foes.list[n].mind;
                if o.state == throng::SEES && was != Mind::Chase && was != Mind::Hunt {
                    self.noticed.push(o.id);
                }
            }
            self.acts(n, o.state, dt as f64);
            let z = &mut self.foes.list[n];
            z.x = o.x;
            z.y = o.y;
            z.z = o.z;
            z.yaw = o.yaw;
            z.mind = mind_of(o.state);
            let cycles = if o.speed > WALKS { foe_cycles(crowd, z.kind, o.speed as f64) } else { 0.0 };
            z.legs(dt, cycles);
            n += 1;
        }
        while n < self.foes.list.len() {
            if lies(&self.foes.list[n]) {
                n += 1;
            } else {
                self.foes.list.remove(n);
            }
        }
        // (whom one is after is not told: its head stays with its body)
        let look = Aim::from_eye(cam).look;
        self.foes.motion(crowd, dt, me, false, [cam.x, cam.y, cam.alt], look);
    }

    // What the n-th does with its limbs by the server's word: it is drawn by the clock of single player's (foe.rs), from when that begins.
    fn acts(&mut self, n: usize, state: u8, dt: f64) {
        let z = &mut self.foes.list[n];
        let was = z.act;
        z.act = if state == throng::WINDS {
            Move::Windup
        } else if state == throng::LUNGES {
            Move::Lunge
        } else if state == throng::RESTS {
            Move::Recover
        } else {
            Move::Free
        };
        z.act_t = if z.act == was { z.act_t + dt } else { 0.0 };
        z.recover = foe::def(z.kind).attack.recover_hit;
        if was == Move::Free && (z.act == Move::Windup || z.act == Move::Lunge) {
            self.attacks.push(z.id);
        }
        if state == throng::DOWN && z.alive() {
            z.down = 0.0;
            self.fell.push(z.id);
        } else if state != throng::DOWN {
            z.down = -1.0;
        }
    }

    // The zombies, for Onslaught::prepare_figures.
    pub fn figures(&self, out: &mut Vec<Figure>) {
        out.clear();
        for z in self.foes.list.iter() {
            out.push(self.foes.figure(z));
        }
    }

    // The near ones' own bones, for Onslaught::set_own.
    pub fn own_poses(&self) -> &[Slot] {
        &self.foes.own
    }

    // For the log of the checks: how many are alive, and the three nearest to (x, y), the fallen too, as number:x,y,z,state.
    pub fn words(&self, x: f64, y: f64) -> String {
        let mut near: Vec<(f64, usize)> = Vec::new();
        for i in 0..self.foes.list.len() {
            let z = &self.foes.list[i];
            let d = flat(z.x, z.y, x, y);
            let mut k = 0;
            while k < near.len() && near[k].0 <= d {
                k += 1;
            }
            near.insert(k, (d, i));
            near.truncate(NAMED);
        }
        let mut s = format!(" zombies {}", self.foes.list.iter().filter(|z| z.alive()).count());
        for w in near.iter() {
            let z = &self.foes.list[w.1];
            s.push_str(&format!(" {}:{:.0},{:.0},{:.0},{}", z.id, z.x, z.y, z.z, state_of(z)));
        }
        s
    }
}
