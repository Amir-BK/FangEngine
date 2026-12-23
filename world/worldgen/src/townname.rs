// worldgen::townname - deterministic feature-aware Slavic town naming (pure Rust/Rattle, zero external deps).
// Canonical names are stored as uppercase Cyrillic letter IDs (0=BOS/EOS, 1=' ', 2='-', 3..=34=A..YA) so
// every source file stays pure ASCII. Road signs draw those Cyrillic letters directly; the map, HUD and
// console transliterate them unambiguously to English ASCII (TownName::to_english).
//
// Two generators work together:
//   1. Semantic Slavic morpheme composer: reads TownProfile (mountain, lake, forest, swamp, desert,
//      airfield, power station, industrial plant, settlement size, and paired neighbor towns) and builds
//      meaningful Russian/Czech-flavored compounds with gender agreement (e.g. Podgorsk, Elektrozavodsk,
//      Ozerovo, Kamyshovo, Stary Bor / Novy Bor).
//   2. Fixed-point neural network (townname_weights): 4-char context MLP conditioned on regional flavor
//      (Russian vs Czech) and settlement class, running 100% in integer math (i8/i32/i64 + LUTs, zero
//      floats) for organic variety across rural villages and hamlets.

use crate::biome::biome_weights;
use crate::hash::Seed;
use crate::relief;
use crate::roads::{town_at, OMT_F, TOWN, VILLAGE};
use crate::townname_weights::{
    B1, B2, EMB, EMB_SCALE, EXP_LUT, NN_CTX, NN_EMB, NN_HIDDEN, NN_IN, NN_OUT, NN_Q, TANH_LUT, W1, W1_SCALE, W2, W2_SCALE,
};
use crate::zones::{candidate, CAND_FOREST, CAND_LAKE, REGION};

// Cyrillic letter IDs (pure ASCII source constants).
pub const CYR_END: u8 = 0;
pub const CYR_SP: u8 = 1;
pub const CYR_HYPH: u8 = 2;
const A: u8 = 3;
const B: u8 = 4;
const V: u8 = 5;
const G: u8 = 6;
const D: u8 = 7;
const E: u8 = 8;
const ZH: u8 = 9;
const Z: u8 = 10;
const I: u8 = 11;
const YJ: u8 = 12; // short I (Й)
const K: u8 = 13;
const L: u8 = 14;
const M: u8 = 15;
const N: u8 = 16;
const O: u8 = 17;
const P: u8 = 18;
const R: u8 = 19;
const S: u8 = 20;
const T: u8 = 21;
const U: u8 = 22;
const F: u8 = 23;
const KH: u8 = 24;
const TS: u8 = 25;
const CH: u8 = 26;
const SH: u8 = 27;
const SHCH: u8 = 28;
const HARD: u8 = 29;
const Y: u8 = 30;
const SOFT: u8 = 31;
const EE: u8 = 32; // Э
const YU: u8 = 33;
const YA: u8 = 34;

// Town feature bitflags.
pub const FEAT_MOUNTAIN: u32 = 1 << 0;
pub const FEAT_LAKE: u32 = 1 << 1;
pub const FEAT_FOREST: u32 = 1 << 2;
pub const FEAT_SWAMP: u32 = 1 << 3;
pub const FEAT_DESERT: u32 = 1 << 4;
pub const FEAT_AIRFIELD: u32 = 1 << 5;
pub const FEAT_POWER: u32 = 1 << 6;
pub const FEAT_INDUSTRIAL: u32 = 1 << 7;
pub const FEAT_PAIRED: u32 = 1 << 8;

pub const MAX_NAME: usize = 32;
pub const SRC_SEMANTIC: u8 = 0;
pub const SRC_NEURAL: u8 = 1;

const GEN_MASC: u8 = 0;
const GEN_FEM: u8 = 1;
const GEN_NEUT: u8 = 2;

const PAIR_MAX_DIST: f64 = 44.0 * OMT_F;

#[derive(Clone, Copy)]
pub struct TownProfile {
    pub ok: bool,
    pub tx: i32,
    pub ty: i32,
    pub wx: f64,
    pub wy: f64,
    pub size: i32,
    pub class: i32,
    pub flags: u32,
    pub pair_anchor_x: i32,
    pub pair_anchor_y: i32,
    pub pair_role: u8, // 0 none, 1 primary (Old/Upper/Great), 2 secondary (New/Lower/Little)
    pub pair_kind: u8, // 0 Old/New, 1 Upper/Lower, 2 Great/Little
    pub mountain_dist: f64,
}

impl TownProfile {
    pub fn none(tx: i32, ty: i32) -> TownProfile {
        TownProfile {
            ok: false,
            tx: tx,
            ty: ty,
            wx: 0.0,
            wy: 0.0,
            size: 0,
            class: 0,
            flags: 0,
            pair_anchor_x: tx,
            pair_anchor_y: ty,
            pair_role: 0,
            pair_kind: 0,
            mountain_dist: 1.0e12,
        }
    }
}

#[derive(Clone, Copy)]
pub struct TownName {
    pub cyr: [u8; MAX_NAME],
    pub len: usize,
    pub flags: u32,
    pub class: i32,
    pub source: u8,
}

impl TownName {
    pub fn empty() -> TownName {
        TownName { cyr: [0u8; MAX_NAME], len: 0, flags: 0, class: 0, source: SRC_SEMANTIC }
    }

    pub fn push(&mut self, id: u8) {
        if self.len < MAX_NAME {
            self.cyr[self.len] = id;
            self.len += 1;
        }
    }

    pub fn append(&mut self, slice: &[u8]) {
        for i in 0..slice.len() {
            self.push(slice[i]);
        }
    }

