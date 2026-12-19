// fang::rng - xorshift32 generator (deterministic, no overflow panics).

use crate::math::Vec3;

#[derive(Clone, Copy)]
pub struct Rng {
    pub state: u32,
}

impl Rng {
    pub fn new(seed: u32) -> Rng {
        let mut s = seed.wrapping_mul(2654435761).wrapping_add(0x9E3779B9);
        if s == 0 {
            s = 0x1234ABCD;
        }
        let mut r = Rng { state: s };
        // warm up
        r.next_u32();
        r.next_u32();
        r
    }
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x = x ^ (x << 13);
        x = x ^ (x >> 17);
        x = x ^ (x << 5);
        self.state = x;
        x
    }
    // uniform in [0, 1)
    pub fn next_f32(&mut self) -> f32 {
        let v = self.next_u32() >> 8;
        (v as f32) * (1.0 / 16777216.0)
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
    // uniformly distributed point on the unit sphere
    pub fn unit_vec3(&mut self) -> Vec3 {
        // rejection sampling in the unit ball
        loop {
            let x = self.range(-1.0, 1.0);
            let y = self.range(-1.0, 1.0);
            let z = self.range(-1.0, 1.0);
            let l2 = x * x + y * y + z * z;
            if l2 <= 1.0 && l2 > 0.0001 {
                let inv = 1.0 / l2.sqrt();
                return Vec3::new(x * inv, y * inv, z * inv);
            }
        }
    }
}
