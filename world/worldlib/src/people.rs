// people - what people wear and look like (Outfit), and the dressed zombies of the crowd, on the same skeleton as the clay figure (body.rs, which the
// plain look draws). The player and the strangers in an outfit are planar.rs's. Of a zombie every part is a grid of rows of points: the rows of
// a trunk, a limb or a skull, the sides of a box. Faces that share a point of a grid share its normal, so a round part shades round, and a row
// marked as a crease (a belt, a cuff, a hem) keeps one normal above and one below, so clothes have clear edges. A row follows one bone or lies
// between two, which is what bends an elbow without folding it (fang::skin::SoftMesh).
//
// The shapes and sizes are ported from ZombieGame (a private game by the same author: public/body-shapes.js, the hair and garment rows,
// and public/zombie-look.js, the dirt and blood), laid on the Quaternius skeleton. Sizes are centimetres on a 180 cm figure, scaled by
// `k`. Bind space: Y up, the figure faces +Z, its left side is +X, feet at y = 0.
//
// The crowd's mesh is one for every zombie: its vertex bytes are (region, blood, dirt, part), people.vert picks the colour of the region from the
// instance's four look bytes (`zombie_look`) and drops the parts (hair cuts, a cap, a skirt) that this zombie does not have. So a crowd shares the
// posed meshes and is still many different people.

use fang::anim::Skeleton;
use fang::batch::MAT_PLAIN;
use crate::mats::{MAT_CLOTH, MAT_SHEEN, MAT_SKIN};
use fang::math::{cos, sin, Vec3, PI};
use fang::skin::SoftMesh;

use crate::planar;
use crate::rigdata::BONE_NAMES;

const HIPS_TO_HEAD: f32 = 60.3;

// The regions of paint. people.vert has the same numbers.
pub const R_SKIN: u8 = 0;
pub const R_TOP: u8 = 1; // the jacket or the top, on the trunk
pub const R_SHIRT: u8 = 2; // the strip of shirt the jacket leaves open
pub const R_ARM: u8 = 3; // sleeve above the elbow
pub const R_FORE: u8 = 4; // sleeve below it
pub const R_THIGH: u8 = 5;
pub const R_SHIN: u8 = 6;
pub const R_BOOT: u8 = 7;
pub const R_SOLE: u8 = 8;
pub const R_HAIR: u8 = 9;
pub const R_BELT: u8 = 10;
pub const R_DARK: u8 = 11; // eye sockets, mouth
pub const R_EYE: u8 = 12;
pub const R_IRIS: u8 = 13;
pub const R_LIP: u8 = 14;
pub const R_CAP: u8 = 15;
pub const R_COLLAR: u8 = 16;
pub const R_SKIRT: u8 = 17;
pub const R_METAL: u8 = 18;
pub const R_BELLY: u8 = 19; // the lower trunk, which a torn shirt leaves bare
pub const R_SEAM: u8 = 20; // seams and pockets of the top
pub const R_HEM: u8 = 21; // the turned-up end of the trousers
pub const R_HAND: u8 = 22;
pub const R_STITCH: u8 = 23; // seams and pockets of the trousers
pub const R_CUFF: u8 = 24; // the end of a sleeve
pub const R_YOKE: u8 = 25; // the shoulders of the top
pub const R_TRIM: u8 = 26; // the stripe under them
pub const R_LOCK: u8 = 27; // the lighter locks of the hair
// Player-only regions (crowd zombies and people.vert only ever see 0..28).
pub const R_PACK_MAIN: u8 = 28;
pub const R_PACK_ACCENT: u8 = 29;
pub const R_PACK_STRAP: u8 = 30;
pub const R_PACK_ROLL: u8 = 31;
pub const R_HAT_TRIM: u8 = 32;
pub const R_VEST: u8 = 33;
pub const R_VEST_TRIM: u8 = 34; // its pockets and the band under the arms
const PLAYER_REGIONS: usize = 35;

// Customization options for the player's figure.
pub const TOP_JACKET: u8 = 0;
pub const TOP_HOODIE: u8 = 1;
pub const TOP_VEST: u8 = 2;
pub const TOP_TEE: u8 = 3;
pub const TOP_NONE: u8 = 4; // a plain undershirt with bare arms
pub const TOP_COUNT: u8 = 5;
pub const TOP_CHOICES: u8 = 4; // those that the launcher offers: TOP_NONE is only what one is without a garment
pub const TOP_NAMES: [&str; 5] = ["Jacket", "Hoodie", "Vest", "T-Shirt", "None"];

// A vest worn over whatever top there is, or none (Outfit::vest). TOP_VEST is older: a top with a vest painted into it.
pub const VEST_NONE: u8 = 0;
pub const VEST_ON: u8 = 1;
pub const VEST_COUNT: u8 = 2;

pub const TOP_COLOR_COUNT: u8 = 8;
pub const TOP_COLOR_NAMES: [&str; 8] = ["Teal", "Olive", "Rust", "Navy", "Charcoal", "Tan", "Ochre", "Burgundy"];
const TOP_COLORS: [[u8; 3]; 8] = [
    [38, 128, 112],  // Teal
    [82, 98, 62],    // Olive
    [156, 72, 48],   // Rust
    [48, 68, 108],   // Navy
    [58, 62, 68],    // Charcoal
    [164, 140, 106], // Tan
    [184, 134, 48],  // Ochre
    [118, 42, 54],   // Burgundy
];

pub const PANTS_JEANS: u8 = 0;
pub const PANTS_CARGO: u8 = 1;
pub const PANTS_KHAKI: u8 = 2;
pub const PANTS_BLACK: u8 = 3;
pub const PANTS_GREY: u8 = 4;
pub const PANTS_BROWN: u8 = 5;
pub const PANTS_NONE: u8 = 6; // plain shorts to the knee
pub const PANTS_COUNT: u8 = 7;
pub const PANTS_CHOICES: u8 = 6; // as TOP_CHOICES
pub const PANTS_NAMES: [&str; 7] = ["Jeans", "Cargo", "Khaki", "Black", "Grey", "Brown", "None"];
const PANTS_COLORS: [[u8; 3]; 7] = [
    [62, 86, 128],  // Jeans
    [82, 90, 62],   // Cargo (olive drab)
    [158, 138, 98], // Khaki
    [42, 44, 48],   // Black
    [98, 102, 108], // Grey
    [104, 74, 52],  // Brown
    [84, 88, 98],   // the shorts
];
const UNDERSHIRT: [u8; 3] = [186, 184, 176];

pub const PACK_NONE: u8 = 0;
pub const PACK_DAYPACK: u8 = 1;
pub const PACK_FIELD: u8 = 2;
pub const PACK_HIKING: u8 = 3;
pub const PACK_TACTICAL: u8 = 4;
pub const PACK_COUNT: u8 = 5;
pub const PACK_NAMES: [&str; 5] = ["None", "Daypack", "Field Pack", "Hiking Pack", "Tactical Pack"];

pub const HAT_NONE: u8 = 0;
pub const HAT_CAP: u8 = 1;
pub const HAT_BEANIE: u8 = 2;
pub const HAT_BOONIE: u8 = 3;
pub const HAT_COUNT: u8 = 4;
pub const HAT_NAMES: [&str; 4] = ["None", "Cap", "Beanie", "Boonie"];

pub const HAIR_SHORT: u8 = 0;
pub const HAIR_LONG: u8 = 1;
pub const HAIR_BUN: u8 = 2;
pub const HAIR_CREST: u8 = 3;
pub const HAIR_BALD: u8 = 4;
pub const HAIR_COUNT: u8 = 5;
pub const HAIR_NAMES: [&str; 5] = ["Short", "Long", "Bun", "Crest", "Bald"];

// Whose body it is (planar.rs).
pub const BODY_MAN: u8 = 0;
pub const BODY_WOMAN: u8 = 1;
pub const BODY_COUNT: u8 = 2;
pub const BODY_NAMES: [&str; 2] = ["Man", "Woman"];

pub const BEARD_NONE: u8 = 0;
pub const BEARD_STUBBLE: u8 = 1;
pub const BEARD_MOUSTACHE: u8 = 2;
pub const BEARD_SHORT: u8 = 3;
pub const BEARD_FULL: u8 = 4;
pub const BEARD_COUNT: u8 = 5;
pub const BEARD_NAMES: [&str; 5] = ["None", "Stubble", "Moustache", "Short Beard", "Full Beard"];

pub const HAIR_COLOR_COUNT: u8 = 6;
pub const HAIR_COLOR_NAMES: [&str; 6] = ["Brown", "Black", "Blonde", "Auburn", "Grey", "Dark Brown"];
const HAIR_COLORS: [[u8; 3]; 6] = [
    [88, 56, 34],   // Brown
    [32, 28, 28],   // Black
    [196, 162, 96], // Blonde
    [136, 62, 36],  // Auburn
    [142, 142, 144],// Grey
    [54, 36, 26],   // Dark Brown
];

pub const SKIN_COUNT: u8 = 5;
pub const SKIN_NAMES: [&str; 5] = ["Light", "Fair", "Medium", "Tan", "Deep"];
const SKIN_COLORS: [[u8; 3]; 5] = [
    [226, 170, 132], // Light
    [238, 198, 168], // Fair
    [198, 142, 102], // Medium
    [164, 110, 74],  // Tan
    [112, 72, 48],   // Deep
];

#[derive(Clone, Copy, PartialEq)]
pub struct Outfit {
    pub top: u8,
    pub top_color: u8,
    pub pants: u8,
    pub pack: u8,
    pub hat: u8,
    pub hair: u8,
    pub hair_color: u8,
    pub skin: u8,
    pub vest: u8,
    pub body: u8,
    pub beard: u8,
}

fn step_u8(v: u8, n: u8, dir: i32) -> u8 {
    let ni = n as i32;
    (((v as i32 + dir) % ni) + ni) as u8 % n
}

fn scale_rgb(c: [u8; 3], f: f32) -> [u8; 3] {
    [
        ((c[0] as f32) * f).max(0.0).min(255.0) as u8,
        ((c[1] as f32) * f).max(0.0).min(255.0) as u8,
        ((c[2] as f32) * f).max(0.0).min(255.0) as u8,
    ]
}

fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [
        ((a[0] as f32) + ((b[0] as f32) - (a[0] as f32)) * t).max(0.0).min(255.0) as u8,
        ((a[1] as f32) + ((b[1] as f32) - (a[1] as f32)) * t).max(0.0).min(255.0) as u8,
        ((a[2] as f32) + ((b[2] as f32) - (a[2] as f32)) * t).max(0.0).min(255.0) as u8,
    ]
}

fn norm_text(val: &str, strip_sep: bool) -> String {
    let mut out = String::new();
    for c in val.trim().chars() {
        if strip_sep && (c == '_' || c == ' ') {
            continue;
        }
        let lc = if c >= 'A' && c <= 'Z' { ((c as u8) + 32) as char } else { c };
        out.push(lc);
    }
    out
}

fn match_name(val: &str, names: &[&str]) -> Option<u8> {
    let q = norm_text(val, true);
    for i in 0..names.len() {
        let n = norm_text(names[i], true);
        if q == n || (q.len() >= 3 && n.starts_with(&q)) {
            return Some(i as u8);
        }
    }
    if let Ok(n) = q.parse::<u8>() {
        if (n as usize) < names.len() {
            return Some(n);
        }
    }
    None
}

impl Outfit {
    pub fn default() -> Outfit {
        Outfit {
            top: TOP_JACKET,
            top_color: 0,
            pants: PANTS_JEANS,
            pack: PACK_DAYPACK,
            hat: HAT_NONE,
            hair: HAIR_SHORT,
            hair_color: 0,
            skin: 0,
            vest: VEST_NONE,
            body: BODY_MAN,
            beard: BEARD_NONE,
        }
    }

    pub fn clamped(&self) -> Outfit {
        Outfit {
            top: self.top % TOP_COUNT,
            top_color: self.top_color % TOP_COLOR_COUNT,
            pants: self.pants % PANTS_COUNT,
            pack: self.pack % PACK_COUNT,
            hat: self.hat % HAT_COUNT,
            hair: self.hair % HAIR_COUNT,
            hair_color: self.hair_color % HAIR_COLOR_COUNT,
            skin: self.skin % SKIN_COUNT,
            vest: self.vest % VEST_COUNT,
            body: self.body % BODY_COUNT,
            beard: self.beard % BEARD_COUNT,
        }
    }

    // As the multiplayer server passes it on. A field more goes behind these.
    pub fn to_bytes(&self) -> Vec<u8> {
        vec![self.top, self.top_color, self.pants, self.pack, self.hat, self.hair, self.hair_color, self.skin, self.vest, self.body, self.beard]
    }

    // Whatever comes is something one can wear; None: too little of it.
    pub fn from_bytes(b: &[u8]) -> Option<Outfit> {
        if b.len() < 8 {
            return None;
        }
        let vest = if b.len() > 8 { b[8] } else { VEST_NONE };
        let body = if b.len() > 9 { b[9] } else { BODY_MAN };
        let beard = if b.len() > 10 { b[10] } else { BEARD_NONE };
        let o = Outfit { top: b[0], top_color: b[1], pants: b[2], pack: b[3], hat: b[4], hair: b[5], hair_color: b[6], skin: b[7], vest: vest, body: body, beard: beard };
        Some(o.clamped())
    }

    pub fn random(seed: u32) -> Outfit {
        let mut h = seed.wrapping_add(0x9e3779b9).wrapping_mul(0x85ebca6b);
        h = (h ^ (h >> 13)).wrapping_mul(0xc2b2ae35);
        h ^= h >> 16;
        let mut g = h.wrapping_add(0x7f4a7c15).wrapping_mul(0x85ebca6b);
        g = (g ^ (g >> 13)).wrapping_mul(0xc2b2ae35);
        g ^= g >> 16;
        let mut k = g.wrapping_add(0x3c6ef372).wrapping_mul(0x85ebca6b);
        k = (k ^ (k >> 13)).wrapping_mul(0xc2b2ae35);
        k ^= k >> 16;
        // a man or a woman, as often the one as the other; every second man is shaven
        let woman = k & 1 == 1;
        let hair = ((g >> 8) & 255) as u8 % HAIR_COUNT;
        let beard = if woman || k & 2 == 0 { BEARD_NONE } else { ((k >> 8) & 255) as u8 % BEARD_COUNT };
        Outfit {
            top: (h & 255) as u8 % TOP_CHOICES,
            top_color: ((h >> 8) & 255) as u8 % TOP_COLOR_COUNT,
            pants: ((h >> 16) & 255) as u8 % PANTS_CHOICES,
            pack: ((h >> 24) & 255) as u8 % PACK_COUNT,
            hat: (g & 255) as u8 % HAT_COUNT,
            hair: if woman && hair == HAIR_BALD { HAIR_LONG } else { hair },
            hair_color: ((g >> 16) & 255) as u8 % HAIR_COLOR_COUNT,
            skin: ((g >> 24) & 255) as u8 % SKIN_COUNT,
            vest: VEST_NONE,
            body: if woman { BODY_WOMAN } else { BODY_MAN },
            beard: beard,
        }
    }

    pub fn step_field(&mut self, field: &str, dir: i32) {
        match field {
            "top" => self.top = step_u8(self.top, TOP_CHOICES, dir),
            "color" | "top_color" => self.top_color = step_u8(self.top_color, TOP_COLOR_COUNT, dir),
            "pants" => self.pants = step_u8(self.pants, PANTS_CHOICES, dir),
            "pack" => self.pack = step_u8(self.pack, PACK_COUNT, dir),
            "hat" => self.hat = step_u8(self.hat, HAT_COUNT, dir),
            "hair" => self.hair = step_u8(self.hair, HAIR_COUNT, dir),
            "hair_color" | "haircolor" => self.hair_color = step_u8(self.hair_color, HAIR_COLOR_COUNT, dir),
            "skin" => self.skin = step_u8(self.skin, SKIN_COUNT, dir),
            "body" => self.body = step_u8(self.body, BODY_COUNT, dir),
            "beard" => self.beard = step_u8(self.beard, BEARD_COUNT, dir),
            _ => {}
        }
    }

    pub fn set_part(&mut self, key: &str, val: &str) -> Result<String, String> {
        let k = norm_text(key, false);
        let v = val.trim();
        if k == "top" {
            let lv = norm_text(v, true);
            if lv == "tee" || lv == "tshirt" || lv == "t-shirt" || lv == "shirt" {
                self.top = TOP_TEE;
                return Ok(format!("top: {}", TOP_NAMES[TOP_TEE as usize]));
            }
            if let Some(i) = match_name(v, &TOP_NAMES) {
                self.top = i;
                return Ok(format!("top: {}", TOP_NAMES[i as usize]));
            }
            return Err("top: jacket, hoodie, vest, tee, none".to_string());
        }
        if k == "color" || k == "top_color" || k == "topcolor" {
            if let Some(i) = match_name(v, &TOP_COLOR_NAMES) {
                self.top_color = i;
                return Ok(format!("color: {}", TOP_COLOR_NAMES[i as usize]));
            }
            return Err("color: teal, olive, rust, navy, charcoal, tan, ochre, burgundy".to_string());
        }
        if k == "pants" || k == "bottom" {
            if let Some(i) = match_name(v, &PANTS_NAMES) {
                self.pants = i;
                return Ok(format!("pants: {}", PANTS_NAMES[i as usize]));
            }
            return Err("pants: jeans, cargo, khaki, black, grey, brown, none".to_string());
        }
        if k == "vest" {
            let lv = norm_text(v, true);
            if lv == "on" || lv == "vest" || lv == "1" {
                self.vest = VEST_ON;
                return Ok("vest: on".to_string());
            }
            if lv == "off" || lv == "none" || lv == "0" {
                self.vest = VEST_NONE;
                return Ok("vest: off".to_string());
            }
            return Err("vest: on, off".to_string());
        }
        if k == "pack" || k == "bag" || k == "backpack" {
            if let Some(i) = match_name(v, &PACK_NAMES) {
                self.pack = i;
                return Ok(format!("pack: {}", PACK_NAMES[i as usize]));
            }
            return Err("pack: none, daypack, field, hiking, tactical".to_string());
        }
        if k == "hat" || k == "head" {
            if let Some(i) = match_name(v, &HAT_NAMES) {
                self.hat = i;
                return Ok(format!("hat: {}", HAT_NAMES[i as usize]));
            }
            return Err("hat: none, cap, beanie, boonie".to_string());
        }
        if k == "hair" {
            if let Some(i) = match_name(v, &HAIR_NAMES) {
                self.hair = i;
                return Ok(format!("hair: {}", HAIR_NAMES[i as usize]));
            }
            return Err("hair: short, long, bun, crest, bald".to_string());
        }
        if k == "haircolor" || k == "hair_color" {
            if let Some(i) = match_name(v, &HAIR_COLOR_NAMES) {
                self.hair_color = i;
                return Ok(format!("hair color: {}", HAIR_COLOR_NAMES[i as usize]));
            }
            return Err("haircolor: brown, black, blonde, auburn, grey, darkbrown".to_string());
        }
        if k == "skin" {
            if let Some(i) = match_name(v, &SKIN_NAMES) {
                self.skin = i;
                return Ok(format!("skin: {}", SKIN_NAMES[i as usize]));
            }
            return Err("skin: light, fair, medium, tan, deep".to_string());
        }
        if k == "body" {
            if let Some(i) = match_name(v, &BODY_NAMES) {
                self.body = i;
                return Ok(format!("body: {}", BODY_NAMES[i as usize]));
            }
            return Err("body: man, woman".to_string());
        }
        if k == "beard" {
            if let Some(i) = match_name(v, &BEARD_NAMES) {
                self.beard = i;
                return Ok(format!("beard: {}", BEARD_NAMES[i as usize]));
            }
            return Err("beard: none, stubble, moustache, short, full".to_string());
        }
        Err("outfit: top, color, pants, vest, pack, hat, hair, haircolor, skin, body, beard, random, reset".to_string())
    }

    pub fn summary(&self) -> String {
        let o = self.clamped();
        // (tools/check-online.mjs compares these words)
        let top = if o.top == TOP_NONE { "No Top".to_string() } else { format!("{} {}", TOP_COLOR_NAMES[o.top_color as usize], TOP_NAMES[o.top as usize]) };
        let pants = if o.pants == PANTS_NONE { "No Trousers" } else { PANTS_NAMES[o.pants as usize] };
        let vest = if o.vest == VEST_ON { "  vest: on" } else { "" };
        format!(
            "{}  {}  pack: {}  hat: {}  hair: {} {}  skin: {}{}",
            top,
            pants,
            PACK_NAMES[o.pack as usize],
            HAT_NAMES[o.hat as usize],
            HAIR_COLOR_NAMES[o.hair_color as usize],
            HAIR_NAMES[o.hair as usize],
            SKIN_NAMES[o.skin as usize],
            vest
        )
    }

