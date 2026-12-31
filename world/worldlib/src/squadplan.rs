// squadplan - what somebody does in his turn in Squad (squad.rs, docs/design/squad.md): those who hold the base, and the four when they play by themselves (checks, films). One
// order at a time: he shoots if that is worth its points, goes where he can shoot and is hidden himself, throws where a shot is no use, loads, and else goes where he last knew
// somebody to be. He knows what his side has seen and nothing more.

use survival::squad::{self as rules, METRE};
use survival::weapon;

use crate::squad::{exposed, eyes, flat, sees, Phase, Squad};
use crate::world::World;

#[derive(Clone, Copy, PartialEq)]
pub enum Order {
    Walk(usize), // to a square
    Shoot(usize, i32, bool), // at whom, steps of aiming, a burst
    Throw([f64; 3]),
    Reload,
    Mend(usize),
    Loose(usize),
    Low, // down, or up again
    Done,
}

// The best that can be done with a gun from somewhere: what it is worth (health it takes), and how.
#[derive(Clone, Copy)]
struct Shot {
    worth: f64,
    at: usize,
    aims: i32,
    burst: bool,
}

const FLESH: f64 = 18.0; // mode.rs: health for a point of a weapon's damage
const STRIDE: i32 = 3; // of the squares he could go to he looks at every third

impl Squad {
    // Whom he can know of: the others that his side sees now.
    fn foes_of(&self, i: usize) -> Vec<usize> {
        let mine = self.units[i].ours;
        (0..self.units.len()).filter(|k| { let u = &self.units[*k]; u.ours != mine && u.alive && u.seen && !u.bound }).collect()
    }

    fn best_shot(&self, i: usize, at: [f64; 3], low: bool, points: i32, shares: &[(usize, f64)]) -> Option<Shot> {
        let u = &self.units[i];
        let w = weapon::def(u.weapon);
        let mut best: Option<Shot> = None;
        for (j, share) in shares.iter() {
            let o = &self.units[*j];
            let metres = flat(at, o.at) / METRE;
            for aims in 0..rules::AIMS + 1 {
                for burst in [false, true] {
                    let cost = rules::shot(u.weapon, aims, burst);
                    if cost > points || burst && (!rules::bursts(u.weapon) || u.loaded < rules::ROUNDS as u16) {
                        continue;
                    }
                    let harm = w.damage * FLESH * if w.pellets > 1 && metres < 8.0 { 3.0 } else { 1.0 };
                    let mut sum = 0.0;
                    for n in 0..if burst { rules::ROUNDS } else { 1 } {
                        sum += harm * rules::chance(u.f.aim, u.weapon, &u.parts, metres, aims, low, *share, n);
                    }
                    let times = (points / cost) as f64;
                    // (more than he has left is worth no more; and who is nearly done for is finished off)
                    let worth = (sum * times).min(o.hp.max(25.0) * 1.1) * if o.hp < 30.0 { 1.25 } else { 1.0 };
                    if worth > best.map_or(0.0, |b| b.worth) {
                        best = Some(Shot { worth: worth, at: *j, aims: aims, burst: burst });
                    }
                }
            }
        }
        best
    }

    // Which of `foes` he would see from there, and how much of each.
    fn shares(&mut self, world: &World, i: usize, at: [f64; 3], low: bool, foes: &[usize]) -> Vec<(usize, f64)> {
        let eye = eyes(at, low);
        let mut out = Vec::new();
        for j in foes.iter() {
            let (o, down) = (self.units[*j].at, self.units[*j].low);
            if self.friend_before(i, eye, o).is_none() && sees(world, eye, o, down, &mut self.near) {
                let share = exposed(world, eye, o, down, &mut self.near).0;
                out.push((*j, share));
            }
        }
        out
    }

    // How much he would be in danger there, crouched if he can: the share that each of them sees of him.
    fn danger(&mut self, world: &World, at: [f64; 3], low: bool, foes: &[usize]) -> f64 {
        let mut sum = 0.0;
        for j in foes.iter() {
            let eye = eyes(self.units[*j].at, false);
            sum += exposed(world, eye, at, low, &mut self.near).0;
        }
        sum
    }

