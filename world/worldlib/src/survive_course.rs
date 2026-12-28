// survive_course - the course of a siege (survival::siege::Course; docs/design/destruction.md, "Sieges"): when one begins, who belongs to it, where
// each stands while they gather and in the lulls, who goes up to try a way, the assaults, and how it ends with its thanks. The zombies walk, choose
// their ways and beat on them as ever (survive_foes.rs): this only tells them when to come, where to wait and when to fall back. Arcade's; a siege
// is not kept. Ours, not ZombieGame's.

use fang::math::{atan2, cos, sin, PI, TWO_PI};
use survival::craft;
use survival::foe;
use survival::senses::{self, Mind};
use survival::siege::{self, End, Place, Turn};
use worldgen::hash::mixed;

use crate::carbox;
use crate::digest::Mix;
use crate::housewalk::{to_local, to_world, HouseWalk};
use crate::obstacle::Obstacle;
use crate::survive::{Aim, EventKind, Step, Survival};
use crate::survive_director::{AFTER_SIEGE, BROKEN_HEALTH};
use crate::survive_foes::{house_at, open_house};
use crate::survive_ownsiege::{OwnHouse, Target};
use crate::town::HouseSpec;
use crate::world::World;

// What one of them is told.
pub const NONE: u8 = 0;  // nothing: it goes as ever
pub const WAIT: u8 = 1;  // to its post, and stands there
pub const TRY: u8 = 2;   // up to a way in that has not been tried, to beat on it for a while
pub const STORM: u8 = 3; // into the house

const POSTS: usize = 12;      // places looked at for one to stand in
const POST_CLEAR: f64 = 45.0; // between two of them
const AT_POST: f64 = 45.0;    // who is so near its post has come
const HELD: f64 = 5.0;        // seconds without coming nearer after which it is given another,
const MOVES: u8 = 2;          // so many times; then it stands where it is
const AROUND: f64 = 4.712388980384689; // the three sides from which they came, as an angle
const GOLDEN: f64 = 0.6180339887498949;
const BY_LAMP: f64 = 200.0;   // nobody waits nearer a street lamp than this,
const BY_FIRE: f64 = 400.0;   // nor a fire
const GROAN_EVERY: f64 = 1.4;
const BRUTE_FAR: f64 = 260.0; // a brute comes so much farther off than the posts
const CALLED: usize = 12;     // the console's `siege` with no number,
pub const CALLED_MOST: usize = 40;
const CALL_FROM: f64 = 900.0; // whom it calls appear so far off the house,
const CALL_SPREAD: f64 = 300.0;
const CALL_FOR: f64 = 20.0;   // and it gives up finding places after this
const GOES: f64 = 400.0;      // who is left when it ends goes so much farther off than its post,
const GOES_FOR: f64 = 20.0;   // and takes no notice for so long

#[derive(Clone, Copy)]
pub struct Order {
    pub kind: u8,
    pub x: f64,
    pub y: f64,
    pub target: Option<Target>, // of a house that is built: the piece it is to beat on
}

impl Order {
    pub fn none() -> Order {
        Order { kind: NONE, x: 0.0, y: 0.0, target: None }
    }
}

#[derive(Clone, Copy)]
pub struct Member {
    pub id: u32,
    pub order: u8,
    pub post: (f64, f64),
    pub there: bool, // it has come to its post, or as near as it gets
    best: f64,       // the least way it has had to go to it,
    idle: f64,       // the seconds since it last came nearer,
    moved: u8,       // and how often it has been given another
    tried: bool,     // it has been up to try
    since: f64,      // of one that tries: the seconds since it set out,
    beat: f64,       // and those it has beaten
    wave: bool,      // it was up when the assault that is on began
    pub target: Option<Target>, // as in its order
}

// The house: one of a town, or one that the player has built (survive_ownsiege.rs).
pub enum Home {
    Town(HouseSpec),
    Own(OwnHouse),
}

