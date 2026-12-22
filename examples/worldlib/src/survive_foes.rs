// survive_foes - the zombies of the survival game: where they are, what they are doing, their attack. Rules: survival::foe and
// survival::senses. Owner: the foes slice.
// This version: ten walkers put in front of the start, which come straight at the player and bite; walls stop them, nothing else.

use fang::math::{atan2, cos, sin, PI};
use fang::rng::Rng;
use survival::foe::{self, FoeKind};
use survival::senses::Mind;

use crate::character::Boom;
use crate::character::Character;
use crate::character::BODY_RADIUS;
use crate::onslaught::{self, Figure};
use crate::survive::{EventKind, Step, Survival};
use crate::world::World;

const START_ZOMBIES: usize = 10;
const FALL: f64 = 0.6; // seconds a dying one takes to go down
const BODY_STAYS: f64 = 60.0; // and it lies this long
const BITE_REACH: f64 = 16.0; // beyond the two radii
const RISE_LIMIT: f64 = 40.0; // nobody bites another storey

#[derive(Clone, Copy, PartialEq)]
pub enum Move {
    Free,
    Windup,
    Lunge,
    Recover,
}

#[derive(Clone, Copy)]
pub struct Zombie {
    pub id: u32,
    pub kind: FoeKind,
    pub x: f64,
    pub y: f64,
    pub z: f64, // the feet
    pub yaw: f32,
    pub hp: f64,
    pub speed: f64,
    pub mind: Mind,
    pub goal_x: f64,
    pub goal_y: f64,
    pub timer: f64, // of the mind: how long it has left to idle, wander, look about or hunt
    pub act: Move,
    pub act_t: f64, // into `act`
    pub bitten: bool, // this lunge has landed or missed
    pub recover: f64,
    pub stagger: f64, // seconds it still reels
    pub phase: f32,   // of the walk, 0..1
    pub pack: bool,   // one of the night's pack
    pub down: f64,    // seconds since it died; below 0: alive
}

impl Zombie {
    pub fn alive(&self) -> bool {
        self.down < 0.0
    }
}

#[derive(Clone, Copy)]
pub struct Noise {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub radius: f64,
}

pub struct Foes {
    pub list: Vec<Zombie>, // the ones in the world, the fallen among them
    pub noises: Vec<Noise>, // made since the last foes_step
    pub stored: usize,      // alive but not in the world (population kept per chunk)
    next_id: u32,
    rng: Rng,
    bite_wait: f64, // until the next bite may land
}

impl Foes {
    pub fn new(seed: u32) -> Foes {
        Foes { list: Vec::new(), noises: Vec::new(), stored: 0, next_id: 1, rng: Rng::new(seed | 1), bite_wait: 0.0 }
    }

    // Puts a zombie into the world (a switched-off kind becomes a walker). Answers its id.
    pub fn spawn(&mut self, kind: FoeKind, x: f64, y: f64, z: f64, yaw: f32, mind: Mind, pack: bool) -> u32 {
        let kind = foe::live_kind(kind);
        let def = foe::def(kind);
        let id = self.next_id;
        self.next_id += 1;
        let speed = def.speed + (self.rng.next_f32() as f64 - 0.5) * def.speed_spread;
        self.list.push(Zombie { id: id, kind: kind, x: x, y: y, z: z, yaw: yaw, hp: def.hp, speed: speed, mind: mind, goal_x: x, goal_y: y, timer: 0.0, act: Move::Free, act_t: 0.0, bitten: false, recover: 0.0, stagger: 0.0, phase: self.rng.next_f32(), pack: pack, down: -1.0 });
        id
    }

    // Alive and in the world: those that are stepped (never more than foe::AWAKE_CAP).
    pub fn awake(&self) -> usize {
        let mut n = 0;
        for i in 0..self.list.len() {
            if self.list[i].alive() {
                n += 1;
            }
        }
        n
    }

    // All that are alive.
    pub fn alive(&self) -> usize {
        self.awake() + self.stored
    }

    // A noise at a point, heard by those within its radius (survival::senses::hears) at the next step.
    pub fn noise(&mut self, x: f64, y: f64, z: f64, radius: f64) {
        self.noises.push(Noise { x: x, y: y, z: z, radius: radius });
    }