    pub fn palette(&self) -> [[u8; 3]; PLAYER_REGIONS] {
        let o = self.clamped();
        let skin = SKIN_COLORS[o.skin as usize];
        let chosen = TOP_COLORS[o.top_color as usize]; // a cap keeps it when there is no top to have it
        let bare = o.top == TOP_NONE;
        let top = if bare { UNDERSHIRT } else { chosen };
        let pants = PANTS_COLORS[o.pants as usize];
        let hair = HAIR_COLORS[o.hair_color as usize];
        let shirt = if bare { UNDERSHIRT } else if o.top == TOP_VEST { [218, 212, 194] } else { [232, 224, 200] };
        let yoke = if bare { top } else { scale_rgb(top, 0.78) };
        let seam = scale_rgb(top, if bare { 0.88 } else { 0.68 });
        let stripe = if o.top == TOP_JACKET { [222, 172, 72] } else { scale_rgb(top, 0.88) };
        let hem = mix_rgb(pants, [235, 235, 235], 0.22);
        let stitch = scale_rgb(pants, 0.76);
        let shorts = o.pants == PANTS_NONE;
        let shin = if shorts { skin } else { pants };
        let belt = if shorts { scale_rgb(pants, 0.8) } else { [74, 46, 26] };
        let (arm, fore, cuff) = if o.top == TOP_VEST {
            (shirt, shirt, scale_rgb(shirt, 0.88))
        } else if bare {
            (skin, skin, skin)
        } else if o.top == TOP_TEE {
            (top, skin, skin)
        } else {
            (top, top, seam)
        };
        let (pack_main, pack_accent, pack_strap, pack_roll) = match o.pack {
            PACK_DAYPACK => ([122, 86, 62], [72, 48, 34], [58, 42, 32], [88, 72, 54]),
            PACK_FIELD => ([98, 106, 72], [116, 76, 44], [84, 56, 36], [148, 134, 104]),
            PACK_HIKING => ([48, 96, 128], [62, 68, 74], [46, 50, 56], [198, 118, 46]),
            PACK_TACTICAL => ([74, 78, 62], [48, 52, 44], [42, 44, 38], [108, 96, 72]),
            _ => ([90, 90, 90], [60, 60, 60], [50, 50, 50], [110, 110, 110]),
        };
        let (cap_col, hat_trim) = match o.hat {
            HAT_CAP => (scale_rgb(chosen, 0.85), [44, 46, 50]),
            HAT_BEANIE => ([126, 64, 52], [96, 48, 38]),
            HAT_BOONIE => ([112, 106, 76], [72, 68, 50]),
            _ => (top, seam),
        };
        [
            skin,                    // 0 skin
            top,                     // 1 top
            shirt,                   // 2 shirt
            arm,                     // 3 upper sleeve
            fore,                    // 4 lower sleeve
            pants,                   // 5 thigh
            shin,                    // 6 shin
            [112, 72, 44],           // 7 boots
            [56, 40, 30],            // 8 soles
            hair,                    // 9 hair
            belt,                    // 10 belt
            [52, 30, 24],            // 11 mouth
            [240, 236, 228],         // 12 eye
            [56, 42, 34],            // 13 iris
            mix_rgb(skin, [164, 76, 72], 0.5), // 14 lip
            cap_col,                 // 15 hat main
            yoke,                    // 16 collar
            top,                     // 17 skirt (unused for player)
            [214, 172, 82],          // 18 metal buckle
            top,                     // 19 lower trunk
            seam,                    // 20 seams / pockets
            hem,                     // 21 turn-ups
            skin,                    // 22 hands
            stitch,                  // 23 trouser seams & pockets
            cuff,                    // 24 cuffs
            yoke,                    // 25 yoke
            stripe,                  // 26 stripe
            mix_rgb(hair, [235, 220, 195], 0.14), // 27 locks
            pack_main,               // 28 pack main
            pack_accent,             // 29 pack accent
            pack_strap,              // 30 pack strap
            pack_roll,               // 31 pack bedroll / mat
            hat_trim,                // 32 hat trim / band / cuff
            [116, 98, 68],           // 33 vest
            [78, 64, 46],            // 34 vest pockets and band
        ]
    }
}

// The parts that only some zombies have (bit numbers of the look's part mask, plus one; 0 is everybody's).
pub const PART_SHORT: u8 = 1;
pub const PART_LONG: u8 = 2;
pub const PART_BUN: u8 = 3;
pub const PART_CREST: u8 = 4;
pub const PART_CAP: u8 = 5;
pub const PART_COLLAR: u8 = 6;
pub const PART_SKIRT: u8 = 7;
pub const PART_HOOD: u8 = 8;

pub fn material(region: u8) -> u8 {
    if region == R_SKIN || region == R_HAND || region == R_LIP || region == R_BELLY {
        MAT_SKIN
    } else if region == R_HAIR || region == R_LOCK || region == R_BOOT || region == R_SOLE || region == R_BELT || region == R_METAL || region == R_PACK_ACCENT {
        MAT_SHEEN
    } else if region == R_EYE || region == R_IRIS || region == R_DARK {
        MAT_PLAIN
    } else {
        MAT_CLOTH
    }
}

// One row of a grid: its points, the middle it is seen from (faces point away from it), the bones it follows and whether it is a hard edge.
struct Row {
    p: Vec<Vec3>,
    axis: Vec3,
    bone: usize,
    left: usize,  // the second bone of the points at x >= 0 ...
    right: usize, // ... and of the others
    weight: f32,  // the second bone's share
    crease: bool,
}

#[derive(Clone, Copy)]
struct Key {
    node: usize,
    region: u8,
    id: u32,
}

struct Maker<'a> {
    skel: &'a Skeleton,
    mesh: SoftMesh,
    k: f32,
    detail: usize, // 0 far, 1 near
    height: f32,   // of the figure, for the stains
}

fn spow(v: f32) -> f32 {
    // |v| to the three quarters with v's sign: a circle turned a little towards a square
    let a = if v < 0.0 { -v } else { v };
    let r = (a * a.sqrt()).sqrt();
    if v < 0.0 {
        -r
    } else {
        r
    }
}

// Point j of n of a ring: (side, depth) for half sizes hw and hd. Point 0 is just right of the front, so that face 0 is centred there.
fn ring_point(j: usize, n: usize, hw: f32, hd: f32) -> (f32, f32) {
    let step = 2.0 * PI / (n as f32);
    let a = 0.5 * PI - 0.5 * step + (j as f32) * step;
    (hw * spow(cos(a)), hd * spow(sin(a)))
}

fn to_byte(v: f32) -> u8 {
    (v.max(0.0).min(1.0) * 255.0) as u8
}

// A point on the trunk: cm to the side of its middle, above a joint, and in front of the middle of the legs.
fn on_trunk(x: f32, joint: Vec3, dy: f32, z: f32, k: f32, leg_z: f32) -> Vec3 {
    Vec3::new(x * k, joint.y + dy * k, leg_z + z * k)
}

fn hash3(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(73856093) ^ (y as u32).wrapping_mul(19349663) ^ (z as u32).wrapping_mul(83492791) ^ seed;
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
    h ^= h >> 16;
    ((h >> 8) as f32) / 16777216.0
}

// Smooth value noise, 0 to 1.
fn noise3(p: Vec3, seed: u32) -> f32 {
    let ix = p.x.floor();
    let iy = p.y.floor();
    let iz = p.z.floor();
    let fx = p.x - ix;
    let fy = p.y - iy;
    let fz = p.z - iz;
    let u = fx * fx * (3.0 - 2.0 * fx);
    let v = fy * fy * (3.0 - 2.0 * fy);
    let w = fz * fz * (3.0 - 2.0 * fz);
    let x = ix as i32;
    let y = iy as i32;
    let z = iz as i32;
    let mut c = [0.0f32; 4];
    for i in 0..4 {
        let dy = (i & 1) as i32;
        let dz = (i >> 1) as i32;
        let a = hash3(x, y + dy, z + dz, seed);
        let b = hash3(x + 1, y + dy, z + dz, seed);
        c[i] = a + (b - a) * u;
    }
    let y0 = c[0] + (c[1] - c[0]) * v;
    let y1 = c[2] + (c[3] - c[2]) * v;
    y0 + (y1 - y0) * w
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).max(0.0).min(1.0);
    t * t * (3.0 - 2.0 * t)
}

// The skull's half width and half depth and the shift of its back at a height above the head joint (cm). Below the chin it carries on
// round the neck and shoulders, which is where long hair hangs.
const SKULL: [(f32, f32, f32, f32); 10] = [
    (-14.0, 10.5, 9.0, -6.5),
    (-7.0, 9.0, 8.0, -4.0),
    (-1.5, 6.0, 6.75, 0.0),
    (2.5, 8.6, 9.6, 0.0),
    (7.0, 10.0, 10.9, 0.0),
    (12.0, 10.8, 11.4, 0.0),
    (17.5, 10.9, 11.5, 0.0),
    (21.5, 9.9, 10.4, 0.0),
    (24.0, 7.4, 7.9, 0.0),
    (25.6, 3.4, 3.8, 0.0),
];

fn skull_at(h: f32) -> (f32, f32, f32) {
    if h <= SKULL[0].0 {
        return (SKULL[0].1, SKULL[0].2, SKULL[0].3);
    }
    for i in 1..10 {
        if h <= SKULL[i].0 {
            let a = SKULL[i - 1];
            let b = SKULL[i];
            let t = (h - a.0) / (b.0 - a.0);
            return (a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t, a.3 + (b.3 - a.3) * t);
        }
    }
    (SKULL[9].1, SKULL[9].2, SKULL[9].3)
}

// How far behind the middle of a trunk ring its surface is, `u` of the half width to the side, for half depth `deep` (as spow shapes it).
fn back_z(u: f32, deep: f32) -> f32 {
    let v = (1.0 - u * u * u.sqrt()).max(0.0);
    -deep * (v * v.sqrt()).sqrt().sqrt()
}