pub struct Course {
    pub rules: siege::Course,
    pub(crate) of: Home, // the house
    foot: [f64; 4],      // its footprint in its own frame: a0, a1, f0, f1
    floor: f64,
    pub mid: (f64, f64), // its middle
    pub members: Vec<Member>,
    pub down: u32,       // who of them has fallen,
    gone: u32,           // and who is simply no longer there
    began: u32,
    fallen: u32,
    from: f32,           // the angle from the house that they came from
    posts: u32,          // how many posts have been given out
    next_try: f64,
    pub tried: Vec<Place>, // the ways that have been tried,
    pub storm: Vec<Place>, // and those the assault goes for;
    pub tried_at: Vec<[f64; 3]>, // the same of a house that is built: the pieces
    pub goes: Vec<Target>,
    pub beats: Vec<(u32, Place, f64)>, // of this step: who of those that try beats on what, which bears so many blows
    groan: f64,
    groans: u32,
    pub got_in: bool,
    pub home: bool,      // the player is in the house; while he is not, and nobody has noticed, they stay by it
    brute: bool,         // one has been sent for
    called: usize,       // of the console's: how many are still to appear,
    calling: f64,        // and for how long it has been at it
}

fn flat(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    ((ax - bx) * (ax - bx) + (ay - by) * (ay - by)).sqrt()
}

impl Course {
    fn new(h: &HouseWalk) -> Course {
        let mid = to_world(&h.spec, (h.a0 + h.a1) * 0.5, (h.f0 + h.f1) * 0.5);
        Course::of(Home::Town(h.spec), [h.a0, h.a1, h.f0, h.f1], h.floor_z(0), mid)
    }

    // Round the built house that (x, y, z) is in a room of.
    fn own(world: &World, x: f64, y: f64, z: f64) -> Option<Course> {
        let (h, foot) = OwnHouse::of(world, x, y, z)?;
        let mid = h.g.world((foot[0] + foot[1]) * 0.5, (foot[2] + foot[3]) * 0.5);
        let floor = h.floor;
        Some(Course::of(Home::Own(h), foot, floor, mid))
    }

    fn of(of: Home, foot: [f64; 4], floor: f64, mid: (f64, f64)) -> Course {
        let lot = match &of {
            Home::Town(s) => (s.lcx, s.lcy),
            Home::Own(_) => mid,
        };
        let from = (mixed(lot.0, lot.1, 6100) * TWO_PI as f64) as f32;
        Course { rules: siege::Course::new(), of: of, foot: foot, floor: floor, mid: mid, members: Vec::new(), down: 0, gone: 0, began: 0, fallen: 0, from: from, posts: 0, next_try: 0.0, tried: Vec::new(), storm: Vec::new(), tried_at: Vec::new(), goes: Vec::new(), beats: Vec::new(), groan: 0.0, groans: 0, got_in: false, home: true, brute: false, called: 0, calling: 0.0 }
    }

    pub fn lot(&self) -> (f64, f64) {
        match &self.of {
            Home::Town(s) => (s.lcx, s.lcy),
            Home::Own(_) => self.mid,
        }
    }

    fn local(&self, x: f64, y: f64) -> (f64, f64) {
        match &self.of {
            Home::Town(s) => to_local(s, x, y),
            Home::Own(h) => h.g.local(x, y),
        }
    }

    // Is somebody at (x, y, z) in the house?
    pub fn inside(&self, world: &World, x: f64, y: f64, z: f64) -> bool {
        match &self.of {
            Home::Town(s) => {
                let house = open_house(world, s.lcx, s.lcy);
                house.is_some() && house_at(world, x, y, z) == house
            }
            Home::Own(h) => h.holds(world, x, y, z),
        }
    }

    pub fn member(&self, id: u32) -> Option<usize> {
        for i in 0..self.members.len() {
            if self.members[i].id == id {
                return Some(i);
            }
        }
        None
    }