    // Unambiguous Cyrillic -> English ASCII transliteration with DayZ-style word-final endings
    // (e.g. "-ый" / "-ий" -> "-y", so СТАРЫЙ -> Stary, НОВЫЙ -> Novy).
    pub fn to_english(&self) -> String {
        let mut out = String::new();
        let mut word_start = true;
        let mut i = 0;
        while i < self.len {
            let c = self.cyr[i];
            if c == CYR_SP || c == CYR_HYPH {
                out.push(if c == CYR_SP { ' ' } else { '-' });
                word_start = true;
                i += 1;
                continue;
            }
            // Check word-final adjective endings: -ЫЙ / -ИЙ -> "y"
            let at_end_2 = i + 2 == self.len || (i + 2 < self.len && (self.cyr[i + 2] == CYR_SP || self.cyr[i + 2] == CYR_HYPH));
            if at_end_2 && i + 1 < self.len && (c == Y || c == I) && self.cyr[i + 1] == YJ {
                out.push(if word_start { 'Y' } else { 'y' });
                word_start = false;
                i += 2;
                continue;
            }
            let s = translit_one(c, word_start);
            out.push_str(s);
            word_start = false;
            i += 1;
        }
        out
    }

    // Real UTF-8 Cyrillic string emitted directly from byte pairs (keeps this source file pure ASCII).
    pub fn to_utf8(&self) -> String {
        let mut bytes: Vec<u8> = Vec::new();
        for i in 0..self.len {
            let c = self.cyr[i];
            if c == CYR_SP {
                bytes.push(b' ');
            } else if c == CYR_HYPH {
                bytes.push(b'-');
            } else if c >= 3 && c <= 34 {
                // Unicode U+0410 (А) = UTF-8 [0xD0, 0x90] .. U+042F (Я) = [0xD0, 0xAF]
                // Alphabet IDs 3..=34 match U+0410..=U+042F consecutively (without Ё).
                bytes.push(0xD0);
                bytes.push(0x90 + (c - 3));
            }
        }
        match String::from_utf8(bytes) {
            Ok(s) => s,
            Err(_) => String::new(),
        }
    }

    pub fn feature_summary(&self) -> String {
        let mut out = String::new();
        if self.class >= TOWN {
            out.push_str("town");
        } else if self.class == VILLAGE {
            out.push_str("village");
        } else {
            out.push_str("hamlet");
        }
        let bits: [(u32, &str); 9] = [
            (FEAT_POWER, "power"),
            (FEAT_INDUSTRIAL, "industrial"),
            (FEAT_MOUNTAIN, "mountain"),
            (FEAT_LAKE, "lake"),
            (FEAT_SWAMP, "swamp"),
            (FEAT_DESERT, "desert"),
            (FEAT_AIRFIELD, "airfield"),
            (FEAT_FOREST, "forest"),
            (FEAT_PAIRED, "paired"),
        ];
        for i in 0..bits.len() {
            if (self.flags & bits[i].0) != 0 {
                out.push_str(", ");
                out.push_str(bits[i].1);
            }
        }
        out
    }
}

fn translit_one(c: u8, cap: bool) -> &'static str {
    if cap {
        return match c {
            A => "A",
            B => "B",
            V => "V",
            G => "G",
            D => "D",
            E => "E",
            ZH => "Zh",
            Z => "Z",
            I => "I",
            YJ => "Y",
            K => "K",
            L => "L",
            M => "M",
            N => "N",
            O => "O",
            P => "P",
            R => "R",
            S => "S",
            T => "T",
            U => "U",
            F => "F",
            KH => "Kh",
            TS => "Ts",
            CH => "Ch",
            SH => "Sh",
            SHCH => "Shch",
            HARD => "",
            Y => "Y",
            SOFT => "",
            EE => "E",
            YU => "Yu",
            YA => "Ya",
            _ => "",
        };
    }
    match c {
        A => "a",
        B => "b",
        V => "v",
        G => "g",
        D => "d",
        E => "e",
        ZH => "zh",
        Z => "z",
        I => "i",
        YJ => "y",
        K => "k",
        L => "l",
        M => "m",
        N => "n",
        O => "o",
        P => "p",
        R => "r",
        S => "s",
        T => "t",
        U => "u",
        F => "f",
        KH => "kh",
        TS => "ts",
        CH => "ch",
        SH => "sh",
        SHCH => "shch",
        HARD => "",
        Y => "y",
        SOFT => "",
        EE => "e",
        YU => "yu",
        YA => "ya",
        _ => "",
    }
}

// ---------------------------------------------------------------- deterministic integer hashing / RNG

fn splitmix64(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E3779B97F4A7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    z ^ (z >> 31)
}

fn town_hash(sh: u32, tx: i32, ty: i32, salt: u64) -> u64 {
    let a = (sh as u64) ^ ((tx as i64 as u64).wrapping_mul(0x517CC1B727220A95));
    let b = ((ty as i64 as u64).wrapping_mul(0x94D049BB133111EB)) ^ salt;
    splitmix64(a.wrapping_add(b))
}

struct IntRng {
    state: u64,
}

impl IntRng {
    fn new(seed: u64) -> IntRng {
        IntRng { state: splitmix64(seed) }
    }
    fn next_u64(&mut self) -> u64 {
        self.state = splitmix64(self.state);
        self.state
    }
    fn next_usize(&mut self, bound: usize) -> usize {
        if bound == 0 {
            return 0;
        }
        (self.next_u64() % (bound as u64)) as usize
    }
}

// ---------------------------------------------------------------- town profiling

