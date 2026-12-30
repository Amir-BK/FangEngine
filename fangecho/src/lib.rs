// fangecho - what the walls round an ear do to a sound, found by rays: which echoes come back, how long and how dull a room rings (trace.rs), and
// which way a sound takes to the ear when a wall is between, through a doorway or round a corner (ways.rs). It is given plain boxes (scene.rs) and knows
// nothing of a game or a mixer. No clock and no chance in it: the same boxes give the same answer in every build.
//
// Metres, seconds and hertz. x and y lie flat, z is up. The origin is the caller's; keep it within a few hundred metres (f32).
pub mod scene;
pub mod trace;
pub mod ways;

pub use scene::{Hit, Opening, Scene, Wall};
pub use trace::{Answer, Echo, Tracer, ECHOES};
pub use ways::{Way, Ways};

pub const SPEED: f32 = 342.0; // of sound, m/s
