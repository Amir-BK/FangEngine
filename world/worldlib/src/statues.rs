// Static casts from the same planar parts as the survivors. Pose the two
// influences of each point just once, when the chunk is built. The numbers in
// the pose are in the artists' rest frame (cm, +Y up, +Z forward, tools/planar).
use fang::batch::Batch;
use fang::color::Color;
use fang::math::{cos, sin, Vec3};

use crate::planardata::*;
use crate::rigdata::BONE_NAMES;

pub const SWORD: u8 = 0;
pub const WORKER: u8 = 1;
pub const GUARD: u8 = 2;

// The name of a point's bone; the planar parts' own bones beyond the skeleton's go with the head.
pub(crate) fn bone_name(bone: i16) -> &'static str {
    let bi = bone as usize;
    if bi < BONE_NAMES.len() {
        BONE_NAMES[bi]
    } else if bi == 34 {
        "Spine2"
    } else {
        "Head"
    }
}

pub struct Cast {
    pub pose: u8,
    pub origin: Vec3,
    pub front: Vec3,
    pub scale: f32,
    pub base: Color,
    pub shadow: Color,
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x,y,z)
}

impl Cast {
    pub fn at(&self, p: Vec3) -> Vec3 {
        let up = v(0.0,1.0,0.0);
        self.origin + (self.front * p.z + up.cross(self.front) * p.x + up * p.y) * self.scale
    }

    // Keep the hues of the casting. Recesses, the hair, edges of garments
    // and the relief of the eyes take progressively more of the oxide.
    pub(crate) fn tint(&self, mat: u16, tone: u16) -> Color {
        let deep = match mat {
            3 => 0.32,
            4 => 0.16,
            5 | 16 => 0.68,
            6 | 7 | 15 => 0.98,
            8 | 17 | 18 => 0.46,
            11 | 13 | 20 | 29 => 0.52,
            9 | 10 | 12 | 19 | 28 => 0.26,
            _ => 0.0,
        };
        self.base.mix(self.shadow, deep).scaled(0.58 + 0.0042 * tone as f32)
    }

    fn head(&self, p: Vec3) -> Vec3 {
        let (yaw, lift, size, neck) = match self.pose {
            SWORD => (0.52, 0.14, 1.16, v(-4.0,144.0,1.0)),
            WORKER => (-0.25, 0.11, 1.08, v(-1.0,144.0,1.0)),
            _ => (0.20, 0.04, 1.1, v(0.0,144.0,2.0)),
        };
        let d = (p - v(0.0,144.6,0.5)) * size;
        let f = d.z * cos(lift) - d.y * sin(lift);
        neck + v(d.x*cos(yaw) + f*sin(yaw), d.y*cos(lift) + d.z*sin(lift), f*cos(yaw) - d.x*sin(yaw))
    }

    // Curl the four planar fingers around a vertical shaft, keeping the
    // thumb above them. The shaft's axis passes through centre.
    fn grip(p: Vec3, centre: Vec3) -> Vec3 {
        let u = p.x.abs() - 77.2;
        let h = p.z + 6.0;
        let r = 3.15 + p.y - 132.8;
        if h > 4.7 {
            return centre + v(-r, 4.5, u + 2.0);
        }
        let a = u.max(0.0) * 0.38;
        let radius = r + u.max(0.0)*0.36;
        centre + v(-radius*cos(a), h, u.min(0.0) + 0.6 + radius*sin(a))
    }

    fn arm(&self, p: Vec3, upper: bool, hand: bool, left: bool) -> Vec3 {
        let s = if left { 1.0 } else { -1.0 };
        let shoulder = self.trunk(v(17.7*s,132.8,-6.0));
        let (elbow, target) = match (self.pose,left) {
            (SWORD,false) => (v(-39.0,160.0,0.0),v(-47.0,192.0,10.0)),
            (SWORD,true) => (v(43.0,127.0,5.0),v(71.0,135.0,12.0)),
            (WORKER,false) => (v(-45.0,148.0,8.0),v(-53.0,168.0,32.0)),
            (WORKER,true) => (v(38.0,109.0,0.0),v(22.0,91.0,12.0)),
            (GUARD,false) => (v(-40.0,110.0,10.0),v(-27.0,119.0,34.0)),
            _ => (v(36.0,106.0,1.0),v(31.0,79.0,9.0)),
        };
        if hand && !left {
            return Self::grip(p,target);
        }
        let wrist = if left { target } else { target + v(-3.0,0.0,-7.5) };
        let (from,to,x,len) = if upper { (shoulder,elbow,17.7,25.3) } else { (elbow,wrist,43.0,25.1) };
        let axis = (to-from).normalized() * s;
        let vertical = v(0.0,0.0,1.0).cross(axis).normalized();
        let front = axis.cross(vertical);
        let width = if self.pose == SWORD { 1.29 } else { 1.08 };
        let y = (p.y-132.8)*width;
        let z = (p.z+6.0)*width;
        if hand && self.pose == SWORD {
            // Palm turned outward, the fingers opening a little as they reach.
            let spread = 0.84 + (p.x-77.0).max(0.0)*0.038;
            return wrist + axis*(p.x-68.1) + vertical*(z*spread) - front*(0.88*y);
        }
        from + (to-from)*((p.x.abs()-x)/len) + vertical*y + front*z
    }

