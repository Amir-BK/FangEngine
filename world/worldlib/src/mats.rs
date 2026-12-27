// mats - what the world's triangles are made of: the numbers for Batch::mat, SkinMesh::mat and SoftVert::mat, beside fang's MAT_PLAIN (0).
// The software renderer does not look at them; the richer look (fangvk's look.frag, which has the same numbers) draws a pattern for each.
pub const MAT_SIDING: u8 = 1;
pub const MAT_BRICK: u8 = 2;
pub const MAT_PLASTER: u8 = 3;
pub const MAT_SHINGLE: u8 = 4;
pub const MAT_TILE: u8 = 5;
pub const MAT_GROUND: u8 = 6;
pub const MAT_ASPHALT: u8 = 7;
pub const MAT_GLASS: u8 = 8;
pub const MAT_FOLIAGE: u8 = 9;
pub const MAT_WATER: u8 = 10;
pub const MAT_WOOD: u8 = 11;
pub const MAT_BARK: u8 = 12;
pub const MAT_ROCK: u8 = 13;
pub const MAT_CONCRETE: u8 = 14;
pub const MAT_DIRT: u8 = 15;
pub const MAT_ENAMEL: u8 = 17; // glossy paint: the body of a car
pub const MAT_INDOOR: u8 = 64; // added to a material: inside a house, where the light of the room falls on it instead of the sky's
pub const MAT_PAINT: u8 = 16; // markings on a road: drawn plain, and they throw no shadow
pub const MAT_GRASS: u8 = 18; // blades of ground cover: shaded as the ground under them
// 20 to 22, 30 and 31 are free
pub const MAT_LAMP: u8 = 29; // the glass of a street lamp or porch lamp (with MAT_LIT); by day it looks like MAT_PLAIN
// Streets of the richer look (worldlib street.rs, fangvk street.glsl). Their corners carry data, not a colour and a normal.
pub const MAT_STREET: u8 = 26; // the road surface
pub const MAT_KERB: u8 = 27; // kerbstones, pavement and the face under them
pub const MAT_VERGE: u8 = 28; // the worn gravel where the ground meets the pavement
pub const MAT_LIT: u8 = 32; // added to a material: it can give light of its own (a lamp's glass, a window with somebody at home)
pub const MAT_CARPAINT: u8 = 23; // a car of the richer look: paint under a clear coat (and its lamp glass, with MAT_LIT)
pub const MAT_CARGLASS: u8 = 24; // its windows: the look lets what is behind them show through
pub const MAT_TAILLAMP: u8 = 25; // its tail lamps (with MAT_LIT): the drawing knows them by this and brightens them while it brakes
// 94 and 95 (30 and 31 with MAT_INDOOR) are the rain and the snow in the air (weather_scene.glsl); 30 and 31 are taken too: look.frag's CROWN and FARCROWN, which grove.vert and tree.vert give the branching trees
// the walls, floors and ceilings of rooms (fangvk's rooms.glsl): the numbers of ground, bark and earth, which no room has, with MAT_INDOOR
pub const MAT_ROOM_WALL: u8 = 64 + 6; // its grain is not one: it says how high the room's floor is
pub const MAT_ROOM_FLOOR: u8 = 64 + 12;
pub const MAT_ROOM_CEILING: u8 = 64 + 15;
pub const MAT_LEAF: u8 = 19; // small leaves: ferns, reeds and the sprays on the near trees' crowns

// What a figure is made of (people.rs; only the richer look reads them).
pub const MAT_SKIN: u8 = 20;
pub const MAT_CLOTH: u8 = 21;
pub const MAT_SHEEN: u8 = 22; // hair and leather: a soft highlight
