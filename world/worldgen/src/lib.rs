// worldgen - the numeric half of the FangEngine "world" example: ports of the world generator of the
// ZombieGame JavaScript/three.js game (hashes, value noise, biome weights, zones, town roads and lots, the legacy
// height field, ground colours, tree styles). Pure functions of a seed and a point, no rendering and no I/O, so the
// same code is checked against the original JavaScript (world/worldcheck, tools/golden) and benchmarked.
// All of it is f64/u32 maths with the same operation order as the JavaScript so results agree to the last bit
// wherever only + - * / and floor are involved.
//
// For a program of your own start with land.rs (README.md): it asks all this in metres. The other modules are what the game is built on.
pub mod land;
pub mod airbase;
pub mod airfield;
pub mod basins;
pub mod biome;
pub mod civic;
pub mod civicplan;
pub mod clearings;
pub mod coast;
pub mod colour;
pub mod edits;
pub mod furnish;
pub mod hash;
pub mod houseplan;
pub mod houseplanner;
pub mod houserooms;
pub mod housestairs;
pub mod housewalls;
pub mod housewfc;
pub mod island;
pub mod keymap;
pub mod known;
pub mod noise;
pub mod opensimplex;
pub mod organic;
pub mod outposts;
pub mod places;
pub mod organic_rng;
pub mod organic_streets;
pub mod relief;
pub mod rivers;
pub mod rivers_ground;
pub mod rivers_levels;
pub mod islerivers;
pub mod isleroads;
pub mod rivers_query;
pub mod rng;
pub mod signs;
pub mod power;
pub mod skilift;
pub mod bunker;
pub mod roads;
pub mod terrain;
pub mod townname;
pub mod townname_weights;
pub mod trees;
pub mod upland;
pub mod water;
pub mod weather;
pub mod weather_sound;
pub mod zones;
