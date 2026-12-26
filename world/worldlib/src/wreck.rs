// wreck - the furniture and the doors of an open house broken by the player (rules: survival::breaking; the blows: survive_break.rs). Ours,
// not ZombieGame's.
//
// A broken piece is kept by the house's lot and its own place in Doors::wrecks. The house's list of furniture then has it as removed, as
// for a line of the edit file, and what stands on it with it: so it is neither drawn nor in the way, and what the seed laid elsewhere
// stays where it is.

use survival::breaking;
use worldgen::furnish::{self, stands_on, Piece, PLACED, REMOVED};

use crate::doors::DoorAt;
use crate::housewalk::{self, enter_box, to_local, HouseWalk, PlanSlot, NOT_APPLIED};
use crate::indoors::piece_along;
use crate::shelves::furniture_stamp;
use crate::sites;
use crate::world::World;

const SPAN: f64 = 1000.0; // as world.rs: nothing of a house is farther than this from the chunk that draws it
const MOST: usize = 4000; // broken pieces kept in a world

// A piece of furniture that was struck. `left`: of its strength, 1 at first; 0: it is gone.
#[derive(Clone, Copy)]
pub struct Wreck {
    pub lot_x: f64, // the house's lot, which names it
    pub lot_y: f64,
    pub kind: u8, // and the piece: what it is and where it stands in the house
    pub floor: usize,
    pub x: f64,
    pub y: f64,
    pub left: f64,
}

impl Wreck {
    fn is(&self, p: &Piece) -> bool {
        self.kind == p.kind && self.floor == p.floor && (self.x - p.x).abs() < 0.01 && (self.y - p.y).abs() < 0.01
    }
}

// A piece that a blow met.
#[derive(Clone, Copy)]
pub struct PieceHit {
    pub t: f64, // how far along the line
    pub slot: usize,
    pub house: usize,
    pub plan: usize, // in World::plans
    pub n: usize,    // in PlanSlot::pieces
    pub piece: Piece,
}

// What a piece of furniture is called, what it is made of (survival::breaking) and how much it bears of that. None: it is not broken.
pub fn made_of(kind: u8) -> Option<(&'static str, u8, f64)> {
    let of = match kind {
        furnish::BED => ("the bed", breaking::JOINERY, 1.6),
        furnish::NIGHTSTAND => ("the nightstand", breaking::JOINERY, 0.6),
        furnish::TABLE_LAMP => ("the lamp", breaking::TRINKET, 1.0),
        furnish::WARDROBE => ("the wardrobe", breaking::JOINERY, 1.6),
        furnish::DRESSER => ("the dresser", breaking::JOINERY, 1.2),
        furnish::DESK => ("the desk", breaking::JOINERY, 1.2),
        furnish::CHAIR => ("the chair", breaking::JOINERY, 0.5),
        furnish::BOOKSHELF => ("the shelves", breaking::JOINERY, 1.2),
        furnish::SOFA => ("the sofa", breaking::CLOTH, 1.5),
        furnish::ARMCHAIR => ("the armchair", breaking::CLOTH, 1.0),
        furnish::COFFEE_TABLE => ("the coffee table", breaking::JOINERY, 0.7),
        furnish::TV => ("the television", breaking::TRINKET, 1.0),
        furnish::TABLE => ("the table", breaking::JOINERY, 1.2),
        furnish::COUNTER => ("the counter", breaking::JOINERY, 1.5),
        furnish::STOVE => ("the stove", breaking::APPLIANCE, 1.0),
        furnish::FRIDGE => ("the fridge", breaking::APPLIANCE, 1.0),
        furnish::SINK => ("the sink", breaking::JOINERY, 1.5),
        furnish::BATH => ("the bath", breaking::POTTERY, 2.0),
        furnish::TOILET => ("the toilet", breaking::POTTERY, 1.0),
        furnish::BASIN => ("the basin", breaking::POTTERY, 0.7),
        furnish::FLOOR_LAMP => ("the lamp", breaking::TRINKET, 1.0),
        furnish::PLANT => ("the plant", breaking::TRINKET, 1.0),
        furnish::PICTURE => ("the picture", breaking::TRINKET, 1.0),
        furnish::MIRROR => ("the mirror", breaking::TRINKET, 1.0),
        furnish::SHOE_CABINET => ("the shoe cabinet", breaking::JOINERY, 0.7),
        furnish::COAT_STAND => ("the coat stand", breaking::JOINERY, 0.5),
        _ => return None,
    };
    Some(of)
}