    // What he does next. A walk to somewhere far is given to him here already: then he has an act.
    pub(crate) fn thinks(&mut self, world: &World, i: usize) -> Order {
        let u = &self.units[i];
        if !u.fights() || u.bound {
            return Order::Done;
        }
        let (ap, cost, at, low) = (u.ap, rules::cost(u.weapon), u.at, u.low);
        if !u.ours && !u.alert && u.knows.is_none() {
            // he goes on with his round, no faster than before
            if !u.route.is_empty() && !u.moved {
                let leg = (u.leg + 1) % u.route.len();
                let to = u.route[leg];
                if u.metres(to) < 3.0 {
                    self.units[i].leg = leg;
                }
                let _ = self.goes_near(world, i, to, 9.0);
                return Order::Done; // (it is given already)
            }
            return Order::Done;
        }
        if u.loaded == 0 {
            return if u.spare > 0 && ap >= rules::RELOAD { Order::Reload } else { Order::Done };
        }
        if u.ours && u.bleeds && u.bandages > 0 && ap >= rules::BANDAGE && u.hp < 0.6 * u.f.health {
            return Order::Mend(i);
        }
        let mut foes = self.foes_of(i);
        foes.sort_by(|a, b| flat(self.units[*a].at, at).total_cmp(&flat(self.units[*b].at, at)));
        foes.truncate(4);
        let here = self.shares(world, i, at, low, &foes);
        let shot = self.best_shot(i, at, low, ap, &here);
        // a grenade where bullets are no use
        if self.units[i].grenades > 0 && ap >= rules::THROW && shot.map_or(0.0, |s| s.worth) < 22.0 {
            for j in foes.iter() {
                let to = self.units[*j].at;
                let far = flat(to, at) / METRE;
                let near = |ours: bool| self.units.iter().filter(|o| o.alive && o.ours == ours && flat(o.at, to) < 11.0 * METRE).count();
                let mine = self.units[i].ours;
                let hit = self.units.iter().filter(|o| o.alive && o.ours != mine && o.seen && flat(o.at, to) < 4.0 * METRE).count();
                if far > 11.0 && far < rules::THROWS && near(mine) == 0 && (hit > 1 || far < 18.0) && !world.indoors(to[0], to[1], to[2] + 30.0) && !world.indoors(at[0], at[1], at[2] + 30.0) {
                    return Order::Throw(to);
                }
            }
        }
        // is there a better place?
        if !self.units[i].moved && ap >= 4 && !foes.is_empty() {
            let budget = if ap >= cost + 3 { ap - cost } else { ap };
            if let Some(to) = self.better_place(world, i, budget, shot.map_or(0.0, |s| s.worth), &foes) {
                return Order::Walk(to);
            }
        }
        if let Some(s) = shot {
            if s.worth > 2.5 {
                return Order::Shoot(s.at, s.aims, s.burst);
            }
        }
        // he sees nobody over what he crouches behind
        if low && ap >= rules::LOW + cost && !foes.is_empty() {
            let up = self.shares(world, i, at, false, &foes);
            if self.best_shot(i, at, false, ap - rules::LOW, &up).map_or(0.0, |s| s.worth) > 6.0 {
                return Order::Low;
            }
        }
        if foes.is_empty() && !self.units[i].moved {
            if let Some(to) = self.goal(i) {
                // (with a shot in hand for whoever comes)
                let metres = ((ap - cost).max(4)) as f64 / if low { rules::LOW_PACE } else { 1.0 };
                if low && ap >= cost + rules::LOW + 5 {
                    return Order::Low;
                }
                if self.goes_near(world, i, to, metres) {
                    return Order::Done; // (it is given already)
                }
            }
            if self.units[i].loaded * 2 < weapon::def(self.units[i].weapon).magazine && self.units[i].spare > 0 && self.units[i].ap >= rules::RELOAD {
                return Order::Reload;
            }
        }
        if !low && self.units[i].ap >= rules::LOW && self.units[i].thought > 0 && (self.units[i].seen || !foes.is_empty()) {
            return Order::Low;
        }
        Order::Done
    }

    // Where he would look for somebody.
    fn goal(&self, i: usize) -> Option<[f64; 3]> {
        let u = &self.units[i];
        if !u.ours {
            return u.knows;
        }
        let mut best: Option<(f64, [f64; 3])> = None;
        for o in self.units.iter() {
            if let (false, true, Some(at)) = (o.ours, o.alive, o.last) {
                let far = u.metres(at);
                if best.map_or(true, |b| far < b.0) {
                    best = Some((far, at));
                }
            }
        }
        match (best, self.captive()) {
            (Some(b), _) if b.0 > 4.0 => Some(b.1),
            (_, Some(c)) if self.units[c].bound => Some(self.units[c].at),
            _ => Some(self.exit),
        }
    }

