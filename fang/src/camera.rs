// fang::camera - looks down its local -Z with +Y up.

use crate::math::{Mat4, Quat, Vec3, PI};

#[derive(Clone, Copy)]
pub struct Camera {
    pub position: Vec3,
    pub orientation: Quat,
    pub fov_y: f32, // radians
    pub near: f32,
    pub far: f32,
}

impl Camera {
    pub fn new() -> Camera {
        Camera {
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            fov_y: 60.0 * PI / 180.0,
            near: 0.1,
            far: 1000.0,
        }
    }
    pub fn forward(&self) -> Vec3 {
        self.orientation.rotate(Vec3::new(0.0, 0.0, -1.0))
    }
    pub fn right(&self) -> Vec3 {
        self.orientation.rotate(Vec3::new(1.0, 0.0, 0.0))
    }
    pub fn up(&self) -> Vec3 {
        self.orientation.rotate(Vec3::new(0.0, 1.0, 0.0))
    }
    // world -> view
    pub fn view_matrix(&self) -> Mat4 {
        let r = Mat4::from_quat(self.orientation.conjugate());
        let t = Mat4::translation(-self.position);
        r.mul(&t)
    }
    pub fn projection(&self, aspect: f32) -> Mat4 {
        Mat4::perspective(self.fov_y, aspect, self.near, self.far)
    }
}