impl PlanSlot {
    // The broken pieces of this house go from its list, after the edit file's lines (apply).
    pub(crate) fn wreck(&mut self, wrecks: &Vec<Wreck>) {
        self.lost.clear();
        let mut any = false;
        for n in 0..self.pieces.len() {
            let p = self.pieces[n];
            if p.state != REMOVED && wrecks.iter().any(|w| w.left <= 0.0 && w.lot_x == self.x && w.lot_y == self.y && w.is(&p)) {
                any = true;
                self.lost.push(p);
                self.pieces[n].state = REMOVED;
            }
        }
        if !any {
            return;
        }
        for n in 0..self.pieces.len() {
            let q = self.pieces[n];
            if q.state != REMOVED && self.lost.iter().any(|p| stands_on(&q, p)) {
                self.lost.push(q);
                self.pieces[n].state = REMOVED;
            }
        }
        // the placed ones, at the end of the list, go for good: a removed one would count as the seed's
        for k in 0..self.lost.len() {
            let p = self.lost[k];
            if p.state == PLACED {
                self.pieces.retain(|q| q.state != REMOVED || q.kind != p.kind || q.floor != p.floor || q.x != p.x || q.y != p.y);
            }
        }
        self.laid = furniture_stamp(&self.pieces);
    }

    // Is this placed piece broken?
    pub fn is_lost(&self, p: &Piece) -> bool {
        self.lost.iter().any(|q| q.state == PLACED && q.kind == p.kind && q.floor == p.floor && q.x == p.x && q.y == p.y)
    }
}