    // Where a ray from the house's middle at `angle` leaves its footprint, and `far` on.
    fn out_from(&self, angle: f64, far: f64) -> (f64, f64) {
        let (dx, dy) = (cos(angle as f32) as f64, sin(angle as f32) as f64);
        let p = self.local(self.mid.0, self.mid.1);
        let q = self.local(self.mid.0 + dx, self.mid.1 + dy);
        let (du, dv) = (q.0 - p.0, q.1 - p.1);
        let (a0, a1, f0, f1) = (self.foot[0], self.foot[1], self.foot[2], self.foot[3]);
        let along = if du > 1.0e-9 { (a1 - p.0) / du } else if du < -1.0e-9 { (a0 - p.0) / du } else { 1.0e9 };
        let across = if dv > 1.0e-9 { (f1 - p.1) / dv } else if dv < -1.0e-9 { (f0 - p.1) / dv } else { 1.0e9 };
        let d = along.min(across) + far;
        (self.mid.0 + dx * d, self.mid.1 + dy * d)
    }

    fn mix_member(e: &Member, m: &mut Mix) {
        m.int(e.id as i64);
        m.int(e.order as i64);
        m.long(e.post.0);
        m.long(e.post.1);
        m.flag(e.there);
        m.flag(e.tried);
        m.flag(e.wave);
        m.long(e.idle);
        m.long(e.since);
        m.long(e.beat);
        if let Some(t) = e.target {
            m.long(t.at[0]);
            m.long(t.at[1]);
        }
    }

    pub(crate) fn mix(&self, m: &mut Mix) {
        let r = &self.rules;
        m.int(r.phase as i64);
        m.int(r.waves as i64);
        m.long(r.t);
        m.long(r.away);
        m.long(r.unseen);
        m.flag(r.followed);
        m.long(self.lot().0);
        m.long(self.lot().1);
        for e in self.members.iter() {
            Course::mix_member(e, m);
        }
        m.int(self.down as i64);
        m.int(self.gone as i64);
        m.int(self.began as i64);
        m.int(self.fallen as i64);
        m.long(self.next_try);
        m.long(self.groan);
        m.flag(self.got_in);
        m.flag(self.home);
        m.int(self.called as i64);
    }
}

impl Survival {
    // The console's `siege [N]` and `siege end`.
    pub(crate) fn siege_command(&mut self, arg: &str) -> String {
        if arg == "end" {
            return match self.course.take() {
                Some(c) => {
                    self.send_away(&c);
                    "the siege is over".to_string()
                }
                None => "there is no siege".to_string(),
            };
        }
        let n = if arg.is_empty() {
            CALLED
        } else {
            match arg.parse::<usize>() {
                Ok(n) if n > 0 => n.min(CALLED_MOST),
                _ => return "siege N, or siege end".to_string(),
            }
        };
        if !self.player.indoors || !self.player.on_foot {
            return "get into a house first".to_string();
        }
        self.siege_asked = n;
        "they are coming".to_string()
    }

    // A siege begins when a horde or a pulse of the night's pack of LEAST or more has come for one who is in a house.
    fn course_begins(&mut self, world: &World) {
        let came = self.events.iter().any(|e| (e.kind == EventKind::Horde || e.kind == EventKind::Pack) && e.amount >= siege::LEAST as f64);
        let asked = self.siege_asked;
        if !came && asked == 0 {
            return;
        }
        self.siege_asked = 0;
        let p = self.player;
        if !(p.on_foot && p.indoors) {
            return;
        }
        let mut c = match house_at(world, p.x, p.y, p.z) {
            Some((slot, k)) => Course::new(&world.slots[slot].open[k]),
            None => match Course::own(world, p.x, p.y, p.z) {
                Some(c) => c,
                None => return,
            },
        };
        c.called = asked;
        // where they came from: the middle of those who are on their way
        let (mut x, mut y, mut n) = (0.0, 0.0, 0);
        for z in self.foes.list.iter() {
            if z.alive() && (z.pack || self.director.members.contains(&z.id)) {
                x += z.x;
                y += z.y;
                n += 1;
            }
        }
        if n > 0 && flat(x / n as f64, y / n as f64, c.mid.0, c.mid.1) > 1.0 {
            c.from = atan2((y / n as f64 - c.mid.1) as f32, (x / n as f64 - c.mid.0) as f32);
        }
        self.course = Some(c);
    }

