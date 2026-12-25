// signal - what the radio tower transmits (docs/design/landmarks.md, "The signal"): the hum's beat, the messages and their Morse, how well
// it is received by distance and which letters get through. Pure: time in seconds and the seed in, no world. Ours, not ZombieGame's.

pub const UNIT: f64 = 0.1; // seconds of a dot: 12 words a minute
pub const HUM_CYCLE: f64 = 2.5; // the buzz and its pause
pub const HUM_BUZZ: f64 = 1.2;
pub const GAP_LEAST: f64 = 60.0; // seconds of hum before the next message,
pub const GAP_SPREAD: f64 = 30.0; // or up to so many more

pub const METRE: f64 = 33.33; // game units

const AGAIN_FROM: usize = 3; // after the last, those from here on over and over

pub const MESSAGES: [&str; 6] = [
    "ANYONE. THIS IS THE TOWER.",
    "DO NOT ANSWER THE DOOR.",
    "THEY COME TO THE HUM. SO WE KEEP IT ON.",
    "WHILE THEY STAND HERE THEY ARE NOT WITH YOU.",
    "MISHA. PAPA IS NOT AT THE DOOR.",
    "ONE MORE NIGHT AT FULL POWER AND SOMEBODY WILL HEAR US.",
];

// Which message comes when `heard` of them have been listened to.
pub fn which(heard: u32) -> usize {
    let n = heard as usize;
    if n < MESSAGES.len() {
        n
    } else {
        AGAIN_FROM + (n - AGAIN_FROM) % (MESSAGES.len() - AGAIN_FROM)
    }
}

// ITU letters, figures and the marks the messages have; "" for what is not sent.
pub fn code(c: u8) -> &'static str {
    const LETTERS: [&str; 26] = [
        ".-", "-...", "-.-.", "-..", ".", "..-.", "--.", "....", "..", ".---", "-.-", ".-..", "--",
        "-.", "---", ".--.", "--.-", ".-.", "...", "-", "..-", "...-", ".--", "-..-", "-.--", "--..",
    ];
    const FIGURES: [&str; 10] = ["-----", ".----", "..---", "...--", "....-", ".....", "-....", "--...", "---..", "----."];
    if c >= b'A' && c <= b'Z' {
        LETTERS[(c - b'A') as usize]
    } else if c >= b'0' && c <= b'9' {
        FIGURES[(c - b'0') as usize]
    } else if c == b'.' {
        ".-.-.-"
    } else if c == b',' {
        "--..--"
    } else {
        ""
    }
}

// Where the sending of `text` stands after `t` seconds: whether the key is down, how many of its characters have gone out whole,
// and how long all of it takes.
pub struct Sent {
    pub down: bool,
    pub chars: usize,
    pub length: f64,
}

pub fn sent(text: &str, t: f64) -> Sent {
    let bytes = text.as_bytes();
    let now = t / UNIT;
    let mut at = 0.0; // in dots
    let mut down = false;
    let mut chars = 0;
    for i in 0..bytes.len() {
        if bytes[i] == b' ' {
            // the gap after the letter before is 3 already
            at += 4.0;
        } else {
            let marks = code(bytes[i]).as_bytes();
            for k in 0..marks.len() {
                let long = if marks[k] == b'-' { 3.0 } else { 1.0 };
                if now >= at && now < at + long {
                    down = true;
                }
                at += long + 1.0;
            }
            if now >= at - 1.0 {
                chars = i + 1;
            }
            at += 2.0;
        }
    }
    Sent { down: down, chars: chars, length: at * UNIT }
}

// Is the buzz sounding, `t` seconds into the hum?
pub fn buzz(t: f64) -> bool {
    t - (t / HUM_CYCLE).floor() * HUM_CYCLE < HUM_BUZZ
}

fn hash(seed: u32, a: u32, b: u32) -> u32 {
    let mut h = seed ^ a.wrapping_mul(0x9e37_79b9) ^ b.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^ (h >> 16)
}

fn share(seed: u32, a: u32, b: u32) -> f64 {
    (hash(seed, a, b) >> 8) as f64 / 16777216.0
}

// Seconds of hum before transmission number `n`.
pub fn gap(seed: u32, n: u32) -> f64 {
    GAP_LEAST + GAP_SPREAD * share(seed, n, 0x6a9)
}

// How well it is received `metres` from the tower: clear to 1.5 km, half at 6 km, only a trace beyond 12 km.
pub fn reception(metres: f64) -> f64 {
    let lerp = |a: f64, b: f64, x: f64, y: f64| -> f64 { x + (y - x) * (metres - a) / (b - a) };
    if metres <= 1500.0 {
        1.0
    } else if metres <= 6000.0 {
        lerp(1500.0, 6000.0, 1.0, 0.5)
    } else if metres <= 12000.0 {
        lerp(6000.0, 12000.0, 0.5, 0.08)
    } else if metres <= 20000.0 {
        lerp(12000.0, 20000.0, 0.08, 0.03)
    } else {
        0.03
    }
}

// Does character `i` of transmission `n` get through the noise?
pub fn gets(seed: u32, n: u32, i: usize, quality: f64) -> bool {
    share(seed, n, i as u32 + 1) < quality
}

// The side of the sky towards (dx, dy) of the world: north is -y, east +x.
pub fn side(dx: f64, dy: f64) -> &'static str {
    // tan of 22.5 degrees
    const EDGE: f64 = 0.41421356;
    let (e, n) = (dx, -dy);
    let east = e.abs() > n.abs() * EDGE;
    let north = n.abs() > e.abs() * EDGE;
    if east && north {
        if n > 0.0 {
            if e > 0.0 { "NORTH EAST" } else { "NORTH WEST" }
        } else if e > 0.0 {
            "SOUTH EAST"
        } else {
            "SOUTH WEST"
        }
    } else if east {
        if e > 0.0 { "EAST" } else { "WEST" }
    } else if n > 0.0 {
        "NORTH"
    } else {
        "SOUTH"
    }
}

// The answer of whoever heard the tower: (dx, dy) from the listener to where the crate comes down, game units.
pub fn answer(dx: f64, dy: f64) -> String {
    // to the nearest hundred metres
    let far = (((dx * dx + dy * dy).sqrt() / METRE / 100.0).round() as u32) * 100;
    let mut text = "WE HEAR YOU. LOOK ".to_string();
    text.push_str(side(dx, dy));
    text.push_str(", ");
    text.push_str(&far.to_string());
    text.push_str(" M.");
    text
}
