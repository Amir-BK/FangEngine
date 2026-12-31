// people - what people wear and look like (Outfit), and who a zombie was: which finished figure, in which colours and of which build.
// The shapes of both are planar.rs's, on the same skeleton as the clay figure (body.rs, which the plain look draws).
//
// Zombies of one figure share a mesh: its vertex bytes are (region, blood, dirt, tone), and people.vert picks the colour of the region from the
// instance's four look bytes (`zombie_look`, `dead_look`). So a crowd shares the posed meshes and is still many different people.
// The dirt and the blood began as ZombieGame's (a private game by the same author: public/zombie-look.js).

use fang::anim::Skeleton;
use fang::batch::MAT_PLAIN;
use crate::mats::{MAT_CLOTH, MAT_SHEEN, MAT_SKIN};
use fang::math::Vec3;
use fang::skin::SoftMesh;

use survival::item::ItemId;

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
pub const TOP_FLANNEL: u8 = 4;
pub const TOP_COAT: u8 = 5;
pub const TOP_NONE: u8 = 6; // a plain undershirt with bare arms
pub const TOP_COUNT: u8 = 7;
pub const TOP_CHOICES: u8 = 6; // those that the launcher offers: TOP_NONE is only what one is without a garment
pub const TOP_NAMES: [&str; 7] = ["Jacket", "Hoodie", "Vest", "T-Shirt", "Flannel", "Coat", "None"];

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
pub const HAT_HELMET: u8 = 4;
pub const HAT_BANDANA: u8 = 5;
pub const HAT_SUNGLASSES: u8 = 6; // (on the head too: there is no other place for them)
pub const HAT_COUNT: u8 = 7;
const HAT_DRAWN: u8 = 6; // of them the first so many are drawn for somebody made up
pub const HAT_NAMES: [&str; 7] = ["None", "Cap", "Beanie", "Boonie", "Helmet", "Bandana", "Sunglasses"];

pub const HAIR_SHORT: u8 = 0;
pub const HAIR_LONG: u8 = 1;
pub const HAIR_BUN: u8 = 2;
pub const HAIR_CREST: u8 = 3;
pub const HAIR_BALD: u8 = 4;
pub const HAIR_PONYTAIL: u8 = 5;
pub const HAIR_BOB: u8 = 6;
pub const HAIR_COUNT: u8 = 7;
pub const HAIR_NAMES: [&str; 7] = ["Short", "Long", "Bun", "Crest", "Bald", "Ponytail", "Bob"];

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