    // Called once a step, after the night and the director have brought whom they bring.
    pub fn course_step(&mut self, s: &Step, world: &World) {
        if !self.mode.sieges {
            return;
        }
        let begins = self.course.is_none();
        if begins {
            self.course_begins(world);
        }
        let mut c = match self.course.take() {
            Some(c) => c,
            None => return,
        };
        if !begins && self.siege_asked > 0 {
            c.called = (c.called + self.siege_asked).min(CALLED_MOST);
            c.calling = 0.0;
            self.siege_asked = 0;
        }
        self.course_calls(&mut c, s.dt, world, &s.aim);
        self.course_joins(&mut c, world);
        if begins {
            let n = c.members.len() as f64;
            self.event(EventKind::SiegeBegins, c.mid.0, c.mid.1, c.floor, n);
        }
        let seen = self.course_counts(&mut c, world);
        if let Some(turn) = c.rules.step(s.dt, &seen) {
            if let Turn::Over(end) = turn {
                self.course_over(&c, end, world);
                return;
            }
            self.course_turns(&mut c, turn, world);
        }
        let pending = self.course_pending(&c);
        if c.members.is_empty() && pending == 0 {
            // (broken only if they fell: nobody is thanked for those who are just not there any more)
            self.course_over(&c, if c.down > 0 && c.gone == 0 { End::Broken } else { End::Lost }, world);
            return;
        }
        self.course_tries(&mut c, s.dt, world);
        self.own_targets(&mut c, world);
        self.course_posts(&mut c, s.dt, world);
        self.course_groans(&mut c, s.dt);
        c.beats.clear();
        self.course = Some(c);
    }

    // How many are still to appear.
    fn course_pending(&self, c: &Course) -> usize {
        let horde = if self.director.horde { self.director.coming } else { 0 };
        let pack = if self.night.out { self.night.waiting } else { 0 };
        horde + pack + c.called
    }

    // The console's: they appear out of sight, one side of the house more than the others.
    fn course_calls(&mut self, c: &mut Course, dt: f64, world: &World, aim: &Aim) {
        if c.called == 0 {
            return;
        }
        c.calling += dt;
        if c.calling > CALL_FOR {
            c.called = 0;
            return;
        }
        let tick = (c.calling * 60.0 + 0.5).floor();
        for k in 0..8 {
            if c.called == 0 || self.foes.awake() >= foe::AWAKE_CAP {
                break;
            }
            let turn = mixed(tick, k as f64, 6101) - 0.5;
            let angle = c.from as f64 + turn * 2.0 * (1.0 + c.calling * 0.3).min(PI as f64);
            let (x, y) = c.out_from(angle, CALL_FROM + CALL_SPREAD * mixed(tick, k as f64, 6102));
            if !self.arrival_ok(world, aim, x, y, foe::def(foe::WALKER).radius) {
                continue;
            }
            let z = world.footing(x, y);
            let yaw = atan2((x - c.mid.0) as f32, (y - c.mid.1) as f32);
            let id = self.foes.spawn(foe::WALKER, x, y, z, yaw, Mind::Hunt, false);
            self.course_takes(c, id, world);
            c.called -= 1;
        }
    }

    // The horde's and the night's pack become the siege's.
    fn course_joins(&mut self, c: &mut Course, world: &World) {
        let mut ids: Vec<u32> = Vec::new();
        for i in 0..self.director.members.len() {
            ids.push(self.director.members[i]);
        }
        // (the siege has its own thanks: the horde has none)
        self.director.members.clear();
        for z in self.foes.list.iter() {
            if z.pack && z.alive() {
                ids.push(z.id);
            }
        }
        for &id in ids.iter() {
            if c.member(id).is_none() && self.foes.list.iter().any(|z| z.id == id && z.alive()) {
                self.course_takes(c, id, world);
            }
        }
    }

    fn course_takes(&mut self, c: &mut Course, id: u32, world: &World) {
        let post = self.course_post(c, world);
        let storms = c.rules.phase == siege::ASSAULT;
        c.members.push(Member { id: id, order: if storms { STORM } else { WAIT }, post: post, there: false, best: 1.0e9, idle: 0.0, moved: 0, tried: false, since: 0.0, beat: 0.0, wave: false, target: None });
    }

