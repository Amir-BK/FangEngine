// body - the clay figure: a few connected "lofts" (rows of eight- or twelve-sided rings) laid on the skeleton's joints: the trunk,
// each arm with its hand, each leg, each foot, the neck, the head, two eyes and a hair cap. Every ring follows one bone, and the
// skin between two rings on different bones stretches across the joint; the result is a flat-shaded fang SkinMesh with one
// colour per triangle.
//
// This is a port of the survivor body of ZombieGame (a private game by the same author; public/body-shapes.js and
// public/body-mesh.js): the same rings, sizes and winding rules, but laid on the Quaternius skeleton instead of the Mixamo
// one. Left out: the other body shapes and size groups, garments, hair styles other than the short cap, beards, chest lobes,
// slots and cloth. Sizes below are centimetres on a 180 cm figure and are scaled to the skeleton by `k` (hips-to-head
// distance over 60.3). The skeleton's bind space: Y up, the figure faces +Z, its left side is +X, feet at y = 0.

use fang::anim::Skeleton;
use fang::color::Color;
use fang::math::{cos, sin, Vec3, PI};
use fang::skin::SkinMesh;

use crate::people;
use crate::rigdata::BONE_NAMES;

const HIPS_TO_HEAD: f32 = 60.3;
const UP: Vec3 = Vec3 { x: 0.0, y: 1.0, z: 0.0 };
const FWD: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 1.0 };

// The colours of the paint regions (ZombieGame's actor-mesh.js bodyColors for a player in the team colour #8af0c3).
#[derive(Clone, Copy)]
pub struct Look {
    pub skin: Color,
    pub top: Color,
    pub bottom: Color,
    pub shoes: Color,
    pub dark: Color,
    pub hair: Color,
    pub torn: bool, // ragged clothes: a bare belly and short sleeves
    pub bare_arms: bool,    // an undershirt: the arms and the shoulders are skin
    pub shorts: bool,       // trousers only to the knee
    pub vest: Option<Color>, // worn over the top
}

impl Look {
    pub fn survivor() -> Look {
        let top = Color::rgb(0x8a, 0xf0, 0xc3);
        Look {
            skin: top.mix(Color::rgb(0xf6, 0xe2, 0xcf), 0.75),
            top: top,
            bottom: Color::rgb(0x2d, 0x3c, 0x46),
            shoes: Color::rgb(0x22, 0x28, 0x2c),
            dark: Color::rgb(0x2d, 0x3c, 0x46).scaled(0.55),
            hair: Color::rgb(0x4a, 0x35, 0x26),
            torn: false,
            bare_arms: false,
            shorts: false,
            vest: None,
        }
    }

    // The undead of the onslaught mode: grey-green skin, drab clothes in tatters. Drawn with a per-zombie tint on top.
    pub fn zombie() -> Look {
        Look {
            skin: Color::rgb(0x9a, 0xb4, 0x86),
            top: Color::rgb(0x7a, 0x6c, 0x5a),
            bottom: Color::rgb(0x4c, 0x4e, 0x58),
            shoes: Color::rgb(0x2a, 0x26, 0x22),
            dark: Color::rgb(0x18, 0x10, 0x0e),
            hair: Color::rgb(0x36, 0x32, 0x2a),
            torn: true,
            bare_arms: false,
            shorts: false,
            vest: None,
        }
    }

    pub fn from_outfit(outfit: &people::Outfit) -> Look {
        let p = outfit.palette();
        let top = Color::rgb(p[people::R_TOP as usize][0], p[people::R_TOP as usize][1], p[people::R_TOP as usize][2]);
        let bottom = Color::rgb(p[people::R_THIGH as usize][0], p[people::R_THIGH as usize][1], p[people::R_THIGH as usize][2]);
        Look {
            skin: Color::rgb(p[people::R_SKIN as usize][0], p[people::R_SKIN as usize][1], p[people::R_SKIN as usize][2]),
            top: top,
            bottom: bottom,
            shoes: Color::rgb(p[people::R_BOOT as usize][0], p[people::R_BOOT as usize][1], p[people::R_BOOT as usize][2]),
            dark: bottom.scaled(0.55),
            hair: Color::rgb(p[people::R_HAIR as usize][0], p[people::R_HAIR as usize][1], p[people::R_HAIR as usize][2]),
            torn: false,
            bare_arms: outfit.top == people::TOP_NONE,
            shorts: outfit.pants == people::PANTS_NONE,
            vest: if outfit.vest == people::VEST_ON { Some(Color::rgb(p[people::R_VEST as usize][0], p[people::R_VEST as usize][1], p[people::R_VEST as usize][2])) } else { None },
        }
    }
}