// The hairline of a cut: how low (cm above the head joint) the hair reaches at an angle from the front, 0 to 180 degrees.
fn hairline(cut: u8, from_front: f32) -> f32 {
    let at = [0.0f32, 35.0, 62.0, 90.0, 118.0, 150.0, 180.0];
    let short = [20.0f32, 19.6, 15.0, 13.0, 8.5, 4.0, 3.0];
    let long = [20.4f32, 18.5, 8.0, -5.0, -9.0, -11.0, -12.0];
    let buzz = [20.8f32, 20.4, 17.0, 14.0, 11.0, 7.5, 6.5];
    let t = if cut == PART_LONG {
        long
    } else if cut == PART_CREST {
        buzz
    } else {
        short
    };
    for i in 1..7 {
        if from_front <= at[i] {
            let f = (from_front - at[i - 1]) / (at[i] - at[i - 1]);
            return t[i - 1] + (t[i] - t[i - 1]) * f;
        }
    }
    t[6]
}

impl<'a> Maker<'a> {
    fn joint(&self, name: &str) -> Vec3 {
        let i = self.bone(name);
        let m = &self.skel.bind_world[i].m;
        Vec3::new(m[12], m[13], m[14])
    }

    fn bone(&self, name: &str) -> usize {
        for i in 0..BONE_NAMES.len() {
            if BONE_NAMES[i] == name {
                return i;
            }
        }
        0
    }

    fn cm(&self, x: f32, y: f32, z: f32) -> Vec3 {
        Vec3::new(x * self.k, y * self.k, z * self.k)
    }

    // The bytes and the material of a vertex.
    fn paint(&self, region: u8, part: u8, at: Vec3) -> ([u8; 4], u8) {
        // dirt climbs from the boots and lies in soft patches; blood is round the mouth, down the chest and on the hands
        let p = at * (1.0 / self.height);
        let patch = noise3(p * 9.0, 101);
        let mut dirt = (1.0 - p.y / 0.5).max(0.0) * (0.45 + 0.75 * smooth(0.3, 0.7, patch));
        if region == R_BOOT {
            dirt = 0.5 + 0.5 * patch;
        }
        dirt = dirt.max(smooth(0.55, 0.8, noise3(p * 6.0, 202)) * 0.8);
        let front = smooth(-0.01, 0.05, p.z);
        let ax = if p.x < 0.0 { -p.x } else { p.x };
        let dy = (p.y - 0.875) / 0.035;
        let mouth = (1.0 - dy * dy).max(0.0) * front * (1.0 - smooth(0.02, 0.07, ax));
        let trail = smooth(0.58, 0.8, p.y) * (1.0 - smooth(0.84, 0.9, p.y)) * front * (1.0 - smooth(0.02, 0.1, ax)) * smooth(0.42, 0.66, noise3(p * 11.0, 303));
        let mut blood = mouth.max(trail);
        if region == R_HAND {
            blood = 0.35 + 0.65 * smooth(0.3, 0.6, noise3(p * 14.0, 404));
        }
        blood = blood.max(smooth(0.72, 0.86, noise3(p * 8.5, 505)) * 0.7);
        if region == R_HAIR || region == R_LOCK || region == R_EYE || region == R_IRIS || region == R_CAP {
            blood = 0.0;
            dirt *= 0.3;
        }
        if region == R_SKIN && p.y > 0.82 {
            dirt *= 0.4;
        }
        ([region, to_byte(blood), to_byte(dirt), part], material(region))
    }

    fn vertex(&mut self, rows: &[Row], r: usize, c: usize, region: u8, part: u8, normal: Vec3) -> u32 {
        let row = &rows[r];
        let p = row.p[c];
        let other = if p.x >= 0.0 { row.left } else { row.right };
        let (color, mat) = self.paint(region, part, p);
        self.mesh.add_vertex(self.skel, row.bone, other, row.weight, p, normal, color, mat)
    }

    // Lays a grid. `regions` paints the faces: one region for all, one for every strip between two rows, or one for every face
    // (strip by strip). `closed` joins the last column to the first; `caps` closes the first and the last row.
    fn grid(&mut self, rows: &[Row], closed: bool, regions: &[u8], part: u8, caps: [bool; 2]) {
        let nr = rows.len();
        if nr < 2 {
            return;
        }
        let nc = rows[0].p.len();
        let faces = if closed { nc } else { nc - 1 };
        // the normals of the points: the sum over the faces that touch them, apart above and below a crease
        let mut acc: Vec<Vec3> = Vec::new();
        for _i in 0..(nr * nc * 2) {
            acc.push(Vec3::ZERO);
        }
        for s in 0..(nr - 1) {
            for c in 0..faces {
                let d = (c + 1) % nc;
                let quad = [(s, c), (s + 1, c), (s + 1, d), (s, d)];
                let mid = (rows[s].p[c] + rows[s + 1].p[c] + rows[s + 1].p[d] + rows[s].p[d]) * 0.25;
                let mut n = (rows[s + 1].p[d] - rows[s].p[c]).cross(rows[s].p[d] - rows[s + 1].p[c]);
                if n.dot(mid - (rows[s].axis + rows[s + 1].axis) * 0.5) < 0.0 {
                    n = -n;
                }
                for q in 0..4 {
                    let (r, col) = quad[q];
                    let side = if rows[r].crease && r != s { 1 } else { 0 };
                    let at = (r * nc + col) * 2 + side;
                    acc[at] = acc[at] + n;
                }
            }
        }
        let mut keys: Vec<Key> = Vec::new();
        for s in 0..(nr - 1) {
            for c in 0..faces {
                let region = if regions.len() == 1 {
                    regions[0]
                } else if regions.len() == nr - 1 {
                    regions[s]
                } else {
                    regions[s * faces + c]
                };
                let d = (c + 1) % nc;
                let quad = [(s, c), (s + 1, c), (s + 1, d), (s, d)];
                let mut ids = [0u32; 4];
                for q in 0..4 {
                    let (r, col) = quad[q];
                    let side = if rows[r].crease && r != s { 1 } else { 0 };
                    let node = (r * nc + col) * 2 + side;
                    let mut found = false;
                    for i in 0..keys.len() {
                        if keys[i].node == node && keys[i].region == region {
                            ids[q] = keys[i].id;
                            found = true;
                            break;
                        }
                    }
                    if !found {
                        let n = acc[node].normalized();
                        ids[q] = self.vertex(rows, r, col, region, part, n);
                        keys.push(Key { node: node, region: region, id: ids[q] });
                    }
                }
                let axis = (rows[s].axis + rows[s + 1].axis) * 0.5;
                let p = [rows[s].p[c], rows[s + 1].p[c], rows[s + 1].p[d], rows[s].p[d]];
                self.tri(ids[0], ids[1], ids[2], p[0], p[1], p[2], (p[0] + p[1] + p[2]) * (1.0 / 3.0) - axis);
                self.tri(ids[0], ids[2], ids[3], p[0], p[2], p[3], (p[0] + p[2] + p[3]) * (1.0 / 3.0) - axis);
            }
        }
        for e in 0..2 {
            if !caps[e] {
                continue;
            }
            let (r, next, s) = if e == 0 { (0usize, 1usize, 0usize) } else { (nr - 1, nr - 2, nr - 2) };
            let region = if regions.len() == 1 {
                regions[0]
            } else if regions.len() == nr - 1 {
                regions[s]
            } else {
                regions[s * faces]
            };
            let out = rows[r].axis - rows[next].axis;
            let n = out.normalized();
            let first = self.vertex(rows, r, 0, region, part, n);
            let mut before = self.vertex(rows, r, 1, region, part, n);
            for i in 2..nc {
                let here = self.vertex(rows, r, i, region, part, n);
                self.tri(first, before, here, rows[r].p[0], rows[r].p[i - 1], rows[r].p[i], out);
                before = here;
            }
        }
    }

    // A triangle wound to face `out`; one without an area is left out.
    fn tri(&mut self, a: u32, b: u32, c: u32, pa: Vec3, pb: Vec3, pc: Vec3, out: Vec3) {
        let n = (pb - pa).cross(pc - pa);
        if n.length_sq() < 1.0e-12 {
            return;
        }
        self.mesh.indices.push(a);
        if n.dot(out) < 0.0 {
            self.mesh.indices.push(c);
            self.mesh.indices.push(b);
        } else {
            self.mesh.indices.push(b);
            self.mesh.indices.push(c);
        }
    }

    // A ring of `n` points about `c`, hw and hd across `side` and `depth`, on one bone.
    fn ring(&self, c: Vec3, side: Vec3, depth: Vec3, n: usize, hw: f32, hd: f32, bone: usize) -> Row {
        let mut p: Vec<Vec3> = Vec::new();
        for j in 0..n {
            let (x, z) = ring_point(j, n, hw * self.k, hd * self.k);
            p.push(c + side * x + depth * z);
        }
        Row { p: p, axis: c, bone: bone, left: bone, right: bone, weight: 0.0, crease: false }
    }

    // A flat four-cornered piece (an eye, a brow, a button), seen from `out`: corners in order round it.
    fn plate(&mut self, p: [Vec3; 4], out: Vec3, bone: usize, region: u8, part: u8) {
        let n = out.normalized();
        let mut ids = [0u32; 4];
        for i in 0..4 {
            let (color, mat) = self.paint(region, part, p[i]);
            ids[i] = self.mesh.add_vertex(self.skel, bone, bone, 0.0, p[i], n, color, mat);
        }
        self.tri(ids[0], ids[1], ids[2], p[0], p[1], p[2], out);
        self.tri(ids[0], ids[2], ids[3], p[0], p[2], p[3], out);
    }

    // A rectangle facing forward or back (`face` +1 or -1) about `c`, w by h cm.
    fn panel(&mut self, c: Vec3, w: f32, h: f32, face: f32, bone: usize, region: u8, part: u8) {
        let x = Vec3::new(w * 0.5 * self.k, 0.0, 0.0);
        let y = Vec3::new(0.0, h * 0.5 * self.k, 0.0);
        self.plate([c - x - y, c + x - y, c + x + y, c - x + y], Vec3::new(0.0, 0.0, face), bone, region, part);
    }

