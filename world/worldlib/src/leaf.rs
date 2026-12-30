// leaf - the door of a tall cupboard as it stands wide open: where it is, and how far the camera may go before it. Which ones stand open
// round the player is for survive_leaf.rs to say.

use crate::world::World;

const LENS: f64 = 8.0; // between the camera and a leaf

// A leaf as it stands wide open, in the world: its hinge, its edge and the height of its top.
#[derive(Clone, Copy)]
pub struct Leaf {
    pub a: (f64, f64),
    pub b: (f64, f64),
    pub top: f64,
}

impl Leaf {
    // From its nearest point to (x, y).
    pub fn off(&self, x: f64, y: f64) -> (f64, f64) {
        let (dx, dy) = (self.b.0 - self.a.0, self.b.1 - self.a.1);
        let t = (((x - self.a.0) * dx + (y - self.a.1) * dy) / (dx * dx + dy * dy).max(1.0e-6)).max(0.0).min(1.0);
        (x - self.a.0 - dx * t, y - self.a.1 - dy * t)
    }

    // How far the camera may go from p towards q, 0 to 1, to stay before it.
    fn before(&self, p: [f64; 3], q: [f64; 3]) -> f64 {
        let (dx, dy) = (self.b.0 - self.a.0, self.b.1 - self.a.1);
        let len = (dx * dx + dy * dy).sqrt().max(1.0e-6);
        // how far p and q are to one side of it
        let side = |x: f64, y: f64| ((x - self.a.0) * dy - (y - self.a.1) * dx) / len;
        let (s, e) = (side(p[0], p[1]), side(q[0], q[1]));
        if s * e >= 0.0 {
            return 1.0;
        }
        let t = s / (s - e);
        let along = ((p[0] + (q[0] - p[0]) * t - self.a.0) * dx + (p[1] + (q[1] - p[1]) * t - self.a.1) * dy) / len;
        if along < 0.0 || along > len || p[2] + (q[2] - p[2]) * t > self.top {
            return 1.0;
        }
        t * (1.0 - LENS / s.abs()).max(0.0)
    }
}

impl World {
    // How far the camera may go from p towards q before the open leaf of a cupboard is between them (the list: Survival::leaf_step).
    pub fn leaf_way(&self, p: [f64; 3], q: [f64; 3]) -> f64 {
        self.leaves.iter().fold(1.0, |m, l| l.before(p, q).min(m))
    }
}
