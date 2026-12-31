// npcshow - the figures of the people who are not players (docs/design/npcs.md, "How they look"): which of them are seen, a Character for each, dressed from
// its bag, moved and posed from where it is in the simulation, with the weapon in its hands, and the words over its head. Nothing here draws (worldvk's
// npcdraw.rs does) and nothing here changes anything the simulation reads: a tape plays the same with and without it. Owner: the NPC pictures.

use fang::batch::Batch;
use fang::math::{atan2, cos, sin, Quat, Vec3, PI};
use survival::fit::SLOTS;
use survival::npc::Nature;
use survival::npcio;
use survival::weapon;

use crate::airdrop::Air;
use crate::character::{wrap_angle, Character, PLAYER_HEIGHT};
use crate::clothes;
use crate::convoy::Falling;
use crate::flightshown;
use crate::people::{self, Outfit};
use crate::survive_held::{self, Holding, MuzzleFlash, Overlay, StanceBlend, HAND_R, PALM};
use crate::survive_npcs::{Npc, Npcs};
use crate::world::World;

pub const DRAWN: f64 = 14000.0; // game units (420 m), as the other players of a shared world (worldvk's online.rs)
pub const MOST: usize = 16; // figures in a frame, the nearest first
const KEPT: usize = 24; // and how many are kept beside, for when one is looked at again,
const UNUSED: f64 = 5.0; // and for how many seconds
const STALE: f64 = 0.5; // one not moved for so long starts afresh
const HEARD: f64 = 3000.0; // game units (90 m): words farther off are not shown
const JUMP: f64 = 100.0; // put elsewhere, not walked
const RAISED: f64 = 1.0; // seconds a gun stays up after its shot

// A weapon where the posed hand has it.
#[derive(Clone, Copy)]
struct InHand {
    weapon: u8,
    at: [f64; 3],
    forward: Vec3,
    up: Vec3,
    shot: f32,
    reload: f32,
    empty: bool,
    outdoors: bool,
}

pub struct Figure {
    pub id: u32,
    pub ch: Character,
    pub far: f64,   // game units from the eye
    pub shown: bool, // it is one of this frame's
    blend: StanceBlend,
    held: Option<InHand>,
    swung: f32, // of the step before, to count the blows
    swings: u32,
    seen: f64,  // when it was last one of a frame
    fresh: bool,
}

// FANG_NPC_ACT="aim,shoot,reload,run,sneak,dead,say,side": for pictures only, everybody is drawn as doing that (the simulation knows nothing of it).
#[derive(Clone, Copy)]
struct Act {
    aim: bool,
    shoot: bool,
    reload: bool,
    run: bool,
    sneak: bool,
    dead: bool,
    say: bool,
    side: bool, // turned a quarter to the left
}

impl Act {
    fn from(text: &str) -> Act {
        let has = |word: &str| text.split(',').any(|w| w.trim() == word);
        Act { aim: has("aim"), shoot: has("shoot"), reload: has("reload"), run: has("run"), sneak: has("sneak"), dead: has("dead"), say: has("say"), side: has("side") }
    }
}

pub struct NpcShow {
    pub watch: bool, // over each head: level, role, health and what it is after (FANG_NPC_WATCH=1)
    pub figures: Vec<Figure>, // the nearest first
    pub soft: bool, // their flashes are drawn as a soft glow (worldvk's shotdraw.rs), not as the star here
    act: Act,
    last: f64, // the game's time at the step before
}

// The looks of one that are not in its bag: from its number, so that they are the same every time.
pub fn looks(id: u32) -> Outfit {
    Outfit::random(id.wrapping_mul(0x2545f491).wrapping_add(0x51ed))
}

