// roompaint - what the walls, floors and ceilings of rooms are papered, painted and laid with in the richer look, and the colour of a house's
// woodwork (docs/design/bleak.md). The patterns are the shader's (fangvk/shaders/rooms.glsl); here is which room gets which. It goes by the
// house's place, the storey and the room's number alone, so it is the same on every machine and whenever a chunk is built again.

use crate::mats::{MAT_BRICK, MAT_INDOOR, MAT_PLASTER, MAT_ROOM_CEILING, MAT_ROOM_FLOOR, MAT_ROOM_WALL, MAT_SIDING};
use fang::color::Color;
use worldgen::civic::{BOATSHED, FIRE, LODGE, POLICE, POWER, SCHOOL, SMOKEHOUSE, TRANSMITTER, WAREHOUSE};
use worldgen::hash::hash2;
use worldgen::houseplan::{ROOM_BATHROOM, ROOM_BEDROOM, ROOM_HALL, ROOM_KITCHEN, ROOM_LIVING};
use worldgen::outposts::{BASE, LAB, NUCLEAR, PRISON, WATCH};

use crate::civicrooms;
use crate::flats::STAIRWELL;
use crate::gfx::Pal;
use crate::premises;
use crate::sites::{CONTROL, GATEHOUSE};
use crate::town::{wall_material, HouseSpec};
use crate::transmitter;
use crate::upkeep;

// The finishes of a wall, by the shader's numbers ...
const LIME: u8 = 0; // whitewash with a little colour in it
const PAPER: u8 = 1; // varieties: stripes, sprigs, damask, rings
const OIL: u8 = 2; // oil paint to breast height, whitewash above it
const TILES: u8 = 3; // the same with tiles
// ... and of a floor
const BOARDS: u8 = 0;
const PARQUET: u8 = 1;
const LINO: u8 = 2;
const FIRED: u8 = 3; // small fired tiles: a check (0) or a grid (1), or a concrete screed (2)

const PAPERS: [(u32, u8); 8] = [(0x9b9678, 2), (0xab9686, 1), (0xada07a, 0), (0x8b9484, 1), (0xa08e78, 2), (0x959b9c, 0), (0xa6986e, 3), (0x998678, 0)];
const OILS: [u32; 6] = [0x81866a, 0x718a85, 0x82655a, 0xa08f66, 0x76868f, 0x72836c];
const LIMES: [u32; 5] = [0xc4beaa, 0xaab3a4, 0xa8b2b5, 0xc0b190, 0xb9a89c];
const GLAZES: [u32; 3] = [0xb8bcb2, 0x98aea9, 0xb6aa8c];
const BOARD_PAINTS: [u32; 4] = [0x7a5547, 0x85694c, 0x7c7467, 0x685145]; // ox blood, ochre brown, grey, dark brown
const LINOS: [u32; 4] = [0x8f836c, 0x7b8577, 0x89705f, 0x7d7f83];
const BARE_BOARDS: [u32; 4] = [0x8a7a62, 0x776753, 0x827867, 0x8c7254]; // the walls of sheds: grey and brown
const CONCRETE: u32 = 0x8a867a;
const WOODWORK: [u32; 5] = [0xaaa593, 0x6d5849, 0x8d9999, 0x939a86, 0xa0967e]; // dirty white, brown, what is left of blue and of green, cream

#[derive(Clone, Copy)]
pub struct Finish {
    pub mat: u8,
    pub col: Color,
}

// A colour that says in its lowest bits which finish it is and which variety.
fn of(pal: &Pal, mat: u8, hex: u32, kind: u8, variety: u8) -> Finish {
    let c = pal.hex(hex);
    Finish { mat: mat, col: Color::rgb(c.r, (c.g & 0xfc) | variety, (c.b & 0xfc) | kind) }
}

fn roll(s: &HouseSpec, k: usize, r: i32, salt: i32) -> f64 {
    hash2(s.lcx.floor() as i32, s.lcy.floor() as i32, salt + r * 16 + (k as i32) * 1024)
}

// A roll from 0 to 1 that goes with a place in a house: storey `k`, `u` units along something in its frame.
pub fn chance(s: &HouseSpec, k: usize, u: f64, salt: i32) -> f64 {
    hash2(s.lcx.floor() as i32 + 7 * (u.round() as i32), s.lcy.floor() as i32, salt + (k as i32) * 1024)
}

fn pick(n: usize, t: f64) -> usize {
    ((n as f64 * t) as usize).min(n - 1)
}

fn paper(pal: &Pal, t: f64) -> Finish {
    let p = PAPERS[pick(PAPERS.len(), t)];
    of(pal, MAT_ROOM_WALL, p.0, PAPER, p.1)
}

fn wall_of(pal: &Pal, hex: u32, kind: u8) -> Finish {
    of(pal, MAT_ROOM_WALL, hex, kind, 0)
}