    // The next post: round the three sides of the house that look to where they came from, out of the light, with the house in sight.
    fn course_post(&mut self, c: &mut Course, world: &World) -> (f64, f64) {
        let n = c.posts;
        c.posts += 1;
        let turns = n as f64 * GOLDEN;
        let spread = turns - turns.floor() - 0.5;
        let angle = c.from as f64 + spread * AROUND;
        let far = siege::GATHER_FROM + (siege::GATHER_TO - siege::GATHER_FROM) * mixed(c.lot().0 + n as f64, c.lot().1, 6103);
        for k in 0..POSTS {
            let aside = 0.17 * ((k + 1) / 2) as f64 * if k % 2 == 1 { 1.0 } else { -1.0 };
            let step = siege::GATHER_TO - siege::GATHER_FROM;
            let on = far - siege::GATHER_FROM + 0.37 * step * k as f64;
            let at = siege::GATHER_FROM + on - (on / step).floor() * step;
            let (x, y) = c.out_from(angle + aside, at);
            if c.members.iter().all(|e| flat(e.post.0, e.post.1, x, y) >= POST_CLEAR) && self.course_stands(c, world, x, y) {
                return (x, y);
            }
        }
        c.out_from(angle, far)
    }

    // May one wait at (x, y)?
    fn course_stands(&mut self, c: &Course, world: &World, x: f64, y: f64) -> bool {
        if !world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
            return false;
        }
        let z = world.footing(x, y);
        if z < world.water(x, y) || world.indoors(x, y, z + 30.0) || world.inside_building(x, y, z + 10.0, &mut self.scratch) {
            return false;
        }
        let (mut cx, mut cy) = (x, y);
        if world.collide_circle(&mut cx, &mut cy, 20.0, z, &mut self.scratch) || self.course_lit(world, x, y) {
            return false;
        }
        // the house in sight: nothing before its walls
        let eye = [x, y, z + 45.0];
        match world.sight_blocked(eye, [c.mid.0, c.mid.1, c.floor + 45.0], &mut self.scratch) {
            Some(t) => {
                let p = c.local(x + (c.mid.0 - x) * t, y + (c.mid.1 - y) * t);
                let (a0, a1, f0, f1) = (c.foot[0], c.foot[1], c.foot[2], c.foot[3]);
                p.0 > a0 - 30.0 && p.0 < a1 + 30.0 && p.1 > f0 - 30.0 && p.1 < f1 + 30.0
            }
            None => true,
        }
    }

    // Is (x, y) in the light of a lamp or a fire?
    pub fn course_lit(&mut self, world: &World, x: f64, y: f64) -> bool {
        if self.craft.props.iter().any(|p| p.kind == craft::PROP_CAMPFIRE && p.on && flat(p.x, p.y, x, y) < BY_FIRE) {
            return true;
        }
        if self.fires.burning.iter().any(|f| flat(f.x, f.y, x, y) < BY_FIRE) || self.blaze.parts.iter().any(|p| p.alight() && p.off(x, y) < BY_FIRE) {
            return true;
        }
        let mut near: Vec<Obstacle> = Vec::new();
        world.obstacles_near(x, y, BY_LAMP, &mut near);
        near.iter().any(|o| carbox::is_lamp(o) && flat(o.x, o.y, x, y) < BY_LAMP)
    }

    // Who has fallen or gone, and what the course is to be told.
    fn course_counts(&mut self, c: &mut Course, world: &World) -> siege::Seen {
        let p = self.player;
        let home = p.on_foot && !self.dead && c.inside(world, p.x, p.y, p.z);
        let shot = self.events.iter().any(|e| e.kind == EventKind::Shot || e.kind == EventKind::Explodes || e.kind == EventKind::NpcShot);
        // (who drives off is heard by all; on foot, by who is near enough to hear the steps or the shot)
        let step = if p.moving { senses::footstep_radius(p.sneaking, p.sprinting) } else { 0.0 };
        let heard = if shot { senses::NOISE_SHOT } else { step };
        let mut noticed = !p.on_foot;
        let mut loud = shot;
        let mut there = true;
        let mut k = 0;
        while k < c.members.len() {
            let id = c.members[k].id;
            let z = self.foes.list.iter().find(|z| z.id == id);
            let (up, gone) = match z {
                Some(z) => (z.alive(), false),
                None => (false, true),
            };
            if !up {
                if !gone {
                    c.down += 1;
                    if c.members[k].wave {
                        c.fallen += 1;
                    }
                } else {
                    c.gone += 1;
                    if c.members[k].wave {
                        c.began = c.began.saturating_sub(1);
                    }
                }
                c.members.remove(k);
                continue;
            }
            if let Some(z) = z {
                let d = flat(z.x, z.y, p.x, p.y);
                noticed = noticed || (z.sees && d <= senses::SIGHT) || d <= heard;
                loud = loud || (z.sees && d < siege::SEEN_NEAR);
                there = there && c.members[k].there;
                c.got_in = c.got_in || c.inside(world, z.x, z.y, z.z);
            }
            k += 1;
        }
        let dawn = self.events.iter().any(|e| e.kind == EventKind::Dawn);
        let all = there && self.course_pending(c) == 0 && !c.members.is_empty();
        c.home = home;
        siege::Seen { home: home, noticed: noticed, loud: loud, there: all, came: c.members.len() as u32 + c.down, down: c.down, began: c.began, fallen: c.fallen, dawn: dawn }
    }

    fn course_turns(&mut self, c: &mut Course, turn: Turn, world: &World) {
        if turn == Turn::Testing {
            c.next_try = 0.0;
        } else if turn == Turn::Lull {
            for e in c.members.iter_mut() {
                e.order = WAIT;
                e.there = false;
                e.best = 1.0e9;
                e.idle = 0.0;
                e.moved = 0;
                e.wave = false;
                e.target = None;
            }
            self.event(EventKind::SiegeLull, c.mid.0, c.mid.1, c.floor, 0.0);
        } else if turn == Turn::Assault {
            if self.night.nights >= siege::BRUTE_NIGHT {
                self.course_brute(c, world);
            }
            let (mut x, mut y) = (0.0, 0.0);
            let mut n = 0;
            for e in c.members.iter_mut() {
                e.order = STORM;
                e.wave = true;
                if let Some(z) = self.foes.list.iter_mut().find(|z| z.id == e.id) {
                    x += z.x;
                    y += z.y;
                    n += 1;
                    z.siege.way = siege::NONE; // everybody chooses anew
                }
            }
            c.began = c.members.len() as u32;
            c.fallen = 0;
            let from = if n > 0 { (x / n as f64, y / n as f64) } else { c.mid };
            let p = self.player;
            c.storm = self.siege_cheapest(world, c.lot(), from, (p.x, p.y, p.z), siege::places(c.members.len()));
            self.own_storm(c, world, from, siege::places(c.members.len()));
            let at = c.out_from(c.from as f64, siege::GATHER_FROM);
            let z = world.footing(at.0, at.1);
            self.event(EventKind::SiegeAssault, at.0, at.1, z, c.rules.waves as f64);
        }
    }

    // A brute with the assault, if none is of the siege yet: it comes from farther off than the others wait.
    fn course_brute(&mut self, c: &mut Course, world: &World) {
        let has = c.members.iter().any(|e| self.foes.list.iter().any(|z| z.id == e.id && z.kind == foe::BRUTE));
        if has || c.brute {
            return;
        }
        for k in 0..16 {
            let angle = c.from as f64 + (mixed(c.lot().0 + k as f64, c.lot().1, 6104) - 0.5) * AROUND;
            let (x, y) = c.out_from(angle, siege::GATHER_TO + BRUTE_FAR);
            if !self.course_stands_clear(world, x, y, foe::def(foe::BRUTE).radius) {
                continue;
            }
            let z = world.footing(x, y);
            let yaw = atan2((x - c.mid.0) as f32, (y - c.mid.1) as f32);
            let id = self.foes.spawn(foe::BRUTE, x, y, z, yaw, Mind::Hunt, false);
            self.director.brutes.push(id);
            self.event(EventKind::Brute, x, y, z, 1.0);
            self.course_takes(c, id, world);
            c.brute = true;
            return;
        }
    }

    // Room for a body of radius r out of doors.
    fn course_stands_clear(&mut self, world: &World, x: f64, y: f64, r: f64) -> bool {
        if !world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
            return false;
        }
        let z = world.footing(x, y);
        let (mut cx, mut cy) = (x, y);
        z >= world.water(x, y) && !world.indoors(x, y, z + 30.0) && !world.inside_building(x, y, z + 10.0, &mut self.scratch) && !world.collide_circle(&mut cx, &mut cy, r + 3.0, z, &mut self.scratch)
    }

    // While they try the doors: one after another goes up, beats on its way for a while, and falls back unless that is nearly open.
    fn course_tries(&mut self, c: &mut Course, dt: f64, world: &World) {
        if c.rules.followed {
            return;
        }
        for i in 0..c.members.len() {
            if c.members[i].order != TRY {
                continue;
            }
            let id = c.members[i].id;
            c.members[i].since += dt;
            let beat = c.beats.iter().find(|b| b.0 == id).copied();
            // (one that has got in stays)
            if let Some(z) = self.foes.list.iter().find(|z| z.id == id) {
                if c.inside(world, z.x, z.y, z.z) {
                    c.members[i].order = STORM;
                    continue;
                }
                let p = z.siege;
                if p.way != siege::NONE && !c.tried.iter().any(|t| t.same(&p)) {
                    c.tried.push(p);
                }
            }
            if let Some(b) = beat {
                c.members[i].beat += dt;
                if c.members[i].beat >= siege::TRY_FOR {
                    if b.2 <= siege::NEARLY {
                        c.members[i].order = STORM;
                    } else {
                        self.course_back(c, i);
                    }
                }
            } else if c.members[i].beat == 0.0 && c.members[i].since >= siege::TRY_MOST {
                self.course_back(c, i);
            }
        }
        if c.rules.phase != siege::TESTING || !c.home {
            return;
        }
        c.next_try -= dt;
        if c.next_try > 0.0 {
            return;
        }
        // the one nearest the house that has not been up yet
        let mut best = 1.0e12;
        let mut pick = None;
        for i in 0..c.members.len() {
            let e = c.members[i];
            if e.order != WAIT || e.tried {
                continue;
            }
            if let Some(z) = self.foes.list.iter().find(|z| z.id == e.id) {
                let d = flat(z.x, z.y, c.mid.0, c.mid.1);
                if d < best && z.kind != foe::BRUTE {
                    best = d;
                    pick = Some(i);
                }
            }
        }
        if let Some(i) = pick {
            c.members[i].order = TRY;
            c.members[i].tried = true;
            c.members[i].since = 0.0;
            c.members[i].beat = 0.0;
            let id = c.members[i].id;
            if let Some(z) = self.foes.list.iter_mut().find(|z| z.id == id) {
                z.siege.way = siege::NONE;
            }
            c.next_try = siege::TRY_GAP + siege::TRY_SPREAD * mixed(c.lot().0 + id as f64, c.lot().1, 6105);
        }
    }

    // Member `i` falls back to its post.
    fn course_back(&mut self, c: &mut Course, i: usize) {
        c.members[i].order = WAIT;
        c.members[i].there = false;
        c.members[i].best = 1.0e9;
        c.members[i].idle = 0.0;
        c.members[i].target = None;
    }

    // Who has come to its post, and who is held up on the way to it: that one gets another, and in the end stands where it is.
    fn course_posts(&mut self, c: &mut Course, dt: f64, world: &World) {
        if c.rules.followed {
            return;
        }
        for i in 0..c.members.len() {
            let e = c.members[i];
            if e.order != WAIT || e.there {
                continue;
            }
            let at = match self.foes.list.iter().find(|z| z.id == e.id) {
                Some(z) => (z.x, z.y),
                None => continue,
            };
            let d = flat(at.0, at.1, e.post.0, e.post.1);
            if d < AT_POST {
                c.members[i].there = true;
            } else if d < e.best - 6.0 {
                c.members[i].best = d;
                c.members[i].idle = 0.0;
            } else {
                c.members[i].idle += dt;
                if c.members[i].idle >= HELD {
                    c.members[i].idle = 0.0;
                    c.members[i].best = 1.0e9;
                    if e.moved < MOVES {
                        c.members[i].moved += 1;
                        let post = self.course_post(c, world);
                        c.members[i].post = post;
                    } else {
                        c.members[i].post = at;
                        c.members[i].there = true;
                    }
                }
            }
        }
    }

    // While they gather they groan by turns, from one side of the house and then from another.
    fn course_groans(&mut self, c: &mut Course, dt: f64) {
        if c.rules.phase != siege::GATHERING || c.rules.followed || c.members.is_empty() {
            return;
        }
        c.groan -= dt;
        if c.groan > 0.0 {
            return;
        }
        c.groan = GROAN_EVERY;
        let mut sides: Vec<(f32, u32)> = c.members.iter().map(|e| (atan2((e.post.1 - c.mid.1) as f32, (e.post.0 - c.mid.0) as f32), e.id)).collect();
        sides.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
        let id = sides[(c.groans as usize * (sides.len() / 3 + 1)) % sides.len()].1;
        c.groans = c.groans.wrapping_add(1);
        if let Some(z) = self.foes.list.iter().find(|z| z.id == id) {
            let (x, y, h) = (z.x, z.y, z.z);
            self.event(EventKind::SiegeGroan, x, y, h, 0.0);
        }
    }

    fn course_over(&mut self, c: &Course, end: End, world: &World) {
        let thanks = !self.dead && (end == End::Spent || end == End::Broken || end == End::Dawn);
        if thanks {
            // (better if none of them got into the house)
            self.thanks(world, if c.got_in { BROKEN_HEALTH } else { 2.0 * BROKEN_HEALTH });
            self.director.rest = AFTER_SIEGE;
        }
        if end != End::Left {
            self.send_away(c);
        }
        let code = if end == End::Spent { 0 } else if end == End::Broken { 1 } else if end == End::Dawn { 2 } else if end == End::Lost { 3 } else { 4 };
        let better = if thanks && !c.got_in { 10 } else { 0 };
        self.event(EventKind::SiegeOver, c.mid.0, c.mid.1, c.floor, (code + better) as f64);
    }

    // Who is left gives it up and goes.
    fn send_away(&mut self, c: &Course) {
        for e in c.members.iter() {
            let angle = atan2((e.post.1 - c.mid.1) as f32, (e.post.0 - c.mid.0) as f32) as f64;
            let goal = c.out_from(angle, siege::GATHER_TO + GOES);
            if let Some(z) = self.foes.list.iter_mut().find(|z| z.id == e.id && z.alive()) {
                z.pack = false;
                z.mind = Mind::Investigate;
                z.goal_x = goal.0;
                z.goal_y = goal.1;
                z.timer = GOES_FOR;
                z.rest = GOES_FOR;
                z.hunt = 0.0;
                z.sees = false;
                z.siege.way = siege::NONE;
            }
        }
    }

    // The line on the screen while a siege is on.
    pub fn siege_line(&self) -> Option<String> {
        let c = self.course.as_ref()?;
        let up = c.members.len();
        let r = &c.rules;
        Some(if r.followed {
            format!("They are after you: {}", up)
        } else if r.phase == siege::GATHERING {
            format!("They are gathering: {}", up + self.course_pending(c))
        } else if r.phase == siege::TESTING {
            format!("They try the doors and windows: {}", up)
        } else if r.phase == siege::ASSAULT {
            format!("Assault {} of {}: {} left", r.waves, siege::WAVES, up)
        } else {
            format!("Lull {} s: {} left", r.left().ceil() as u32, up)
        })
    }
}
