// geom - the An-2's dimensions, shared by the mesh (an2.rs) and the flight model (model.rs).
//
// Model frame: metres, origin at the centre of gravity, +X to the pilot's right (starboard), +Y up, and the nose points to -Z (so the
// tail is at +Z). This is the renderer's own convention (the camera looks down -Z): drawing the model with the identity matrix
// shows it flying away from the default camera, and a rotation of the model by the plane's attitude quaternion needs no axis swap.
// World frame of the flight model: metres, X east, Y up, Z south, so heading 0 (north) is -Z and heading 90 degrees is +X. These are
// the renderer's axes too: the world's game x is X and its game y is Z (see units.rs).

use fang::math::Vec3;

// Real figures (Antonov An-2; the numbers of the type's published specification, see README.md).
pub const WING_SPAN_UPPER: f32 = 18.2;
pub const WING_SPAN_LOWER: f32 = 14.2;
pub const WING_AREA: f32 = 71.5;
pub const LENGTH: f32 = 12.4;
pub const PROP_RADIUS: f32 = 1.8;

// The propeller hub (the spin axis is the model's Z axis) and the pilot's eye (the left seat, forward in the glazed cockpit).
pub const PROP_HUB: Vec3 = Vec3 { x: 0.0, y: 0.25, z: -5.45 };
pub const PILOT_EYE: Vec3 = Vec3 { x: -0.35, y: 1.42, z: -2.85 };

// Wheel contact points: the lowest point of each tyre, in the unloaded state.
pub const MAIN_WHEEL_RADIUS: f32 = 0.55;
pub const MAIN_LEFT: Vec3 = Vec3 { x: -1.75, y: -2.2, z: -0.6 };
pub const MAIN_RIGHT: Vec3 = Vec3 { x: 1.75, y: -2.2, z: -0.6 };
pub const TAIL_WHEEL: Vec3 = Vec3 { x: 0.0, y: -1.02, z: 5.3 };
pub const TAIL_WHEEL_RADIUS: f32 = 0.2;

// Points that must never touch the ground (a touch is a crash): left and right wing tips (lower, upper), prop tip, cowl, belly,
// tail belly, fin top, tailplane tips.
pub const CRASH_POINTS: [Vec3; 14] = [
    Vec3 { x: -7.1, y: -0.45, z: -0.4 },
    Vec3 { x: 7.1, y: -0.45, z: -0.4 },
    Vec3 { x: -9.1, y: 1.75, z: -0.8 },
    Vec3 { x: 9.1, y: 1.75, z: -0.8 },
    Vec3 { x: 0.0, y: -1.55, z: -5.45 },
    Vec3 { x: 0.0, y: -0.62, z: -5.0 },
    Vec3 { x: 0.0, y: -1.1, z: 0.5 },
    Vec3 { x: 0.0, y: -0.9, z: 2.5 },
    Vec3 { x: 0.0, y: -0.45, z: 6.4 },
    Vec3 { x: 0.0, y: 2.65, z: 6.2 },
    Vec3 { x: -2.7, y: 0.75, z: 5.8 },
    Vec3 { x: 2.7, y: 0.75, z: 5.8 },
    Vec3 { x: 0.0, y: 1.9, z: -3.0 },
    Vec3 { x: 0.0, y: 1.9, z: 1.0 },
];
// What each crash point is called (an index into the crash reasons of model.rs): 0 wing tip, 1 nose, 2 belly, 3 tail.
pub const CRASH_KIND: [u8; 14] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 3, 3, 2, 2];

// The overall extent of the model in its own frame (level attitude, wheels loaded as at rest): min and max corners.
pub const BOUNDS_MIN: Vec3 = Vec3 { x: -9.1, y: -2.2, z: -5.4 };
pub const BOUNDS_MAX: Vec3 = Vec3 { x: 9.1, y: 2.7, z: 6.65 };
// Radius of a sphere about the origin that contains the model.
pub const BOUNDING_RADIUS: f32 = 9.6;