    // A box of four-cornered faces between two ends, w by d cm at each end (`na` of them across), rounded by its normals.
    fn tube(&mut self, a: Vec3, b: Vec3, n: usize, wa: f32, da: f32, wb: f32, db: f32, bone: usize, region: u8, part: u8, caps: [bool; 2]) {
        let u = (b - a).normalized();
        let fwd = if u.z.abs() > 0.9 { Vec3::new(0.0, 1.0, 0.0) } else { Vec3::new(0.0, 0.0, 1.0) };
        let depth = (fwd - u * fwd.dot(u)).normalized();
        let side = u.cross(depth);
        let rows = [self.ring(a, side, depth, n, wa * 0.5, da * 0.5, bone), self.ring(b, side, depth, n, wb * 0.5, db * 0.5, bone)];
        self.grid(&rows, true, &[region], part, caps);
    }

    // ---- the trunk ----------------------------------------------------------------------------------------------------------

    fn trunk(&mut self) {
        let k = self.k;
        let hips = self.joint("Hips");
        let spine = self.joint("Spine");
        let spine1 = self.joint("Spine1");
        let spine2 = self.joint("Spine2");
        let neck = self.joint("Neck");
        let b_hips = self.bone("Hips");
        let b_spine = self.bone("Spine");
        let b_spine1 = self.bone("Spine1");
        let b_spine2 = self.bone("Spine2");
        let b_lt = self.bone("LeftUpLeg");
        let b_rt = self.bone("RightUpLeg");
        let leg_z = (self.joint("LeftUpLeg").z + self.joint("RightUpLeg").z) * 0.5;
        // (joint, dy, half width, front, back, bone, second bone, its share, crease, region of the strip above)
        let rows: [(Vec3, f32, f32, f32, f32, usize, usize, f32, bool, u8); 15] = [
            (hips, -13.0, 8.5, 6.0, -7.0, b_hips, b_hips, 0.0, false, R_THIGH),
            (hips, -7.5, 16.0, 9.8, -11.4, b_hips, b_hips, 0.0, false, R_THIGH),
            (hips, -0.5, 15.6, 9.8, -11.2, b_hips, b_hips, 0.0, false, R_THIGH),
            (hips, 2.6, 15.3, 9.7, -11.0, b_hips, b_hips, 0.0, true, R_BELT),
            (hips, 6.4, 15.0, 9.5, -10.9, b_hips, b_spine, 0.3, true, R_BELLY),
            // the jacket's waistband stands out over the belt
            (hips, 6.0, 16.2, 10.4, -12.0, b_hips, b_spine, 0.3, true, R_SEAM),
            (hips, 9.4, 15.6, 10.0, -11.9, b_hips, b_spine, 0.55, true, R_BELLY),
            (spine, 5.0, 14.6, 9.0, -12.2, b_spine, b_spine1, 0.25, false, R_TOP),
            (spine1, 3.0, 16.4, 9.3, -13.9, b_spine1, b_spine2, 0.3, false, R_TOP),
            (spine2, 0.0, 19.0, 10.0, -15.6, b_spine2, b_spine2, 0.0, false, R_TRIM),
            (spine2, 2.4, 19.7, 10.0, -15.8, b_spine2, b_spine2, 0.0, false, R_YOKE),
            (spine2, 7.6, 20.6, 9.6, -15.8, b_spine2, b_spine2, 0.0, false, R_YOKE),
            (neck, -2.6, 18.4, 8.2, -14.6, b_spine2, b_spine2, 0.0, false, R_YOKE),
            (neck, 0.9, 11.4, 5.6, -11.8, b_spine2, b_spine2, 0.0, false, R_YOKE),
            (neck, 3.2, 6.8, 3.6, -9.6, b_spine2, b_spine2, 0.0, false, R_YOKE),
        ];
        let far: [usize; 8] = [0, 1, 3, 4, 7, 11, 12, 14];
        let n = if self.detail == 1 { 10 } else { 6 };
        let mut pick: Vec<usize> = Vec::new();
        if self.detail == 0 {
            for i in 0..8 {
                pick.push(far[i]);
            }
        } else {
            for i in 0..15 {
                if self.detail == 1 && (i == 2 || i == 13) {
                    continue;
                }
                pick.push(i);
            }
        }
        let mut list: Vec<Row> = Vec::new();
        let mut regions: Vec<u8> = Vec::new();
        for i in 0..pick.len() {
            let (j, dy, hw, zf, zb, bone, second, share, crease, region) = rows[pick[i]];
            let c = Vec3::new(j.x, j.y + dy * k, leg_z + (zf + zb) * 0.5 * k);
            let mut row = self.ring(c, Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0), n, hw, (zf - zb) * 0.5, bone);
            row.left = second;
            row.right = second;
            row.weight = share;
            row.crease = crease;
            if pick[i] == 1 {
                // the seat and the groin go a little with the thigh of their side
                row.left = b_lt;
                row.right = b_rt;
                row.weight = 0.22;
            }
            list.push(row);
            if i + 1 < pick.len() {
                for c in 0..n {
                    // the front faces show the shirt where the jacket is open, wider towards the neck
                    let off = if c <= n / 2 { c } else { n - c };
                    let mut r = region;
                    if (region == R_TOP || region == R_BELLY || region == R_YOKE || region == R_TRIM) && off == 0 && pick[i] >= 6 {
                        r = R_SHIRT;
                    }
                    // a torn top of the dead bares a patch on one side, not a clean band all round
                    if r == R_BELLY && (c * 10 < n || c * 10 >= n * 4) {
                        r = R_TOP;
                    }
                    regions.push(r);
                }
            }
        }
        self.grid(&list, true, &regions, 0, [true, true]);
    }

    // A collar that stands round the back and sides of the neck and folds out, open at the throat.
    fn collar(&mut self) {
        let neck = self.joint("Neck");
        let b = self.bone("Spine2");
        let leg_z = (self.joint("LeftUpLeg").z + self.joint("RightUpLeg").z) * 0.5;
        let n = 10;
        // (dy above the neck joint, half width, front, back): the jacket's collar up and folded out, the shirt's standing inside it
        let rows: [(f32, f32, f32, f32); 3] = [(0.6, 9.6, 6.0, -11.6), (5.4, 7.2, 4.4, -10.4), (2.4, 10.2, 7.0, -13.0)];
        let inner: [(f32, f32, f32, f32); 2] = [(3.0, 7.4, 4.0, -10.3), (8.0, 6.3, 3.0, -9.0)];
        for layer in 0..2 {
            let count = if layer == 0 { 3 } else { 2 };
            let mut list: Vec<Row> = Vec::new();
            for i in 0..count {
                let (dy, hw, zf, zb) = if layer == 0 { rows[i] } else { inner[i] };
                let c = Vec3::new(neck.x, neck.y + dy * self.k, leg_z + (zf + zb) * 0.5 * self.k);
                let full = self.ring(c, Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0), n, hw, (zf - zb) * 0.5, b);
                // all but the front face, from one side of the throat round to the other
                let mut p: Vec<Vec3> = Vec::new();
                for j in 1..(n + 1) {
                    p.push(full.p[j % n]);
                }
                list.push(Row { p: p, axis: c, bone: b, left: b, right: b, weight: 0.0, crease: layer == 0 && i == 1 });
            }
            self.grid(&list, false, &[if layer == 0 { R_COLLAR } else { R_SHIRT }], PART_COLLAR, [false, false]);
        }
        // the points of the fold at the throat
        for si in 0..2 {
            let s = if si == 0 { 1.0f32 } else { -1.0 };
            let k = self.k;
            let p = [on_trunk(1.6 * s, neck, 4.0, 4.6, k, leg_z), on_trunk(7.0 * s, neck, 2.4, 6.2, k, leg_z), on_trunk(5.6 * s, neck, -3.4, 8.9, k, leg_z), on_trunk(1.8 * s, neck, 0.0, 7.4, k, leg_z)];
            self.plate(p, Vec3::new(0.2 * s, 0.4, 1.0), b, R_SHIRT, PART_COLLAR);
        }
    }

    fn neck(&mut self) {
        let neck = self.joint("Neck");
        let head = self.joint("Head");
        let b_spine2 = self.bone("Spine2");
        let b_neck = self.bone("Neck");
        let b_head = self.bone("Head");
        let n = if self.detail == 1 { 8 } else { 5 };
        let x = Vec3::new(1.0, 0.0, 0.0);
        let z = Vec3::new(0.0, 0.0, 1.0);
        let rows = [
            self.ring(neck + self.cm(0.0, -1.0, 0.0), x, z, n, 5.2, 5.4, b_spine2),
            self.ring(neck + (head - neck) * 0.5, x, z, n, 4.7, 4.9, b_neck),
            self.ring(head + self.cm(0.0, 3.0, 0.4), x, z, n, 4.8, 5.0, b_head),
        ];
        self.grid(&rows, true, &[R_SKIN], 0, [false, false]);
    }

    // ---- the head ----------------------------------------------------------------------------------------------------------

    // The middle of the skull at a height above the head joint.
    fn skull(&self, h: f32) -> Vec3 {
        self.joint("Head") + self.cm(0.0, h, 1.5)
    }

    // How far in front of the skull's middle the face is, x cm to the side at height h (cm).
    fn face_z(&self, x: f32, h: f32, n: usize) -> f32 {
        let (hw, hd, _back) = skull_at(h);
        // the ring is a polygon: the flat of the front faces is inside the round shape
        let mut u = (if x < 0.0 { -x } else { x }) / hw;
        u = u.min(0.95);
        // |x/hw|^(8/3) + |z/hd|^(8/3) = 1 for this ring; (1 - u^2.67)^0.375 is close enough to it here
        let v = 1.0 - u * u * u.sqrt();
        let z = (v.max(0.0).sqrt() * v.max(0.0).sqrt().sqrt()).sqrt();
        let flat = if n >= 16 { 1.0 } else if n >= 10 { 0.98 } else { 0.95 };
        hd * z.max(0.3) * flat
    }

    fn head(&mut self) {
        let b = self.bone("Head");
        let n = if self.detail == 1 { 10 } else { 7 };
        let heights: [f32; 8] = [-1.5, 2.5, 7.0, 12.0, 17.5, 21.5, 24.0, 25.4];
        let far: [f32; 5] = [-1.5, 4.0, 14.0, 21.5, 25.0];
        let mut list: Vec<Row> = Vec::new();
        let count = if self.detail == 0 { 5 } else { 8 };
        for i in 0..count {
            if self.detail == 1 && (i == 2 || i == 5) {
                continue;
            }
            let h = if self.detail == 0 { far[i] } else { heights[i] };
            let (hw, hd, _back) = skull_at(h);
            list.push(self.ring(self.skull(h), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0), n, hw, hd, b));
        }
        self.grid(&list, true, &[R_SKIN], 0, [true, true]);
        self.face(n);
    }

    // Eyes, brows, nose, mouth and ears. A zombie's eyes sit in dark hollows with a pale speck, and its mouth hangs open.
    fn face(&mut self, n: usize) {
        let b = self.bone("Head");
        for si in 0..2 {
            let s = if si == 0 { 1.0f32 } else { -1.0 };
            let x = 4.3 * s;
            let z = self.face_z(x, 11.0, n);
            let c = self.skull(11.0) + self.cm(x, 0.0, z + 0.25);
            self.panel(c, 4.8, 3.4, 1.0, b, R_DARK, 0);
            if self.detail > 0 {
                self.panel(c + self.cm(-0.3 * s, -0.2, 0.25), 1.8, 1.4, 1.0, b, R_EYE, 0);
            }
            if self.detail == 0 {
                continue;
            }
            // the brows: a bar each, lower in the middle
            let bz = self.face_z(x, 14.0, n) + 0.55;
            let tilt = 0.9;
            let inner = self.skull(14.1) + self.cm(1.9 * s, -tilt * 0.5, self.face_z(1.9, 14.0, n) + 0.55);
            let outer = self.skull(14.1) + self.cm(6.9 * s, tilt * 0.5, bz);
            let up = self.cm(0.0, 1.05, 0.0);
            self.plate([inner, outer, outer + up, inner + up], Vec3::new(0.0, 0.1, 1.0), b, R_DARK, 0);
            // the ears
            let (hw, _hd, _back) = skull_at(10.0);
            let e = self.skull(10.0) + self.cm(s * (hw + 0.5), -2.8, -1.0);
            self.tube(e, e + self.cm(0.6 * s, 5.4, -0.6), 4, 2.0, 3.2, 2.6, 4.8, b, R_SKIN, 0, [true, true]);
        }
        if self.detail == 0 {
            let c = self.skull(3.4) + self.cm(0.0, 0.0, self.face_z(0.0, 3.4, n) + 0.3);
            self.panel(c, 5.0, 2.4, 1.0, b, R_DARK, 0);
            return;
        }
        // the nose: a ridge from between the eyes to a tip, and its two sides
        let top = self.skull(11.6) + self.cm(0.0, 0.0, self.face_z(0.0, 11.6, n) - 0.1);
        let tip = self.skull(6.6) + self.cm(0.0, 0.0, self.face_z(0.0, 6.6, n) + 2.5);
        for si in 0..2 {
            let s = if si == 0 { 1.0f32 } else { -1.0 };
            let wing = self.skull(6.2) + self.cm(2.1 * s, 0.0, self.face_z(2.1, 6.2, n) - 0.1);
            let base = self.skull(5.6) + self.cm(0.0, 0.0, self.face_z(0.0, 5.6, n) + 0.6);
            self.plate([top, tip, tip, wing], Vec3::new(s, 0.2, 0.5), b, R_SKIN, 0);
            self.plate([tip, base, wing, wing], Vec3::new(s * 0.4, -1.0, 0.5), b, R_SKIN, 0);
        }
        // the mouth
        let mz = self.face_z(0.0, 3.0, n) + 0.3;
        let c = self.skull(2.8) + self.cm(0.0, 0.0, mz);
        self.panel(c, 5.6, 2.8, 1.0, b, R_DARK, 0);
        self.panel(c + self.cm(0.6, 0.8, 0.2), 3.0, 0.8, 1.0, b, R_EYE, 0); // bared teeth
    }

    // A hair cut: a shell over the skull from the crown down to the cut's hairline, in flat locks of uneven thickness.
    fn hair(&mut self, cut: u8, part: u8, grow: f32) {
        let b = self.bone("Head");
        // as many sides as the skull has at this detail : flats that do not line up with it show scalp
        let n = if self.detail == 1 { 10 } else { 7 };
        let steps = if self.detail == 1 { 4 } else { 3 };
        let step = 2.0 * PI / (n as f32);
        let crown = 26.4 + grow * 0.6; // clear of the skull's top, 25.4
        let mut list: Vec<Row> = Vec::new();
        for i in 0..(steps + 1) {
            let t = (i as f32) / (steps as f32);
            let mut p: Vec<Vec3> = Vec::new();
            let mut mid = 0.0f32;
            for j in 0..n {
                if i == 0 {
                    p.push(self.skull(crown + 0.4) + self.cm(0.0, 0.0, -1.0));
                    mid += crown;
                    continue;
                }
                let a = 0.5 * PI - 0.5 * step + (j as f32) * step;
                let mut from_front = (a - 0.5 * PI).abs() * 180.0 / PI;
                if from_front > 180.0 {
                    from_front = 360.0 - from_front;
                }
                // every other lock hangs lower, more so on the dead
                let lock = if j % 2 == 0 { 1.0f32 } else { -1.0 };
                let wild = 1.8;
                let low = hairline(cut, from_front) - lock * if cut == PART_CREST { 0.0 } else { wild };
                // the coarse shells need a ring where the skull is widest: a straight face from the crown to the nape would run inside it
                let upper = if self.detail == 0 { 23.0 } else { 21.0 };
                let h = if i == steps {
                    low
                } else if i == steps - 1 {
                    if low < 11.0 { 13.0 } else { (upper + low) * 0.5 }
                } else if i == 1 && self.detail == 1 {
                    25.0
                } else {
                    upper
                };
                let (hw, hd, back) = skull_at(h.min(24.6));
                let tuft = if cut == PART_CREST || self.detail == 0 { 0.0 } else { (hash3(i as i32, j as i32, 7, 9) - 0.35) * 1.5 };
                let thick = grow * (1.0 - 0.3 * t * t) + 0.25 + tuft;
                // a fringe swept to one side: the front is not the same on the left and the right
                let sweep = if from_front < 50.0 && i == steps && cut != PART_CREST { 1.0 + 0.8 * cos(a) } else { 0.0 };
                let least = 1.2;
                let (x, mut z) = ring_point(j, n, hw + thick.max(least), hd + thick.max(least));
                if z < 0.0 {
                    z += back;
                }
                p.push(self.skull(h - sweep) + self.cm(x, 0.0, z));
                mid += h;
            }
            let axis = self.skull((mid / (n as f32) - 6.0).max(-6.0));
            list.push(Row { p: p, axis: axis, bone: b, left: b, right: b, weight: 0.0, crease: false });
        }
        if cut == PART_LONG {
            // the hanging ends follow the neck rather than every nod
            let b_neck = self.bone("Neck");
            for i in 0..list.len() {
                let t = (i as f32) / (steps as f32);
                list[i].left = b_neck;
                list[i].right = b_neck;
                list[i].weight = 0.7 * smooth(0.55, 1.0, t);
            }
        }
        if self.detail == 0 {
            self.grid(&list, true, &[R_HAIR], part, [false, false]);
            return;
        }
        // every face by itself, so that each lock takes the light its own way
        for i in 0..steps {
            for j in 0..n {
                let d = (j + 1) % n;
                let one = [
                    Row { p: vec![list[i].p[j], list[i].p[d]], axis: list[i].axis, bone: list[i].bone, left: list[i].left, right: list[i].right, weight: list[i].weight, crease: false },
                    Row { p: vec![list[i + 1].p[j], list[i + 1].p[d]], axis: list[i + 1].axis, bone: list[i + 1].bone, left: list[i + 1].left, right: list[i + 1].right, weight: list[i + 1].weight, crease: false },
                ];
                self.grid(&one, false, &[R_HAIR], part, [false, false]);
            }
        }
    }

    fn bun(&mut self) {
        let b = self.bone("Head");
        let n = if self.detail == 1 { 8 } else { 5 };
        let c = self.skull(18.0) + self.cm(0.0, 0.0, -14.0);
        let x = Vec3::new(1.0, 0.0, 0.0);
        let y = Vec3::new(0.0, 1.0, 0.0);
        let mut near = self.ring(c + self.cm(0.0, 0.0, 3.0), x, y, n, 4.0, 4.0, b);
        near.axis = c;
        let mut wide = self.ring(c, x, y, n, 5.6, 5.4, b);
        wide.axis = c;
        let mut end = self.ring(c + self.cm(0.0, 0.0, -3.8), x, y, n, 3.0, 2.9, b);
        end.axis = c;
        self.grid(&[near, wide, end], true, &[R_HAIR], PART_BUN, [false, true]);
    }

    fn crest(&mut self) {
        let b = self.bone("Head");
        // (height, z from the skull's middle)
        let line: [(f32, f32); 5] = [(20.0, 10.6), (26.5, 5.0), (27.4, -3.0), (23.5, -10.5), (13.0, -12.6)];
        let mut list: Vec<Row> = Vec::new();
        for i in 0..5 {
            let (h, z) = line[i];
            let c = self.skull(h) + self.cm(0.0, 0.0, z);
            let out = (c - self.skull(10.0)).normalized();
            let side = Vec3::new(1.0, 0.0, 0.0);
            let fin = if i == 0 || i == 4 { 0.6 } else { 2.2 };
            let p: Vec<Vec3> = vec![c - side * (2.3 * self.k) - out * (1.5 * self.k), c + out * (fin * self.k), c + side * (2.3 * self.k) - out * (1.5 * self.k)];
            list.push(Row { p: p, axis: c - out * (3.0 * self.k), bone: b, left: b, right: b, weight: 0.0, crease: false });
        }
        self.grid(&list, false, &[R_HAIR], PART_CREST, [false, false]);
    }

    fn cap(&mut self) {
        let b = self.bone("Head");
        let n = if self.detail == 1 { 10 } else { 7 };
        let mut list: Vec<Row> = Vec::new();
        let heights: [f32; 4] = [28.4, 26.0, 21.0, 16.8];
        for i in 0..4 {
            if self.detail == 0 && i == 1 {
                continue;
            }
            let h = heights[i];
            let (hw, hd, _back) = skull_at(h.min(24.6));
            let grow = if i == 0 { -1.8 } else if i == 1 { 2.4 } else { 3.5 };
            list.push(self.ring(self.skull(h), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0), n, hw + grow, hd + grow, b));
        }
        self.grid(&list, true, &[R_CAP], PART_CAP, [true, false]);
        // the peak, seen from above and below
        let (_hw, hd, _back) = skull_at(17.0);
        let brim = self.skull(17.4);
        let p = [brim + self.cm(-8.6, 0.0, hd * 0.75), brim + self.cm(-6.4, -0.7, hd + 8.0), brim + self.cm(6.4, -0.7, hd + 8.0), brim + self.cm(8.6, 0.0, hd * 0.75)];
        self.plate(p, Vec3::new(0.0, 1.0, 0.1), b, R_CAP, PART_CAP);
        self.plate(p, Vec3::new(0.0, -1.0, 0.0), b, R_CAP, PART_CAP);
    }

    // A hood lying on the upper back.
    fn hood(&mut self, part: u8) {
        let neck = self.joint("Neck");
        let b = self.bone("Spine2");
        let n = if self.detail == 1 { 10 } else { 6 };
        let leg_z = (self.joint("LeftUpLeg").z + self.joint("RightUpLeg").z) * 0.5;
        let x = Vec3::new(1.0, 0.0, 0.0);
        let z = Vec3::new(0.0, 0.0, 1.0);
        let k = self.k;
        let top = Vec3::new(neck.x, neck.y + 4.0 * k, leg_z - 9.5 * k);
        let back = Vec3::new(neck.x, neck.y - 3.0 * k, leg_z - 14.0 * k);
        let tip = Vec3::new(neck.x, neck.y - 10.0 * k, leg_z - 14.8 * k);
        let rows = [self.ring(top, x, z, n, 7.6, 3.4, b), self.ring(back, x, z, n, 12.6, 5.8, b), self.ring(tip, x, z, n, 8.6, 3.6, b)];
        self.grid(&rows, true, &[R_TOP, R_SEAM], part, [true, true]);
    }

    // ---- arms and hands ------------------------------------------------------------------------------------------------------

    fn arm(&mut self, side: usize) {
        let k = self.k;
        let names = if side == 0 { ["LeftArm", "LeftForeArm", "LeftHand"] } else { ["RightArm", "RightForeArm", "RightHand"] };
        let b_a = self.bone(names[0]);
        let b_f = self.bone(names[1]);
        let b_h = self.bone(names[2]);
        let b_chest = self.bone("Spine2");
        let sh = self.joint(names[0]);
        let el = self.joint(names[1]);
        let wr = self.joint(names[2]);
        let upper = (el - sh).normalized();
        let lower = (wr - el).normalized();
        // (a point, half thickness, half depth, bone, second, share, crease, region of the strip to the next row)
        let rows: [(Vec3, f32, f32, usize, usize, f32, bool, u8); 12] = [
            (sh + upper * (-6.0 * k), 0.3, 0.3, b_a, b_chest, 0.6, false, R_ARM),
            (sh + upper * (-2.0 * k) + Vec3::new(0.0, -1.5 * k, 0.0), 4.9, 7.0, b_a, b_chest, 0.5, false, R_ARM),
            (sh + (el - sh) * 0.22 + Vec3::new(0.0, -0.6 * k, 0.0), 6.1, 6.8, b_a, b_a, 0.0, false, R_ARM),
            (sh + (el - sh) * 0.6, 5.6, 6.1, b_a, b_a, 0.0, false, R_ARM),
            (sh + (el - sh) * 0.88, 5.2, 5.6, b_a, b_f, 0.2, false, R_ARM),
            (el, 5.3, 5.7, b_a, b_f, 0.5, false, R_FORE),
            (el + (wr - el) * 0.14, 5.5, 5.9, b_f, b_a, 0.2, false, R_FORE),
            (el + (wr - el) * 0.55, 5.0, 5.4, b_f, b_f, 0.0, false, R_FORE),
            (el + (wr - el) * 0.84, 4.2, 4.7, b_f, b_f, 0.0, true, R_CUFF),
            // the cuff stands a little proud of the sleeve
            (el + (wr - el) * 0.85, 4.9, 5.4, b_f, b_f, 0.0, true, R_CUFF),
            (el + (wr - el) * 0.98, 4.7, 5.2, b_f, b_h, 0.4, true, R_HAND),
            (wr + lower * (1.0 * k), 2.6, 3.8, b_h, b_f, 0.35, false, R_HAND),
        ];
        let n = if self.detail == 1 { 8 } else { 5 };
        let far: [usize; 6] = [0, 1, 5, 8, 10, 11];
        let mut list: Vec<Row> = Vec::new();
        let mut regions: Vec<u8> = Vec::new();
        let fwd = Vec3::new(0.0, 0.0, 1.0);
        let near: [usize; 10] = [0, 1, 2, 3, 4, 5, 7, 8, 10, 11];
        let count = if self.detail == 0 { 6 } else { 10 };
        for i in 0..count {
            let at = if self.detail == 0 { far[i] } else { near[i] };
            let (c, hw, hd, bone, second, share, crease, region) = rows[at];
            let u = if at <= 4 { upper } else { lower };
            let depth = (fwd - u * fwd.dot(u)).normalized();
            let across = u.cross(depth);
            let mut row = self.ring(c, across, depth, n, hw, hd, bone);
            row.left = second;
            row.right = second;
            row.weight = share;
            row.crease = crease;
            list.push(row);
            if i + 1 < count {
                regions.push(region);
            }
        }
        self.grid(&list, true, &regions, 0, [false, true]);
        self.hand(b_h, wr, lower);
    }

    fn hand(&mut self, bone: usize, wr: Vec3, along: Vec3) {
        let k = self.k;
        // the rest pose holds the arms out with the palms down: across the hand is z, through it is y
        let fwd = Vec3::new(0.0, 0.0, 1.0);
        let across = (fwd - along * fwd.dot(along)).normalized();
        let thick = along.cross(across);
        let down = if thick.y > 0.0 { -thick } else { thick };
        let n = 5;
        if self.detail == 0 {
            self.tube(wr + along * (0.0 * k), wr + along * (15.0 * k), 4, 3.6, 8.0, 2.6, 5.6, bone, R_HAND, 0, [false, true]);
            return;
        }
        // the palm
        let rows = [
            self.ring(wr + along * (0.0 * k), thick, across, n, 1.9, 3.3, bone),
            self.ring(wr + along * (4.0 * k), thick, across, n, 1.9, 4.6, bone),
            self.ring(wr + along * (8.6 * k), thick, across, n, 1.5, 4.5, bone),
        ];
        self.grid(&rows, true, &[R_HAND], 0, [false, true]);
        // the fingers as one claw
        let a = wr + along * (8.4 * k);
        let m = a + along * (4.4 * k) + down * (1.2 * k);
        let e = m + along * (2.6 * k) + down * (2.6 * k);
        self.tube(a, m, 4, 2.6, 8.4, 2.3, 7.8, bone, R_HAND, 0, [false, false]);
        self.tube(m, e, 4, 2.3, 7.8, 1.5, 6.4, bone, R_HAND, 0, [false, true]);
        // the thumb, forward of the palm
        let a = wr + along * (2.6 * k) + across * (3.6 * k);
        let m = wr + along * (6.0 * k) + across * (6.0 * k) + down * (1.0 * k);
        let e = wr + along * (9.4 * k) + across * (6.4 * k) + down * (1.9 * k);
        self.tube(a, m, 4, 2.9, 3.0, 2.4, 2.5, bone, R_HAND, 0, [false, false]);
        self.tube(m, e, 4, 2.4, 2.5, 1.6, 1.7, bone, R_HAND, 0, [false, true]);
    }

    // ---- legs and boots -----------------------------------------------------------------------------------------------------

    fn leg(&mut self, side: usize) {
        let k = self.k;
        let names = if side == 0 { ["LeftUpLeg", "LeftLeg", "LeftFoot", "LeftToeBase"] } else { ["RightUpLeg", "RightLeg", "RightFoot", "RightToeBase"] };
        let b1 = self.bone(names[0]);
        let b2 = self.bone(names[1]);
        let b3 = self.bone(names[2]);
        let b4 = self.bone(names[3]);
        let b_hips = self.bone("Hips");
        let hip = self.joint(names[0]);
        let knee = self.joint(names[1]);
        let ankle = self.joint(names[2]);
        let toe = self.joint(names[3]);
        let rows: [(Vec3, f32, f32, usize, usize, f32, bool, u8); 13] = [
            (hip + Vec3::new(0.0, 5.0 * k, 0.0), 6.0, 6.6, b1, b_hips, 0.7, false, R_THIGH),
            (hip + (knee - hip) * 0.06, 8.6, 9.3, b1, b_hips, 0.35, false, R_THIGH),
            (hip + (knee - hip) * 0.3, 8.3, 9.0, b1, b1, 0.0, false, R_THIGH),
            (hip + (knee - hip) * 0.65, 7.1, 7.7, b1, b1, 0.0, false, R_THIGH),
            (hip + (knee - hip) * 0.89, 6.4, 6.9, b1, b2, 0.18, false, R_THIGH),
            (knee, 6.4, 7.0, b1, b2, 0.5, false, R_SHIN),
            (knee + (ankle - knee) * 0.11, 6.4, 7.0, b2, b1, 0.18, false, R_SHIN),
            (knee + (ankle - knee) * 0.33, 6.4, 7.0, b2, b2, 0.0, false, R_SHIN),
            (knee + (ankle - knee) * 0.66, 5.4, 5.8, b2, b2, 0.0, true, R_HEM),
            // the turn-up: a band that stands out over the boot
            (knee + (ankle - knee) * 0.665, 6.4, 6.8, b2, b2, 0.0, true, R_HEM),
            (knee + (ankle - knee) * 0.775, 6.3, 6.7, b2, b2, 0.0, true, R_BOOT),
            (knee + (ankle - knee) * 0.78, 5.0, 5.6, b2, b2, 0.0, true, R_BOOT),
            (ankle + Vec3::new(0.0, -2.0 * k, 0.0), 5.2, 6.0, b2, b3, 0.6, false, R_BOOT),
        ];
        let n = if self.detail == 1 { 8 } else { 5 };
        let far: [usize; 6] = [0, 1, 5, 8, 10, 12];
        let near: [usize; 10] = [0, 1, 2, 4, 5, 6, 8, 9, 10, 12];
        let count = if self.detail == 0 { 6 } else { 10 };
        let mut list: Vec<Row> = Vec::new();
        let mut regions: Vec<u8> = Vec::new();
        for i in 0..count {
            let at = if self.detail == 0 { far[i] } else { near[i] };
            let (c, hw, hd, bone, second, share, crease, region) = rows[at];
            let next = if at <= 4 { knee - hip } else { ankle - knee };
            let u = next.normalized();
            let fwd = Vec3::new(0.0, 0.0, 1.0);
            let depth = (fwd - u * fwd.dot(u)).normalized();
            let across = u.cross(depth);
            let mut row = self.ring(c, across, depth, n, hw, hd, bone);
            row.left = second;
            row.right = second;
            row.weight = share;
            row.crease = crease;
            list.push(row);
            if i + 1 < count {
                regions.push(if self.detail == 0 && region == R_HEM { R_BOOT } else { region });
            }
        }
        self.grid(&list, true, &regions, 0, [false, false]);
        // the boot: heel to toe cap on a sole, bending at the toe joint. (x, height of the middle, z, half width, half height, bone)
        let foot: [(f32, f32, f32, f32, f32, usize); 5] = [
            (ankle.x, 5.2, ankle.z - 6.8 * k, 4.3, 3.6, b3),
            (ankle.x, 6.6, ankle.z - 4.4 * k, 5.4, 5.0, b3),
            (toe.x, 5.4, toe.z - 0.5 * k, 5.7, 3.8, b3),
            (toe.x, 4.7, toe.z + 4.6 * k, 5.5, 3.1, b4),
            (toe.x, 3.6, toe.z + 8.4 * k, 4.2, 2.0, b4),
        ];
        let nf = if self.detail == 1 { 6 } else { 4 };
        let layers = if self.detail == 0 { 1 } else { 2 };
        for layer in 0..layers {
            let sole = layer == 1;
            let mut rows: Vec<Row> = Vec::new();
            for i in 0..5 {
                if (self.detail == 0 && (i == 1 || i == 3)) || (self.detail == 1 && i == 1) {
                    continue;
                }
                let (x, y, z, hw, hh, bone) = foot[i];
                let low = if self.detail == 0 { 0.8 } else { 0.0 };
                let c = if sole { Vec3::new(x, 1.3 * k, z + if i == 4 { 0.6 * k } else { 0.0 }) } else { Vec3::new(x, (y - low) * k, z) };
                let w = if sole { hw + 0.45 } else { hw };
                let d = if sole { 1.3 } else { hh + low };
                rows.push(self.ring(c, Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), nf, w, d, bone));
            }
            self.grid(&rows, true, &[if sole { R_SOLE } else { R_BOOT }], 0, [true, true]);
        }
    }

    // A knee-length skirt round the hips and thighs.
    fn skirt(&mut self) {
        let k = self.k;
        let hips = self.joint("Hips");
        let knee = self.joint("LeftLeg").y.min(self.joint("RightLeg").y);
        let b_hips = self.bone("Hips");
        let b_lt = self.bone("LeftUpLeg");
        let b_rt = self.bone("RightUpLeg");
        let leg_z = (self.joint("LeftUpLeg").z + self.joint("RightUpLeg").z) * 0.5;
        let hem = (knee - hips.y) / k + 3.0;
        // (dy from the hips, half width, half depth, the thigh's share)
        let rows: [(f32, f32, f32, f32); 4] = [(6.6, 15.8, 11.4, 0.0), (-6.0, 18.2, 13.6, 0.3), (-18.0, 19.4, 14.8, 0.65), (hem, 21.5, 16.5, 0.85)];
        let n = if self.detail == 1 { 10 } else { 5 };
        let mut list: Vec<Row> = Vec::new();
        for i in 0..4 {
            if self.detail == 0 && i == 1 {
                continue;
            }
            let (dy, hw, hd, share) = rows[i];
            let c = Vec3::new(hips.x, hips.y + dy * k, leg_z - 0.8 * k);
            let mut row = self.ring(c, Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0), n, hw, hd, b_hips);
            row.left = b_lt;
            row.right = b_rt;
            row.weight = share;
            list.push(row);
        }
        self.grid(&list, true, &[R_SKIRT], PART_SKIRT, [false, false]);
    }
}