// Deterministic check whether anchor (ax, ay) (with (ax + ay) even) pairs with (ax + 1, ay) or (ax, ay + 1).
// Returns (partner_tx, partner_ty, ok, pair_kind).
fn anchor_pair(seed: &Seed, ax: i32, ay: i32) -> (i32, i32, bool, u8) {
    if ((ax.wrapping_add(ay)) & 1) != 0 {
        return (0, 0, false, 0);
    }
    let ta = town_at(seed, ax, ay);
    if !ta.ok {
        return (0, 0, false, 0);
    }
    let h = town_hash(seed.sh, ax, ay, 0x70616972);
    if (h % 100) >= 35 {
        return (0, 0, false, 0);
    }
    let dir = ((h >> 8) % 2) as i32;
    let first_dx = if dir == 0 { 1 } else { 0 };
    let first_dy = if dir == 0 { 0 } else { 1 };
    let ax_w = (ta.cx as f64) * OMT_F;
    let ay_w = (ta.cy as f64) * OMT_F;
    let pair_kind = ((h >> 16) % 3) as u8;
    for attempt in 0..2 {
        let bx = ax + if attempt == 0 { first_dx } else { 1 - first_dx };
        let by = ay + if attempt == 0 { first_dy } else { 1 - first_dy };
        let tb = town_at(seed, bx, by);
        if !tb.ok {
            continue;
        }
        let bx_w = (tb.cx as f64) * OMT_F;
        let by_w = (tb.cy as f64) * OMT_F;
        let dx = bx_w - ax_w;
        let dy = by_w - ay_w;
        if dx * dx + dy * dy < PAIR_MAX_DIST * PAIR_MAX_DIST {
            return (bx, by, true, pair_kind);
        }
    }
    (0, 0, false, 0)
}

pub fn town_profile(seed: &Seed, tx: i32, ty: i32) -> TownProfile {
    let t = town_at(seed, tx, ty);
    if !t.ok {
        return TownProfile::none(tx, ty);
    }
    let wx = (t.cx as f64) * OMT_F;
    let wy = (t.cy as f64) * OMT_F;
    let mut flags: u32 = 0;
    let mut m_dist = 1.0e12;
    if seed.relief {
        m_dist = relief::range_dist_at(seed.sh, wx, wy);
        if m_dist < 42000.0 {
            flags |= FEAT_MOUNTAIN;
        }
    }
    let rx0 = (wx / REGION).floor() as i32;
    let ry0 = (wy / REGION).floor() as i32;
    let mut near_lake = false;
    let mut near_forest = false;
    for ry in (ry0 - 1)..(ry0 + 2) {
        for rx in (rx0 - 1)..(rx0 + 2) {
            let c = candidate(seed, rx, ry);
            let dx = c.x - wx;
            let dy = c.y - wy;
            let d2 = dx * dx + dy * dy;
            if c.kind == CAND_LAKE {
                let lim = c.r + 5500.0;
                if d2 < lim * lim && !relief::range_near(seed, c.x, c.y, c.r + relief::LAKE_MARGIN) {
                    near_lake = true;
                }
            } else if c.kind == CAND_FOREST {
                let lim = c.r + 2500.0;
                if d2 < lim * lim {
                    near_forest = true;
                }
            }
        }
    }
    if near_lake {
        flags |= FEAT_LAKE;
    }
    if near_forest {
        flags |= FEAT_FOREST;
    }
    let bw = biome_weights(seed, wx, wy);
    if bw.swamp > 0.35 {
        flags |= FEAT_SWAMP;
    }
    if bw.desert > 0.35 {
        flags |= FEAT_DESERT;
    }
    if t.class >= VILLAGE && !(seed.relief && m_dist < relief::AIR_MARGIN) {
        flags |= FEAT_AIRFIELD;
    }
    if t.class == TOWN {
        let ph = town_hash(seed.sh, tx, ty, 0x706F776572) % 100;
        if ph < 18 {
            flags |= FEAT_POWER;
        } else if ph < 36 {
            flags |= FEAT_INDUSTRIAL;
        }
    }
    // Check canonical neighbor pairing without recursion.
    let mut pair_anchor_x = tx;
    let mut pair_anchor_y = ty;
    let mut pair_role: u8 = 0;
    let mut pair_kind: u8 = 0;
    if ((tx.wrapping_add(ty)) & 1) == 0 {
        let (bx, by, ok, pk) = anchor_pair(seed, tx, ty);
        if ok {
            let tb = town_at(seed, bx, by);
            flags |= FEAT_PAIRED;
            pair_kind = pk;
            pair_role = pair_primary_role(seed, t.class, wx, wy, tb.class, (tb.cx as f64) * OMT_F, (tb.cy as f64) * OMT_F, true, pk);
        }
    } else {
        // See if an even neighbor (tx - 1, ty) or (tx, ty - 1) anchors us.
        let checks = [(tx - 1, ty), (tx, ty - 1)];
        for ci in 0..2 {
            let ax = checks[ci].0;
            let ay = checks[ci].1;
            let (bx, by, ok, pk) = anchor_pair(seed, ax, ay);
            if ok && bx == tx && by == ty {
                let ta = town_at(seed, ax, ay);
                flags |= FEAT_PAIRED;
                pair_anchor_x = ax;
                pair_anchor_y = ay;
                pair_kind = pk;
                pair_role = pair_primary_role(seed, ta.class, (ta.cx as f64) * OMT_F, (ta.cy as f64) * OMT_F, t.class, wx, wy, false, pk);
                break;
            }
        }
    }
    TownProfile {
        ok: true,
        tx: tx,
        ty: ty,
        wx: wx,
        wy: wy,
        size: t.size,
        class: t.class,
        flags: flags,
        pair_anchor_x: pair_anchor_x,
        pair_anchor_y: pair_anchor_y,
        pair_role: pair_role,
        pair_kind: pair_kind,
        mountain_dist: m_dist,
    }
}

