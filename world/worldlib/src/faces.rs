// faces - the heads that a player may choose (people.rs draws them): how the front of the skull is shaped and coloured, from a row of numbers
// for each. Sizes are people.rs's: centimetres on a 180 cm figure, x to the side, h above the head joint, z in front of the skull's middle.
// Face 0 is not here: it is the older head, flat pieces on a smooth skull, which the crowd has too.

pub const PLANAR: u8 = 7; // not a face but the whole planar survivor (planar.rs)
pub const FACE_COUNT: u8 = 8;
pub const FACE_NAMES: [&str; 8] = ["Classic", "Plain", "Lean", "Broad", "Soft", "Weathered", "Sharp", "Test"];

pub struct Shape {
    pub wide: f32,   // the skull's width against the older one's
    pub jaw: f32,    // half width at the corners of the jaw
    pub chin: f32,   // half width of the chin
    pub ahead: f32,  // how far the chin comes forward
    pub brow: f32,   // the ridge over the eyes
    pub socket: f32, // how deep the eyes lie
    pub cheek: f32,  // the cheekbones
    pub hollow: f32, // the cheeks under them
    pub nose: f32,   // how far it stands out, and its half width at the wings
    pub nose_w: f32,
    pub eye_w: f32, // half width and half height of an open eye, and how much higher its outer corner is
    pub eye_h: f32,
    pub slant: f32,
    pub lips: f32,    // how full
    pub mouth_w: f32, // half width
    pub brow_h: f32,  // how thick the brows are, and how much higher their outer end is
    pub brow_up: f32,
    pub stubble: f32, // 0 none, 1 a beard
    pub lines: f32,   // of age
    pub whites: bool, // false: only the shadow of the eyes
}

const SHAPES: [Shape; 6] = [
    // Plain: hardly any features, no whites
    Shape { wide: 0.90, jaw: 7.0, chin: 3.6, ahead: 0.0, brow: 0.7, socket: 1.3, cheek: 0.3, hollow: 0.2, nose: 2.3, nose_w: 1.7, eye_w: 1.35, eye_h: 0.42, slant: 0.0, lips: 0.25, mouth_w: 2.0, brow_h: 0.75, brow_up: 0.0, stubble: 0.0, lines: 0.0, whites: false },
    // Lean: long and narrow, hollow cheeks, a shadow of a beard
    Shape { wide: 0.86, jaw: 6.5, chin: 3.2, ahead: 0.3, brow: 0.8, socket: 1.4, cheek: 0.7, hollow: 0.9, nose: 2.8, nose_w: 1.55, eye_w: 1.4, eye_h: 0.58, slant: 0.1, lips: 0.3, mouth_w: 2.2, brow_h: 0.8, brow_up: 0.15, stubble: 0.35, lines: 0.15, whites: true },
    // Broad: a heavy jaw and a beard
    Shape { wide: 0.93, jaw: 8.3, chin: 4.6, ahead: 0.5, brow: 1.0, socket: 1.3, cheek: 0.4, hollow: 0.1, nose: 2.6, nose_w: 2.1, eye_w: 1.4, eye_h: 0.55, slant: -0.05, lips: 0.35, mouth_w: 2.4, brow_h: 1.05, brow_up: -0.1, stubble: 1.0, lines: 0.2, whites: true },
    // Soft: a round face, larger eyes, full lips
    Shape { wide: 0.87, jaw: 6.4, chin: 2.8, ahead: -0.3, brow: 0.25, socket: 0.9, cheek: 0.6, hollow: 0.0, nose: 1.9, nose_w: 1.4, eye_w: 1.55, eye_h: 0.74, slant: 0.2, lips: 0.6, mouth_w: 2.0, brow_h: 0.5, brow_up: 0.3, stubble: 0.0, lines: 0.0, whites: true },
    // Weathered: old, lined, narrow eyes under a heavy brow
    Shape { wide: 0.89, jaw: 7.3, chin: 3.7, ahead: 0.2, brow: 1.1, socket: 1.6, cheek: 0.8, hollow: 0.7, nose: 3.1, nose_w: 1.9, eye_w: 1.35, eye_h: 0.46, slant: -0.2, lips: 0.15, mouth_w: 2.3, brow_h: 0.95, brow_up: -0.3, stubble: 0.25, lines: 1.0, whites: true },
    // Sharp: high cheekbones, a narrow chin, slanted eyes
    Shape { wide: 0.86, jaw: 6.0, chin: 2.4, ahead: 0.1, brow: 0.4, socket: 1.1, cheek: 1.0, hollow: 0.5, nose: 2.2, nose_w: 1.35, eye_w: 1.55, eye_h: 0.62, slant: 0.4, lips: 0.45, mouth_w: 2.0, brow_h: 0.55, brow_up: 0.5, stubble: 0.0, lines: 0.0, whites: true },
];

