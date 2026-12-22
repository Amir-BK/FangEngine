// fangsynth - sounds that follow the game, written as text. A patch (patch.rs) says how a sound is made: inputs the game drives,
// knobs a person turns, and one named step on a line. A preset is a list of knob values for a patch. A Voice (voice.rs) is one
// playing copy. The same patch, preset, inputs and seeds give the same samples in every build. Nothing here touches a device.
// The design is docs/design/audio.md; the patches are in sounds/.
pub mod patch;
pub mod voice;

pub use patch::{parse_patch, parse_presets, Patch, Preset};
pub use voice::Voice;

pub const RATE: usize = 44100; // samples a second, as rattlib and fangsound have it
pub const BLOCK: usize = 64; // samples worked out at a time; an input or a knob moves in a straight line inside one
