// angles - an angle brought back into one turn, for what a figure and a vehicle both count.

use fang::math::{PI, TWO_PI};

// An angle wrapped into [-pi, pi).
pub fn wrap_angle(a: f32) -> f32 {
    let k = ((a + PI) / TWO_PI).floor();
    a - k * TWO_PI
}

pub(crate) fn wrap64(a: f64) -> f64 {
    let two = 6.283185307179586;
    a - two * ((a + 3.141592653589793) / two).floor()
}
