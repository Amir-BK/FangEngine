// cam - where the camera is and looks: what the game moves, and what survival aims along.

pub const MOUSE_SENS: f32 = 0.0035;

pub struct Cam {
    pub x: f64,
    pub y: f64,
    pub alt: f64,
    pub yaw: f32,
    pub pitch: f32,
}