fn pair_primary_role(seed: &Seed, a_class: i32, ax: f64, ay: f64, b_class: i32, bx: f64, by: f64, is_anchor: bool, pair_kind: u8) -> u8 {
    let a_first = if pair_kind == 1 && seed.relief {
        let ha = relief::height_at(seed.sh, ax, ay);
        let hb = relief::height_at(seed.sh, bx, by);
        if (ha - hb).abs() > 10.0 {
            ha >= hb
        } else {
            a_class >= b_class
        }
    } else if pair_kind == 2 {
        a_class >= b_class
    } else {
        true
    };
    if is_anchor {
        if a_first { 1 } else { 2 }
    } else {
        if a_first { 2 } else { 1 }
    }
}

// ---------------------------------------------------------------- fixed-point neural generator

fn is_vowel(c: u8) -> bool {
    c == A || c == E || c == I || c == O || c == U || c == Y || c == EE || c == YU || c == YA
}

fn tanh_q10(x_q10: i32) -> i32 {
    if x_q10 <= -4096 {
        return TANH_LUT[0] as i32;
    }
    if x_q10 >= 4096 {
        return TANH_LUT[255] as i32;
    }
    let idx = (((x_q10 + 4096) as i64 * 255) / 8192) as usize;
    TANH_LUT[idx] as i32
}

fn exp_q12(d_q10: i32) -> u32 {
    if d_q10 <= -8192 {
        return 0;
    }
    if d_q10 >= 0 {
        return EXP_LUT[255] as u32;
    }
    let idx = (((d_q10 + 8192) as i64 * 255) / 8192) as usize;
    EXP_LUT[idx] as u32
}

fn nn_sample_once(rng: &mut IntRng, class: i32, flavor: u8, temp_q10: i32) -> TownName {
    let mut out = TownName::empty();
    out.class = class;
    out.source = SRC_NEURAL;
    let mut ctx = [0usize; NN_CTX];
    let cond: [i32; 4] = [
        if flavor == 1 { NN_Q } else { 0 },
        if flavor == 0 { NN_Q } else { 0 },
        if class <= 0 { NN_Q } else { 0 },
        if class >= TOWN { NN_Q } else { 0 },
    ];
    let mut inp = [0i32; NN_IN];
    let mut h = [0i32; NN_HIDDEN];
    let mut logits = [0i32; NN_OUT];
    let mut weights = [0u32; NN_OUT];

    for _step in 0..16 {
        // Fill input vector from 4-char embeddings + 4 conditioning bits (all in Q10).
        for c_i in 0..NN_CTX {
            let base = ctx[c_i] * NN_EMB;
            let dst = c_i * NN_EMB;
            for k in 0..NN_EMB {
                inp[dst + k] = (EMB[base + k] as i32) * EMB_SCALE;
            }
        }
        for k in 0..4 {
            inp[NN_CTX * NN_EMB + k] = cond[k];
        }
        // Hidden layer: h = tanh(W1 * inp + B1)
        for j in 0..NN_HIDDEN {
            let mut acc: i64 = 0;
            let base = j * NN_IN;
            for k in 0..NN_IN {
                acc += (W1[base + k] as i64) * (inp[k] as i64);
            }
            let z = B1[j] + ((acc * (W1_SCALE as i64)) / (NN_Q as i64)) as i32;
            h[j] = tanh_q10(z);
        }
        // Output layer: logits = (W2 * h + B2) / temp
        let mut mx: i32 = -1000000000;
        for j in 0..NN_OUT {
            let mut acc: i64 = 0;
            let base = j * NN_HIDDEN;
            for k in 0..NN_HIDDEN {
                acc += (W2[base + k] as i64) * (h[k] as i64);
            }
            let mut l = B2[j] + ((acc * (W2_SCALE as i64)) / (NN_Q as i64)) as i32;
            l = (l * NN_Q) / temp_q10;
            logits[j] = l;
            if l > mx {
                mx = l;
            }
        }
        let mut total: u64 = 0;
        for j in 0..NN_OUT {
            let w = exp_q12(logits[j] - mx);
            weights[j] = w;
            total += w as u64;
        }
        if total == 0 {
            break;
        }
        let pick = rng.next_u64() % total;
        let mut cur: u64 = 0;
        let mut nxt: usize = 0;
        for j in 0..NN_OUT {
            cur += weights[j] as u64;
            if pick < cur {
                nxt = j;
                break;
            }
        }
        if nxt == 0 {
            break;
        }
        out.push(nxt as u8);
        for c_i in 0..(NN_CTX - 1) {
            ctx[c_i] = ctx[c_i + 1];
        }
        ctx[NN_CTX - 1] = nxt;
    }
    out
}

fn good_nn_name(n: &TownName) -> bool {
    if n.len < 5 || n.len > 12 {
        return false;
    }
    let first = n.cyr[0];
    if first == HARD || first == SOFT || first == Y || first == YJ || first == CYR_SP || first == CYR_HYPH {
        return false;
    }
    let last = n.cyr[n.len - 1];
    if last == HARD || last == CYR_SP || last == CYR_HYPH {
        return false;
    }
    // Reject awkward unpronounceable final two-consonant clusters (allow common Slavic ones like -ск, -цк, -ст, -рг, -нт).
    let prev = n.cyr[n.len - 2];
    if !is_vowel(last) && last != SOFT && last != YJ && !is_vowel(prev) && prev != SOFT && prev != YJ {
        let ok_end = (prev == S && last == K)
            || (prev == TS && last == K)
            || (prev == S && last == T)
            || (prev == R && last == G)
            || (prev == R && last == K)
            || (prev == R && last == D)
            || (prev == N && last == T)
            || (prev == N && last == D)
            || (prev == L && last == M)
            || (prev == L && last == T)
            || (prev == SH && last == K);
        if !ok_end {
            return false;
        }
    }
    let mut vowels = 0usize;
    let mut cons_run = 0usize;
    let mut same_run = 1usize;
    for i in 0..n.len {
        let c = n.cyr[i];
        if c < 3 || c > 34 {
            return false;
        }
        if i > 0 && c == n.cyr[i - 1] {
            same_run += 1;
            if same_run >= 3 {
                return false;
            }
        } else {
            same_run = 1;
        }
        if is_vowel(c) {
            vowels += 1;
            cons_run = 0;
        } else if c != SOFT && c != HARD {
            cons_run += 1;
            if cons_run >= 4 {
                return false;
            }
        }
    }
    vowels >= 2
}

