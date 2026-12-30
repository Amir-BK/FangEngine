// mind - the scripted driver by itself (survival::npcmind): what one of each nature does about somebody, tried with Views made by hand. No world: a small stage on which
// the NPC turns and walks, and others stand or come nearer.

use fang::math::{atan2, cos, sin};
use survival::npc::{Level, Nature, Role, Skill};
use survival::npcio::{self, wrap, Contact, Controls, Hand, Place, View, AWAY, COVER, FOE, FRIEND, GUN, HOUSE, LAST_SEEN, LEADER, PERSON, POST, STRANGER, ZOMBIE, ZONE};
use survival::npcmind::{Mood, Script};
use survival::weapon;

use crate::Tally;

#[derive(Clone, Copy)]
struct Other {
    what: u8,
    side: u8,
    id: u32,
    x: f32,
    y: f32,
    v: [f32; 2],
    seen: bool,
    holds: u8,
}

struct Stage {
    mind: Script,
    v: View,
    x: f32,
    y: f32,
    look: f32,
    t: f32,
    others: Vec<Other>,
    places: Vec<(u8, u32, f32, f32, f32)>, // what, id, x, y, worth
    goal: Option<(u8, u32, f32, f32)>,
    fired: u32,
    said: Vec<u8>,
}

fn stage(role: Role, nature: Nature, level: Level) -> Stage {
    let mut v = View::new(role, nature);
    v.dt = 1.0 / 30.0;
    v.me.level = level.index() as f32 / 3.0;
    v.arm = npcio::Arm { weapon: weapon::PISTOL, gun: true, loaded: 12, magazine: 12, spare: 24, reload: 0.0, wait: 0.0, shot: npcio::LONG_AGO, cone: 0.02, has_gun: true, has_blade: true };
    Stage { mind: Script::new(Skill::of(level), role, nature, 7), v: v, x: 0.0, y: 0.0, look: 0.0, t: 0.0, others: Vec::new(), places: Vec::new(), goal: None, fired: 0, said: Vec::new() }
}

impl Stage {
    fn sees(&self, x: f32, y: f32) -> (f32, f32) {
        let (dx, dy) = (x - self.x, y - self.y);
        (wrap(atan2(-dx, -dy) - self.look), (dx * dx + dy * dy).sqrt().max(1.0))
    }

    fn step(&mut self) -> Controls {
        let dt = self.v.dt;
        self.t += dt;
        self.v.time += dt as f64;
        self.v.struck += dt;
        self.v.passed += dt;
        self.v.arm.shot += dt;
        for o in self.others.iter_mut() {
            o.x += o.v[0] * dt;
            o.y += o.v[1] * dt;
        }
        for k in 0..npcio::KNOWN {
            self.v.known[k] = Contact::none();
            if k < self.others.len() {
                let o = self.others[k];
                let (b, d) = self.sees(o.x, o.y);
                let old = self.v.known[k].age;
                self.v.known[k] = Contact { what: o.what, side: o.side, id: o.id, bearing: b, rise: 0.0, distance: d, across: 0.0, towards: 0.0, age: if o.seen { 0.0 } else { old + 1.0 }, sure: 1.0, stature: 1.0, open: 1.0, holds: o.holds, aims: false };
            }
        }
        for k in 0..npcio::PLACES {
            self.v.places[k] = Place::none();
            if k < self.places.len() {
                let p = self.places[k];
                let (b, d) = self.sees(p.2, p.3);
                self.v.places[k] = Place { what: p.0, id: p.1, bearing: b, distance: d, worth: p.4, side: 1 };
            }
        }
        self.v.way.on = self.goal.is_some();
        if let Some(g) = self.goal {
            let (b, d) = self.sees(g.2, g.3);
            self.v.way = npcio::Way { on: true, there: d < 26.0, what: g.0, id: g.1, bearing: b, distance: d, left: d };
        }
        let c = self.mind.think(&self.v).sound();
        if (c.goal as usize) < self.places.len() {
            let p = self.places[c.goal as usize];
            self.goal = Some((p.0, p.1, p.2, p.3));
        } else if c.goal == npcio::STAY {
            self.goal = None;
        }
        self.look = wrap(self.look + c.turn);
        let pace = if c.sprint { 290.0 } else if c.sneak { 48.0 } else { 185.0 } * dt;
        let (s, k) = (sin(self.look), cos(self.look));
        self.x += (-s * c.ahead + k * c.aside) * pace;
        self.y += (-k * c.ahead - s * c.aside) * pace;
        self.v.arm.wait = (self.v.arm.wait - dt).max(0.0);
        if c.fire && self.v.arm.wait <= 0.0 && self.v.arm.loaded > 0 && c.hand != Hand::Blade {
            self.fired += 1;
            self.v.arm.loaded -= 1;
            self.v.arm.wait = 0.3;
            self.v.arm.shot = 0.0;
        }
        if c.say != npcio::NOTHING {
            self.said.push(c.say);
        }
        c
    }