// One ring of a loft: centred on c, w wide and d deep across the loft's axis, with `chamfer` of its corners cut.
struct Ring {
    c: Vec3,
    w: f32,
    d: f32,
    chamfer: f32,
    bone: usize,
}

struct Body<'a> {
    skel: &'a Skeleton,
    mesh: SkinMesh,
    k: f32,
    // joint positions in bind space, by role
    hips: Vec3,
    look: Look,
    min_y: f32,
    max_y: f32,
    low: bool, // the low-detail variant: four- and eight-sided rings, every other ring, no eyes, thumbs or back hair
}

fn unit(v: Vec3) -> Vec3 {
    v.normalized()
}

// The corners of one ring as (side, depth) offsets: a rectangle with cut corners (8), or with each corner rounded in two
// steps (12). Appended to `out`.
fn ring_points(hw: f32, hd: f32, c: f32, sides: usize, out: &mut Vec<(f32, f32)>) {
    if sides == 4 {
        out.push((hw, hd));
        out.push((hw, -hd));
        out.push((-hw, -hd));
        out.push((-hw, hd));
        return;
    }
    if sides != 12 {
        out.push((hw - c, hd));
        out.push((hw, hd - c));
        out.push((hw, -hd + c));
        out.push((hw - c, -hd));
        out.push((-hw + c, -hd));
        out.push((-hw, -hd + c));
        out.push((-hw, hd - c));
        out.push((-hw + c, hd));
        return;
    }
    let corners = [(hw - c, hd - c, 0.0f32), (-hw + c, hd - c, 90.0), (-hw + c, -hd + c, 180.0), (hw - c, -hd + c, 270.0)];
    for ci in 0..4 {
        let (cx, cz, a0) = corners[ci];
        for j in 0..3 {
            let a = (a0 + 45.0 * (j as f32)) * PI / 180.0;
            out.push((cx + c * cos(a), cz + c * sin(a)));
        }
    }
}

impl<'a> Body<'a> {
    fn joint(&self, name: &str) -> Vec3 {
        for i in 0..BONE_NAMES.len() {
            if BONE_NAMES[i] == name {
                let m = &self.skel.bind_world[i].m;
                return Vec3::new(m[12], m[13], m[14]);
            }
        }
        Vec3::ZERO
    }

    fn bone(&self, name: &str) -> usize {
        for i in 0..BONE_NAMES.len() {
            if BONE_NAMES[i] == name {
                return i;
            }
        }
        0
    }

    fn up(&self, n: f32) -> Vec3 {
        UP * (n * self.k)
    }
    fn fwd(&self, n: f32) -> Vec3 {
        FWD * (n * self.k)
    }
    fn side(&self, n: f32) -> Vec3 {
        Vec3::new(n * self.k, 0.0, 0.0)
    }

    // A ring with its size given in centimetres.
    fn ring(&self, at: Vec3, w: f32, d: f32, bone: usize, chamfer: f32) -> Ring {
        Ring { c: at, w: w * self.k, d: d * self.k, chamfer: chamfer, bone: bone }
    }

    // A point `t` of the way from joint a to joint b.
    fn along(&self, a: &str, b: &str, t: f32) -> Vec3 {
        let pa = self.joint(a);
        pa + (self.joint(b) - pa) * t
    }

