// worldlib - the part of the world example that does not draw: the chunk ring, the terrain / town / scatter / character
// geometry as fang Batches and SkinMeshes, the character and its boom camera, and the game state with its controls and HUD
// (game.rs). The software binary (world/world) and the Vulkan one (world/worldvk) are both a thin loop around it.
pub mod afar; // the vehicles that stand too far off for those that keep them
pub mod airbase;
pub mod airdrop; // a round of battle royale begins in an aeroplane
pub mod airfield;
pub mod angles;
pub mod barn;
pub mod church; // the church of the towns and larger villages
mod church_looks;
pub mod churchyard; // and the graves beside it
pub mod samples; // one building of every kind, for the tools
pub mod beds;
pub mod brush; // the wild bushes, and what flattens them
pub mod bikemodel;
pub mod bikepose;
pub mod bikes;
pub mod landing;
pub mod landmarks;
pub mod lodge;
pub mod boatmodel;
pub mod boats;
pub mod cam;
pub mod blazeshow; // what is seen of a fire: flames, smoke, light, sparks
pub mod boatshown; // the boats of a shared world
pub mod body;
pub mod bridge;
pub mod carbody;
pub mod carbox; // a car as a box on the ground
pub mod blocks;
pub mod cellways;
pub mod logfly; // and one that a car has struck, in flight
pub mod logs; // the trees that have been felled
pub mod logwalk; // and a log as something in the way
pub mod ruins; // the houses that have come down
pub mod logdraw; // and how the plain ones are drawn, with their notches
pub mod wordsbreak; // the console's words for both
pub mod ruindraw; // and what they look like
pub mod keep; // what stays of the world round what the player has built
pub mod breakwall;
pub mod bunker;
pub mod roofs; // and holes in roofs
pub mod roofcut; // and how they look
pub mod wreck; // broken furniture and doors
pub mod walls; // what stands out of a building's walls in the richer look
pub mod cardrive;
pub mod carmodel;
pub mod cardents; // the look of a car that ran into things
pub mod cars;
pub mod character;
pub mod chunk;
pub mod chute; // the parachute as it is seen
pub mod clock;
pub mod clothes; // what the figure of single player wears
pub mod clutter; // what was left lying in the rooms; only drawn
pub mod closeups; // the goods on the shelves, the lamps and the television sets near the camera; only drawn
pub mod collide;
pub mod commands; // the words of the console: what there is, what each takes, and how a line begun goes on
pub mod company; // the other players of a shared world, as a client draws them
pub mod convoy; // and the vehicles they sit in
pub mod stage; // a scene: units, orders and a cinematic camera (docs/design/scenes.md)
pub mod stagefile;
pub mod stagepath;
pub mod tumble; // one stiff thing that flies and comes to rest
pub mod vault; // on-foot jumping, low-obstacle/window vaulting, and procedural jump/vault poses
pub mod settle; // letters that stand or fall on uneven ground
pub mod cloth; // XPBD vertex cloth simulation for long coat hems
pub mod cyrillic;
pub mod deck;
pub mod digest;
pub mod felled; // what cars have knocked down in a shared world
pub mod feet; // a figure on foot as numbers
pub mod fishers;
pub mod fleet; // the cars and bicycles of a shared world
pub mod fleetair; // the aircraft and the parachutes of such a world
pub mod fleetboat; // the boats of such a world
pub mod lighthouse;
pub mod port;
pub mod powerline;
mod port_cargo;
mod port_crane;
pub mod portside;
mod portside_looks;
pub mod sheds;
pub mod ship;
pub mod statuepark;
pub mod statuepark_figures;
mod statuepark_poses;
pub mod statuepark_reliefs;
mod statuepark_props;
pub mod statuepark_hall;
pub mod statuepark_stairs;
pub mod statuepark_trees;
pub mod terminal;
pub mod tower;
pub mod transmitter;
pub mod wharf;
pub mod doors;
pub mod doorways; // the door in front, and the way through it
pub mod drivetrain;
pub mod editfile;
pub mod editor;
mod editor_rooms;
pub mod eztree;
pub mod fardetail;
pub mod falls;
pub mod farbuildings;
pub mod farforest;
pub mod farhouses;
pub mod farmap;
pub mod farroads;
pub mod fingerprint;
pub mod flats;
pub mod flight;
pub mod flightkeys;
pub mod floors; // what is under a place
pub mod flightshown;
pub mod foliage;
pub mod frames;
pub mod furniture;
pub mod game;
pub mod gfx;
pub mod groundcover;
pub mod grove; // the tall branching trees (Pal::forest)
pub mod hair; // extended procedural bones: dynamic hair, brim, cords, eyelids, brows
pub mod hearing;
pub mod hedge; // how a hedge looks: its body and the leaves on it
pub mod homing; // when a vehicle that was left somewhere stands at its place again, in the game for one
pub mod horde; // the zombies of a shared world, as the server asks for them
pub mod throng; // the zombies of a shared world, as a client draws them
pub mod mob; // ... as single player's zombies, to be drawn and heard
pub mod standin; // the stand-in for their fights with players, until slice 5
pub mod housechange; // which houses a change of the edits touched
pub mod housewalk;
pub mod indoors;
pub mod interior;
pub mod ragged;
pub mod stairs;
pub mod stairlooks; // and how they look
pub mod invwin; // survival's inventory window, without its drawing
pub mod invshared; // and what it asks of a shared world's server
pub mod shared; // the game in a world shared with others
pub mod led; // the own figure when a server decides where it is
pub mod mats; // what triangles are made of
pub mod markers; // the places marked on the map
pub mod manyeyes; // a World that keeps chunks for several eyes
pub mod nightlights;
pub mod obstacle;
mod wallart;
mod oldfurniture; // the furniture of the richer look
pub mod onslaught;
pub mod padkeys;
pub mod parkedcars;
pub mod parks;
mod waterpoints;
pub mod paving;
pub mod peek; // leaning out to a side
pub mod planar; // the planar test pair
mod planardata;
pub mod people; // the dressed figures of the richer look
pub mod pieces;
pub mod premises;
pub mod posecache; // which posed mesh of the dressed dead a renderer keeps where
pub mod pointed;
pub mod pointer;
mod pointer_rooms;
pub mod ragdoll;
pub mod reach; // arms and legs put where they have to be
pub mod reuse; // worlds that share what they have worked out, for the check programs
pub mod ride; // one step of a vehicle, the same for a server and its clients
pub mod oldbase; // an airfield's control tower and barracks in the richer look
pub mod oldcivic; // the outside of the state's buildings in the richer look
pub mod pumpgun; // the shotgun
pub mod oldarms; // the arms that lie about, and what is fitted to them
mod oldtrade;
pub mod oldport; // the richer look: the lift truck, crates, drums, rope and bollards of a quay
pub mod oldshed; // the richer look: a garden shed of boards, its roof, its door
pub mod oldshelves; // the richer look: books, tins, files and what else stands on shelves
pub mod yardlife; // the richer look: the small things people left in gardens, fields and streets
pub mod oldyard; // the richer look: benches, lamps, poles, bins, fences, tables and washing of the towns
pub mod oldwear; // clothes, packs and hats as they lie about
pub mod olditems; // how the things that lie about look after years; the loot goes by their older shapes
pub mod upkeep; // how well a building of the richer look has been looked after
pub mod roomlight; // by which windows and doors daylight gets into the rooms near the camera
pub mod roompaint; // what rooms are papered, painted and laid with
pub mod royale; // a round of last one standing, alone against bots
pub mod airlift; // Airlift: supplies between the colonies by helicopter
pub mod squad; // Squad: four against a walled base, in turns
pub mod squadgrid; // its ground in squares,
pub mod squadplan; // what the others decide,
pub mod squadview; // the pointer, the keys and the camera,
pub mod squadpanel; // the cards and buttons,
pub mod squadkit; // and what they take along
pub mod airpilot; // somebody who plays it with its keys, for checks and films
pub mod hook; // the line under a helicopter, and the crate on it
pub mod rush; // Onslaught: a run of it, on survival's body and world
pub mod rig; // the rules of the skeleton: hands, joints, looking round
pub mod rigdata;
pub mod scatter;
pub mod seeds;
pub mod screens; // what hides the view though it stops nobody: signs, awnings, eaves
pub mod shapes;
pub mod skies;
pub mod skilift;
pub mod skydive;
pub mod slung;
mod stance;
pub mod skypose;
pub mod sounding;
pub mod soot; // what a fire leaves on a house that still stands
pub mod solids;
pub mod spots; // where a small thing lies on the furniture and the floor
pub mod street;
pub mod provisions;
pub mod wildlife;
pub mod fauna_sim;
pub mod flock;
mod animal;
mod beast;
mod boar;
mod crow;
mod deer;
mod fox;
mod rabbit;
mod wolf;
pub mod swarm; // the dead as Airlift sees them, from the air
pub mod strikes; // the poses of blows
pub mod survive;
pub mod testmap; // a small island with one of everything
mod survive_bag;
pub mod survive_doors;
pub mod survive_fight;
pub mod survive_fit;
pub mod survive_foes;
pub mod survive_held;
pub mod shelves; // what lies in the houses, for one and for many
pub mod survive_loot;
pub mod survive_lying;
pub mod survive_sights;
pub mod survive_steady;
pub mod survive_director;
pub mod survive_crate;
pub mod survive_peek; // Q and E lean out to the sides
pub mod survive_plough; // an aircraft goes on through what it strikes
pub mod survive_blast;
pub mod survive_blaze;
pub mod survive_break;
pub mod survive_collapse; // what a house that gives way does
pub mod survive_course; // the course of a siege
pub mod survive_ownsiege; // and of one of a house that the player has built
pub mod crashing; // what a car runs into in a house
pub mod survive_crash; // and what comes of it
pub mod survive_harm; // what breaks without a blow of the player's
pub mod survive_rush; // Onslaught's gun, and what its horde breaks
pub mod survive_timber; // what a felled tree does
pub mod survive_build;
pub mod survive_craft;
pub mod survive_camp; // what stands in the world of one's own making, and is used there
pub mod survive_fortify;
pub mod survive_mend;
pub mod survive_raise;
pub mod storeys;
pub mod gables; // and the shape of its roof
pub mod splinters; // and what is seen and heard of it when they do (felled.rs)
pub mod survive_debris;
pub mod survive_haunt;
pub mod survive_fire;
pub mod survive_hide;
pub mod survive_stalk;
pub mod survive_rooms; // and find round the furniture
pub mod survive_sill; // zombies climb through windows
pub mod survive_warn; // what holds up a floor is about to go
pub mod leaf;
pub mod survive_room;
pub mod survive_swing; // no room ahead for the gun: held in, at the hip, or upright and not shot
pub mod survive_leaf; // the open doors of tall cupboards move one aside
pub mod survive_window;
pub mod survive_within;
pub mod survive_night;
pub mod survive_npcs; // people who are not players (docs/design/npcs.md)
pub mod survive_npccome;
pub mod survive_npcday;
pub mod survive_npceyes;
pub mod survive_npchands;
pub mod survive_npcways;
pub mod npcshow; // their figures in the picture
pub mod survive_rounds;
pub mod survive_signal;
pub mod survive_sounds;
pub mod things;
mod civic;
mod civicrooms; // what stands in the rooms of the public buildings
pub mod roomuse; // what a room is used for, as its furniture looks
pub mod ladders; // climbed on foot, and the roofs they lead to
pub mod letters; // solid 3D capitals for titles in the landscape
pub mod sites;
pub mod outposts;
mod memorial;
mod statues;
pub mod motion;
pub mod lying; // the figure flat on the ground
pub mod town;
pub mod townprops;
pub mod signfall; // a road sign that is knocked over: what a chunk keeps of it
pub mod townsign;
mod roadsigns;
pub mod traffic;
pub mod walker; // a step on foot as the multiplayer server and its clients take it
pub mod waves;
pub mod waterfauna;
pub mod weather_sounds;
pub mod windsock;
pub mod world;
pub mod worldmap;
pub mod zombie_pose; // how the richer look's zombies hold themselves