pub fn shape(face: u8) -> Option<&'static Shape> {
    if face == 0 || face >= PLANAR {
        return None;
    }
    Some(&SHAPES[face as usize - 1])
}

// The rows of the sculpted head, from under the chin to where the older skull goes on as it was (narrower).
pub const HEIGHTS: [f32; 23] = [-2.0, -1.2, 0.0, 1.2, 2.3, 3.1, 3.9, 4.8, 5.6, 6.4, 7.4, 8.6, 9.8, 10.6, 11.4, 12.2, 13.2, 14.2, 15.6, 17.5, 21.5, 24.0, 25.4];
// Its columns over the front, as shares of the half width there, and over the back, from the ear to the nape.
pub const FRONT: [f32; 11] = [0.0, 0.08, 0.17, 0.26, 0.36, 0.47, 0.58, 0.70, 0.82, 0.93, 1.0];
pub const BACK: [f32; 3] = [0.92, 0.7, 0.36];

fn bump(d: f32, w: f32) -> f32 {
    // 1 in the middle, 0 from w on, smooth
    let t = 1.0 - (d * d) / (w * w);
    if t <= 0.0 { 0.0 } else { t * t }
}

fn between(list: &[(f32, f32)], h: f32) -> f32 {
    if h <= list[0].0 {
        return list[0].1;
    }
    for i in 1..list.len() {
        if h <= list[i].0 {
            let t = (h - list[i - 1].0) / (list[i].0 - list[i - 1].0);
            let s = t * t * (3.0 - 2.0 * t);
            return list[i - 1].1 + (list[i].1 - list[i - 1].1) * s;
        }
    }
    list[list.len() - 1].1
}

fn round(u: f32) -> f32 {
    // the depth of the skull's ring at a share u of its half width: people.rs's superellipse
    let v = (1.0 - u * u * u.max(0.0).sqrt().sqrt() * u.max(0.0).sqrt()).max(0.0);
    let r = v.sqrt().sqrt(); // v^(1/4)
    r * r.sqrt() // v^(3/8)
}

impl Shape {
    // The skull's half width at a height; `old`: the older skull's there.
    pub fn half_width(&self, h: f32, old: f32) -> f32 {
        let top = old * self.wide;
        if h >= 12.0 {
            return top;
        }
        let at12 = 10.8 * self.wide;
        between(&[(-2.0, self.chin * 0.75), (-1.2, self.chin * 1.1), (0.0, self.chin * 1.35), (3.4, self.jaw), (8.0, at12 * 0.94), (12.0, at12)], h)
    }

    pub fn front(&self, h: f32, old: f32) -> f32 {
        if h >= 15.0 {
            return old;
        }
        between(&[(-2.0, 6.6), (-1.2, 9.0 + self.ahead), (0.0, 9.8 + self.ahead), (2.3, 9.7 + self.ahead * 0.5), (5.0, 10.2), (9.0, 10.6), (15.0, 11.45)], h)
    }

    pub fn back(&self, h: f32, old: f32) -> f32 {
        if h >= 12.0 {
            return old;
        }
        between(&[(-2.0, 4.6), (2.3, 6.4), (7.0, 9.6), (12.0, 11.4)], h)
    }

    // How far in front of the skull's middle the face is at x and h. `old`: the older skull's half width and depth at h.
    pub fn z(&self, x: f32, h: f32, old: (f32, f32)) -> f32 {
        let ax = x.abs();
        let hw = self.half_width(h, old.0);
        let u = (ax / hw).min(1.0);
        self.front(h, old.1) * round(u) + self.carved(ax, h)
    }