// What one is drawn in: what it wears by its bag, bandits in dark colours with bandanas/beanies, tougher survivors with helmets/boonies.
pub fn dress(n: &Npc) -> Outfit {
    if let Some(o) = n.wears {
        return o;
    }
    let mut chosen = looks(n.id);
    let bandit = n.role == survival::npc::Role::Bandit;
    if bandit {
        // navy, charcoal, burgundy
        chosen.top_color = [3, 4, 7][(n.id % 3) as usize];
        chosen.pants = people::PANTS_BLACK;
        chosen.top = [people::TOP_JACKET, people::TOP_COAT, people::TOP_HOODIE][(n.id % 3) as usize];
    }
    let mut o = clothes::worn(&n.bag.list, &chosen).clamped();
    if o.hat == people::HAT_NONE {
        if bandit {
            o.hat = if n.id % 2 == 0 { people::HAT_BANDANA } else { people::HAT_BEANIE };
        } else if n.level.index() >= 2 {
            o.hat = if n.id % 2 == 0 { people::HAT_HELMET } else { people::HAT_BOONIE };
        }
    }
    o
}

// What one says (npcio::WARN ...), three ways each. A `victim`, who never meant to fight and was attacked, runs with other words than a bandit.
pub fn words(said: u8, id: u32, victim: bool) -> Option<&'static str> {
    let ways: [&'static str; 3] = match said {
        npcio::WARN => ["That's close enough!", "Stay back!", "Not another step!"],
        npcio::GREET => ["Hey there.", "Easy, friend.", "Still alive, then?"],
        npcio::CONTACT => ["Over there!", "I see one!", "Contact!"],
        npcio::RELOADS => ["Reloading!", "Loading, cover me!", "Changing!"],
        npcio::FLEES if victim => ["Leave me alone!", "Please, don't!", "Help! Somebody!"],
        npcio::FLEES => ["I'm out of here!", "Falling back!", "Not worth it!"],
        npcio::HURT => ["Hey! What was that for?", "Are you out of your mind?", "I've done nothing to you!"],
        _ => return None,
    };
    Some(ways[(id % 3) as usize])
}

fn goal_word(what: u8) -> &'static str {
    match what {
        npcio::COVER => "to cover",
        npcio::THING => "to a thing",
        npcio::BODY => "to a body",
        npcio::HOUSE => "to a house",
        npcio::OPENING => "to board up",
        npcio::POST => "to a post",
        npcio::LEADER => "to the leader",
        npcio::LAST_SEEN => "to where one was",
        npcio::AWAY => "away",
        npcio::ZONE => "into the circle",
        _ => "nowhere",
    }
}

// The line over its head for who watches.
pub fn watched(n: &Npc) -> String {
    let doing = if n.dead {
        "dead".to_string()
    } else {
        match n.going.goal {
            Some(s) => format!("{}, {}", n.mood(), goal_word(s.what)),
            None => n.mood().to_string(),
        }
    };
    format!("{} {}  {} hp  {}", n.level.name(), n.role.name(), n.needs.health.ceil() as i64, doing)
}

impl NpcShow {
    pub fn new() -> NpcShow {
        let watch = std::env::var("FANG_NPC_WATCH").map_or(false, |v| v.trim() == "1");
        let act = Act::from(&std::env::var("FANG_NPC_ACT").unwrap_or_default());
        NpcShow { watch: watch, figures: Vec::new(), soft: false, act: act, last: 0.0 }
    }