    fn better_place(&mut self, world: &World, i: usize, budget: i32, now: f64, foes: &[usize]) -> Option<usize> {
        let f = self.field_from(i, self.reach(i, budget))?;
        let (at, ap, low, home, hold) = { let u = &self.units[i]; (u.at, u.ap, u.low, u.home, u.hold) };
        let taken = self.others(i);
        let pace = if low { rules::LOW_PACE } else { 1.0 };
        let weight = if self.units[i].hp < 35.0 { 34.0 } else { 20.0 };
        let stay = now - weight * self.danger(world, at, low || ap >= rules::LOW, foes);
        let mut best: Option<(f64, usize)> = None;
        for c in 0..self.grid.free.len() {
            let (cx, cy) = (c as i32 % self.grid.n, c as i32 / self.grid.n);
            if cx % STRIDE != 0 || cy % STRIDE != 0 || !f.reached(c) || c == f.from {
                continue;
            }
            let p = self.grid.place(c);
            if hold > 0.0 && flat(p, home) > hold || taken.iter().any(|t| flat(*t, p) < 24.0) {
                continue;
            }
            let left = ap - rules::walk(f.far(c) / METRE, low);
            let shares = self.shares(world, i, p, low, foes);
            let worth = self.best_shot(i, p, low, left, &shares).map_or(0.0, |s| s.worth);
            let danger = self.danger(world, p, low || left >= rules::LOW, foes);
            let score = worth - weight * danger - f.far(c) / METRE * 0.25 * pace;
            if best.map_or(true, |b| score > b.0) {
                best = Some((score, c));
            }
        }
        match best {
            Some((score, c)) if score > stay + 7.0 => Some(c),
            _ => None,
        }
    }

    // ---- the four by themselves

    pub(crate) fn plays(&mut self, world: &World) {
        if self.phase == Phase::Stopped {
            let i = self.chosen;
            let foes = self.foes_of(i);
            let (at, low, ap) = (self.units[i].at, self.units[i].low, self.units[i].ap);
            let shares = self.shares(world, i, at, low, &foes);
            let shot = self.best_shot(i, at, low, ap, &shares);
            let done = match shot {
                Some(s) => !self.order(world, i, Order::Shoot(s.at, s.aims, s.burst)),
                None => true,
            };
            if done {
                self.end_turn();
            }
            return;
        }
        for i in 0..self.units.len() {
            if !self.units[i].ours || !self.units[i].fights() || self.units[i].thought >= 8 {
                continue;
            }
            self.units[i].thought += 1;
            let o = self.thinks(world, i);
            if self.units[i].act.is_some() || o != Order::Done && self.order(world, i, o) {
                self.choose(i);
                return;
            }
            self.units[i].thought = 8;
        }
        self.end_turn();
    }

    pub(crate) fn plays_free(&mut self, world: &World) {
        let c = match self.captive() {
            Some(c) => c,
            None => return,
        };
        let bound = self.units[c].bound;
        // wounds first
        for i in 0..self.units.len() {
            if !self.units[i].ours || !self.units[i].fights() || self.units[i].bandages == 0 {
                continue;
            }
            let hurt = (0..self.units.len()).filter(|k| self.units[*k].ours && self.units[*k].alive && !self.units[*k].bound && (self.units[*k].bleeds || self.units[*k].hp < 0.7 * self.units[*k].f.health));
            if let Some(j) = hurt.min_by(|a, b| self.units[*a].hp.total_cmp(&self.units[*b].hp)) {
                if self.order(world, i, Order::Mend(j)) {
                    return;
                }
            }
        }
        for i in 0..self.units.len() {
            let u = &self.units[i];
            if u.ours && u.fights() && u.spare > 0 && u.loaded * 2 < weapon::def(u.weapon).magazine {
                let _ = self.order(world, i, Order::Reload);
            }
        }
        let to = if bound { self.units[c].at } else { self.exit };
        for i in 0..self.units.len() {
            if !self.units[i].ours || !self.units[i].alive || self.units[i].bound || self.units[i].act.is_some() {
                continue;
            }
            if self.units[i].low {
                let _ = self.order(world, i, Order::Low);
            }
            if bound && self.units[i].metres(to) < 9.0 {
                if self.order(world, i, Order::Loose(c)) {
                    return;
                }
            } else {
                if self.units[i].pause <= 0.0 && !self.goes_near(world, i, to, if bound { 7.0 } else { 30.0 }) {
                    self.units[i].pause = 1.0;
                }
            }
        }
    }
}