// Who the player and the strangers are: the planar man or woman, in an outfit.
pub fn survivor_with(skel: &Skeleton, outfit: &Outfit) -> SoftMesh {
    planar::survivor(skel, centimetre(skel), &outfit.clamped())
}

// The planar zombie, at the crowd's size.
pub fn planar_zombie(skel: &Skeleton) -> SoftMesh {
    planar::zombie(skel, centimetre(skel))
}

// What a zombie wears because of who it was: nothing special, or the clothes of a service.
pub const DRESS_ANY: u8 = 0;
pub const DRESS_POLICE: u8 = 1;
pub const DRESS_SOLDIER: u8 = 2;

// The finished figures a zombie may be (planar.rs), each at LODS levels of detail; a figure's mesh has everything it needs and nothing hidden.
pub const DEAD_FIGURES: usize = planar::DEAD_FIGURES;

// Which of them zombie `id` is, from its number alone, so that it is the same near and far, alive and as a body.
pub fn dead_figure(id: u32, brute: bool, runner: bool, dress: u8) -> usize {
    planar::dead_figure(id, brute, runner, dress)
}

// Figure `which` (0..DEAD_FIGURES) at level of detail `lod` (0 near, 1 far), at the crowd's size.
pub fn dead(skel: &Skeleton, which: usize, lod: usize) -> SoftMesh {
    planar::dead(skel, centimetre(skel), which, lod)
}

