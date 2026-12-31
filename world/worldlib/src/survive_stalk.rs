// survive_stalk - the one that follows: now and then a single feral hunts the player in its own way. It keeps some way off, stands
// still when the player looks at it and then slips away to the side. When the player's back has been turned long enough, or the
// player is badly hurt, it comes with a shriek, bites once and is gone again, until somebody kills it. By a house it stands before the
// windows. Its eyes shine in the dark (worldvk daylight.rs). It is moved through the goals of an ordinary zombie that looks for
// something; it neither sees nor hears by itself (Zombie.rest). Ours, not ZombieGame's.

use fang::math::{atan2, cos, sin, Mat4};
use fang::rng::Rng;
use survival::foe;
use survival::item;
use survival::bag::Stack;
use survival::senses::Mind;

use crate::onslaught::Onslaught;
use crate::survive::{EventKind, Step, Survival};
use crate::world::World;

const FIRST: f64 = 24.0; // seconds of a life before it comes,
const AGAIN: f64 = 75.0; // and after it was killed or lost until the next
const TOUGH: f64 = 2.3; // its health: an ordinary feral has 1.05
const FROM: f64 = 780.0; // it appears this far behind the player
const KEEPS: f64 = 460.0; // and stays this far off
const LOST: f64 = 2600.0;
const FOLLOWS: f64 = 150.0; // units a second,
const SLINKS: f64 = 245.0; // when it slips away,
const COMES: f64 = 212.0; // and when it comes for the player
const SEEN: f64 = 1000.0; // farther off it is not made out
const SEEN_COS: f64 = 0.86; // the cosine of how far from the middle of the view
const STARES: f64 = 1.0; // seconds it stands still when it is seen
const AWAY: f64 = 3.2; // it slips away for so long
const PATIENCE: f64 = 10.0; // seconds unseen and near before it comes
const HURT: f64 = 45.0; // health below which it comes sooner
const BOLD: u32 = 4; // seen so often, it stops hiding
const RUSH_LASTS: f64 = 9.0;
const SCRATCHES: f64 = 5.0; // seconds between two noises it makes at a house

#[derive(Clone, Copy, PartialEq)]
pub enum Mood {
    Follows,
    Stares,
    Slinks,
    Comes,
}

pub struct Stalk {
    pub who: u32, // the zombie's id, 0: nobody
    pub mood: Mood,
    left: f64, // seconds of the mood
    pub wait: f64, // until the next one comes
    patience: f64,
    pub seen: u32, // times the player has seen it
    hp: f64,
    look: f64,
    watched: bool,
    scratch: f64,
    rng: Rng,
}

impl Stalk {
    pub fn new(seed: u32) -> Stalk {
        Stalk { who: 0, mood: Mood::Follows, left: 0.0, wait: FIRST, patience: 0.0, seen: 0, hp: 0.0, look: 0.0, watched: false, scratch: 0.0, rng: Rng::new(seed | 1) }
    }
}