    // Once a frame, after the simulation. `eye` and `forward` are the camera's, in the renderer's units with the world's (ox, oy) at its middle;
    // `seconds`: the game's time.
    pub fn update(&mut self, npcs: &Npcs, world: &World, ox: f64, oy: f64, eye: Vec3, forward: Vec3, seconds: f64) {
        if !npcs.on {
            self.figures.clear();
            return;
        }
        let dt = (seconds - self.last).max(0.0).min(0.1) as f32;
        self.last = seconds;
        // who may be seen, the nearest first
        let mut near: Vec<(f64, usize)> = Vec::new();
        for i in 0..npcs.list.len() {
            if npcs.list[i].hidden || matches!(npcs.list[i].air, Air::Aboard { .. }) {
                continue;
            }
            let p = npcs.list[i].place();
            let at = Vec3::new(((p[0] - ox) * 0.01) as f32, (p[2] * 0.01) as f32, ((p[1] - oy) * 0.01) as f32);
            let to = at - eye;
            let far = (to.x as f64) * (to.x as f64) + (to.z as f64) * (to.z as f64);
            let far = far.sqrt() * 100.0;
            if far <= DRAWN && to.dot(forward) >= -1.5 {
                near.push((far, i));
            }
        }
        near.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        near.truncate(MOST);
        for f in self.figures.iter_mut() {
            f.shown = false;
        }
        let mut made = false; // a mesh a frame, no more: building one takes long
        for k in 0..near.len() {
            let n = &npcs.list[near[k].1];
            let at = match self.figures.iter().position(|f| f.id == n.id) {
                Some(j) => j,
                None => {
                    if made {
                        continue;
                    }
                    made = true;
                    let mut ch = Character::new();
                    ch.outfit = dress(n);
                    ch.chosen = ch.outfit;
                    ch.mien = n.mien;
                    ch.set_rich(true);
                    ch.motion.begin_at((n.id % 97) as f32 * 1.37);
                    self.figures.push(Figure { id: n.id, ch: ch, far: 0.0, shown: false, blend: StanceBlend::new(), held: None, swung: 10.0, swings: 0, seen: 0.0, fresh: true });
                    self.figures.len() - 1
                }
            };
            let act = self.act;
            let f = &mut self.figures[at];
            f.far = near[k].0;
            f.shown = true;
            if f.fresh || seconds - f.seen > STALE || seconds < f.seen {
                f.fresh = true;
            }
            f.seen = seconds;
            // what it wears may change (a cap picked up, a dead one searched)
            let wears = dress(n);
            if f.ch.outfit != wears && !made {
                made = true;
                f.ch.wear(wears);
            }
            f.ch.set_mien(n.mien);
            f.step(n, npcs.between(), world, act, dt, seconds);
        }
        // drop what is not used any more
        self.figures.retain(|f| seconds - f.seen < UNUSED && npcs.at(f.id).is_some());
        self.figures.sort_by(|a, b| b.shown.cmp(&a.shown).then(a.far.partial_cmp(&b.far).unwrap_or(std::cmp::Ordering::Equal)));
        self.figures.truncate(KEPT);
    }

    // The weapons in their hands and the flashes at their muzzles.
    pub fn weapons(&self, ox: f64, oy: f64, out: &mut Batch) {
        for f in self.figures.iter() {
            if !f.shown {
                continue;
            }
            if let Some(h) = f.held {
                let at = Vec3::new(((h.at[0] - ox) * 0.01) as f32, (h.at[2] * 0.01) as f32, ((h.at[1] - oy) * 0.01) as f32);
                let from = out.mats.len();
                survive_held::draw_action(out, h.weapon, at, h.forward, h.up, h.shot, h.reload, h.empty, [None; SLOTS], false);
                // (as the player's: the look thins out what is plain between the camera and the player)
                if h.outdoors {
                    survive_held::keep_whole(out, from);
                }
            }
        }
        if !self.soft {
            for f in self.flashes() {
                f.build(ox, oy, out);
            }
        }
    }

    // The flashes of their shots and the light they leave, as of the last update.
    pub fn flashes(&self) -> Vec<MuzzleFlash> {
        let mut all = Vec::new();
        for f in self.figures.iter().filter(|f| f.shown) {
            if let Some(h) = f.held {
                if weapon::def(h.weapon).gun && h.weapon != weapon::CROSSBOW && (h.shot as f64) < survive_held::GLOW_LIFE {
                    let (x, y) = survive_held::muzzle(h.weapon);
                    let d = h.forward * x + h.up * y;
                    let at = [h.at[0] + d.x as f64, h.at[1] + d.z as f64, h.at[2] + d.y as f64];
                    all.push(MuzzleFlash { weapon: h.weapon, at: at, forward: h.forward.normalized(), age: h.shot as f64, sights: false });
                }
            }
        }
        all
    }