pub const EYE_COLOR_COUNT: u8 = 6;
pub const EYE_COLOR_NAMES: [&str; 6] = ["Brown", "Dark Brown", "Hazel", "Green", "Blue", "Grey"];
const EYE_COLORS: [[u8; 3]; 6] = [
    [84, 64, 48],    // Brown
    [50, 36, 30],    // Dark Brown
    [126, 98, 46],   // Hazel
    [76, 118, 70],   // Green
    [66, 112, 158],  // Blue
    [124, 136, 144], // Grey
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
    pub eye_color: u8,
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
            eye_color: 0,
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
            eye_color: self.eye_color % EYE_COLOR_COUNT,
        }
    }

    // As the multiplayer server passes it on. A field more goes behind these.
    pub fn to_bytes(&self) -> Vec<u8> {
        vec![self.top, self.top_color, self.pants, self.pack, self.hat, self.hair, self.hair_color, self.skin, self.vest, self.body, self.beard, self.eye_color]
    }

    // Whatever comes is something one can wear; None: too little of it.
    pub fn from_bytes(b: &[u8]) -> Option<Outfit> {
        if b.len() < 8 {
            return None;
        }
        let vest = if b.len() > 8 { b[8] } else { VEST_NONE };
        let body = if b.len() > 9 { b[9] } else { BODY_MAN };
        let beard = if b.len() > 10 { b[10] } else { BEARD_NONE };
        let eye_color = if b.len() > 11 { b[11] } else { 0 };
        let o = Outfit { top: b[0], top_color: b[1], pants: b[2], pack: b[3], hat: b[4], hair: b[5], hair_color: b[6], skin: b[7], vest: vest, body: body, beard: beard, eye_color: eye_color };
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
            hat: (g & 255) as u8 % HAT_DRAWN,
            hair: if woman && hair == HAIR_BALD { HAIR_LONG } else { hair },
            hair_color: ((g >> 16) & 255) as u8 % HAIR_COLOR_COUNT,
            skin: ((g >> 24) & 255) as u8 % SKIN_COUNT,
            vest: VEST_NONE,
            body: if woman { BODY_WOMAN } else { BODY_MAN },
            beard: beard,
            eye_color: ((k >> 16) & 255) as u8 % EYE_COLOR_COUNT,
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
            "eye_color" => self.eye_color = step_u8(self.eye_color, EYE_COLOR_COUNT, dir),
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
            return Err("top: jacket, hoodie, vest, tee, flannel, coat, none".to_string());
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
            return Err("hat: none, cap, beanie, boonie, helmet, bandana".to_string());
        }
        if k == "hair" {
            if let Some(i) = match_name(v, &HAIR_NAMES) {
                self.hair = i;
                return Ok(format!("hair: {}", HAIR_NAMES[i as usize]));
            }
            return Err("hair: short, long, bun, crest, bald, ponytail, bob".to_string());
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
        if k == "eyecolor" || k == "eye_color" || k == "eyes" {
            if let Some(i) = match_name(v, &EYE_COLOR_NAMES) {
                self.eye_color = i;
                return Ok(format!("eye color: {}", EYE_COLOR_NAMES[i as usize]));
            }
            return Err("eyecolor: brown, darkbrown, hazel, green, blue, grey".to_string());
        }
        Err("outfit: top, color, pants, vest, pack, hat, hair, haircolor, eyecolor, skin, body, beard, random, reset".to_string())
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
            HAT_HELMET => ([86, 92, 74], [54, 56, 48]),
            HAT_BANDANA => (scale_rgb(chosen, 0.92), scale_rgb(chosen, 0.65)),
            HAT_SUNGLASSES => ([30, 32, 36], [30, 32, 36]),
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
            EYE_COLORS[o.eye_color as usize], // 13 iris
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

pub fn material(region: u8) -> u8 {
    let r = region % 40;
    if r == R_SKIN || r == R_HAND || r == R_LIP || r == R_BELLY {
        MAT_SKIN
    } else if r == R_HAIR || r == R_LOCK || r == R_BOOT || r == R_SOLE || r == R_BELT || r == R_METAL || r == R_PACK_ACCENT {
        MAT_SHEEN
    } else if r == R_EYE || r == R_IRIS || r == R_DARK {
        MAT_PLAIN
    } else {
        MAT_CLOTH
    }
}

// What a scene (stage.rs) puts on somebody's face and neck, beside what the game does: all nought otherwise.
#[derive(Clone, Copy, PartialEq)]
pub struct Mien {
    pub turn: f32,             // the head turned from where the body faces, radians, left positive; a little of it is the chest's
    pub held: bool,            // and no idle looking about
    pub smile: u8,             // 0 to SMILES: the mouth's corners up, a brow raised, the lids a little narrowed
    pub eyes: i8,              // the eyes to the side, -EYES to EYES, to the left positive
    pub tint: Option<[u8; 3]>, // the top in a colour of its own
}

pub const SMILES: u8 = 12;
pub const EYES: i8 = 6;

impl Mien {
    pub fn none() -> Mien {
        Mien { turn: 0.0, held: false, smile: 0, eyes: 0, tint: None }
    }

    // Whether it takes another mesh.
    pub fn same_face(&self, o: &Mien) -> bool {
        self.smile == o.smile && self.eyes == o.eyes && self.tint == o.tint
    }
}

// Who the player and the strangers are: the planar man or woman, in an outfit.
pub fn survivor_with(skel: &Skeleton, outfit: &Outfit) -> SoftMesh {
    planar::survivor(skel, centimetre(skel), &outfit.clamped(), &Mien::none())
}

pub fn survivor_as(skel: &Skeleton, outfit: &Outfit, mien: &Mien) -> SoftMesh {
    planar::survivor(skel, centimetre(skel), &outfit.clamped(), mien)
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

// The bits of a look's third byte (people.vert leaves out what has none), as far as they are things that can be taken off a body.
pub const LOOK_HAT: u8 = 4;
pub const LOOK_PACK: u8 = 8;
pub const LOOK_LAYER: u8 = 16;
pub const LOOK_FACE: u8 = 32;
pub const LOOK_HAIR: u8 = 64; // under a hat there is none

// What a zombie wears that is of use to somebody: the bit of its look and the thing. It is exactly what is seen of it: the drawing goes by the
// same bytes. Its clothes are not among them: they are torn.
pub fn dead_gear(id: u32, brute: bool, runner: bool, dress: u8, out: &mut Vec<(u8, ItemId)>) {
    let which = dead_figure(id, brute, runner, dress);
    let look = dead_look(zombie_look(id, brute, runner).0, which);
    out.clear();
    for (bit, what) in planar::gear(which) {
        if let Some(what) = what {
            if look[2] & bit != 0 {
                out.push((bit, what));
            }
        }
    }
}

// The look of one from whom `taken` (LOOK_*) has been taken.
pub fn bared(look: [u8; 4], taken: u8) -> [u8; 4] {
    let mut b = look[2] & !taken;
    if taken & LOOK_HAT != 0 {
        b |= LOOK_HAIR;
    }
    [look[0], look[1], b, look[3]]
}

// A centimetre of a figure 180 cm tall in the skeleton's units.
fn centimetre(skel: &Skeleton) -> f32 {
    let at = |name: &str| skel.bind_world[BONE_NAMES.iter().position(|n| *n == name).unwrap_or(0)].transform_point(Vec3::ZERO);
    (at("Head") - at("Hips")).length() / HIPS_TO_HEAD
}

const PACKS: u32 = 8;
const LAYERS: u32 = 15;

// Who a zombie was: its look bytes (people.vert reads them; dead_look adds the last) and how much wider and taller than usual it is, from its
// number alone, so that the game's random series is not touched. `brute` and `runner` are the kinds that have their own build.
//   byte 0: colour of the top (low 4 bits), of the trousers (high 4)
//   byte 1: skin (3 bits), hair colour (3), boots (2)
//   byte 2: colour of the shirt (2 bits); 128: a lot of blood
pub fn zombie_look(id: u32, brute: bool, runner: bool) -> ([u8; 4], f32, f32) {
    let mut h = id.wrapping_add(0x2b1d).wrapping_mul(0x9e3779b1);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
    h ^= h >> 16;
    let mut g = h.wrapping_add(0x6d2b79f5).wrapping_mul(0x9e3779b1);
    g = (g ^ (g >> 16)).wrapping_mul(0x7feb352d);
    g = (g ^ (g >> 15)).wrapping_mul(0x846ca68b);
    g ^= g >> 16;
    let blood = if (g & 3) == 0 { 128 } else { 0 };
    // Modular accessory bitmask in bits 2..6 (matching people.vert slot 1..5):
    //   bit 2 (4):  opt_hat (~33% civilians; tuned per role in dead_look)
    //   bit 3 (8):  opt_pack (PACKS in a hundred)
    //   bit 4 (16): opt_layer (LAYERS in a hundred; who was in a service: dead_look)
    //   bit 5 (32): opt_face (~22%)
    //   bit 6 (64): opt_hair (!opt_hat so hair never clips through a hat)
    let opt_hat = ((g >> 2) % 3) == 0;
    // (what gives room, and can be taken off the body: rare, and by dice that decide nothing else)
    let mut k = g.wrapping_add(0x3c6ef372).wrapping_mul(0x85ebca6b);
    k = (k ^ (k >> 13)).wrapping_mul(0xc2b2ae35);
    k ^= k >> 16;
    let opt_pack = (k & 0xffff) % 100 < PACKS;
    let opt_layer = (k >> 16) % 100 < LAYERS;
    let opt_face = ((g >> 7) % 9) < 2;
    let opt_hair = !opt_hat;
    let mut flags = blood;
    if opt_hat { flags |= 4; }
    if opt_pack { flags |= 8; }
    if opt_layer { flags |= 16; }
    if opt_face { flags |= 32; }
    if opt_hair { flags |= 64; }
    let bytes = [(h & 255) as u8, ((h >> 8) & 255) as u8, (((h >> 16) & 3) | flags) as u8, 0];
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