impl Survival {
    // Before the zombies' own step: what this one wants.
    pub fn stalk_step(&mut self, s: &Step, world: &World) {
        if self.dead || !self.director.on || !self.mode.hunts {
            return;
        }
        if self.stalk.who == 0 {
            self.stalk.wait -= s.dt;
            if self.stalk.wait <= 0.0 && self.player.on_foot {
                self.stalk.wait = 0.5;
                self.stalk_arrives(s, world);
            }
            return;
        }
        let mut at = None;
        for i in 0..self.foes.list.len() {
            if self.foes.list[i].id == self.stalk.who {
                at = Some(i);
            }
        }
        let (px, py) = (self.player.x, self.player.y);
        let i = match at {
            Some(i) if self.foes.list[i].alive() => i,
            Some(i) => {
                // dead: what it had taken from others lies there
                let z = self.foes.list[i];
                self.drop_stack(Stack { item: item::MEDKIT, count: 1 }, z.x, z.y, z.z);
                self.event(EventKind::StalkerDied, z.x, z.y, z.z, 0.0);
                self.stalk_over();
                return;
            }
            None => {
                self.stalk_over();
                return;
            }
        };
        let mut z = self.foes.list[i];
        let (dx, dy) = (px - z.x, py - z.y);
        let d = (dx * dx + dy * dy).sqrt();
        self.stalk.look -= s.dt;
        if self.stalk.look <= 0.0 {
            self.stalk.look = 0.12;
            self.stalk.watched = self.stalk_watched(s, world, z.x, z.y, z.z);
        }
        let watched = self.stalk.watched;
        if (d > LOST || !self.player.on_foot) && !watched {
            // left behind, or the player drives off
            self.foes.list.remove(i);
            self.stalk_over();
            return;
        }
        self.stalk.left -= s.dt;
        let struck = z.hp < self.stalk.hp - 0.01;
        self.stalk.hp = z.hp;
        if struck && z.burn <= 0.0 {
            self.stalk_slinks(&mut z, dx, dy, d);
        }
        match self.stalk.mood {
            Mood::Follows => {
                if d < KEEPS * 1.6 && !watched {
                    self.stalk.patience -= if self.needs.health < HURT { 3.0 } else { 1.0 } * s.dt;
                }
                if watched {
                    self.stalk.seen += 1;
                    let n = self.stalk.seen;
                    self.event(EventKind::Stalker, z.x, z.y, z.z, n as f64);
                    self.stalk.mood = if n >= BOLD { Mood::Comes } else { Mood::Stares };
                    self.stalk.left = if n >= BOLD { RUSH_LASTS } else { STARES };
                } else if self.stalk.patience <= 0.0 && !self.unseen() {
                    self.stalk.mood = Mood::Comes;
                    self.stalk.left = RUSH_LASTS;
                    self.event(EventKind::StalkerComes, z.x, z.y, z.z, 0.0);
                }
                self.stalk.scratch -= s.dt;
                if self.player.indoors && d < KEEPS && self.stalk.scratch <= 0.0 {
                    self.stalk.scratch = SCRATCHES;
                    self.event(EventKind::Prowls, z.x, z.y, z.z, 9.0);
                }
            }
            Mood::Stares => {
                if self.stalk.left <= 0.0 {
                    self.stalk_slinks(&mut z, dx, dy, d);
                }
            }
            Mood::Slinks => {
                if self.stalk.left <= 0.0 {
                    self.stalk.mood = Mood::Follows;
                    self.stalk.patience = PATIENCE * (0.6 + 0.6 * (self.stalk.rng.next_f32() as f64));
                }
            }
            Mood::Comes => {
                if z.bitten || self.stalk.left <= 0.0 || self.unseen() {
                    self.stalk_slinks(&mut z, dx, dy, d);
                }
            }
        }
        // what it does about it
        z.rest = 1.0;
        z.sees = false;
        z.idle = 0.0;
        match self.stalk.mood {
            Mood::Follows => {
                let near = d < if self.player.indoors { KEEPS * 0.4 } else { KEEPS };
                z.speed = FOLLOWS;
                z.mind = if near { Mind::Idle } else { Mind::Investigate };
                z.goal_x = px;
                z.goal_y = py;
                z.timer = 2.0;
            }
            Mood::Stares => {
                z.mind = Mind::Idle;
                z.timer = 2.0;
            }
            Mood::Slinks => {
                z.speed = SLINKS;
                z.mind = Mind::Investigate;
                z.timer = 2.0;
            }
            Mood::Comes => {
                z.speed = COMES;
                z.rest = 0.0;
                if z.mind != Mind::Chase {
                    z.mind = Mind::Hunt;
                }
                z.hunt = z.hunt.max(2.0);
            }
        }
        if z.mind == Mind::Idle && d > 1.0 {
            // it looks at the player
            z.face_x = dx / d;
            z.face_y = dy / d;
            z.yaw = atan2(-(z.face_x as f32), -(z.face_y as f32));
        }
        z.after = 0; // it follows the player, whoever else is about
        self.foes.list[i] = z;
    }

