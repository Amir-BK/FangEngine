// game::tune - gameplay constants.

pub const W: i32 = 640;
pub const H: i32 = 360;

pub const CUBE: f32 = 120.0; // side of the toroidal world cube (ship at the centre)
pub const FOG_START: f32 = 28.0;
pub const FOG_END: f32 = 58.0;
pub const DUST_CUBE: f32 = 50.0;
pub const DUST_COUNT: usize = 90;
pub const STAR_COUNT: usize = 300;

pub const MAX_DT: f32 = 0.05;

pub const YAW_RATE: f32 = 2.0; // rad/s at full input
pub const PITCH_RATE: f32 = 1.7;
pub const TURN_RESP: f32 = 9.0; // angular-velocity smoothing, 1/s
// Mouse aiming (protocol v2): radians of yaw and pitch per pixel of mouse motion, on top of the keys; a ship that is not aimed with the mouse is unchanged.
pub const MOUSE_SENS: f32 = 0.0035;
pub const CAM_FOLLOW: f32 = 8.0; // camera orientation follow, 1/s
pub const THRUST: f32 = 30.0;
pub const MAX_SPEED: f32 = 36.0;
pub const BRAKE: f32 = 2.4; // velocity damping 1/s while braking
pub const DRAG: f32 = 0.02; // passive damping 1/s
pub const SHIP_RADIUS: f32 = 0.9;

pub const FIRE_COOLDOWN: f32 = 0.18;
pub const BULLET_SPEED: f32 = 95.0;
pub const BULLET_LIFE: f32 = 1.5;

pub const START_LIVES: i32 = 3;
pub const INVULN: f32 = 2.5;
pub const RESPAWN_DELAY: f32 = 2.0;
pub const WAVE_DELAY: f32 = 2.0;

pub const MAX_PARTICLES: usize = 600;

pub const ROCK_VARIANTS: usize = 5;
pub const ROCK_R: [f32; 3] = [6.0, 3.0, 1.5];
pub const ROCK_SCORE: [u32; 3] = [20, 50, 100];
pub const SPAWN_CLEAR: f32 = 38.0; // no asteroid spawns closer than this to the ship
