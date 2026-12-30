// peek - leaning out to a side on foot (docs/design/aiming.md, "Leaning"; the keys: survive_peek.rs). The feet stay where they are; what looks, shoots
// and is shot at goes aside: the eye behind the sights, the camera's pivot, the place a shot comes from, and what others see of one and aim at. They
// all go equally far, so that whoever can be shot from there can shoot back. A wall in the way lets one lean only as far as there is room.
// Upright (`Peek::out` 0) nothing here changes a bit of anything.

use fang::math::{cos, sin};

use crate::character::Character;
use crate::motion::{about_z, HEAD, NECK, SPINE0, SPINE1, SPINE2};
use crate::obstacle::Obstacle;
use crate::reach;
use crate::world::World;
use fang::anim::Pose;

pub const OUT: f64 = 16.0; // game units that the head and the chest go aside (48 cm; the body is 12 to each side)
const CLEAR: f64 = 9.0; // and so much is kept free beyond them (the camera at the eye keeps 8 from walls)
const RATE: f32 = 14.0; // how quickly one gets there: most of the way in 0.15 s
const HEIGHTS: [f64; 2] = [34.0, 54.0]; // above the feet: what must have room
const LOW: f64 = 11.0; // so much lower crouched

// The figure's part in it: how far the hips go, model metres, and what each joint turns, radians.
const HIPS: f32 = 0.12;
const TURNS: [f32; 4] = [0.10, 0.18, 0.16, 0.12]; // hips, and up the spine
const UPRIGHT: f32 = 0.30; // of it the neck and the head take back

#[derive(Clone, Copy)]
pub struct Peek {
    pub out: f32, // -1 all the way to the left .. 1 to the right
    yaw: f32,     // of who looks (the camera's): aside is square to it
}

impl Peek {
    pub fn none() -> Peek {
        Peek { out: 0.0, yaw: 0.0 }
    }

    // How far (x, y) what looks and shoots is from over the feet, game units.
    pub fn aside(&self) -> [f64; 2] {
        if self.out == 0.0 {
            return [0.0; 2];
        }
        let d = OUT * self.out as f64;
        [cos(self.yaw) as f64 * d, -(sin(self.yaw) as f64) * d]
    }
}

impl Character {
    // Once a step: towards `want` (-1 left, 1 right, 0 upright) of one who looks along `yaw`.
    pub fn lean_out(&mut self, world: &World, want: f32, yaw: f32, dt: f32, scratch: &mut Vec<Obstacle>) {
        if want == 0.0 && self.peek.out == 0.0 {
            return;
        }
        self.peek.yaw = yaw;
        let mut out = self.peek.out + (want - self.peek.out) * (RATE * dt).min(1.0);
        if (out - want).abs() < 0.01 {
            out = want;
        }
        let room = self.room_aside(world, if out < 0.0 { -1.0 } else { 1.0 }, scratch);
        self.peek.out = out.max(-room).min(room);
        self.invalidate_pose();
    }

    // The share of the way to a side (-1 or 1) that is free.
    fn room_aside(&self, world: &World, side: f64, scratch: &mut Vec<Obstacle>) -> f32 {
        let far = OUT + CLEAR;
        let (dx, dy) = (cos(self.peek.yaw) as f64 * side * far, -(sin(self.peek.yaw) as f64) * side * far);
        let mut free = 1.0f64;
        for up in HEIGHTS {
            let z = self.z + up - LOW * self.crouch as f64;
            if let Some(t) = world.sight_blocked([self.x, self.y, z], [self.x + dx, self.y + dy, z], scratch) {
                free = free.min(((t * far - CLEAR) / OUT).max(0.0));
            }
        }
        free as f32
    }

    // Where a point `standing` above the feet, `lying` when flat, is with the lean.
    pub fn aloft(&self, standing: f64, lying: f64) -> [f64; 3] {
        let a = self.peek.aside();
        [self.x + a[0], self.y + a[1], self.lowered(self.z + standing, lying)]
    }

    // The hips go a little to the side and the spine bends over them; the head stays more upright. (The legs then reach for the feet: motion.rs.)
    pub(crate) fn lean_pose(&self, p: &mut Pose) {
        let out = self.peek.out * (1.0 - self.motion.fallen());
        if out == 0.0 {
            return;
        }
        // (the model looks along +Z, so its right is -X)
        p.root.x -= HIPS * out;
        for (bone, turn) in [0, SPINE0, SPINE1, SPINE2].iter().zip(TURNS.iter()) {
            reach::turn(&self.skel, p, *bone, about_z(turn * out));
        }
        reach::turn(&self.skel, p, NECK, about_z(-0.4 * UPRIGHT * out));
        reach::turn(&self.skel, p, HEAD, about_z(-0.6 * UPRIGHT * out));
    }
}
