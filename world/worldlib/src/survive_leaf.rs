// survive_leaf - the open doors of a wardrobe, a locker or a fridge move aside whoever stands in them: a body behind such a leaf had its arm
// come through it. Only the player, and only as far as there is room; who walks against one goes round it. The camera comes in before a leaf
// that would stand between it and the player (leaf.rs). Drawers and the low doors of kitchen cupboards, over which one leans, are left
// alone. Ours, not ZombieGame's.

use crate::character::Character;
use crate::furniture;
use crate::leaf::Leaf;
use crate::shelves::Opening;
use crate::survive::Survival;
use crate::world::World;

pub const CLEAR: f64 = 17.0; // the middle of the body from a leaf: the shoulders, and an arm that holds something
const TALL: f64 = 45.0; // a leaf that ends lower than this over the feet is leant over
const PACE: f64 = 70.0; // units a second one is moved, slower than a walk
const BODY: f64 = 14.0;
const ARMS: f64 = 38.0; // a leaf nearer than this: what is in the hands is held in (survive_held.rs)
const ROUND: f64 = 110.0; // so near is a piece looked at (the camera's boom is 97 long indoors)

impl Opening {
    // The tall leaves of this piece as they stand wide open.
    pub fn leaves(&self, out: &mut Vec<Leaf>) {
        let (w, d) = self.size();
        let mut list = Vec::new();
        furniture::fronts(self.piece.kind, w, self.piece.height, &mut list);
        for f in list.iter() {
            if f.drawer || f.h1 < TALL {
                continue;
            }
            let [u0, v0, u1, v1] = furniture::leaf_line(self.piece.kind, d, f, list.len(), 1.0);
            let at = |u: f64, v: f64| (self.cx - self.fy * u + self.fx * v, self.cy + self.fx * u + self.fy * v);
            out.push(Leaf { a: at(u0, v0), b: at(u1, v1), top: self.z + f.h1 });
        }
    }
}

impl Survival {
    pub(crate) fn leaf_step(&mut self, world: &mut World, ch: &mut Character, dt: f64) {
        for h in self.loot.shelves.houses.iter() {
            for o in h.openings.iter() {
                if o.swing >= 1.0 && (o.cx - ch.x).abs() < ROUND && (o.cy - ch.y).abs() < ROUND && (o.z - ch.z).abs() < 30.0 {
                    o.leaves(&mut world.leaves);
                }
            }
        }
        self.fight.near = world.leaves.iter().any(|l| {
            let (ax, ay) = l.off(ch.x, ch.y);
            ax * ax + ay * ay < ARMS * ARMS
        });
        // (where the server says where one stands nobody is moved)
        if self.loot.shelves.shared || !self.player.indoors || self.hide.is_some() || self.leap.is_some() || self.slip.is_some() || self.lying {
            return;
        }
        let (mut px, mut py) = (0.0, 0.0);
        for l in world.leaves.iter() {
            let (ax, ay) = l.off(ch.x, ch.y);
            let d = (ax * ax + ay * ay).sqrt();
            if d < CLEAR && d > 0.01 {
                px += ax / d * (CLEAR - d);
                py += ay / d * (CLEAR - d);
            }
        }
        let d = (px * px + py * py).sqrt();
        if d < 0.05 {
            return;
        }
        let step = (PACE * dt).min(d);
        let (mut x, mut y) = (ch.x + px / d * step, ch.y + py / d * step);
        world.collide_circle(&mut x, &mut y, BODY, ch.z, &mut self.scratch);
        // (what stands about may push one farther than this, or up against another wall)
        if (x - ch.x).abs() + (y - ch.y).abs() <= step * 2.0 {
            ch.x = x;
            ch.y = y;
        }
    }
}