    // The first living zombie the line from `from` along the unit vector `dir` meets within `reach` (each a standing cylinder), and
    // how far that is. Walls are the caller's to ask about.
    pub fn ray_hit(&self, from: [f64; 3], dir: [f64; 3], reach: f64) -> Option<(usize, f64)> {
        let mut best: Option<(usize, f64)> = None;
        let mut near = reach;
        let flat = dir[0] * dir[0] + dir[1] * dir[1];
        if flat < 1.0e-9 {
            return None;
        }
        for i in 0..self.list.len() {
            let z = self.list[i];
            if !z.alive() {
                continue;
            }
            let def = foe::def(z.kind);
            let dx = from[0] - z.x;
            let dy = from[1] - z.y;
            let b = dx * dir[0] + dy * dir[1];
            let c = dx * dx + dy * dy - def.radius * def.radius;
            let disc = b * b - flat * c;
            if disc <= 0.0 {
                continue;
            }
            let t = ((-b - disc.sqrt()) / flat).max(0.0);
            if t > near || (-b + disc.sqrt()) < 0.0 {
                continue;
            }
            let h = from[2] + dir[2] * t - z.z;
            if h < 0.0 || h > 62.0 * def.scale {
                continue;
            }
            near = t;
            best = Some((i, t));
        }
        best
    }
}

fn turned(yaw: f32, want: f32, most: f32) -> f32 {
    let mut d = want - yaw;
    while d > PI {
        d -= 2.0 * PI;
    }
    while d < -PI {
        d += 2.0 * PI;
    }
    yaw + d.max(-most).min(most)
}

impl Survival {
    // The zombies a life begins with: (x, y) is the player, `yaw` where it looks.
    pub fn foes_start(&mut self, world: &World, x: f64, y: f64, yaw: f32) {
        for i in 0..START_ZOMBIES {
            // in front, one behind the other, so that they come one after another
            let angle = yaw + (((i * 3) % 10) as f32 - 4.5) * 0.09;
            let far = 300.0 + 100.0 * (i as f64);
            let mut zx = x - (sin(angle) as f64) * far;
            let mut zy = y - (cos(angle) as f64) * far;
            let ground = world.footing(zx, zy);
            world.collide_circle(&mut zx, &mut zy, foe::def(foe::WALKER).radius, ground, &mut self.scratch);
            let z = world.footing(zx, zy);
            self.foes.spawn(foe::WALKER, zx, zy, z, angle + PI, Mind::Hunt, false);
        }
    }

    pub fn foes_step(&mut self, s: &Step, world: &mut World, _ch: &mut Character, _boom: &mut Boom) {
        let dt = s.dt;
        self.foes.noises.clear();
        self.foes.bite_wait = (self.foes.bite_wait - dt).max(0.0);
        let prey = !self.dead && self.player.on_foot;
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let mut i = 0;
        while i < self.foes.list.len() {
            let mut z = self.foes.list[i];
            if !z.alive() {
                z.down += dt;
                if z.down > BODY_STAYS {
                    self.foes.list.remove(i);
                    continue;
                }
                self.foes.list[i] = z;
                i += 1;
                continue;
            }
            let def = foe::def(z.kind);
            let dx = px - z.x;
            let dy = py - z.y;
            let d = (dx * dx + dy * dy).sqrt();
            let level = (pz - z.z).abs() < RISE_LIMIT;
            let stop = def.radius + BODY_RADIUS + 2.0;
            let mut go = 0.0; // the distance it walks this step
            if z.stagger > 0.0 {
                z.stagger -= dt;
                if def.attack.interruptible && z.act == Move::Windup {
                    z.act = Move::Free;
                }
            } else {
                if z.act == Move::Free {
                    if prey && level && d <= def.attack.start_range {
                        z.act = Move::Windup;
                        z.act_t = 0.0;
                        self.event(EventKind::Attack, z.x, z.y, z.z, z.kind as f64);
                    } else if d > stop {
                        go = (z.speed * dt).min(d - stop);
                    }
                } else {
                    z.act_t += dt;
                    if z.act == Move::Windup {
                        if z.act_t >= def.attack.windup {
                            z.act = Move::Lunge;
                            z.act_t = 0.0;
                            z.bitten = false;
                            z.recover = def.attack.recover_miss;
                        }
                    } else if z.act == Move::Lunge {
                        go = (def.attack.lunge_distance / def.attack.lunge_time * dt).min((d - stop).max(0.0));
                        if !z.bitten && z.act_t >= def.attack.hit_delay {
                            if d - go <= def.radius + BODY_RADIUS + BITE_REACH && prey && level && self.foes.bite_wait <= 0.0 {
                                z.bitten = true;
                                z.recover = def.attack.recover_hit;
                                self.foes.bite_wait = foe::BITE_GAP;
                                let bleed = (self.foes.rng.next_f32() as f64) < def.bleed;
                                self.hurt_player(def.damage, z.x, z.y, z.z, bleed);
                            }
                        }
                        if z.act_t >= def.attack.lunge_time {
                            z.act = Move::Recover;
                            z.act_t = 0.0;
                        }
                    } else if z.act_t >= z.recover {
                        z.act = Move::Free;
                    }
                }
                if d > 1.0 && z.act != Move::Recover {
                    z.yaw = turned(z.yaw, atan2(-(dx as f32), -(dy as f32)), 7.0 * dt as f32);
                }
            }
            // apart from one another
            let mut ax = 0.0;
            let mut ay = 0.0;
            for k in 0..self.foes.list.len() {
                let o = self.foes.list[k];
                if k == i || !o.alive() {
                    continue;
                }
                let ex = z.x - o.x;
                let ey = z.y - o.y;
                let e = (ex * ex + ey * ey).sqrt();
                let need = def.radius + foe::def(o.kind).radius;
                if e < need && e > 0.001 {
                    ax += ex / e * (need - e);
                    ay += ey / e * (need - e);
                }
            }
            let mut x = z.x + ax * (4.0 * dt).min(0.5);
            let mut y = z.y + ay * (4.0 * dt).min(0.5);
            if go > 0.0 && d > 0.001 {
                x += dx / d * go;
                y += dy / d * go;
                z.phase += (dt as f32) * s.crowd.cycle_rate(def.figure == foe::FIGURE_RUNNER, z.speed as f32, def.scale as f32);
                z.phase -= z.phase.floor();
            }
            if x != z.x || y != z.y {
                world.collide_circle(&mut x, &mut y, def.radius, z.z, &mut self.scratch);
                z.x = x;
                z.y = y;
                z.z = world.stand(x, y, z.z);
            }
            self.foes.list[i] = z;
            i += 1;
        }
    }