    fn trunk(&self, p: Vec3) -> Vec3 {
        let t = ((p.y-84.0)/55.0).max(0.0).min(1.0);
        if self.pose == SWORD {
            v(p.x*1.18-4.0*t, p.y, p.z*1.18+3.0*t)
        } else {
            v(p.x*1.13-t, p.y, p.z+2.0*t)
        }
    }

    fn joint(&self, p: Vec3, name: &str) -> Vec3 {
        match name {
            "Head" => self.head(p),
            "Neck" => self.trunk(p)*0.5 + self.head(p)*0.5,
            "LeftArm" | "LeftForeArm" | "LeftHand" => self.arm(p,name == "LeftArm",name == "LeftHand",true),
            "RightArm" | "RightForeArm" | "RightHand" => self.arm(p,name == "RightArm",name == "RightHand",false),
            "LeftUpLeg" | "LeftLeg" | "LeftFoot" | "LeftToeBase" |
            "RightUpLeg" | "RightLeg" | "RightFoot" | "RightToeBase" => {
                let side = if p.x > 0.0 { 1.0 } else { -1.0 };
                let stride = ((86.0-p.y)/74.0).max(0.0).min(1.0);
                let amount = if self.pose == SWORD { 13.0 } else { 10.5 };
                p + v(side*amount*stride,0.0,side*14.0*stride)
            }
            _ => self.trunk(p),
        }
    }

    fn part(&self, b: &mut Batch, points: &[[i16;8]], faces: &[[u16;6]]) {
        // Stone statues never blink: skip the retractable eyelid shutter (bone 31).
        // The basin figure emerges from the rock at the waist.
        let drawn = |f: &[u16;6]| points[f[0] as usize][3] != 31 && (self.pose != GUARD || points[f[0] as usize][1] >= 7000);
        let place = |p: Vec3, bone: &str, other: &str, share: f32| {
            let mut placed = self.joint(p, bone);
            if share > 0.0 {
                let other = self.joint(p, other);
                placed = placed + (other-placed)*share;
            }
            placed
        };
        let paint = |mat: u16, tone: u16, _at: Vec3| self.tint(mat,tone);
        self.part_by(b,points,faces,&drawn,&place,&paint);
    }

    // One part of the planar figures: the faces that `drawn` keeps, every point put where `place` says (from where it is at rest, its bone,
    // its second bone and that one's share; the answer is in the artists' frame), every face in the colour `paint` gives (its material,
    // its tone and where its first corner came to lie).
    pub(crate) fn part_by(&self, b: &mut Batch, points: &[[i16;8]], faces: &[[u16;6]], drawn: &dyn Fn(&[u16;6]) -> bool,
        place: &dyn Fn(Vec3, &str, &str, f32) -> Vec3, paint: &dyn Fn(u16, u16, Vec3) -> Color) {
        // Only the points of the faces that are drawn.
        let mut ids = vec![u32::MAX; points.len()];
        for f in faces.iter().filter(|f| drawn(f)) {
            for k in 0..4 {
                ids[f[k] as usize] = 0;
            }
        }
        for (i, q) in points.iter().enumerate() {
            if ids[i] != 0 {
                continue;
            }
            let p = v(q[0] as f32,q[1] as f32,q[2] as f32)*0.01;
            let placed = place(p, bone_name(q[3]), bone_name(q[4]), q[5] as f32/255.0);
            ids[i] = b.add_vertex(self.at(placed));
        }
        for f in faces.iter().filter(|f| drawn(f)) {
            let id = |i: usize| ids[f[i] as usize];
            let col = paint(f[4],f[5],b.positions[id(0) as usize]);
            b.add_tri(id(0),id(1),id(2),col);
            if f[3] != f[0] {
                b.add_tri(id(0),id(2),id(3),col);
            }
        }
    }

    pub fn draw(&self, b: &mut Batch) {
        if self.pose == SWORD {
            self.part(b,&WOMAN_POINTS,&WOMAN_FACES);
            self.part(b,&WOMAN_BARE_POINTS,&WOMAN_BARE_FACES);
            self.part(b,&WOMAN_HAIR_BUN_POINTS,&WOMAN_HAIR_BUN_FACES);
        } else {
            self.part(b,&MAN_POINTS,&MAN_FACES);
            self.part(b,&MAN_JACKET_POINTS,&MAN_JACKET_FACES);
            if self.pose == GUARD {
                self.part(b,&MAN_HAIR_SHORT_POINTS,&MAN_HAIR_SHORT_FACES);
            } else {
                self.part(b,&MAN_TUCKED_SHORT_POINTS,&MAN_TUCKED_SHORT_FACES);
                self.part(b,&MAN_CAP_POINTS,&MAN_CAP_FACES);
                self.part(b,&MAN_JEANS_POINTS,&MAN_JEANS_FACES);
                self.part(b,&MAN_BEARD_MOUSTACHE_POINTS,&MAN_BEARD_MOUSTACHE_FACES);
            }
        }
    }
}