    // Adds one loft: rings joined by flat faces, closed at the ends `caps` names. `regions` gives the colour of each segment
    // (one colour = all of them); a cap takes the colour of the segment next to it. `depth_ref` is the direction the rings'
    // depth runs along (default: forward, or up for a loft that runs forward).
    fn loft(&mut self, rings: &[Ring], sides: usize, caps: [bool; 2], regions: &[Color], depth_ref: Option<Vec3>) {
        if !self.low {
            self.loft_rings(rings, sides, caps, regions, depth_ref);
            return;
        }
        // low detail: half the sides, and every other ring of a long loft (the last one always stays)
        let nr = rings.len();
        let mut keep: Vec<usize> = Vec::new();
        if nr >= 5 {
            let mut i = 0;
            while i < nr {
                keep.push(i);
                i += 2;
            }
            if keep[keep.len() - 1] != nr - 1 {
                keep.push(nr - 1);
            }
        } else {
            for i in 0..nr {
                keep.push(i);
            }
        }
        let mut rs: Vec<Ring> = Vec::new();
        for k in 0..keep.len() {
            let r = &rings[keep[k]];
            rs.push(Ring { c: r.c, w: r.w, d: r.d, chamfer: r.chamfer, bone: r.bone });
        }
        let mut cols: Vec<Color> = Vec::new();
        if regions.len() == 1 {
            cols.push(regions[0]);
        } else {
            for k in 0..(keep.len() - 1) {
                cols.push(regions[keep[k]]);
            }
        }
        self.loft_rings(&rs, if sides == 12 { 8 } else { 4 }, caps, &cols, depth_ref);
    }

    fn loft_rings(&mut self, rings: &[Ring], sides: usize, caps: [bool; 2], regions: &[Color], depth_ref: Option<Vec3>) {
        let nr = rings.len();
        if nr < 2 {
            return;
        }
        let first = rings[0].c;
        let last = rings[nr - 1].c;
        let span = last - first;
        let len2 = if span.length_sq() > 0.0 { span.length_sq() } else { 1.0 };
        let u = unit(span);
        let rf = match depth_ref {
            Some(r) => r,
            None => {
                if u.dot(FWD).abs() > 0.9 {
                    UP
                } else {
                    FWD
                }
            }
        };
        let depth = unit(rf - u * rf.dot(u));
        let side = u.cross(depth);
        // vertices, ring by ring
        let mut pts: Vec<(f32, f32)> = Vec::new();
        let mut ids: Vec<u32> = Vec::new(); // nr * sides
        let floor = 0.01 * self.k;
        for ri in 0..nr {
            let r = &rings[ri];
            let hw = (r.w * 0.5).max(floor);
            let hd = (r.d * 0.5).max(floor);
            let c = r.chamfer.max(0.02) * hw.min(hd);
            pts.clear();
            ring_points(hw, hd, c, sides, &mut pts);
            for i in 0..sides {
                let p = r.c + side * pts[i].0 + depth * pts[i].1;
                if p.y < self.min_y {
                    self.min_y = p.y;
                }
                if p.y > self.max_y {
                    self.max_y = p.y;
                }
                let id = self.mesh.add_vertex(self.skel, r.bone, p);
                ids.push(id);
            }
        }
        let segs = nr - 1;
        // triangles, each wound so that it faces away from the loft's centre line
        for s in 0..segs {
            let col = if regions.len() == 1 { regions[0] } else { regions[s] };
            for i in 0..sides {
                let j = (i + 1) % sides;
                let a0 = ids[s * sides + i];
                let b0 = ids[(s + 1) * sides + i];
                let b1 = ids[(s + 1) * sides + j];
                let a1 = ids[s * sides + j];
                self.out_tri(a0, b0, b1, col, first, span, len2, 0.0);
                self.out_tri(a0, b1, a1, col, first, span, len2, 0.0);
            }
        }
        for e in 0..2 {
            if !caps[e] {
                continue;
            }
            let (ring, seg, end) = if e == 0 { (0usize, 0usize, -1.0f32) } else { (nr - 1, segs - 1, 1.0f32) };
            let col = if regions.len() == 1 { regions[0] } else { regions[seg] };
            for i in 1..(sides - 1) {
                self.out_tri(ids[ring * sides], ids[ring * sides + i], ids[ring * sides + i + 1], col, first, span, len2, end);
            }
        }
    }