pub fn nn_town_name(seed: u64, class: i32, flavor: u8) -> TownName {
    let mut rng = IntRng::new(seed);
    for _try in 0..24 {
        let cand = nn_sample_once(&mut rng, class, flavor, 740);
        if good_nn_name(&cand) {
            return cand;
        }
    }
    // Deterministic safe fallback (guaranteed valid Cyrillic village name).
    let mut fb = TownName::empty();
    fb.class = class;
    fb.source = SRC_NEURAL;
    if flavor == 1 {
        fb.append(&[B, O, R, O, V, I, TS, E]);
    } else {
        fb.append(&[P, E, T, R, O, V, K, A]);
    }
    fb
}

// ---------------------------------------------------------------- semantic Slavic morpheme composer

#[derive(Clone, Copy)]
struct Stem {
    bytes: [u8; 16],
    len: usize,
    gen: u8,
}

fn mk_stem(s: &[u8], gen: u8) -> Stem {
    let mut b = [0u8; 16];
    let n = if s.len() < 16 { s.len() } else { 16 };
    for i in 0..n {
        b[i] = s[i];
    }
    Stem { bytes: b, len: n, gen: gen }
}

fn pick_power(h: u64) -> Stem {
    let idx = (h % 8) as usize;
    match idx {
        0 => mk_stem(&[EE, L, E, K, T, R, O, Z, A, V, O, D, S, K], GEN_MASC), // Elektrozavodsk
        1 => mk_stem(&[EE, L, E, K, T, R, O, G, O, R, S, K], GEN_MASC),       // Elektrogorsk
        2 => mk_stem(&[S, V, E, T, L, O, D, A, R, S, K], GEN_MASC),          // Svetlodarsk
        3 => mk_stem(&[T, E, P, L, O, G, O, R, S, K], GEN_MASC),             // Teplogorsk
        4 => mk_stem(&[EE, N, E, R, G, O, G, R, A, D], GEN_MASC),            // Energograd
        5 => mk_stem(&[I, S, K, R, O, V, S, K], GEN_MASC),                   // Iskrovsk
        6 => mk_stem(&[S, V, E, T, L, O, G, O, R, S, K], GEN_MASC),          // Svetlogorsk
        _ => mk_stem(&[T, E, P, L, O, Z, A, V, O, D, S, K], GEN_MASC),       // Teplozavodsk
    }
}

fn pick_industrial(h: u64) -> Stem {
    let idx = (h % 8) as usize;
    match idx {
        0 => mk_stem(&[Z, A, V, O, D, S, K], GEN_MASC),                      // Zavodsk
        1 => mk_stem(&[R, U, D, N, O, G, O, R, S, K], GEN_MASC),             // Rudnogorsk
        2 => mk_stem(&[S, T, A, L, E, G, R, A, D], GEN_MASC),                // Stalegrad
        3 => mk_stem(&[ZH, E, L, E, Z, N, O, G, O, R, S, K], GEN_MASC),      // Zheleznogorsk
        4 => mk_stem(&[K, U, Z, N, E, TS, K], GEN_MASC),                     // Kuznetsk
        5 => mk_stem(&[U, G, O, L, SOFT, S, K], GEN_MASC),                   // Ugolsk
        6 => mk_stem(&[M, A, SH, I, N, O, G, R, A, D], GEN_MASC),            // Mashinograd
        _ => mk_stem(&[K, R, A, S, N, O, Z, A, V, O, D, S, K], GEN_MASC),    // Krasnozavodsk
    }
}

fn pick_mountain(h: u64, class: i32) -> Stem {
    if class >= TOWN {
        return match (h % 6) as usize {
            0 => mk_stem(&[P, O, D, G, O, R, S, K], GEN_MASC),               // Podgorsk
            1 => mk_stem(&[CH, E, R, N, O, G, O, R, S, K], GEN_MASC),        // Chernogorsk
            2 => mk_stem(&[Z, E, L, E, N, O, G, O, R, S, K], GEN_MASC),      // Zelenogorsk
            3 => mk_stem(&[B, E, L, O, G, O, R, S, K], GEN_MASC),            // Belogorsk
            4 => mk_stem(&[K, R, A, S, N, O, G, O, R, S, K], GEN_MASC),      // Krasnogorsk
            _ => mk_stem(&[K, A, M, E, N, S, K], GEN_MASC),                  // Kamensk
        };
    }
    if class == VILLAGE {
        return match (h % 6) as usize {
            0 => mk_stem(&[K, A, M, E, N, I, TS, E], GEN_FEM),               // Kamenice
            1 => mk_stem(&[P, O, D, G, O, R, SOFT, E], GEN_NEUT),            // Podgorye
            2 => mk_stem(&[G, O, R, N, O, E], GEN_NEUT),                     // Gornoe
            3 => mk_stem(&[S, K, A, L, SOFT, N, O, E], GEN_NEUT),            // Skalnoye
            4 => mk_stem(&[KH, R, E, B, T, O, V, O], GEN_NEUT),              // Khrebtovo
            _ => mk_stem(&[U, T, E, S, N, O, E], GEN_NEUT),                  // Utesnoe
        };
    }
    match (h % 5) as usize {
        0 => mk_stem(&[K, A, M, E, N, K, A], GEN_FEM),                       // Kamenka
        1 => mk_stem(&[S, K, A, L, K, A], GEN_FEM),                          // Skalka
        2 => mk_stem(&[G, O, R, K, A], GEN_FEM),                             // Gorka
        3 => mk_stem(&[P, E, R, E, V, A, L], GEN_MASC),                      // Pereval
        _ => mk_stem(&[V, R, KH, O, V, E, TS], GEN_MASC),                    // Vrkhovets
    }
}

