// fingerprint - the game's state as a few numbers, one for each part, to tell whether two runs are still the same run (docs/design/feedback.md:
// a tape and its replay). From the exact bits of the values that decide what happens next, the dice among them; what is only drawn is
// left out. A part that is not in the game is 0.

pub use crate::digest::Mix;
use crate::game::Game;

pub const PARTS: usize = 14;
pub const NAMES: [&str; PARTS] = ["player", "needs", "bag", "foes", "fight", "loot", "night", "animals", "cars", "flight", "traffic", "horde", "chunks", "doors"];

fn player(g: &Game) -> u64 {
    let mut m = Mix::new();
    m.long(g.seconds);
    m.flag(g.char_mode);
    m.long(g.cam.x);
    m.long(g.cam.y);
    m.long(g.cam.alt);
    m.real(g.cam.yaw);
    m.real(g.cam.pitch);
    m.long(g.ch.x);
    m.long(g.ch.y);
    m.long(g.ch.z);
    m.real(g.ch.yaw);
    m.real(g.ch.speed);
    m.real(g.ch.aside);
    m.real(g.boom.yaw);
    m.real(g.boom.zoom);
    m.real(g.boom.t);
    m.real(g.boom.tilt);
    m.real(g.boom.inside);
    m.real(g.boom.side);
    m.real(g.boom.door);
    if g.world.sea {
        // (only then, so that older tapes agree)
        m.flag(g.ch.swimming);
    }
    if g.ch.climbing {
        m.int(if g.ch.heads_down { 2 } else { 1 }); // (only then, for the same reason)
    }
    m.get()
}

// The chunks that are loaded, and how they were built. Their content follows from the seed, the edits and that.
fn chunks(g: &Game) -> u64 {
    let w = &g.world;
    let mut m = Mix::new();
    m.int(w.seed_idx as i64);
    m.flag(w.organic);
    if w.seed.laid() {
        m.int(1); // (nothing without it, so that older tapes keep their marks)
    }
    m.int(w.radius as i64);
    m.int(w.edits_stamp as i64);
    for c in w.slots.iter() {
        if c.live {
            m.int(c.cx as i64);
            m.int(c.cy as i64);
            m.flag(c.detail);
            m.flag(c.inner);
            m.flag(c.stale);
            m.int(c.ajar as i64);
            m.int(c.obs.len() as i64);
        }
    }
    m.get()
}

fn doors(g: &Game) -> u64 {
    let mut m = Mix::new();
    for d in g.world.doors.list.iter() {
        m.long(d.lot_x);
        m.long(d.lot_y);
        m.int(d.n as i64);
        m.flag(d.open);
        m.long(d.hp);
    }
    // (nothing where no wall was struck: a tape from before walls broke still ends in the same numbers)
    for h in g.world.doors.holes.iter() {
        m.long(h.lot_x);
        m.long(h.lot_y);
        m.long(h.cut.lo);
        m.long(h.cut.z0);
        m.long(h.left);
    }
    for h in g.world.doors.roofs.iter() {
        for v in [h.lot_x, h.lot_y, h.a, h.f, h.ua, h.uf, h.long, h.wide] {
            m.long(v);
        }
    }
    for w in g.world.doors.wrecks.iter() {
        m.long(w.lot_x);
        m.long(w.lot_y);
        m.int(w.kind as i64);
        m.long(w.x);
        m.long(w.y);
        m.long(w.left);
    }
    // (nothing where nothing has burnt)
    for (n, list) in [&g.world.doors.burnt, &g.world.doors.doused].into_iter().enumerate() {
        for b in list.iter() {
            m.long(b.lot_x);
            m.long(b.lot_y);
            m.int((n * 1000000 + b.floor as usize * 10000 + b.i as usize * 100 + b.j as usize) as i64);
        }
    }
    crate::survive_fortify::mix(&g.world.doors.forts, &mut m);
    for b in g.world.blocks.list.iter() {
        m.int(b.kind as i64);
        m.long(b.x);
        m.long(b.y);
        m.long(b.z);
        m.long(b.left);
        if b.framed() {
            m.int(b.turn as i64);
        }
    }
    crate::survive_raise::mix(&g.world.blocks.plans, &mut m);
    if let Some(s) = g.survival.as_ref() {
        crate::survive_mend::mix(&s.raise.lost, &mut m);
    }
    // (nothing where no tree has been felled)
    for l in g.world.logs.list.iter() {
        m.long(l.x);
        m.long(l.y);
        m.long(l.ux);
        m.long(l.uy);
        m.long(l.rest);
        m.long(l.age);
        m.int(l.told as i64);
        m.int(l.gone as i64);
        m.int(l.at as i64);
        m.long(l.left);
        m.int(l.part as i64);
        m.int(l.first as i64);
        m.int(l.end as i64);
        m.int(l.n as i64);
        m.int(l.snaps as i64);
        for v in l.off.at {
            m.long(v);
        }
        if l.burnt {
            m.flag(true);
        }
        if l.post != 0 {
            m.int(l.post as i64);
        }
        if let Some(f) = &l.flight {
            for v in [f.c, f.d, f.v, f.w] {
                for q in v {
                    m.long(q);
                }
            }
        }
    }
    // (nothing where no house has come down)
    for r in g.world.ruins.list.iter() {
        m.long(r.spec.lcx);
        m.long(r.spec.lcy);
        m.long(r.age);
        m.int(r.told as i64);
        if r.burnt > 0.0 {
            m.long(r.burnt);
        }
    }
    for c in g.world.ruins.cracks.iter() {
        m.long(c.spec.lcx);
        m.long(c.spec.lcy);
        m.long(c.left);
    }
    m.get()
}

