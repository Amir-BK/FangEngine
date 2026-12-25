// senses - what a zombie sees and hears, and how loud the player is. Ported from ZombieGame's senses.js (and the noise radii of
// sim/players.js, search.js, weapons.js). Pure: whether something is in the way is asked of the world by the caller
// (World::sight_blocked) and passed in. Owner: the foes slice.

use fang::math::{cos, sin, TWO_PI};

pub const SIGHT: f64 = 420.0;
pub const SIGHT_SNEAKING: f64 = 210.0;
pub const SIGHT_LYING: f64 = 120.0; // one who lies flat
pub const CONE_COS: f64 = 0.5; // half the view cone: 60 degrees
pub const CONE_NEAR: f64 = 65.0; // nearer than this it needs no cone
pub const WALL_HEARING: f64 = 0.65; // through a wall a noise carries this much of its radius
pub const HUNT_MEMORY: f64 = 15.0; // seconds it hunts after losing sight
pub const WANDER_SPEED: f64 = 18.0;
pub const INVESTIGATE_NOISE: f64 = 5.0; // seconds it goes towards a noise ...
pub const INVESTIGATE_SIGHT: f64 = 3.0; // ... and towards where the player was last seen
pub const HUNT_LINGER: f64 = 1.0; // and towards where it last was, once a hunt has run out
// On purpose unlike the original (3 to 7 standing, 1.5 to 3 strolling): the undisturbed stroll more than they stand.
pub const IDLE_MIN: f64 = 1.5; // it stands this long, or up to IDLE_SPREAD longer,
pub const IDLE_SPREAD: f64 = 2.5;
pub const WANDER_MIN: f64 = 3.0; // and strolls this long, or up to WANDER_SPREAD longer
pub const WANDER_SPREAD: f64 = 4.0;
pub const ARRIVED: f64 = 10.0; // this near what it went to look at, it is there

// noises: how far they carry, game units
pub const NOISE_SNEAKING: f64 = 25.0; // a footstep
pub const NOISE_LYING: f64 = 10.0; // of one who crawls
pub const NOISE_WALKING: f64 = 110.0;
pub const NOISE_SPRINTING: f64 = 160.0;
pub const NOISE_SWIMMING: f64 = 60.0; // the strokes of one who swims, fast or not
pub const STEP_EVERY: f64 = 0.6; // seconds between two footstep noises
pub const NOISE_MOTOR: f64 = 900.0; // a boat's outboard flat out; rowing is 0.04 of it, between a sneaking step and a swimmer
pub const NOISE_SEARCHING: f64 = 220.0;
pub const NOISE_SHOT: f64 = 950.0; // times the weapon's own factor
pub const NOISE_MELEE: f64 = 60.0;
// ours: the cry of a zombie that has noticed the player, and a feral's
pub const NOISE_CRY: f64 = 330.0;
pub const NOISE_SHRIEK: f64 = 650.0;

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

// The same for one who lies flat on the ground.
pub fn sight_range_lying(light: f64) -> f64 {
    SIGHT_LYING * light
}

// Is the point (dx, dy) from the zombie, looking along the unit vector (fx, fy), near enough and inside its view cone?
pub fn in_view(dx: f64, dy: f64, fx: f64, fy: f64, range: f64) -> bool {
    let d = (dx * dx + dy * dy).sqrt();
    if d > range {
        return false;
    }
    d < CONE_NEAR || dx * fx + dy * fy >= d * CONE_COS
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

// What a zombie has in its head (senses.js updateZombieSenses). `timer` is how long what it is doing still lasts: standing, strolling
// or going to look; `hunt` how long it still knows where the player is after losing sight; (face_x, face_y) is where it looks.
#[derive(Clone, Copy)]
pub struct Brain {
    pub mind: Mind,
    pub goal_x: f64,
    pub goal_y: f64,
    pub timer: f64,
    pub hunt: f64,
    pub face_x: f64,
    pub face_y: f64,
}

// How long a zombie stands before it strolls, `roll` in [0, 1).
pub fn idle_time(roll: f64) -> f64 {
    IDLE_MIN + roll * IDLE_SPREAD
}

// The way from (x, y) towards the goal, one step of it: nothing when it is within `near`.
fn towards(b: &mut Brain, x: f64, y: f64, speed: f64, dt: f64, near: f64) -> (f64, f64) {
    let dx = b.goal_x - x;
    let dy = b.goal_y - y;
    let d = (dx * dx + dy * dy).sqrt();
    if d <= near || d <= 0.0 {
        return (0.0, 0.0);
    }
    let step = d.min(speed * dt);
    b.face_x = dx / d;
    b.face_y = dy / d;
    (dx / d * step, dy / d * step)
}

// One step of one zombie that stands at (x, y) and walks at `speed`: `seen` is where it sees the player, `heard` where the noise it
// has just heard was, `prey` where the player is, for as long as there is one to hunt (alive and on foot). `roll1` and `roll2`, in
// [0, 1), are the dice of this step, used in that order. Answers how far it wants to move.
pub fn think(b: &mut Brain, x: f64, y: f64, seen: Option<(f64, f64)>, heard: Option<(f64, f64)>, prey: Option<(f64, f64)>, speed: f64, dt: f64, roll1: f64, roll2: f64) -> (f64, f64) {
    b.timer -= dt;
    b.hunt -= dt;
    if let Some(p) = seen {
        b.mind = Mind::Chase;
        b.goal_x = p.0;
        b.goal_y = p.1;
        b.timer = INVESTIGATE_SIGHT;
        return towards(b, x, y, speed, dt, 0.0);
    }
    if b.mind == Mind::Chase {
        b.mind = Mind::Hunt; // lost sight of its quarry
        b.hunt = HUNT_MEMORY;
    }
    if b.mind == Mind::Hunt {
        match prey {
            Some(p) => {
                if b.hunt > 0.0 {
                    b.goal_x = p.0;
                    b.goal_y = p.1;
                    b.timer = HUNT_LINGER;
                    return towards(b, x, y, speed, dt, ARRIVED);
                }
            }
            None => {}
        }
        b.mind = Mind::Investigate;
    }
    // a noise (a hunter does not come this far)
    if let Some(n) = heard {
        b.mind = Mind::Investigate;
        b.goal_x = n.0;
        b.goal_y = n.1;
        b.timer = INVESTIGATE_NOISE;
    }
    if b.mind == Mind::Investigate {
        let dx = b.goal_x - x;
        let dy = b.goal_y - y;
        if b.timer > 0.0 && dx * dx + dy * dy > ARRIVED * ARRIVED {
            return towards(b, x, y, speed, dt, ARRIVED);
        }
        b.mind = Mind::Idle;
        b.timer = idle_time(roll1);
        return (0.0, 0.0);
    }
    if b.mind == Mind::Idle {
        if b.timer <= 0.0 {
            b.mind = Mind::Wander;
            b.timer = WANDER_MIN + roll1 * WANDER_SPREAD;
            let angle = (roll2 as f32) * TWO_PI;
            b.face_x = cos(angle) as f64;
            b.face_y = sin(angle) as f64;
        }
    } else if b.timer <= 0.0 {
        b.mind = Mind::Idle;
        b.timer = idle_time(roll1);
    }
    if b.mind == Mind::Wander {
        return (b.face_x * WANDER_SPEED * dt, b.face_y * WANDER_SPEED * dt);
    }
    (0.0, 0.0)
}