fn pick_lake(h: u64, class: i32) -> Stem {
    if class >= TOWN {
        return match (h % 5) as usize {
            0 => mk_stem(&[O, Z, E, R, S, K], GEN_MASC),                     // Ozersk
            1 => mk_stem(&[O, Z, E, R, O, G, R, A, D], GEN_MASC),            // Ozerograd
            2 => mk_stem(&[T, I, KH, O, V, O, D, S, K], GEN_MASC),           // Tikhovodsk
            3 => mk_stem(&[K, R, A, S, N, O, S, T, A, V], GEN_MASC),         // Krasnostav
            _ => mk_stem(&[S, V, E, T, L, O, Z, E, R, S, K], GEN_MASC),      // Svetlozersk
        };
    }
    if class == VILLAGE {
        return match (h % 6) as usize {
            0 => mk_stem(&[O, Z, E, R, O, V, O], GEN_NEUT),                  // Ozerovo
            1 => mk_stem(&[R, Y, B, N, O, E], GEN_NEUT),                     // Rybnoe
            2 => mk_stem(&[Z, A, O, Z, E, R, SOFT, E], GEN_NEUT),            // Zaozerye
            3 => mk_stem(&[P, R, I, B, R, E, ZH, N, O, E], GEN_NEUT),        // Pribrezhnoe
            4 => mk_stem(&[O, Z, E, R, N, O, E], GEN_NEUT),                  // Ozernoe
            _ => mk_stem(&[P, L, E, S, O], GEN_NEUT),                        // Pleso
        };
    }
    match (h % 4) as usize {
        0 => mk_stem(&[B, E, R, E, ZH, K, I], GEN_MASC),                     // Berezhki
        1 => mk_stem(&[Z, A, T, O, N], GEN_MASC),                            // Zaton
        2 => mk_stem(&[R, Y, B, K, A], GEN_FEM),                             // Rybka
        _ => mk_stem(&[P, R, U, D, K, I], GEN_MASC),                         // Prudki
    }
}

fn pick_swamp(h: u64, class: i32) -> Stem {
    if class >= TOWN {
        return match (h % 4) as usize {
            0 => mk_stem(&[B, O, L, O, T, S, K], GEN_MASC),                  // Bolotsk
            1 => mk_stem(&[G, R, YA, Z, O, V, E, TS], GEN_MASC),             // Gryazovets
            2 => mk_stem(&[K, A, M, Y, SH, E, V, S, K], GEN_MASC),           // Kamyshevsk
            _ => mk_stem(&[B, L, A, T, N, O, G, R, A, D], GEN_MASC),         // Blatnograd
        };
    }
    if class == VILLAGE {
        return match (h % 6) as usize {
            0 => mk_stem(&[K, A, M, Y, SH, O, V, O], GEN_NEUT),              // Kamyshovo
            1 => mk_stem(&[B, O, L, O, T, N, O, E], GEN_NEUT),               // Bolotnoe
            2 => mk_stem(&[B, L, A, T, N, I, TS, E], GEN_FEM),               // Blatnice
            3 => mk_stem(&[M, O, KH, O, V, O, E], GEN_NEUT),                 // Mokhovoe
            4 => mk_stem(&[Z, A, B, O, L, O, T, SOFT, E], GEN_NEUT),         // Zabolotye
            _ => mk_stem(&[O, L, SOFT, KH, O, V, O], GEN_NEUT),              // Olkhovo
        };
    }
    match (h % 4) as usize {
        0 => mk_stem(&[T, O, P, K, I], GEN_MASC),                            // Topki
        1 => mk_stem(&[B, A, L, O, T, A], GEN_FEM),                          // Balota
        2 => mk_stem(&[M, O, KH, O, V, K, A], GEN_FEM),                      // Mokhovka
        _ => mk_stem(&[I, V, O, V, K, A], GEN_FEM),                          // Ivovka
    }
}

