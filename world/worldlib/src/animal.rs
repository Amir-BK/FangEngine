// animal - which drawing belongs to which animal (deer.rs, fox.rs, rabbit.rs, wolf.rs, boar.rs, crow.rs),
// how far its steps go, and the carcass pose when dead.
use fang::batch::Batch;
use fang::math::{Vec3, TWO_PI};
use survival::fauna;

use crate::shapes::Local;
use crate::wildlife::{Animal, BOAR, CROW, DEER, FOX, RABBIT, WOLF};
use crate::{boar, crow, deer, fox, rabbit, wolf};

// Radians of `stride` for every game unit gone at the speed it has. (A large one takes longer strides, or its feet would slide.)
pub fn pace(a: &Animal) -> f32 {
    let (long, scale) = match a.kind {
        DEER => (deer::GAIT.stride(a.speed), deer::scale(a)),
        FOX => (fox::GAIT.stride(a.speed), a.size),
        RABBIT => (rabbit::GAIT.stride(a.speed), a.size),
        WOLF => (wolf::GAIT.stride(a.speed), a.size),
        BOAR => (boar::GAIT.stride(a.speed), a.size),
        CROW => return 0.14,
        _ => (rabbit::GAIT.stride(a.speed), a.size),
    };
    TWO_PI / (long * crate::beast::CM * scale)
}

pub fn draw(b: &mut Batch, a: &Animal, ox: f64, oy: f64) {
    let mut pose = *a;
    let mut f = Local::new(a.x - ox, a.y - oy, a.z + a.altitude, a.yaw);
    if !a.alive() && a.kind != CROW {
        // Carcass pose: rolled onto its side on the ground.
        let r = fauna::def(a.kind).radius as f32;
        pose.speed = 0.0;
        pose.graze = 0.0;
        pose.alarm = 0.0;
        pose.anger = 0.0;
        pose.idle = 0.2;
        let old_up = f.up;
        let old_side = f.side;
        f.origin = f.origin + Vec3::new(0.0, r * 0.0035, 0.0);
        f.up = old_side;
        f.side = old_up * -1.0;
    }
    match pose.kind {
        DEER => deer::draw(b, &pose, f),
        FOX => fox::draw(b, &pose, f),
        RABBIT => rabbit::draw(b, &pose, f),
        WOLF => wolf::draw(b, &pose, f),
        BOAR => boar::draw(b, &pose, f),
        CROW => crow::draw(b, &pose, f),
        _ => rabbit::draw(b, &pose, f),
    }
}