// The look bytes of a zombie (zombie_look's) as figure `which` wears them.
pub fn dead_look(bytes: [u8; 4], which: usize) -> [u8; 4] {
    planar::dead_look(bytes, which)
}

// A centimetre of a figure 180 cm tall in the skeleton's units.
fn centimetre(skel: &Skeleton) -> f32 {
    let at = |name: &str| skel.bind_world[BONE_NAMES.iter().position(|n| *n == name).unwrap_or(0)].transform_point(Vec3::ZERO);
    (at("Head") - at("Hips")).length() / HIPS_TO_HEAD
}

// The mesh the whole crowd shares, at one of two levels of detail, on `skel`'s rest pose: everything somebody in it may have; people.vert drops
// what this one does not. `height` is the clay figure's (feet to crown, model units): the two are drawn at one scale.
pub fn crowd(skel: &Skeleton, low: bool, height: f32) -> SoftMesh {
    let detail = if low { 0 } else { 1 };
    let mut m = Maker { skel: skel, mesh: SoftMesh::new(), k: centimetre(skel), detail: detail, height: height };
    m.trunk();
    m.neck();
    m.head();
    for side in 0..2 {
        m.arm(side);
        m.leg(side);
    }
    m.hair(PART_SHORT, PART_SHORT, 1.7);
    m.hair(PART_LONG, PART_LONG, 2.1);
    m.hair(PART_CREST, PART_CREST, 0.3);
    m.crest();
    m.cap();
    m.skirt();
    if detail > 0 {
        m.bun();
        m.collar();
        m.hood(PART_HOOD);
    }
    m.mesh
}