fn pick_forest(h: u64, class: i32) -> Stem {
    if class >= TOWN {
        return match (h % 5) as usize {
            0 => mk_stem(&[B, O, R, O, V, S, K], GEN_MASC),                  // Borovsk
            1 => mk_stem(&[V, Y, B, O, R], GEN_MASC),                        // Vybor
            2 => mk_stem(&[L, E, S, N, O, G, O, R, S, K], GEN_MASC),         // Lesnogorsk
            3 => mk_stem(&[D, U, B, R, A, V, S, K], GEN_MASC),               // Dubravsk
            _ => mk_stem(&[S, O, S, N, O, V, S, K], GEN_MASC),               // Sosnovsk
        };
    }
    if class == VILLAGE {
        return match (h % 6) as usize {
            0 => mk_stem(&[B, E, R, E, Z, I, N, O], GEN_NEUT),               // Berezino
            1 => mk_stem(&[Z, A, L, E, S, SOFT, E], GEN_NEUT),               // Zalesye
            2 => mk_stem(&[D, U, B, R, A, V, A], GEN_FEM),                   // Dubrava
            3 => mk_stem(&[YA, S, E, N, E, V, O], GEN_NEUT),                 // Yasenevo
            4 => mk_stem(&[B, O, R, O, V, I, TS, E], GEN_FEM),               // Borovice
            _ => mk_stem(&[P, O, L, YA, N, A], GEN_FEM),                     // Polyana
        };
    }
    match (h % 5) as usize {
        0 => mk_stem(&[S, O, S, N, O, V, K, A], GEN_FEM),                    // Sosnovka
        1 => mk_stem(&[D, U, B, R, O, V, K, A], GEN_FEM),                    // Dubrovka
        2 => mk_stem(&[E, L, O, V, K, A], GEN_FEM),                          // Elovka
        3 => mk_stem(&[K, E, D, R, O, V, K, A], GEN_FEM),                    // Kedrovka
        _ => mk_stem(&[L, I, P, O, V, K, A], GEN_FEM),                       // Lipovka
    }
}

fn pick_desert(h: u64, class: i32) -> Stem {
    if class >= TOWN {
        return match (h % 4) as usize {
            0 => mk_stem(&[S, T, E, P, N, O, G, O, R, S, K], GEN_MASC),      // Stepnogorsk
            1 => mk_stem(&[K, R, A, S, N, O, YA, R, S, K], GEN_MASC),        // Krasnoyarsk
            2 => mk_stem(&[S, O, L, N, E, CH, N, O, G, R, A, D], GEN_MASC),  // Solnechnograd
            _ => mk_stem(&[P, E, S, CH, A, N, S, K], GEN_MASC),              // Peschansk
        };
    }
    if class == VILLAGE {
        return match (h % 5) as usize {
            0 => mk_stem(&[S, U, KH, O, V, O], GEN_NEUT),                    // Sukhovo
            1 => mk_stem(&[S, T, E, P, N, O, E], GEN_NEUT),                  // Stepnoe
            2 => mk_stem(&[S, O, L, YA, N, O, YJ], GEN_MASC),                // Solyanoy
            3 => mk_stem(&[S, O, L, N, E, CH, N, Y, YJ], GEN_MASC),          // Solnechny
            _ => mk_stem(&[K, R, A, S, N, O, YA, R, O, V, O], GEN_NEUT),     // Krasnoyarovo
        };
    }
    match (h % 4) as usize {
        0 => mk_stem(&[P, E, S, K, I], GEN_MASC),                            // Peski
        1 => mk_stem(&[G, L, I, N, K, A], GEN_FEM),                          // Glinka
        2 => mk_stem(&[P, U, S, T, Y, N, K, A], GEN_FEM),                    // Pustynka
        _ => mk_stem(&[B, A, L, K, A], GEN_FEM),                             // Balka
    }
}

fn pick_airfield(h: u64, class: i32) -> Stem {
    if class >= TOWN {
        return match (h % 4) as usize {
            0 => mk_stem(&[K, R, Y, L, O, V, S, K], GEN_MASC),               // Krylovsk
            1 => mk_stem(&[CH, K, A, L, O, V, S, K], GEN_MASC),              // Chkalovsk
            2 => mk_stem(&[S, O, K, O, L, S, K], GEN_MASC),                  // Sokolsk
            _ => mk_stem(&[O, R, L, O, V, S, K], GEN_MASC),                  // Orlovsk
        };
    }
    match (h % 4) as usize {
        0 => mk_stem(&[S, O, K, O, L, O, V, O], GEN_NEUT),                   // Sokolovo
        1 => mk_stem(&[O, R, L, O, V, K, A], GEN_FEM),                       // Orlovka
        2 => mk_stem(&[L, E, T, N, YA, N, Y], GEN_MASC),                     // Letnyany
        _ => mk_stem(&[V, Z, L, E, T, N, Y, YJ], GEN_MASC),                  // Vzletny
    }
}

fn pick_pair_noun(h: u64, flags: u32) -> Stem {
    if (flags & FEAT_MOUNTAIN) != 0 {
        return match (h % 3) as usize {
            0 => mk_stem(&[K, A, M, E, N, K, A], GEN_FEM),
            1 => mk_stem(&[G, O, R, A], GEN_FEM),
            _ => mk_stem(&[S, K, A, L, A], GEN_FEM),
        };
    }
    if (flags & FEAT_LAKE) != 0 {
        return match (h % 3) as usize {
            0 => mk_stem(&[O, Z, E, R, O], GEN_NEUT),
            1 => mk_stem(&[Z, A, T, O, N], GEN_MASC),
            _ => mk_stem(&[B, E, R, E, G], GEN_MASC),
        };
    }
    if (flags & FEAT_FOREST) != 0 {
        return match (h % 3) as usize {
            0 => mk_stem(&[B, O, R], GEN_MASC),
            1 => mk_stem(&[L, E, S], GEN_MASC),
            _ => mk_stem(&[D, U, B, R, A, V, A], GEN_FEM),
        };
    }
    match (h % 5) as usize {
        0 => mk_stem(&[S, O, B, O, R], GEN_MASC),                            // Sobor (classic DayZ!)
        1 => mk_stem(&[S, E, L, O], GEN_NEUT),                               // Selo
        2 => mk_stem(&[D, O, L], GEN_MASC),                                  // Dol
        3 => mk_stem(&[P, O, L, E], GEN_NEUT),                               // Pole
        _ => mk_stem(&[L, U, G], GEN_MASC),                                  // Lug
    }
}

