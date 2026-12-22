// senses - what a zombie sees and hears, and how loud the player is. Ported from ZombieGame's senses.js (and the noise radii of
// sim/players.js, search.js, weapons.js). Pure: whether something is in the way is asked of the world by the caller
// (World::sight_blocked) and passed in. Owner: the foes slice.

pub const SIGHT: f64 = 420.0;
pub const SIGHT_SNEAKING: f64 = 210.0;
pub const CONE_COS: f64 = 0.5; // half the view cone: 60 degrees
pub const CONE_NEAR: f64 = 65.0; // nearer than this it needs no cone
pub const WALL_HEARING: f64 = 0.65; // through a wall a noise carries this much of its radius
pub const HUNT_MEMORY: f64 = 15.0; // seconds it hunts after losing sight
pub const WANDER_SPEED: f64 = 18.0;
pub const INVESTIGATE_NOISE: f64 = 5.0; // seconds of looking about after reaching a noise ...
pub const INVESTIGATE_SIGHT: f64 = 3.0; // ... and after reaching where the player was last seen

// noises: how far they carry, game units
pub const NOISE_SNEAKING: f64 = 25.0; // a footstep
pub const NOISE_WALKING: f64 = 110.0;
pub const NOISE_SPRINTING: f64 = 160.0;
pub const STEP_EVERY: f64 = 0.6; // seconds between two footstep noises
pub const NOISE_SEARCHING: f64 = 220.0;
pub const NOISE_SHOT: f64 = 950.0; // times the weapon's own factor
pub const NOISE_MELEE: f64 = 60.0;

// What a zombie is doing. Hunt: it knows where the player is and comes (the night's pack, and after a chase).
#[derive(Clone, Copy, PartialEq)]
pub enum Mind {
    Idle,
    Wander,
    Investigate,
    Chase,
    Hunt,
}

// How far a zombie sees: `light` is 1 by day and night::NIGHT_SIGHT by night.
pub fn sight_range(sneaking: bool, light: f64) -> f64 {
    (if sneaking { SIGHT_SNEAKING } else { SIGHT }) * light
}

// Is the point (dx, dy) from the zombie, looking along the unit vector (fx, fy), near enough and inside its view cone?
pub fn in_view(dx: f64, dy: f64, fx: f64, fy: f64, range: f64) -> bool {
    let d = (dx * dx + dy * dy).sqrt();
    if d > range {
        return false;
    }
    d <= CONE_NEAR || dx * fx + dy * fy >= d * CONE_COS
}

// Is a noise of `radius` heard `distance` away by a zombie whose hearing factor is `hearing`?
pub fn hears(distance: f64, radius: f64, hearing: f64, wall_between: bool) -> bool {
    let reach = if wall_between { radius * WALL_HEARING * hearing } else { radius * hearing };
    distance <= reach
}

pub fn footstep_radius(sneaking: bool, sprinting: bool) -> f64 {
    if sneaking {
        NOISE_SNEAKING
    } else if sprinting {
        NOISE_SPRINTING
    } else {
        NOISE_WALKING
    }
}