    // A blow or a bullet lands on zombie `i` (foes.list), from (from_x, from_y): damage, the reel, the push. True if that killed it.
    pub fn hurt_zombie(&mut self, world: &World, i: usize, damage: f64, bullet: bool, from_x: f64, from_y: f64, stagger: f64, push: f64) -> bool {
        if i >= self.foes.list.len() || !self.foes.list[i].alive() {
            return false;
        }
        let mut z = self.foes.list[i];
        let def = foe::def(z.kind);
        let done = if bullet { damage * def.bullet_factor } else { damage };
        z.hp -= done;
        z.stagger = z.stagger.max(stagger);
        z.mind = Mind::Hunt;
        let dx = z.x - from_x;
        let dy = z.y - from_y;
        let d = (dx * dx + dy * dy).sqrt();
        if d > 0.001 {
            z.x += dx / d * push;
            z.y += dy / d * push;
            world.collide_circle(&mut z.x, &mut z.y, def.radius, z.z, &mut self.scratch);
            z.z = world.stand(z.x, z.y, z.z);
        }
        self.event(EventKind::Hit, z.x, z.y, z.z, done);
        let killed = z.hp <= 1.0e-6; // three fists of 0.7 are a walker's 2.1, whatever the rounding says
        if killed {
            z.down = 0.0;
            self.kills += 1;
            self.event(EventKind::ZombieDied, z.x, z.y, z.z, z.kind as f64);
        }
        self.foes.list[i] = z;
        killed
    }

    pub fn foes_figures(&self, out: &mut Vec<Figure>) {
        for i in 0..self.foes.list.len() {
            let z = self.foes.list[i];
            let def = foe::def(z.kind);
            let kind = def.figure;
            let jog = kind == foe::FIGURE_RUNNER;
            let mut pose = onslaught::walk_pose(jog, z.phase);
            let mut lean = 0.0f32;
            if !z.alive() {
                pose = onslaught::death_pose(z.id);
                lean = onslaught::death_lean((z.down / FALL) as f32);
            } else if z.stagger > 0.0 {
                lean = -0.4 * (z.stagger / 0.35).min(1.0) as f32;
            } else if z.act == Move::Windup || z.act == Move::Lunge {
                let whole = def.attack.windup + def.attack.lunge_time;
                let t = if z.act == Move::Windup { z.act_t } else { def.attack.windup + z.act_t };
                let phase = ((t / whole) as f32).min(0.999);
                pose = onslaught::attack_pose(phase);
                lean = onslaught::attack_lean(phase);
            }
            out.push(Figure { x: z.x, y: z.y, z: z.z, yaw: z.yaw, lean: lean, kind: kind, variant: (z.id % 4) as u8, pose: pose, id: z.id });
        }
    }
}