fn pair_adjective(pair_kind: u8, role: u8, gen: u8) -> &'static [u8] {
    if pair_kind == 1 {
        // Upper / Lower
        if role == 1 {
            return match gen {
                GEN_FEM => &[V, E, R, KH, N, YA, YA],
                GEN_NEUT => &[V, E, R, KH, N, E, E],
                _ => &[V, E, R, KH, N, I, YJ],
            };
        }
        return match gen {
            GEN_FEM => &[N, I, ZH, N, YA, YA],
            GEN_NEUT => &[N, I, ZH, N, E, E],
            _ => &[N, I, ZH, N, I, YJ],
        };
    }
    if pair_kind == 2 {
        // Great / Little
        if role == 1 {
            return match gen {
                GEN_FEM => &[B, O, L, SOFT, SH, A, YA],
                GEN_NEUT => &[B, O, L, SOFT, SH, O, E],
                _ => &[B, O, L, SOFT, SH, O, YJ],
            };
        }
        return match gen {
            GEN_FEM => &[M, A, L, A, YA],
            GEN_NEUT => &[M, A, L, O, E],
            _ => &[M, A, L, Y, YJ],
        };
    }
    // Old / New
    if role == 1 {
        return match gen {
            GEN_FEM => &[S, T, A, R, A, YA],
            GEN_NEUT => &[S, T, A, R, O, E],
            _ => &[S, T, A, R, Y, YJ],
        };
    }
    match gen {
        GEN_FEM => &[N, O, V, A, YA],
        GEN_NEUT => &[N, O, V, O, E],
        _ => &[N, O, V, Y, YJ],
    }
}

// ---------------------------------------------------------------- public entry points

pub fn town_name(seed: &Seed, tx: i32, ty: i32) -> TownName {
    let p = town_profile(seed, tx, ty);
    if !p.ok {
        return TownName::empty();
    }
    let h = town_hash(seed.sh, tx, ty, 0x6E616D65);
    let mut name = TownName::empty();
    name.flags = p.flags;
    name.class = p.class;

    // 1. Paired neighbor towns share a noun from their canonical anchor.
    if (p.flags & FEAT_PAIRED) != 0 {
        let ah = town_hash(seed.sh, p.pair_anchor_x, p.pair_anchor_y, 0x62617365);
        let noun = pick_pair_noun(ah, p.flags);
        let adj = pair_adjective(p.pair_kind, p.pair_role, noun.gen);
        name.append(adj);
        name.push(CYR_SP);
        name.append(&noun.bytes[..noun.len]);
        name.source = SRC_SEMANTIC;
        return name;
    }

    // 2. Power station or industrial plant on a full town.
    if (p.flags & FEAT_POWER) != 0 {
        let stem = pick_power(h);
        name.append(&stem.bytes[..stem.len]);
        name.source = SRC_SEMANTIC;
        return name;
    }
    if (p.flags & FEAT_INDUSTRIAL) != 0 {
        let stem = pick_industrial(h);
        name.append(&stem.bytes[..stem.len]);
        name.source = SRC_SEMANTIC;
        return name;
    }

    // 3. Salient geographic features (power/mountain/lake/swamp/desert/airfield).
    let strong_mask = FEAT_MOUNTAIN | FEAT_LAKE | FEAT_SWAMP | FEAT_DESERT | FEAT_AIRFIELD;
    let strong = p.flags & strong_mask;
    if strong != 0 {
        // Choose one strong feature deterministically (about 80% semantic, 20% NN for natural variety on villages).
        let use_nn = p.class < TOWN && ((h >> 24) % 100) < 20;
        if !use_nn {
            let mut choices = [0u32; 5];
            let mut nc = 0usize;
            if (strong & FEAT_MOUNTAIN) != 0 { choices[nc] = FEAT_MOUNTAIN; nc += 1; }
            if (strong & FEAT_LAKE) != 0 { choices[nc] = FEAT_LAKE; nc += 1; }
            if (strong & FEAT_SWAMP) != 0 { choices[nc] = FEAT_SWAMP; nc += 1; }
            if (strong & FEAT_DESERT) != 0 { choices[nc] = FEAT_DESERT; nc += 1; }
            if (strong & FEAT_AIRFIELD) != 0 { choices[nc] = FEAT_AIRFIELD; nc += 1; }
            let picked = choices[((h >> 12) as usize) % nc];
            let stem = if picked == FEAT_MOUNTAIN {
                pick_mountain(h, p.class)
            } else if picked == FEAT_LAKE {
                pick_lake(h, p.class)
            } else if picked == FEAT_SWAMP {
                pick_swamp(h, p.class)
            } else if picked == FEAT_DESERT {
                pick_desert(h, p.class)
            } else {
                pick_airfield(h, p.class)
            };
            name.append(&stem.bytes[..stem.len]);
            name.source = SRC_SEMANTIC;
            return name;
        }
    }

    // 4. Forest settlements: ~65% semantic forest name, ~35% neural Slavic name.
    if (p.flags & FEAT_FOREST) != 0 && ((h >> 20) % 100) < 65 {
        let stem = pick_forest(h, p.class);
        name.append(&stem.bytes[..stem.len]);
        name.source = SRC_SEMANTIC;
        return name;
    }

    // 5. Ordinary rural/plains settlement: generate with the fixed-point neural network!
    let flavor = ((town_hash(seed.sh, tx, ty, 0x666C6176) >> 4) & 1) as u8;
    let mut nn = nn_town_name(h, p.class, flavor);
    nn.flags = p.flags;
    nn
}

pub fn town_name_at(seed: &Seed, tx: i32, ty: i32) -> Option<TownName> {
    if !town_at(seed, tx, ty).ok {
        return None;
    }
    Some(town_name(seed, tx, ty))
}
