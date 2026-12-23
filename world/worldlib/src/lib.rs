// worldlib - the part of the world example that does not draw: the chunk ring, the terrain / town / scatter / character
// geometry as fang Batches and SkinMeshes, the character and its boom camera, and the game state with its controls and HUD
// (game.rs). The software binary (world/world) and the Vulkan one (world/worldvk) are both a thin loop around it.
pub mod airfield;
pub mod body;
pub mod carbody;
pub mod cardrive;
pub mod carmodel;
pub mod cars;
pub mod character;
pub mod chunk;
pub mod clock;
pub mod collide;
pub mod doors;
pub mod drivetrain;
pub mod editfile;
pub mod editor;
pub mod eztree;
pub mod farforest;
pub mod farhouses;
pub mod farmap;
pub mod farroads;
pub mod fingerprint;
pub mod flight;
pub mod foliage;
pub mod furniture;
pub mod game;
pub mod gfx;
pub mod groundcover;
pub mod grove; // the tall branching trees (Pal::forest)
pub mod housechange; // which houses a change of the edits touched
pub mod housewalk;
pub mod interior;
pub mod nightlights;
pub mod obstacle;
pub mod onslaught;
pub mod padkeys;
pub mod parkedcars;
pub mod people; // the dressed figures of the richer look
pub mod pointed;
pub mod pointer;
pub mod ragdoll;
pub mod rigdata;
pub mod scatter;
pub mod shapes;
pub mod sounding;
pub mod street;
pub mod provisions;
pub mod wildlife;
mod animal;
pub mod survive;
pub mod survive_doors;
pub mod survive_fight;
pub mod survive_foes;
pub mod survive_held;
pub mod survive_loot;
pub mod survive_night;
pub mod survive_sounds;
pub mod things;
mod civic;
pub mod sites;
mod outposts;
pub mod town;
pub mod townprops;
pub mod traffic;
pub mod world;