    // What the features add to the smooth skull.
    fn carved(&self, ax: f32, h: f32) -> f32 {
        let mut d = 0.0;
        d += self.brow * bump(h - 13.7, 1.9) * bump(ax - 3.2, 4.6);
        d -= self.socket * bump(h - 11.2, 2.6) * bump(ax - 3.7, 3.0);
        d += self.cheek * bump(h - 8.4, 3.0) * bump(ax - 5.6, 3.2);
        d -= self.hollow * bump(h - 4.4, 3.4) * bump(ax - 5.6, 2.8);
        // the nose: from between the brows down to its tip, then sharply back to the lip
        if h > 4.9 && h < 14.4 {
            let out = between(&[(4.9, 0.0), (5.6, self.nose * 0.72), (6.4, self.nose), (7.4, self.nose * 0.86), (11.4, self.nose * 0.36), (14.4, 0.0)], h);
            let half = between(&[(5.0, self.nose_w * 1.35), (6.6, self.nose_w * 1.3), (8.6, 1.35), (11.4, 1.15), (14.4, 1.6)], h);
            d += out * bump(ax, half);
        }
        // the mouth stands out a little; two lips and the line between them, and the dent over the chin
        d += 0.6 * bump(h - 3.2, 3.0) * bump(ax, 4.2);
        let lip = bump(ax, self.mouth_w + 0.6);
        d += self.lips * lip * (bump(h - 3.9, 0.9) * 0.8 + bump(h - 2.3, 1.0));
        d -= 0.35 * lip * bump(h - 3.1, 0.7);
        d -= 0.45 * bump(h - 1.2, 1.1) * bump(ax, 2.6);
        d += 0.5 * bump(h + 0.3, 1.6) * bump(ax, self.chin * 0.9);
        // a beard has some depth; age draws a fold from the nose to the corner of the mouth
        if self.stubble > 0.9 {
            d += 0.7 * self.hairy(ax, h);
        }
        d -= 0.35 * self.lines * self.fold(ax, h);
        d
    }

    fn fold(&self, ax: f32, h: f32) -> f32 {
        if h < 2.2 || h > 7.0 {
            return 0.0;
        }
        bump(ax - (3.5 - (h - 2.2) * 0.28), 0.9)
    }

    // Where the beard grows: 0 to 1.
    fn hairy(&self, ax: f32, h: f32) -> f32 {
        // the cheeks' line rises towards the ear
        let line = 3.2 + (ax - 2.4).max(0.0) * 0.85;
        let jaw = ((line - h) / 1.2).max(0.0).min(1.0);
        let lip = bump(h - 4.6, 1.0) * bump(ax, 3.2);
        let mouth = bump(h - 3.0, 1.5) * bump(ax, self.mouth_w + 0.5);
        (jaw.max(lip) - mouth * 1.4).max(0.0).min(1.0)
    }

    // The colour of the skin at a point of the face. `skin`, `lip`, `hair`: the palette's.
    pub fn tint(&self, x: f32, h: f32, skin: [u8; 3], lip: [u8; 3], hair: [u8; 3]) -> [u8; 3] {
        let ax = x.abs();
        let mut c = [skin[0] as f32, skin[1] as f32, skin[2] as f32];
        let mut toward = |to: [f32; 3], t: f32| {
            for i in 0..3 {
                c[i] += (to[i] - c[i]) * t;
            }
        };
        let s = [skin[0] as f32, skin[1] as f32, skin[2] as f32];
        let dark = [s[0] * 0.52, s[1] * 0.42, s[2] * 0.40];
        let warm = [s[0], s[1] * 0.80, s[2] * 0.78];
        toward(warm, 0.45 * bump(h - 7.6, 2.8) * bump(ax - 5.0, 3.4));
        toward(warm, 0.45 * bump(h - 6.6, 1.8) * bump(ax, 2.4));
        // the shadows that the sun does not draw: round the eyes, beside and under the nose, under the lip and the jaw
        toward(dark, (0.42 + 0.12 * self.lines) * bump(h - 11.3, 2.3) * bump(ax - 3.5, 3.1));
        toward(dark, 0.30 * bump(h - 5.3, 0.9) * bump(ax, 2.6));
        toward(dark, 0.22 * bump(h - 1.3, 1.0) * bump(ax, 2.4));
        toward(dark, 0.20 * self.hollow * bump(h - 4.6, 3.2) * bump(ax - 5.6, 2.8));
        toward(dark, 0.40 * self.lines * self.fold(ax, h));
        toward(dark, 0.30 * ((-0.6 - h) / 1.4).max(0.0).min(1.0));
        let l = [lip[0] as f32, lip[1] as f32, lip[2] as f32];
        toward(l, (0.45 + 0.6 * self.lips).min(0.9) * bump(ax, self.mouth_w + 0.5) * bump(h - 3.1, 1.6));
        if self.stubble > 0.0 {
            let f = [hair[0] as f32 * 0.8, hair[1] as f32 * 0.8, hair[2] as f32 * 0.8];
            toward(f, (self.stubble * 0.92) * self.hairy(ax, h));
        }
        [c[0].max(0.0).min(255.0) as u8, c[1].max(0.0).min(255.0) as u8, c[2].max(0.0).min(255.0) as u8]
    }
}
