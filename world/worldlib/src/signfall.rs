// signfall - what a chunk keeps of its road signs so that one can be knocked over whole (survive_debris.rs): the triangles it was drawn with, taken
// from the chunk's own mesh as it is built, and what stays of it in the ground. A sign stands on one post or on two; each post is a thing of its
// own that gives way (carbox::is_sign), and the plate goes with the first of them.

use fang::batch::{Batch, MAT_PLAIN};
use fang::color::Color;
use fang::math::Vec3;
use worldgen::edits;
use worldgen::terrain::Ctx;

use crate::obstacle::{Obstacle, SIGN};
use crate::shapes::{link, prism, pt};
use crate::world::World;

pub struct Stood {
    pub posts: Vec<[f64; 2]>,       // each one's own place, as its obstacle has it
    pub parts: Vec<(usize, usize)>, // the triangles of each post, and at last those of the plate, from and to
    pub shape: Batch,               // local to the chunk
}

// Has the sign or the post whose own place is (x, y) been knocked down?
pub fn down(ctx: &Ctx, x: f64, y: f64) -> bool {
    ctx.edits.knocked(edits::SIGN, x, y).is_some()
}

// The obstacle of a sign is one that gives way.
pub fn gives(mut o: Obstacle) -> Obstacle {
    o.prop = true;
    o.size = SIGN;
    o
}

// The sign that `b` has got since it had `marks[0]` triangles: up to `marks[k + 1]` post k, up to the last mark the plate.
pub fn keep(out: &mut Vec<Stood>, b: &Batch, posts: &[[f64; 2]], marks: &[usize]) {
    let mut shape = Batch::new();
    let first = marks[0];
    for t in first..marks[marks.len() - 1] {
        let v = |n: usize| b.positions[b.indices[t * 3 + n] as usize];
        shape.mat = b.mats[t];
        shape.add_tri_pts(v(0), v(1), v(2), b.colors[t]);
    }
    let mut parts: Vec<(usize, usize)> = Vec::new();
    for k in 1..marks.len() {
        parts.push((marks[k - 1] - first, marks[k] - first));
    }
    while parts.len() <= posts.len() {
        parts.push((0, 0)); // (no plate of its own: it is one with the post, or gone)
    }
    out.push(Stood { posts: posts.to_vec(), parts: parts, shape: shape });
}

// What is left of a post in the ground: a stub, torn off and bent.
pub fn stub(b: &mut Batch, x: f64, y: f64, g: f64, r: f64, col: Color) {
    b.mat = MAT_PLAIN;
    prism(b, x, y, g - 8.0, r, 12.0, 6, false, col);
    let k = worldgen::hash::mixed(x, y, 431) * 6.28;
    let (dx, dy) = (fang::math::cos(k as f32) as f64, fang::math::sin(k as f32) as f64);
    let at = pt(x, g + 3.0, y);
    let tip: Vec3 = pt(x + dx * 4.0, g + 9.5, y + dy * 4.0);
    link(b, at, tip, (r * 0.95) as f32, (r * 0.6) as f32, col);
}

impl World {
    // The sign one of whose posts is `o`, the corner of its chunk, and which post that is.
    pub fn sign_of(&self, o: &Obstacle) -> Option<(&Stood, (f64, f64), usize)> {
        for s in self.slots.iter() {
            let (ox, oy) = (s.cx as f64 * 1000.0, s.cy as f64 * 1000.0);
            if !s.live || (o.x - ox - 500.0).abs() > 900.0 || (o.y - oy - 500.0).abs() > 900.0 {
                continue;
            }
            for t in s.signs.iter() {
                if let Some(k) = t.posts.iter().position(|p| (p[0] - o.x).abs() < 0.05 && (p[1] - o.y).abs() < 0.05) {
                    return Some((t, (ox, oy), k));
                }
            }
        }
        None
    }
}