// The wall of room `r` of storey `k`, whose kind is `room`.
pub fn wall(pal: &Pal, s: &HouseSpec, k: usize, r: i32, room: u8) -> Finish {
    let (which, t) = (roll(s, k, r, 7401), roll(s, k, r, 7402));
    // a whole house has one oil paint: it came in one tin
    let oil = OILS[pick(OILS.len(), roll(s, 0, 0, 7403))];
    let lime = LIMES[pick(LIMES.len(), t)];
    // sheds and stores of timber and of iron were never plastered
    if s.civic == SMOKEHOUSE || s.civic == BOATSHED || s.civic == WAREHOUSE || s.civic == WATCH {
        let c = pal.hex(BARE_BOARDS[pick(BARE_BOARDS.len(), roll(s, 0, 0, 7405))]);
        return Finish { mat: MAT_SIDING | MAT_INDOOR, col: if s.civic == SMOKEHOUSE { c.scaled(0.88) } else { c } };
    }
    match room {
        ROOM_LIVING => if which < 0.80 { paper(pal, t) } else { wall_of(pal, lime, LIME) },
        ROOM_BEDROOM => if which < 0.60 { paper(pal, t) } else { wall_of(pal, lime, LIME) },
        ROOM_KITCHEN => if which < 0.55 { wall_of(pal, oil, OIL) } else if which < 0.85 { wall_of(pal, GLAZES[pick(3, t)], TILES) } else { wall_of(pal, lime, LIME) },
        ROOM_BATHROOM => if which < 0.65 { wall_of(pal, GLAZES[pick(3, t)], TILES) } else { wall_of(pal, oil, OIL) },
        ROOM_HALL => if which < 0.70 { wall_of(pal, oil, OIL) } else { wall_of(pal, LIMES[0], LIME) },
        premises::KITCHEN | premises::LAVATORY => wall_of(pal, GLAZES[pick(3, t)], TILES),
        STAIRWELL => wall_of(pal, if roll(s, 0, 0, 7404) < 0.5 { 0x718a85 } else { 0x72836c }, OIL),
        _ => {
            // the state's own paint
            let hex = match s.civic {
                BASE | GATEHOUSE => 0x7a7e62,
                POLICE => 0x707f8a,
                SCHOOL => 0x718a85,
                FIRE => 0x82655a,
                PRISON => 0x727d70,
                POWER | NUCLEAR | LAB | CONTROL => 0x7c8c83,
                k if worldgen::civic::flats(k) => oil,
                _ => OILS[pick(OILS.len(), t)],
            };
            wall_of(pal, hex, OIL)
        }
    }
}

// The floor of room `r`. `wet`: one that has always had tiles (a kitchen, a bathroom, a stairwell, a shop).
pub fn floor(pal: &Pal, s: &HouseSpec, k: usize, r: i32, room: u8, wet: bool) -> Finish {
    let (which, t) = (roll(s, k, r, 7411), roll(s, k, r, 7412));
    let boards = of(pal, MAT_ROOM_FLOOR, BOARD_PAINTS[pick(4, roll(s, 0, 0, 7413))], BOARDS, 0);
    let lino = of(pal, MAT_ROOM_FLOOR, LINOS[pick(4, t)], LINO, 0);
    let fired = of(pal, MAT_ROOM_FLOOR, if t < 0.5 { 0x8c7762 } else { 0x86867e }, FIRED, if which < 0.5 { 0 } else { 1 });
    if s.civic == LODGE {
        return boards;
    }
    if s.civic == BOATSHED || s.civic == WAREHOUSE || civicrooms::is(s.civic) && r >= 0 && civicrooms::concrete_floor(s, k, r as usize)
        || s.civic == TRANSMITTER && (room == transmitter::GENERATOR || room == transmitter::STORE) {
        return of(pal, MAT_ROOM_FLOOR, CONCRETE, FIRED, 2);
    }
    if s.civic == SMOKEHOUSE || s.civic == WATCH {
        return of(pal, MAT_ROOM_FLOOR, BOARD_PAINTS[2], BOARDS, 0);
    }
    if room == ROOM_KITCHEN {
        return if which < 0.45 { lino } else if which < 0.75 { boards } else { fired };
    }
    if wet {
        return fired;
    }
    match room {
        ROOM_LIVING | ROOM_BEDROOM => if which < 0.50 { boards } else if which < 0.82 { of(pal, MAT_ROOM_FLOOR, 0x8e775c, PARQUET, 0) } else { lino },
        ROOM_HALL => if k == 0 && roll(s, 0, 0, 7414) < 0.5 { fired } else { boards },
        _ => match s.civic {
            BASE | SCHOOL | GATEHOUSE => of(pal, MAT_ROOM_FLOOR, BOARD_PAINTS[0], BOARDS, 0),
            POWER | NUCLEAR | LAB | PRISON | FIRE => fired,
            _ => lino,
        },
    }
}