    // What stands over the heads this frame: (where, the text, is it for who watches).
    pub fn labels(&self, npcs: &Npcs) -> Vec<([f64; 3], String, bool)> {
        let mut all = Vec::new();
        for f in self.figures.iter() {
            if !f.shown {
                continue;
            }
            let i = match npcs.at(f.id) {
                Some(i) => i,
                None => continue,
            };
            let n = &npcs.list[i];
            let dead = n.dead || self.act.dead;
            let up = if dead { 0.4 } else { 1.2 - 0.3 * f.ch.crouch as f64 };
            let mut at = [f.ch.x, f.ch.y, f.ch.z + (PLAYER_HEIGHT as f64) * up];
            let said = if self.act.say { npcio::WARN } else if n.said_t > 0.0 { n.said } else { npcio::NOTHING };
            if let Some(w) = words(said, n.id, n.nature != Nature::Hostile && !n.eyes.grudges.is_empty()) {
                if !dead && f.far <= HEARD {
                    all.push((at, w.to_string(), false));
                    at[2] += 9.0; // (the other line above it)
                }
            }
            if (self.watch || npcs.watch) && f.far <= HEARD {
                all.push((at, watched(n), true));
            }
        }
        all
    }
}

impl Figure {
    // One frame of one figure: where it is between two steps, its gait, its arms and what they hold.
    fn step(&mut self, n: &Npc, between: f64, world: &World, act: Act, dt: f32, seconds: f64) {
        let (a, b) = (n.before.place(), n.feet.place());
        let jumped = (b[0] - a[0]).abs() > JUMP || (b[1] - a[1]).abs() > JUMP || (b[2] - a[2]).abs() > JUMP;
        let t = if jumped { 1.0 } else { between };
        let lerp = |p: u32, q: u32| f32::from_bits(p) + (f32::from_bits(q) - f32::from_bits(p)) * t as f32;
        let turn = |p: u32, q: u32| wrap_angle(f32::from_bits(p) + wrap_angle(f32::from_bits(q) - f32::from_bits(p)) * t as f32);
        let mut at = [0.0; 3];
        for i in 0..3 {
            at[i] = a[i] + (b[i] - a[i]) * t;
        }
        let side = if act.side { PI * 0.5 } else { 0.0 };
        let dead = n.dead || act.dead;
        let fresh = self.fresh;
        self.fresh = false;
        let yaw = wrap_angle(turn(n.before.yaw, n.feet.yaw) + side);
        let ch = &mut self.ch;
        if fresh {
            ch.place(at[0], at[1], yaw);
            self.blend.reset();
            self.swung = n.hands.swung as f32;
        }
        if let (Air::Falls { dive, .. }, false) = (n.air, dead) {
            let d = Falling { who: 0, x: at[0], y: at[1], z: at[2], yaw: yaw as f64, tip: dive.tip, turn: dive.turn, open: dive.open, brakes: dive.brakes };
            flightshown::pose_diver(world, ch, &d, seconds as f32 + n.id as f32 * 0.7, dt);
            self.held = None;
            return;
        }
        ch.set_rig(false);
        ch.falling = None;
        ch.stand_as(&n.feet, world);
        ch.x = at[0];
        ch.y = at[1];
        ch.z = at[2];
        ch.yaw = yaw;
        ch.speed = lerp(n.before.speed, n.feet.speed);
        if act.run {
            ch.speed = 300.0;
            ch.aside = 0.0;
            ch.legs = 0.0;
        }
        if act.sneak {
            ch.sneaking = true;
        }
        if dead {
            ch.speed = 0.0;
            ch.aside = 0.0;
            ch.legs = 0.0;
            ch.sneaking = false;
        }
        let w = if dead { weapon::FISTS } else { n.hands.weapon };
        let def = weapon::def(w);
        let shot = if act.shoot { 0.02 } else { n.hands.shot };
        let swung = n.hands.swung as f32;
        if swung < self.swung {
            self.swings = self.swings.wrapping_add(1);
        }
        self.swung = swung;
        let aims = !dead && (n.aims || act.aim || act.shoot);
        let reload = if act.reload {
            0.4
        } else if n.hands.reload > 0.0 && def.reload > 0.0 {
            (1.0 - n.hands.reload / def.reload) as f32
        } else {
            -1.0
        };
        if dead {
            if !ch.motion.dead {
                ch.motion.dead = true;
                ch.arms = Overlay::none();
                // one that already lay there when it came into view does not fall again
                if fresh {
                    let long = (n.down as f32).max(if act.dead { 3.0 } else { 0.0 }).min(3.0);
                    let mut gone = 0.0;
                    while gone < long {
                        ch.animate(0.1);
                        gone += 0.1;
                    }
                }
            }
        } else {
            ch.motion.dead = false;
        }
        ch.animate(dt);
        ch.float(world, seconds, dt);
        ch.settle(world, dt);
        self.held = None;
        if dead {
            ch.motion.arms_at(weapon::FISTS, 10.0, 0, 10.0);
            ch.arms = Overlay::none();
            ch.invalidate_pose();
            return;
        }
        // the arms, as survive_fight.rs (pose_hands) has the player's: where it looks, in the figure's own space
        let look = wrap_angle(n.look + side - ch.yaw);
        let rise = n.pitch.max(-1.0).min(1.0);
        let holding = Holding {
            weapon: w,
            aim: Vec3::new(0.0, 0.0, 1.0),
            raised: def.gun && (aims || shot < RAISED),
            reload: reload,
            swung: swung,
            swings: self.swings,
            met: false,
            shot: shot as f32,
            upm: ch.units_per_metre(),
            speed: ch.speed,
            sprint: n.sprints || act.run,
            crouch: ch.crouch,
            phase: ch.stride().unwrap_or(0.0),
            time: seconds as f32,
            on: [None; SLOTS],
            close: 0.0,
            give: 0.0,
            caught: (-1.0, 0.0),
        };
        let aside = atan2(sin(look), cos(look));
        let (holding, stance) = survive_held::arms_now(&mut self.blend, holding, aside, rise, dt, fresh);
        ch.motion.arms_at(w, holding.swung, holding.swings, holding.shot);
        ch.arms = stance.arms;
        ch.invalidate_pose();
        if w == weapon::FISTS {
            return;
        }
        let model = ch.pose(ch.x, ch.y);
        let bones = ch.bones();
        if bones.len() <= HAND_R {
            return;
        }
        let wrist = bones[HAND_R].transform_point(Vec3::ZERO);
        let along = bones[HAND_R].transform_dir(Vec3::new(0.0, 1.0, 0.0)).normalized();
        let grip = model.transform_point(wrist + along * PALM);
        let turned = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), ch.yaw + PI);
        let (forward, up) = match ch.held {
            Some(h) if !def.gun => (model.transform_dir(h.haft).normalized(), model.transform_dir(h.top).normalized()),
            _ => (turned.rotate(stance.forward), turned.rotate(stance.up)),
        };
        let grip = grip - model.transform_dir(survive_held::hand_motion(holding, stance.forward, stance.up));
        let place = [ch.x + (grip.x as f64) * 100.0, ch.y + (grip.z as f64) * 100.0, (grip.y as f64) * 100.0];
        let outdoors = !world.indoors(ch.x, ch.y, ch.z + 30.0);
        self.held = Some(InHand { weapon: w, at: place, forward: forward, up: up, shot: shot as f32, reload: reload, empty: n.hands.loaded[w as usize] == 0, outdoors: outdoors });
    }
}
