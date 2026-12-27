// animal - which drawing belongs to which animal (deer.rs, fox.rs, rabbit.rs), and how far its steps go.
use fang::batch::Batch;
use fang::math::TWO_PI;

use crate::shapes::Local;
use crate::wildlife::{Animal, DEER, FOX};
use crate::{deer, fox, rabbit};

// Radians of `stride` for every game unit gone at the speed it has. (A large one takes longer strides, or its feet would slide.)
pub fn pace(a: &Animal) -> f32 {
    let (long, scale) = match a.kind {
        DEER => (deer::GAIT.stride(a.speed), deer::scale(a)),
        FOX => (fox::GAIT.stride(a.speed), a.size),
        _ => (rabbit::GAIT.stride(a.speed), a.size),
    };
    TWO_PI / (long * crate::beast::CM * scale)
}

pub fn draw(b: &mut Batch, a: &Animal, ox: f64, oy: f64) {
    let f = Local::new(a.x - ox, a.y - oy, a.z, a.yaw);
    match a.kind {
        DEER => deer::draw(b, a, f),
        FOX => fox::draw(b, a, f),
        _ => rabbit::draw(b, a, f),
    }
}