// How much rain has come through the ceiling of room `r` of storey `k`, 0 to 3: it comes in at the top.
pub fn rain(pal: &Pal, s: &HouseSpec, k: usize, r: i32) -> u8 {
    if !upkeep::left(pal) {
        return if pal.upkeep == upkeep::WORN && k + 1 >= s.storeys as usize && roll(s, k, r, 7431) >= 0.70 { 1 } else { 0 };
    }
    let t = roll(s, k, r, 7431);
    if k + 1 >= s.storeys as usize { if t < 0.20 { 0 } else if t < 0.55 { 1 } else if t < 0.85 { 2 } else { 3 } } else if t < 0.60 { 0 } else if t < 0.90 { 1 } else { 2 }
}

// The ceiling of room `r` of storey `k`: the finish says how much rain has come through it.
pub fn ceiling(pal: &Pal, s: &HouseSpec, k: usize, r: i32) -> Finish {
    of(pal, MAT_ROOM_CEILING, 0xc6c2b4, rain(pal, s, k, r), 0)
}

// The byte of a wall that says how high the floor of its room is (rooms.glsl): what is left of it over whole RUNs.
const RUN: f64 = 125.0;
pub fn height_byte(floor: f64) -> u8 {
    let u = floor / RUN;
    (((u - u.floor()) * 255.0 + 0.5) as i32 % 255) as u8
}

// A room higher than this has walls whose upper part says nothing: the byte cannot tell a RUN from 0.
pub const TELLS: f64 = 120.0;

// A house's woodwork, outside and in: the frames of its windows and doors, its barge boards and porch posts.
pub fn woodwork(pal: &Pal, s: &HouseSpec) -> Color {
    if pal.rich && s.civic == CONTROL {
        return pal.hex(0x5b605c); // (steel, painted grey)
    }
    if !pal.rich || s.civic != 0 {
        return pal.trim;
    }
    pal.hex(WOODWORK[pick(WOODWORK.len(), roll(s, 0, 0, 7421))])
}

// The doors between its rooms: painted when the walls were, and not since.
pub fn inner_door(pal: &Pal, s: &HouseSpec) -> Color {
    const DOORS: [u32; 4] = [0xa8a190, 0x9a8a70, 0x7f7365, 0x8f9384];
    if !pal.rich {
        return pal.door;
    }
    pal.hex(DOORS[if s.civic != 0 { 0 } else { pick(DOORS.len(), roll(s, 0, 0, 7422)) }])
}

// The walls of a home: its material has its own colours.
pub fn house_wall(pal: &Pal, s: &HouseSpec) -> Color {
    const BRICKS: [u32; 4] = [0xb3aa9d, 0xaca49a, 0xbdb3a0, 0xb0aca3]; // (the shader's bricks are redder than this, its mortar is this)
    const TIMBERS: [u32; 4] = [0xa8a294, 0x99856d, 0xa0a593, 0xa1a7a7]; // bare and grey, brown, and what is left of green and of blue paint
    if !pal.rich || s.civic != 0 {
        return pal.walls[s.wi];
    }
    match wall_material(s) {
        MAT_BRICK => pal.hex(BRICKS[s.wi & 3]),
        MAT_SIDING => pal.hex(TIMBERS[s.wi & 3]),
        _ => pal.walls[s.wi],
    }
}

// A colour of the plain look, forty years on.
pub fn aged(pal: &Pal, hex: u32) -> Color {
    if !pal.rich {
        return pal.hex(hex);
    }
    let worn = upkeep::wear(pal) as f32;
    pal.hex(hex).mix(pal.hex(0x7a7264), 0.12 + 0.24 * worn).scaled(0.98 - 0.08 * worn)
}

// The bytes that make something else of glass (look.frag): glass bricks, from outside and from the room, and splinters in a frame.
pub const BRICKS: u8 = 0;
pub const BRICKS_INSIDE: u8 = 1;
pub const SPLINTERS: u8 = 2;

// The byte of an outer wall that has stood in the weather: where its foot is, for the dirt and the damp there (rooms.glsl's OUT_RUN).
pub const OUT_RUN: f64 = 510.0;
pub fn foot_byte(foot: f64) -> u8 {
    let u = foot / OUT_RUN;
    (((u - u.floor()) * 255.0 + 0.5) as i32 % 255) as u8
}

// Zinc and tin plate: sills, copings, gutters.
pub fn tin(pal: &Pal) -> Color {
    pal.hex(0x7b7f80)
}

pub fn chimney(pal: &Pal) -> Color {
    if pal.rich { pal.hex(0xb0a395) } else { pal.walls[2] }
}

// The plaster of the reveals round a window or a door, and what else is neither wall nor woodwork.
pub fn reveal(pal: &Pal) -> Finish {
    Finish { mat: MAT_PLASTER | MAT_INDOOR, col: pal.hex(0xaea78f) }
}
