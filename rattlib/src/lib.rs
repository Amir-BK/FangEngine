// rattlib - a small game library for programs written by agents, on the Fang engine. See README.md: it is meant to be read alone.
pub mod app;
pub mod backend;
pub mod collide;
pub mod draw;
pub mod geom;
pub mod input;
pub mod list;
pub mod png;
pub mod raster;
pub mod report;
pub mod script;
pub mod see;
pub mod types;
pub mod sound;
pub mod synth;
pub mod wav;

pub use app::App;
pub use collide::*;
pub use draw::MeshId;
pub use fang::math::{atan2, cos, sin, PI};
pub use geom::text_width;
pub use input::{Key, Mouse};
pub use types::{vec2, vec3, Color, Rect, Vec2, Vec3};
pub use sound::Sound;
pub use synth::{Tone, Wave};