    fn stalk_over(&mut self) {
        self.stalk.who = 0;
        self.stalk.wait = AGAIN;
        self.stalk.watched = false;
    }

    // Away from the player and to the side.
    fn stalk_slinks(&mut self, z: &mut crate::survive_foes::Zombie, dx: f64, dy: f64, d: f64) {
        self.stalk.mood = Mood::Slinks;
        self.stalk.left = AWAY;
        z.bitten = false;
        let side = if self.stalk.rng.next_f32() < 0.5 { 1.0 } else { -1.0 };
        let (ux, uy) = if d > 1.0 { (dx / d, dy / d) } else { (1.0, 0.0) };
        z.goal_x = z.x - ux * 420.0 - uy * side * 460.0;
        z.goal_y = z.y - uy * 420.0 + ux * side * 460.0;
        z.way_t = 0.0;
        z.act = crate::survive_foes::Move::Free;
    }

    fn stalk_arrives(&mut self, s: &Step, world: &World) {
        // behind the player
        let turn = atan2(-(s.aim.look[1] as f32), -(s.aim.look[0] as f32)) + (self.stalk.rng.next_f32() - 0.5) * 1.6;
        let far = FROM + 200.0 * (self.stalk.rng.next_f32() as f64);
        let x = self.player.x + (cos(turn) as f64) * far;
        let y = self.player.y + (sin(turn) as f64) * far;
        if !self.arrival_ok(world, &s.aim, x, y, foe::def(foe::FERAL).radius) {
            return;
        }
        let z = world.footing(x, y);
        let who = self.foes.spawn(foe::FERAL, x, y, z, 0.0, Mind::Investigate, false);
        for q in self.foes.list.iter_mut() {
            if q.id == who {
                q.hp = TOUGH;
                q.goal_x = self.player.x;
                q.goal_y = self.player.y;
            }
        }
        self.stalk.who = who;
        self.stalk.hp = TOUGH;
        self.stalk.mood = Mood::Follows;
        self.stalk.seen = 0;
        self.stalk.patience = PATIENCE;
    }

    fn stalk_watched(&mut self, s: &Step, world: &World, x: f64, y: f64, z: f64) -> bool {
        let e = s.aim.eye;
        let head = [x, y, z + 38.0];
        let v = [head[0] - e[0], head[1] - e[1], head[2] - e[2]];
        let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if len > SEEN || len < 1.0 {
            return false;
        }
        let along = (v[0] * s.aim.look[0] + v[1] * s.aim.look[1] + v[2] * s.aim.look[2]) / len;
        along > SEEN_COS && world.sight_blocked(e, head, &mut self.scratch).is_none()
    }
}

// The head of the one that follows as it is drawn: what of it moves is in game units, about the place its figure stands on. None where
// there is none, it lies, or the plain look is on.
pub struct Face {
    pub at: [f64; 3],
    pub head: Mat4,
}

const HEAD_BONE: usize = 5;

impl Survival {
    pub fn stalker_face(&self, crowd: &Onslaught) -> Option<Face> {
        let z = self.foes.list.iter().find(|z| z.id == self.stalk.who && z.alive() && z.knock <= 0.0)?;
        if self.stalk.who == 0 || !crowd.rich() || self.foes.doll_index(z.id).is_some() {
            return None;
        }
        let f = self.foes.figure(z);
        let mut bones: Vec<Mat4> = Vec::new();
        self.foes.bones_of(crowd, &f, &mut bones);
        if bones.len() <= HEAD_BONE {
            return None;
        }
        Some(Face { at: [f.x, f.y, f.z], head: bones[HEAD_BONE] })
    }
}