impl World {
    // The open houses that a line from a to b may meet: the chunk's slot and the place in it.
    fn homes_along(&self, a: [f64; 3], b: [f64; 3]) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        if !self.houses {
            return out;
        }
        let x0 = ((a[0].min(b[0]) - SPAN) / 1000.0).floor() as i32;
        let x1 = ((a[0].max(b[0]) + SPAN) / 1000.0).floor() as i32;
        let y0 = ((a[1].min(b[1]) - SPAN) / 1000.0).floor() as i32;
        let y1 = ((a[1].max(b[1]) + SPAN) / 1000.0).floor() as i32;
        let len = (b[0] - a[0]).abs() + (b[1] - a[1]).abs();
        for cy in y0..(y1 + 1) {
            for cx in x0..(x1 + 1) {
                let i = match self.get(cx, cy) {
                    Some(i) => i,
                    None => continue,
                };
                for k in 0..self.slots[i].open.len() {
                    let h = &self.slots[i].open[k];
                    if (h.cx - a[0]).abs() <= h.reach + len && (h.cy - a[1]).abs() <= h.reach + len {
                        out.push((i, k));
                    }
                }
            }
        }
        out
    }

    // The first piece of furniture that the line from a to b (x, y, height) meets.
    pub fn furniture_met(&self, a: [f64; 3], b: [f64; 3]) -> Option<PieceHit> {
        let homes = self.homes_along(a, b);
        let mut best: Option<PieceHit> = None;
        for m in 0..homes.len() {
            let (i, k) = homes[m];
            let h = &self.slots[i].open[k];
            let at = match housewalk::find_plan(&self.plans, &h.spec) {
                Some(p) if self.plans[p].ready() => p,
                _ => continue,
            };
            let (pa, pf) = to_local(&h.spec, a[0], a[1]);
            let (qa, qf) = to_local(&h.spec, b[0], b[1]);
            if let Some((t, n)) = piece_along(&self.plans[at], [pa, pf, a[2]], [qa, qf, b[2]], &[]) {
                if best.map(|m| t < m.t).unwrap_or(true) {
                    best = Some(PieceHit { t: t, slot: i, house: k, plan: at, n: n, piece: self.plans[at].pieces[n] });
                }
            }
        }
        best
    }

    // The first door that stands in the way of the line from a to b: a shut one, or the leaf of an open one that is out in the room.
    pub fn door_met(&self, a: [f64; 3], b: [f64; 3]) -> Option<(f64, DoorAt)> {
        let homes = self.homes_along(a, b);
        let mut best: Option<(f64, DoorAt)> = None;
        for m in 0..homes.len() {
            let (i, k) = homes[m];
            let h = &self.slots[i].open[k];
            let (pa, pf) = to_local(&h.spec, a[0], a[1]);
            let (qa, qf) = to_local(&h.spec, b[0], b[1]);
            for n in 0..h.doors.len() {
                if let Some(d) = h.door_block(n) {
                    let t = enter_box([pa, pf, a[2]], [qa, qf, b[2]], &d, 0.0);
                    if t <= 1.0 && best.map(|m| t < m.0).unwrap_or(true) {
                        best = Some((t, DoorAt { slot: i, house: k, n: n }));
                    }
                }
            }
        }
        best
    }

    // Takes `part` of its strength off a piece of furniture. Answers what is left of it, 1 to 0; at 0 it goes, and the house is made again
    // without it in this frame or the next.
    pub fn hurt_piece(&mut self, m: &PieceHit, part: f64) -> f64 {
        let (x, y) = (self.plans[m.plan].x, self.plans[m.plan].y);
        let mut n = self.doors.wrecks.len();
        for k in 0..self.doors.wrecks.len() {
            let w = &self.doors.wrecks[k];
            if w.lot_x == x && w.lot_y == y && w.is(&m.piece) {
                n = k;
            }
        }
        if n == self.doors.wrecks.len() {
            if n >= MOST {
                return 1.0;
            }
            self.doors.wrecks.push(Wreck { lot_x: x, lot_y: y, kind: m.piece.kind, floor: m.piece.floor, x: m.piece.x, y: m.piece.y, left: 1.0 });
        }
        let left = self.doors.wrecks[n].left - part;
        // (so many tenths are a whole, whatever the rounding)
        self.doors.wrecks[n].left = if left < 1.0e-6 { 0.0 } else { left };
        if self.doors.wrecks[n].left <= 0.0 {
            self.plans[m.plan].stamp = NOT_APPLIED;
            self.slots[m.slot].stale = true;
        }
        self.doors.wrecks[n].left
    }

    // All furniture whole again (a new life).
    pub(crate) fn mend_furniture(&mut self) {
        for n in 0..self.doors.wrecks.len() {
            let w = self.doors.wrecks[n];
            if w.left > 0.0 {
                continue;
            }
            for k in 0..self.plans.len() {
                if self.plans[k].x == w.lot_x && self.plans[k].y == w.lot_y {
                    self.plans[k].stamp = NOT_APPLIED;
                }
            }
            for i in 0..self.slots.len() {
                if self.slots[i].live && self.slots[i].open.iter().any(|h: &HouseWalk| h.spec.lcx == w.lot_x && h.spec.lcy == w.lot_y) {
                    self.slots[i].stale = true;
                }
            }
        }
        self.doors.wrecks.clear();
    }

    // The furniture of the house of this lot is to be gone through again for what is broken.
    pub(crate) fn plan_again(&mut self, lot_x: f64, lot_y: f64) {
        for k in 0..self.plans.len() {
            if self.plans[k].x == lot_x && self.plans[k].y == lot_y {
                self.plans[k].stamp = NOT_APPLIED;
            }
        }
    }

    // Can this door be beaten down by hand? Not the gate of a hangar or a barn.
    pub fn door_breaks(&self, at: DoorAt) -> bool {
        let h = &self.slots[at.slot].open[at.house];
        !(h.spec.civic == sites::HANGAR || (crate::barn::is(h.spec.civic) && h.cuts[h.doors[at.n].cut].front))
    }
}