    fn runs(&mut self, seconds: f32) -> Controls {
        let mut c = Controls::still();
        for _ in 0..(seconds * 30.0) as i32 {
            c = self.step();
        }
        c
    }
}

fn person(side: u8, id: u32, x: f32, y: f32) -> Other {
    Other { what: PERSON, side: side, id: id, x: x, y: y, v: [0.0, 0.0], seen: true, holds: GUN }
}

pub fn run(t: &mut Tally) {
    // forward for a look of 0 is (0, -1)
    let mut s = stage(Role::Scavenger, Nature::Wary, Level::Regular);
    s.others.push(person(STRANGER, 1, 40.0, -900.0));
    s.others[0].v = [0.0, 170.0];
    s.runs(2.0);
    let far = s.said.len();
    s.runs(2.0);
    let (warned, early) = (s.said.contains(&npcio::WARN), s.fired);
    s.others[0].v = [0.0, 0.0];
    s.others[0].x = s.x + 20.0;
    s.others[0].y = s.y - 160.0;
    s.runs(4.0);
    t.line(far == 0 && warned && early == 0 && s.fired > 0, &format!("a wary one lets a stranger be at 30 m, warns the one who comes on, and shoots only when that does not help ({} shots)", s.fired));

    let mut s = stage(Role::Scavenger, Nature::Wary, Level::Regular);
    s.others.push(person(STRANGER, 1, 40.0, -450.0));
    s.runs(1.5);
    s.others[0].v = [0.0, -150.0];
    s.runs(8.0);
    t.line(s.said.contains(&npcio::WARN) && s.fired == 0 && s.mind.mood != Mood::Fight, "and does nothing to one who goes away again");

    let mut s = stage(Role::Builder, Nature::Friendly, Level::Veteran);
    s.others.push(person(STRANGER, 1, 30.0, -200.0));
    s.runs(8.0);
    let calm = s.fired == 0 && s.said.iter().filter(|w| **w == npcio::GREET).count() == 1;
    s.others[0].side = FOE; // (it has been shot at: survive_npceyes.rs)
    s.v.struck = 0.0;
    s.runs(4.0);
    t.line(calm && s.fired > 0, "a friendly one greets once and shoots back only");

    let mut s = stage(Role::Bandit, Nature::Hostile, Level::Veteran);
    s.others.push(person(FOE, 1, 0.0, -600.0));
    s.others.push(person(FRIEND, 101, 2.0, -300.0));
    let mut blind = 0;
    for _ in 0..150 {
        // (always between the two, wherever it walks)
        s.others[1].x = s.x * 0.5;
        s.others[1].y = (s.y - 600.0) * 0.5;
        let before = s.fired;
        s.step();
        blind += s.fired - before;
    }
    let held = blind;
    s.others.remove(1);
    s.runs(4.0);
    t.line(held == 0 && s.fired > 0, &format!("a hostile one shoots on sight, but not through a friend ({} shots after he had gone)", s.fired));

    let mut s = stage(Role::Bandit, Nature::Hostile, Level::Rookie);
    s.v.me.health = 20.0;
    s.others.push(person(FOE, 1, 0.0, -500.0));
    s.places.push((AWAY, 1, 0.0, 900.0, 0.5));
    let c = s.runs(3.0);
    let ran = s.mind.mood == Mood::Flee && c.sprint && s.y > 300.0;
    let mut f = stage(Role::Fighter, Nature::Hostile, Level::Rookie);
    f.v.me.health = 20.0;
    f.others.push(person(FOE, 1, 0.0, -500.0));
    f.places.push((AWAY, 1, 0.0, 900.0, 0.5));
    f.runs(3.0);
    t.line(ran && f.mind.mood != Mood::Flee, &format!("a rookie who is badly hurt runs ({} units in 3 seconds); a fighter of the arena never does", s.y.round()));

    // nothing in its hands, one with a gun ahead, a house to the side and one behind that one
    let mut s = stage(Role::Fighter, Nature::Hostile, Level::Regular);
    s.v.arm = npcio::Arm { weapon: weapon::FISTS, gun: false, loaded: 0, magazine: 0, spare: 0, reload: 0.0, wait: 0.0, shot: npcio::LONG_AGO, cone: 0.02, has_gun: false, has_blade: false };
    s.others.push(person(FOE, 1, 0.0, -700.0));
    s.places.push((HOUSE, 4, 0.0, -900.0, 0.45));
    s.places.push((HOUSE, 5, 600.0, 200.0, 0.45));
    let mut there = false;
    for _ in 0..150 {
        s.step();
        there = there || (s.goal.map_or(false, |g| g.1 == 5) && s.sees(600.0, 200.0).1 < 30.0);
    }
    let looked = s.mind.mood == Mood::Arm;
    s.others[0].x = s.x + 100.0;
    s.others[0].y = s.y;
    s.step();
    t.line(there && looked && s.mind.mood == Mood::Fight, "one with bare hands looks for a weapon first, not beyond its foe, and hits back when that one is at its throat");

    // and with nothing to find: it does not stand at a post or in the middle of the circle to be shot
    let mut s = stage(Role::Fighter, Nature::Hostile, Level::Elite);
    s.v.arm = npcio::Arm { weapon: weapon::FISTS, gun: false, loaded: 0, magazine: 0, spare: 0, reload: 0.0, wait: 0.0, shot: npcio::LONG_AGO, cone: 0.02, has_gun: false, has_blade: false };
    s.v.zone.on = true;
    s.v.zone.radius = 2000.0;
    s.others.push(person(FOE, 1, 0.0, -700.0));
    s.places.push((ZONE, 1, 0.0, 30.0, 0.1));
    s.places.push((POST, 2, 60.0, 0.0, 0.2));
    s.runs(3.0);
    let left = s.sees(0.0, -700.0).1;
    t.line(s.mind.mood == Mood::Fight && left < 400.0, &format!("with nothing to find it goes for its foe, not to a post or the middle of the circle to wait ({} of 700 units left)", left.round()));

    let mut s = stage(Role::Bandit, Nature::Hostile, Level::Elite);
    s.others.push(person(FOE, 1, 0.0, -700.0));
    s.places.push((COVER, 9, 150.0, 40.0, 0.8));
    let mut hid = false;
    for _ in 0..450 {
        s.v.passed = 0.2; // under fire
        s.step();
        hid = hid || (s.mind.mood == Mood::Hide && s.goal.map_or(false, |g| g.0 == COVER) && s.sees(150.0, 40.0).1 < 30.0);
    }
    t.line(hid, "an elite under fire gets behind cover");

    let mut s = stage(Role::Scavenger, Nature::Wary, Level::Regular);
    s.v.arm.loaded = 0;
    s.others.push(person(FOE, 1, 0.0, -400.0));
    let mut loads = false;
    for _ in 0..30 {
        loads = loads || s.step().reload;
    }
    t.line(loads, "an empty gun is loaded, not clicked");

    let mut s = stage(Role::Scavenger, Nature::Wary, Level::Regular);
    s.v.me.health = 30.0;
    s.v.me.bandages = 1;
    let c = s.runs(0.5);
    s.v.me.health = 90.0;
    s.v.me.food = 20.0;
    s.v.me.meals = 1;
    let e = s.runs(0.5);
    t.line(c.hand == Hand::Bandage && e.hand == Hand::Meal, "with nobody about it dresses its wounds, and eats when it is hungry");

    let mut s = stage(Role::Scavenger, Nature::Wary, Level::Regular);
    s.places.push((HOUSE, 5, 300.0, -500.0, 0.45));
    s.places.push((npcio::POST, 6, -800.0, 0.0, 0.15));
    let mut acts = false;
    for _ in 0..240 {
        let c = s.step();
        acts = acts || (c.act && s.sees(300.0, -500.0).1 < 30.0);
    }
    t.line(acts, "a scavenger goes to the house rather than nowhere in particular, and sets to work there");

    // one of a band whose leader stands still: what is far from there is not for it (it went out and turned back, for minutes), what is next to them is
    let mut s = stage(Role::Bandit, Nature::Hostile, Level::Regular);
    s.places.push((LEADER, 3, 0.0, -60.0, 0.25));
    s.places.push((HOUSE, 5, 1500.0, -200.0, 0.45));
    s.places.push((POST, 9, 250.0, 100.0, 0.2));
    let mut walked = 0.0;
    for _ in 0..1800 {
        let (x, y) = (s.x, s.y);
        s.step();
        walked += ((s.x - x) * (s.x - x) + (s.y - y) * (s.y - y)).sqrt();
    }
    s.places.push((HOUSE, 6, 300.0, -200.0, 0.45));
    let mut near = false;
    for _ in 0..300 {
        s.step();
        near = near || s.sees(300.0, -200.0).1 < 30.0;
    }
    t.line(walked < 200.0 && near, &format!("one of a band whose leader stands still does not pace ({} units in a minute), and looks into the house beside them", walked.round()));
    // and with a leader who walks on, past a house, it keeps up
    let mut s = stage(Role::Bandit, Nature::Hostile, Level::Regular);
    s.places.push((LEADER, 3, 0.0, -100.0, 0.7));
    s.places.push((HOUSE, 6, 300.0, -400.0, 0.45));
    let mut most: f32 = 0.0;
    for _ in 0..600 {
        s.places[0].3 -= 150.0 * s.v.dt;
        s.step();
        most = most.max(s.sees(s.places[0].2, s.places[0].3).1);
    }
    t.line(most < 200.0, &format!("and keeps up with one who walks on, never more than {} units behind", most.round()));

    // zombies: one is for the blade, a crowd is for the gun or for the legs
    let zombie = |id: u32, x: f32, y: f32| Other { what: ZOMBIE, side: FOE, id: id, x: x, y: y, v: [0.0, 0.0], seen: true, holds: npcio::BARE };
    let mut s = stage(Role::Scavenger, Nature::Wary, Level::Regular);
    s.others.push(zombie(1, 0.0, -150.0));
    let one = s.runs(1.0);
    let mut s = stage(Role::Scavenger, Nature::Wary, Level::Regular);
    for k in 0..3 {
        s.others.push(zombie(k, -60.0 + 60.0 * k as f32, -200.0));
    }
    let three = s.runs(1.0);
    let mut s = stage(Role::Scavenger, Nature::Wary, Level::Regular);
    for k in 0..5 {
        s.others.push(zombie(k, -100.0 + 50.0 * k as f32, -200.0));
    }
    s.runs(1.0);
    t.line(one.hand == Hand::Blade && three.hand == Hand::Gun && s.mind.mood == Mood::Flee, "one zombie is for the blade, three are for the gun, five for the legs");

    // one that cannot get at it (two stood so for eleven minutes, it with the blade up) is left alone after a while; one that gets through is not
    let mut s = stage(Role::Scavenger, Nature::Wary, Level::Regular);
    s.others.push(zombie(1, 0.0, -224.0));
    s.places.push((HOUSE, 5, 700.0, 100.0, 0.45));
    s.runs(4.0);
    let waits = s.mind.mood == Mood::Fight && s.x.abs() < 60.0;
    s.runs(14.0);
    let gone = s.sees(700.0, 100.0).1 < 30.0;
    s.others[0].x = s.x;
    s.others[0].y = s.y - 90.0;
    let c = s.runs(0.3);
    t.line(waits && gone && s.mind.mood == Mood::Fight && c.hand == Hand::Blade, "it does not wait for ever for a zombie that gets no nearer, but fights the one that gets through");

    let mut s = stage(Role::Bandit, Nature::Hostile, Level::Veteran);
    s.others.push(person(FOE, 1, 0.0, -500.0));
    s.runs(1.0);
    s.others[0].seen = false;
    s.places.push((LAST_SEEN, 1, 0.0, -500.0, 0.8));
    s.runs(9.0);
    t.line(s.y < -250.0, &format!("a bandit goes after a foe who is out of sight ({} units in 9 seconds)", (-s.y).round()));

    // Battle Royale self-preservation: a hurt fighter in a round disengages to flee/heal, while an arena fighter never does
    let mut r = stage(Role::Fighter, Nature::Hostile, Level::Regular);
    r.v.zone.on = true;
    r.v.zone.radius = 5000.0;
    r.v.me.health = 20.0;
    r.v.me.bandages = 1;
    r.others.push(person(FOE, 1, 0.0, -500.0));
    r.places.push((AWAY, 1, 0.0, 900.0, 0.5));
    let c = r.runs(2.0);
    let mut a = stage(Role::Fighter, Nature::Hostile, Level::Regular);
    a.v.me.health = 20.0;
    a.v.me.bandages = 1;
    a.others.push(person(FOE, 1, 0.0, -500.0));
    a.places.push((AWAY, 1, 0.0, 900.0, 0.5));
    a.runs(2.0);
    t.line(r.mind.mood == Mood::Flee && c.sprint && a.mind.mood != Mood::Flee, "a hurt fighter in a round disengages to flee; an arena fighter never does");

    // Zone-safe fleeing: outside the circle, a fleeing fighter runs toward ZONE instead of AWAY
    let mut zf = stage(Role::Fighter, Nature::Hostile, Level::Regular);
    zf.v.zone.on = true;
    zf.v.zone.outside = true;
    zf.v.zone.radius = 5000.0;
    zf.v.me.health = 20.0;
    zf.v.me.bandages = 1;
    zf.others.push(person(FOE, 1, 0.0, -300.0));
    zf.places.push((AWAY, 1, 0.0, 900.0, 0.5));
    zf.places.push((ZONE, 1, 0.0, -900.0, 1.3));
    zf.runs(1.5);
    t.line(zf.mind.mood == Mood::Flee && zf.goal.map_or(false, |g| g.0 == ZONE), "outside the circle, a fleeing fighter runs into the safe zone instead of AWAY");

    // Zombie Royale noise discipline & kiting: a veteran in gunfire=3 kites/flees 3 zombies instead of firing loud shots
    let mut zv = stage(Role::Fighter, Nature::Hostile, Level::Veteran);
    zv.v.zone.on = true;
    zv.v.zone.radius = 5000.0;
    zv.v.gunfire = 3.0;
    for k in 0..3 {
        zv.others.push(zombie(k, -60.0 + 60.0 * k as f32, -200.0));
    }
    zv.runs(1.0);
    let mut zn = stage(Role::Fighter, Nature::Hostile, Level::Rookie);
    zn.v.zone.on = true;
    zn.v.zone.radius = 5000.0;
    zn.v.gunfire = 1.0;
    for k in 0..3 {
        zn.others.push(zombie(k, -60.0 + 60.0 * k as f32, -200.0));
    }
    zn.runs(1.0);
    t.line(zv.fired == 0 && zv.mind.mood == Mood::Flee && zn.fired > 0, &format!("in Zombie Royale a veteran kites 3 zombies quietly ({} shots), while a normal-gunfire rookie shoots ({} shots)", zv.fired, zn.fired));

    // Zombie Royale indoor siege evasion: after a loud shot indoors, a veteran sprints for the outdoor AWAY spot
    let mut se = stage(Role::Fighter, Nature::Hostile, Level::Veteran);
    se.v.zone.on = true;
    se.v.zone.radius = 5000.0;
    se.v.gunfire = 3.0;
    se.v.me.indoors = true;
    se.v.arm.shot = 1.0;
    se.places.push((AWAY, 2, 0.0, -500.0, 0.9));
    se.places.push((HOUSE, 5, 300.0, 0.0, 0.45));
    se.places.push((POST, 6, 400.0, 200.0, 0.15));
    let sc = se.runs(0.5);
    t.line(se.goal.map_or(false, |g| g.0 == AWAY) && sc.sprint, "after a loud shot indoors in Zombie Royale, a veteran sprints out to AWAY");

    // Never gives up on ZONE: even when pathfinding reports no way, it keeps walking inward
    let mut ng = stage(Role::Fighter, Nature::Hostile, Level::Regular);
    ng.v.zone.on = true;
    ng.v.zone.outside = true;
    ng.v.zone.radius = 2000.0;
    ng.v.zone.bearing = 0.0;
    ng.places.push((ZONE, 1, 0.0, -1000.0, 1.6));
    ng.goal = Some((ZONE, 1, 0.0, -1000.0));
    let mut walked_in = true;
    for _ in 0..15 {
        ng.v.way = npcio::Way { on: false, there: false, what: ZONE, id: 1, bearing: 0.0, distance: 1000.0, left: 1000.0 };
        let c = ng.mind.think(&ng.v).sound();
        walked_in = walked_in && c.ahead > 0.5;
    }
    t.line(walked_in, "outside the circle, a bot never blacklists ZONE and keeps walking inward when no path is ready");

    // No bandaging in the gas when healthy enough to sprint inward
    let mut nb = stage(Role::Fighter, Nature::Hostile, Level::Veteran);
    nb.v.zone.on = true;
    nb.v.zone.outside = true;
    nb.v.zone.radius = 2000.0;
    nb.v.zone.bearing = 0.0;
    nb.v.me.health = 50.0;
    nb.v.me.bandages = 2;
    nb.places.push((ZONE, 1, 0.0, -1000.0, 1.6));
    let nbc = nb.runs(0.5);
    t.line(nbc.hand != Hand::Bandage && nb.y < -40.0, &format!("outside the circle at 50 health, a veteran runs inward instead of stopping to bandage (y {})", nb.y.round()));

    // Standing-circle edge discipline: inside a standing circle near its rim, it does not backpedal outward
    let mut ec = stage(Role::Fighter, Nature::Hostile, Level::Regular);
    ec.v.zone.on = true;
    ec.v.zone.outside = false;
    ec.v.zone.shrinks = 0.0;
    ec.v.zone.radius = 2000.0;
    ec.v.zone.distance = 1850.0;
    ec.v.zone.bearing = 0.0; // center ahead (0, -1), wall behind (0, +1)
    ec.others.push(person(FOE, 1, 0.0, -120.0)); // close foe ahead; default retreat would go to +Y (outside)
    let mut stayed_in = true;
    for _ in 0..30 {
        ec.v.zone.bearing = ec.sees(0.0, -1000.0).0;
        let c = ec.step();
        if ec.y > 40.0 {
            stayed_in = false;
        }
        let _ = c;
    }
    t.line(stayed_in, &format!("near the rim of a standing circle, a bot does not backpedal into the gas (y {})", ec.y.round()));
}