    // Emits a triangle, swapping two corners if its normal points towards the loft's centre line (`end` != 0: a cap, which
    // must face along the loft's axis towards that end).
    fn out_tri(&mut self, a: u32, b: u32, c: u32, col: Color, first: Vec3, span: Vec3, len2: f32, end: f32) {
        // positions in bind space: recover them from the bone-local ones through the bone's rest matrix
        let pa = self.bind_pos(a);
        let pb = self.bind_pos(b);
        let pc = self.bind_pos(c);
        let n = (pb - pa).cross(pc - pa);
        let out = if end != 0.0 {
            span * end
        } else {
            let mid = (pa + pb + pc) * (1.0 / 3.0);
            let t = (mid - first).dot(span) / len2;
            mid - (first + span * t)
        };
        if n.dot(out) < 0.0 {
            self.mesh.add_tri(a, c, b, col);
        } else {
            self.mesh.add_tri(a, b, c, col);
        }
    }

    fn bind_pos(&self, id: u32) -> Vec3 {
        let i = id as usize;
        self.skel.bind_world[self.mesh.bones[i] as usize].transform_point(self.mesh.positions[i])
    }

    // A single-bone block (eyes, hair): a to b, w by d at a, with bevelled ends. `taper` scales its size towards b.
    fn block(&mut self, bone: usize, col: Color, a: Vec3, b: Vec3, w: f32, d: f32, taper: f32, chamfer: f32, bevel: f32) {
        let l = (b - a).length() / self.k;
        let e = bevel.min(l * 0.3).min(w * 0.3).min(d * 0.3);
        let ts = [0.0, e / l, 1.0 - e / l, 1.0];
        let insets = [e, 0.0, 0.0, e];
        let mut rings: Vec<Ring> = Vec::new();
        for i in 0..4 {
            let t = ts[i];
            let f = 1.0 + (taper - 1.0) * t;
            let rw = (w * f - insets[i] * 2.0).max(0.2);
            let rd = (d * f - insets[i] * 2.0).max(0.2);
            rings.push(self.ring(a + (b - a) * t, rw, rd, bone, chamfer));
        }
        self.loft(&rings, 8, [true, true], &[col], None);
    }
}

// Builds the figure on `skel`'s rest pose. Returns the mesh and the figure's height (model units, feet to crown).
pub fn build(skel: &Skeleton, look: &Look) -> (SkinMesh, f32) {
    build_detail(skel, look, false)
}

// Builds the clay figure using a customized Outfit, including a simple backpack block when equipped.
pub fn build_with_outfit(skel: &Skeleton, outfit: &people::Outfit) -> (SkinMesh, f32) {
    let o = outfit.clamped();
    let look = Look::from_outfit(&o);
    let (mut mesh, height) = build_detail(skel, &look, false);
    if o.pack != people::PACK_NONE {
        let p = o.palette();
        let main = Color::rgb(p[people::R_PACK_MAIN as usize][0], p[people::R_PACK_MAIN as usize][1], p[people::R_PACK_MAIN as usize][2]);
        let mut b = Body { skel: skel, mesh: mesh, k: 1.0, hips: Vec3::ZERO, look: look, min_y: 1.0e9, max_y: -1.0e9, low: false };
        b.hips = b.joint("Hips");
        let head = b.joint("Head");
        b.k = (head - b.hips).length() / HIPS_TO_HEAD;
        let spine1 = b.joint("Spine1");
        let spine2 = b.joint("Spine2");
        let bone_s2 = b.bone("Spine2");
        let leg_z = (b.joint("LeftUpLeg").z + b.joint("RightUpLeg").z) * 0.5;
        let a = Vec3::new(0.0, spine1.y - 4.0 * b.k, leg_z - 22.0 * b.k);
        let c = Vec3::new(0.0, spine2.y + 8.0 * b.k, leg_z - 22.0 * b.k);
        let (w, d) = if o.pack == people::PACK_HIKING { (31.0, 18.0) } else { (27.0, 13.0) };
        b.block(bone_s2, main, a, c, w, d, 0.94, 0.25, 2.0);
        mesh = b.mesh;
    }
    (mesh, height)
}