impl Game {
    // One number a part, in the order of NAMES.
    pub fn fingerprint(&self) -> [u64; PARTS] {
        let mut out = [0u64; PARTS];
        out[0] = player(self);
        if let Some(s) = &self.survival {
            let mut m = Mix::new();
            let n = &s.needs;
            let v = [n.health, n.food, n.water, n.stamina, n.heal_tick, n.starve_tick, n.bleed_tick, n.bleed_left, n.clock, n.regen_at, n.hurt_at, s.seconds, s.clock.hour];
            for i in 0..v.len() {
                m.long(v[i]);
            }
            m.int(n.bleeding as i64);
            m.flag(n.winded);
            m.flag(s.dead);
            m.flag(s.sneaking);
            if s.arms {
                m.flag(s.lying);
                m.flag(s.lie_click);
                m.real(self.ch.prone);
            }
            m.int(s.kills as i64);
            m.int(s.clock.day as i64);
            if self.world.sea {
                m.long(n.drown_tick);
            }
            out[1] = m.get();

            let mut m = Mix::new();
            m.cell(s.selected);
            match s.hand_from {
                Some(c) => m.cell(c),
                None => m.word(u64::MAX),
            }
            m.flag(s.bag_open);
            for e in s.bag.list.iter() {
                m.entry(e);
            }
            for h in s.bag.hot.iter() {
                match h {
                    Some(what) => m.int(*what as i64),
                    None => m.word(u64::MAX),
                }
            }
            out[2] = m.get();

            let mut m = Mix::new();
            s.foes.mix(&mut m);
            if s.npcs.on {
                s.npcs.mix(&mut m); // (only then, so that older tapes agree)
            }
            s.collapse.mix(&mut m);
            s.blasts.mix(&mut m);
            s.blaze.mix(&mut m);
            if let Some(c) = &s.course {
                c.mix(&mut m); // (only while there is one, so that older tapes agree)
            }
            out[3] = m.get();

            let mut m = Mix::new();
            let f = &s.fight;
            let v = [f.cooldown, f.reload_left, f.swung, f.shot, f.bloom, f.spread, f.ready, f.coming];
            for i in 0..v.len() {
                m.long(v[i]);
            }
            for n in f.loaded.iter() {
                m.int(*n as i64);
            }
            m.int(f.reloading as i64);
            m.int(f.swings as i64);
            m.word(f.rng.state as u64);
            if s.ballistics {
                // (only then, so that older tapes agree)
                m.int(f.rounds.len() as i64);
                for r in f.rounds.iter() {
                    m.int(r.round.weapon as i64);
                    for k in 0..3 {
                        m.long(r.round.at[k]);
                        m.long(r.round.v[k]);
                    }
                }
                for z in f.zero.iter() {
                    m.int(*z as i64);
                }
                m.long(s.steady.breath);
                m.long(s.steady.held);
                m.flag(s.steady.gasps);
                m.flag(s.steady.key);
                let b = &self.boom;
                for v in [b.sway.0, b.sway.1, b.kick[0], b.kick[1], b.back[0], b.back[1]] {
                    m.real(v);
                }
            }
            // (only with the sights on, so that older tapes agree)
            if self.sights_on {
                m.flag(s.sights.up);
                m.long(s.sights.pressed);
                m.int(s.sights.zoom as i64);
                m.real(self.boom.sights);
                m.real(self.boom.owe_yaw);
                m.real(self.boom.owe_tilt);
            }
            // (only with something fitted, which takes the arms switch: else older tapes agree)
            if s.arms && !s.fitted.is_empty() {
                for w in 0..survival::weapon::COUNT {
                    for part in s.fitted.on(w as u8) {
                        match part {
                            Some(what) => m.int(what as i64),
                            None => m.word(u64::MAX),
                        }
                    }
                }
            }
            out[4] = m.get();

            let mut m = Mix::new();
            s.loot.mix(&mut m);
            if !s.craft.is_empty() {
                s.craft.mix(&mut m);
                s.camp.mix(&mut m);
            }
            out[5] = m.get();

            let mut m = Mix::new();
            m.int(s.night.nights as i64);
            m.int(s.night.lived as i64);
            m.flag(s.night.out);
            m.int(s.night.pulses as i64);
            m.int(s.night.waiting as i64);
            m.word(s.night.rng.state as u64);
            s.signal.mix(&mut m);
            if let Some(c) = &s.drops.answer {
                m.long(c.x);
                m.long(c.y);
                m.long(c.high);
                m.flag(c.open);
            }
            out[6] = m.get();

            let mut m = Mix::new();
            for a in s.wildlife.animals.iter() {
                m.int(a.kind as i64);
                m.long(a.x);
                m.long(a.y);
                m.long(a.z);
                m.real(a.yaw);
                m.real(a.speed);
                m.long(a.alarm);
            }
            out[7] = m.get();
        }
        // the cars and, with the sea on only so that older tapes agree, the boats
        let boats = if self.world.sea { self.boats.as_ref() } else { None };
        if self.cars.is_some() || boats.is_some() {
            let mut m = Mix::new();
            if let Some(c) = &self.cars {
                c.mix(&mut m);
                if let Some(b) = &self.bikes {
                    b.mix(&mut m);
                }
            }
            if let Some(b) = boats {
                b.mix(&mut m);
            }
            out[8] = m.get();
        }
        if let Some(f) = &self.flight {
            let mut m = Mix::new();
            m.flag(f.placed);
            m.flag(f.settled);
            m.flag(f.aboard);
            m.long(f.origin.0);
            m.long(f.origin.1);
            m.vec(f.plane.pos);
            m.vec(f.plane.vel);
            m.vec(f.plane.omega);
            m.real(f.plane.att.x);
            m.real(f.plane.att.y);
            m.real(f.plane.att.z);
            m.real(f.plane.att.w);
            m.real(f.plane.power);
            m.real(f.plane.throttle);
            m.real(f.plane.flaps);
            m.flag(f.rotor);
            m.long(f.other.origin.0);
            // (nothing while neither has flown into something)
            for p in f.ploughs.iter().flatten() {
                for v in [p.vel[0], p.vel[1], p.vel[2], p.went, p.age, p.turns, p.wings[0], p.wings[1]] {
                    m.long(v);
                }
            }
            m.long(f.other.origin.1);
            m.vec(f.other.plane.pos);
            out[9] = m.get();
        }
        if let Some(t) = &self.traffic {
            let mut m = Mix::new();
            t.mix(&mut m);
            out[10] = m.get();
        }
        let mut m = Mix::new();
        self.onslaught.mix(&mut m);
        if let Some(r) = &self.rush {
            r.mix(&mut m);
        }
        if let Some(a) = &self.airlift {
            a.mix(&mut m);
        }
        if let Some(q) = &self.squad {
            q.mix(&mut m);
        }
        if let Some(w) = &self.swarm {
            w.mix(&mut m);
        }
        out[11] = m.get();
        out[12] = chunks(self);
        out[13] = doors(self);
        out
    }
}