// Who a zombie was: its four look bytes (people.vert reads them) and how much wider and taller than usual it is, from its number alone,
// so that the game's random series is not touched. `brute` and `runner` are the kinds that have their own build.
//   byte 0: colour of the top (low 4 bits), of the trousers (high 4)
//   byte 1: skin (3 bits), hair colour (3), boots (2)
//   byte 2: colour of the shirt (3 bits), then short sleeves, shorts, a torn shirt, a waistcoat, a lot of blood
//   byte 3: which of the parts it has, one bit each
pub fn zombie_look(id: u32, brute: bool, runner: bool) -> ([u8; 4], f32, f32) {
    let mut h = id.wrapping_add(0x2b1d).wrapping_mul(0x9e3779b1);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
    h ^= h >> 16;
    let mut g = h.wrapping_add(0x6d2b79f5).wrapping_mul(0x9e3779b1);
    g = (g ^ (g >> 16)).wrapping_mul(0x7feb352d);
    g = (g ^ (g >> 15)).wrapping_mul(0x846ca68b);
    g ^= g >> 16;
    let top = h & 15;
    let bottom = (h >> 4) & 15;
    let skin = (h >> 8) & 7;
    let hair = (h >> 11) & 7;
    let boots = (h >> 14) & 3;
    let shirt = (h >> 16) & 7;
    let mut flags = 0u32;
    if (h >> 19) % 3 == 0 {
        flags |= 8; // short sleeves
    }
    if (h >> 22) % 6 == 0 {
        flags |= 16; // shorts
    }
    if (h >> 25) % 7 == 0 {
        flags |= 32; // torn
    }
    if (h >> 28) % 5 == 0 {
        flags |= 64; // a waistcoat
    }
    if (g & 3) == 0 {
        flags |= 128; // much blood
    }
    // the hair cut, then what goes with it
    let cut = (g >> 2) % 16;
    let bun = cut == 11 || cut == 12;
    let mut mask = if cut < 7 || cut == 15 {
        1u32 << (PART_SHORT - 1)
    } else if cut < 11 {
        1u32 << (PART_LONG - 1)
    } else if bun {
        (1u32 << (PART_SHORT - 1)) | (1u32 << (PART_BUN - 1))
    } else if cut == 13 {
        1u32 << (PART_CREST - 1)
    } else {
        0 // bald
    };
    let extra = (g >> 8) % 16;
    if extra < 3 && !bun && cut != 13 {
        mask |= 1u32 << (PART_CAP - 1);
    }
    if extra >= 3 && extra < 7 {
        mask |= 1u32 << (PART_COLLAR - 1);
    }
    if extra >= 7 && extra < 9 {
        mask |= 1u32 << (PART_HOOD - 1);
    }
    let skirt = (cut >= 7 && cut < 13) && (g >> 13) % 3 == 0;
    if skirt {
        mask |= 1u32 << (PART_SKIRT - 1);
        flags |= 16; // bare legs below it
    }
    let bytes = [(top | (bottom << 4)) as u8, (skin | (hair << 3) | (boots << 6)) as u8, (shirt | flags) as u8, mask as u8];
    let mut wide = 0.9 + 0.2 * (((g >> 16) & 255) as f32) / 255.0;
    let mut tall = 0.93 + 0.13 * ((g >> 24) as f32) / 255.0;
    if brute {
        wide *= 1.14;
    }
    if runner {
        wide *= 0.92;
        tall *= 1.02;
    }
    (bytes, wide, tall)
}