// The same figure with `low` true: the low-detail variant for crowds seen from afar (about a quarter of the triangles).
pub fn build_detail(skel: &Skeleton, look: &Look, low: bool) -> (SkinMesh, f32) {
    let mut b = Body { skel: skel, mesh: SkinMesh::new(), k: 1.0, hips: Vec3::ZERO, look: *look, min_y: 1.0e9, max_y: -1.0e9, low: low };
    b.hips = b.joint("Hips");
    let head = b.joint("Head");
    let k = (head - b.hips).length() / HIPS_TO_HEAD;
    b.k = k;
    let lk = b.look;
    let hips = b.hips;
    let spine = b.joint("Spine");
    let spine1 = b.joint("Spine1");
    let spine2 = b.joint("Spine2");
    let neck = b.joint("Neck");
    let bone_hips = b.bone("Hips");
    let bone_spine = b.bone("Spine");
    let bone_spine1 = b.bone("Spine1");
    let bone_spine2 = b.bone("Spine2");
    let bone_neck = b.bone("Neck");
    let bone_head = b.bone("Head");

    // Trunk: one surface from the crotch to the collar, trousers up to the belt (segments 0-1), shirt above. Each row is a
    // ring: its height above a joint (cm), half width, and the front and back extents (cm, from the leg line: the legs'
    // z is the reference the rows were measured against).
    let leg_z = (b.joint("LeftUpLeg").z + b.joint("RightUpLeg").z) * 0.5;
    // (joint, dy, half width, front, back, bone)
    let rows: [(Vec3, f32, f32, f32, f32, usize); 11] = [
        (hips, -12.3, 9.5, 7.0, -8.0, bone_hips),
        (hips, -7.3, 16.5, 10.5, -12.5, bone_hips),
        (hips, 1.7, 15.6, 10.0, -11.0, bone_hips),
        (hips, 4.7, 16.0, 10.2, -11.4, bone_hips),
        (spine, 2.8, 13.4, 8.4, -11.4, bone_spine),
        (spine1, 2.6, 15.6, 8.6, -13.6, bone_spine1),
        (spine2, -0.7, 18.4, 9.4, -15.2, bone_spine2),
        (spine2, 7.3, 20.4, 8.9, -15.4, bone_spine2),
        (neck, -2.8, 17.0, 7.6, -14.4, bone_spine2),
        (neck, 0.45, 10.6, 5.2, -11.6, bone_spine2),
        (neck, 2.85, 6.6, 3.2, -9.6, bone_spine2),
    ];
    let mut trunk: Vec<Ring> = Vec::new();
    for i in 0..11 {
        let (j, dy, hw, zf, zb, bone) = rows[i];
        let at = Vec3::new(j.x, j.y + dy * k, leg_z + (zf + zb) * 0.5 * k);
        trunk.push(b.ring(at, 2.0 * hw, zf - zb, bone, 0.38));
    }
    let mut tr = [lk.bottom, lk.bottom, lk.top, lk.top, lk.top, lk.top, lk.top, lk.top, lk.top, lk.top];
    if lk.torn {
        tr[3] = lk.skin;
    }
    if lk.bare_arms {
        // the shoulders above the undershirt
        tr[7] = lk.skin;
        tr[8] = lk.skin;
        tr[9] = lk.skin;
    }
    b.loft(&trunk, 8, [true, true], &tr, None);
    // A vest: a shell round the trunk from the belt to the shoulders, ring for ring on the same bones, so nothing comes through it.
    if let Some(col) = lk.vest {
        let mut shell: Vec<Ring> = Vec::new();
        for i in 3..9 {
            let (j, dy, hw, zf, zb, bone) = rows[i];
            let at = Vec3::new(j.x, j.y + dy * k, leg_z + (zf + zb) * 0.5 * k);
            shell.push(b.ring(at, 2.0 * hw + 2.2, zf - zb + 2.2, bone, 0.38));
        }
        b.loft(&shell, 8, [true, true], &[col], None);
    }

    // Neck: runs into the chest and the head, so no end caps.
    let neck_rings = [
        b.ring(neck + b.up(-1.0), 10.5, 11.0, bone_spine2, 0.34),
        b.ring(b.along("Neck", "Head", 0.5), 9.8, 10.2, bone_neck, 0.34),
        b.ring(head + b.up(2.0), 9.6, 10.0, bone_head, 0.34),
    ];
    b.loft(&neck_rings, 8, [false, false], &[lk.skin], None);

    // Head: narrow chin, wide cheeks, a flat crown (twelve-sided rings, so it is round), and two big eyes.
    let skull = head + b.fwd(1.5);
    let face = [(-1.5f32, 12.0f32, 13.5f32), (2.5, 17.5, 19.5), (10.0, 21.5, 22.5), (17.5, 22.0, 23.0), (23.0, 18.5, 19.5), (25.0, 11.0, 12.0)];
    let mut head_rings: Vec<Ring> = Vec::new();
    for i in 0..6 {
        head_rings.push(b.ring(skull + b.up(face[i].0), face[i].1, face[i].2, bone_head, 0.4));
    }
    b.loft(&head_rings, 12, [true, true], &[lk.skin], None);
    for si in 0..2 {
        if low {
            break;
        }
        let s = if si == 0 { 1.0f32 } else { -1.0 };
        let e0 = skull + b.up(11.0) + b.fwd(9.6) + b.side(5.0 * s);
        let e1 = skull + b.up(11.0) + b.fwd(12.0) + b.side(5.0 * s);
        let eye = [b.ring(e0, 4.2, 4.6, bone_head, 0.3), b.ring(e1, 3.6, 4.0, bone_head, 0.3)];
        b.loft(&eye, 8, [false, true], &[lk.dark], None);
    }
    // Hair: a cap over the crown and a strip down the back of the head (the game's "short" style).
    let top = |h: f32| skull + UP * (h * k);
    let hc0 = top(17.5) + b.fwd(-0.6);
    let hc1 = top(26.0) + b.fwd(-0.6);
    b.block(bone_head, lk.hair, hc0, hc1, 24.2, 25.0, 0.86, 0.3, 2.0);
    if !low {
        let hb0 = top(9.0) + b.fwd(-11.2);
        let hb1 = top(19.0) + b.fwd(-11.6);
        b.block(bone_head, lk.hair, hb0, hb1, 21.0, 4.5, 1.0, 0.3, 1.2);
    }

    for si in 0..2 {
        let a_name = if si == 0 { "LeftArm" } else { "RightArm" };
        let f_name = if si == 0 { "LeftForeArm" } else { "RightForeArm" };
        let h_name = if si == 0 { "LeftHand" } else { "RightHand" };
        let bone_a = b.bone(a_name);
        let bone_f = b.bone(f_name);
        let bone_h = b.bone(h_name);
        let sh = b.joint(a_name);
        let el = b.joint(f_name);
        let wr = b.joint(h_name);
        let upper = unit(el - sh);
        let lower = unit(wr - el);
        let u_at = |t: f32| sh + (el - sh) * t;
        let f_at = |t: f32| el + (wr - el) * t;
        let h_at = |nn: f32| wr + lower * (nn * k);
        // Arm and hand: one shape from inside the shoulder to the fingertips. The shirt sleeve covers the first four
        // segments (down to the elbow).
        let arm = [
            b.ring(sh + upper * (-6.0 * k), 0.4, 0.4, bone_a, 0.28),
            b.ring(sh + upper * (-2.0 * k), 12.4, 14.8, bone_a, 0.28),
            b.ring(u_at(0.28), 13.0, 14.6, bone_a, 0.28),
            b.ring(u_at(0.62), 12.0, 13.0, bone_a, 0.28),
            b.ring(u_at(1.0), 10.8, 11.6, bone_a, 0.28),
            b.ring(f_at(0.2), 11.8, 12.4, bone_f, 0.28),
            b.ring(f_at(0.85), 8.8, 9.4, bone_f, 0.28),
            b.ring(f_at(1.0), 8.2, 9.2, bone_f, 0.28),
            b.ring(h_at(3.5), 8.2, 11.0, bone_h, 0.28),
            b.ring(h_at(10.0), 7.6, 10.8, bone_h, 0.28),
            b.ring(h_at(12.5), 5.0, 8.0, bone_h, 0.28),
        ];
        let mut ar = [lk.top, lk.top, lk.top, lk.top, lk.skin, lk.skin, lk.skin, lk.skin, lk.skin, lk.skin];
        if lk.torn {
            ar[2] = lk.skin;
            ar[3] = lk.skin;
        }
        if lk.bare_arms {
            ar = [lk.skin; 10];
        }
        b.loft(&arm, 8, [false, true], &ar, None);
        // Thumb: a short wedge forward and down from the palm.
        let thumb = [
            b.ring(h_at(2.7) + Vec3::new(0.0, -0.8 * k, 4.6 * k), 5.4, 5.0, bone_h, 0.35),
            b.ring(h_at(10.7) + Vec3::new(0.0, -1.4 * k, 6.6 * k), 4.2, 4.0, bone_h, 0.35),
        ];
        if !low {
            b.loft(&thumb, 8, [false, true], &[lk.skin], None);
        }

        // Leg: one shape from inside the hip to the ankle.
        let l1 = if si == 0 { "LeftUpLeg" } else { "RightUpLeg" };
        let l2 = if si == 0 { "LeftLeg" } else { "RightLeg" };
        let l3 = if si == 0 { "LeftFoot" } else { "RightFoot" };
        let l4 = if si == 0 { "LeftToeBase" } else { "RightToeBase" };
        let bone_l1 = b.bone(l1);
        let bone_l2 = b.bone(l2);
        let bone_l3 = b.bone(l3);
        let bone_l4 = b.bone(l4);
        let hip = b.joint(l1);
        let ankle = b.joint(l3);
        let toe = b.joint(l4);
        let th = |t: f32| b.along(l1, l2, t);
        let shn = |t: f32| b.along(l2, l3, t);
        let leg = [
            b.ring(hip + b.up(5.0), 12.0, 13.0, bone_l1, 0.28),
            b.ring(th(0.04), 17.5, 18.5, bone_l1, 0.28),
            b.ring(th(0.5), 15.5, 16.5, bone_l1, 0.28),
            b.ring(th(1.0), 12.4, 13.2, bone_l1, 0.28),
            b.ring(shn(0.22), 13.0, 14.2, bone_l2, 0.28),
            b.ring(shn(0.85), 9.6, 10.2, bone_l2, 0.28),
            b.ring(shn(1.0) + b.up(-3.0), 8.6, 9.2, bone_l2, 0.28),
        ];
        let mut lc = [lk.bottom; 6];
        if lk.shorts {
            lc[3] = lk.skin;
            lc[4] = lk.skin;
            lc[5] = lk.skin;
        }
        b.loft(&leg, 8, [false, true], &lc, None);
        // Foot: heel to toe tip, bending at the toe joint (w is the width, d the height).
        let shoe = |x: f32, y: f32, z: f32, w: f32, d: f32, bone: usize| -> Ring { Ring { c: Vec3::new(x, y * k, z), w: w * k, d: d * k, chamfer: 0.22, bone: bone } };
        let foot = [
            shoe(ankle.x, 3.4, ankle.z - 8.0 * k, 8.5, 6.5, bone_l3),
            shoe(ankle.x, 4.7, ankle.z - 6.0 * k, 10.5, 9.4, bone_l3),
            shoe(toe.x, 4.1, toe.z - 0.5 * k, 11.0, 8.2, bone_l3),
            shoe(toe.x, 3.2, toe.z + 6.0 * k, 10.6, 6.4, bone_l4),
            shoe(toe.x, 1.8, toe.z + 14.0 * k, 7.4, 3.6, bone_l4),
        ];
        b.loft(&foot, 8, [true, true], &[lk.shoes], Some(UP));
    }
    let height = b.max_y - b.min_y.min(0.0);
    (b.mesh, height)
}
