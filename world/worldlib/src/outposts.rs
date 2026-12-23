// Compound furniture in site-local coordinates. One chunk owns each mesh.
// Neighbour chunks collect the same solids for walking, driving and flight.
use fang::batch::{Batch, MAT_CLOTH, MAT_CONCRETE, MAT_ENAMEL, MAT_PLAIN};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::outposts::{Site, BASE, LAB, MEMORIAL, NUCLEAR, PRISON, WATCH, WATER};
use crate::chunk::LIFT_N;
use crate::gfx::Pal;
use crate::obstacle::{Obstacle, KIND_BOX, KIND_POLE};
use crate::shapes::{disc, link, pt, quad_pts, tri_pts};
use crate::town::Frame;

// The nuclear station from afar, as boxes that farhouses.rs can record (heights 100, 190 or 280, sides 320 to 800): the middle, the foot,
// the half width and half depth, the height, and whether it has the turbine hall's red roof. The coolers' boxes are as wide as a
// square of the same area as the round shell.
pub const FAR_PLANT: [[f64; 7]; 18] = [
    [-845.0, -710.0, 0.0, 303.0, 303.0, 280.0, 0.0],
    [-845.0, -710.0, 280.0, 233.0, 233.0, 280.0, 0.0],
    [-845.0, -710.0, 560.0, 183.0, 183.0, 280.0, 0.0],
    [-845.0, -710.0, 840.0, 170.0, 170.0, 280.0, 0.0],
    [-845.0, -710.0, 1120.0, 178.0, 178.0, 100.0, 0.0],
    [-15.0, -710.0, 0.0, 303.0, 303.0, 280.0, 0.0],
    [-15.0, -710.0, 280.0, 233.0, 233.0, 280.0, 0.0],
    [-15.0, -710.0, 560.0, 183.0, 183.0, 280.0, 0.0],
    [-15.0, -710.0, 840.0, 170.0, 170.0, 280.0, 0.0],
    [-15.0, -710.0, 1120.0, 178.0, 178.0, 100.0, 0.0],
    [790.0, -550.0, 0.0, 295.0, 295.0, 280.0, 0.0],
    [790.0, -550.0, 280.0, 295.0, 295.0, 280.0, 0.0],
    [790.0, -550.0, 560.0, 230.0, 230.0, 100.0, 0.0],
    [790.0, -550.0, 660.0, 160.0, 160.0, 100.0, 0.0],
    [735.0, 172.0, 0.0, 361.0, 255.0, 280.0, 1.0],
    [735.0, 172.0, 280.0, 361.0, 255.0, 100.0, 1.0],
    [735.0, 682.0, 0.0, 361.0, 255.0, 280.0, 1.0],
    [735.0, 682.0, 280.0, 361.0, 255.0, 100.0, 1.0],
];
pub const PLANT_CONCRETE: u32 = 0xb9b4a7;

// A box of another landmark from afar (farhouses.rs, on an island with its own roads): its middle from the site's, its foot above the site's
// ground, its half sides, height (100, 190 or 280) and colour; and the middle of what it stands for, whose chunk draws the real thing.
#[derive(Clone, Copy)]
pub struct FarPart {
    pub x: f64,
    pub y: f64,
    pub foot: f64,
    pub hw: f64,
    pub hd: f64,
    pub h: f64,
    pub col: u32,
    pub roof: usize, // one of the palette's four
    pub ox: f64,
    pub oy: f64,
}

fn part(out: &mut Vec<FarPart>, x: f64, y: f64, foot: f64, hw: f64, hd: f64, h: f64, col: u32) {
    out.push(FarPart { x: x, y: y, foot: foot, hw: hw, hd: hd, h: h, col: col, roof: 2, ox: x, oy: y });
}

// The water tower, the laboratory's domes, the towers of a prison or a base, the prison's wall and the sword memorial. No box is narrower
// than 320 (the record's least), so what is slim reads stouter; a base's low wire wall has none.
pub fn far_parts(s: &Site, out: &mut Vec<FarPart>) {
    out.clear();
    if s.kind == WATER {
        part(out, 0.0, 0.0, 0.0, 160.0, 160.0, 280.0, 0x446578);
        part(out, 0.0, 0.0, 250.0, 160.0, 160.0, 280.0, 0x446578);
        part(out, 0.0, 0.0, 510.0, 160.0, 160.0, 280.0, 0x446578);
        for i in 0..out.len() {
            out[i].roof = 1;
        }
    } else if s.kind == LAB {
        for x in [-458.0, 458.0] {
            part(out, x, 291.0, 0.0, 160.0, 160.0, 280.0, 0xe2dece);
        }
    } else if s.kind == PRISON || s.kind == BASE {
        let r = s.half - 110.0;
        for x in [-r, r] {
            for y in [-r, r] {
                if s.kind == PRISON || y < 0.0 {
                    part(out, x, y, 0.0, 160.0, 160.0, 280.0, 0x70736a);
                }
            }
        }
        if s.kind == PRISON {
            // each length of wall (Yard::perimeter) in boxes of 800 at most
            for side in [-1.0, 1.0] {
                for run in [(side * (r + 130.0) * 0.5, r, (r - 130.0) * 0.5, 8.0), (side * (r + 38.0) * 0.5, -r, (r - 38.0) * 0.5, 8.0), (side * r, 0.0, 8.0, r)] {
                    let long = run.2.max(run.3);
                    let n = (long / 400.0).ceil().max(1.0);
                    let each = long / n;
                    for k in 0..(n as i32) {
                        let at = -long + each * (2 * k + 1) as f64;
                        let (x, y, hw, hd) = if run.2 > run.3 { (run.0 + at, run.1, each, 160.0) } else { (run.0, run.1 + at, 160.0, each) };
                        out.push(FarPart { x: x, y: y, foot: -35.0, hw: hw, hd: hd, h: 190.0, col: 0x7d7f73, roof: 2, ox: run.0, oy: run.1 });
                    }
                }
            }
        }
    } else if s.kind == MEMORIAL {
        part(out, 0.0, 0.0, 0.0, 400.0, 400.0, 190.0, 0x78483e);
        part(out, 0.0, 0.0, 170.0, 350.0, 300.0, 280.0, 0xd2ccbb);
        part(out, 0.0, 0.0, 450.0, 320.0, 240.0, 280.0, 0xd2ccbb);
        part(out, 0.0, 0.0, 730.0, 220.0, 190.0, 280.0, 0xd2ccbb);
        part(out, 0.0, 0.0, 1010.0, 160.0, 160.0, 280.0, 0xd2ccbb);
        part(out, 0.0, 0.0, 1290.0, 190.0, 160.0, 280.0, 0xd2ccbb);
        part(out, 0.0, 0.0, 1570.0, 160.0, 160.0, 280.0, 0xd2ccbb);
        // the raised arm, the outstretched one and the windblown train; the blade is too thin for a box
        part(out, -340.0, 60.0, 1500.0, 160.0, 160.0, 280.0, 0xd2ccbb);
        part(out, -460.0, 100.0, 1750.0, 160.0, 160.0, 190.0, 0xd2ccbb);
        part(out, 330.0, 60.0, 1430.0, 200.0, 160.0, 100.0, 0xd2ccbb);
        part(out, 700.0, 110.0, 1450.0, 180.0, 160.0, 100.0, 0xd2ccbb);
        part(out, -380.0, -180.0, 850.0, 220.0, 160.0, 280.0, 0xb7b2a4);
        part(out, -480.0, -200.0, 1120.0, 180.0, 160.0, 190.0, 0xb7b2a4);
        // (all of it is drawn by the plinth's chunk)
        for i in 0..out.len() {
            out[i].roof = 3;
            out[i].ox = 0.0;
            out[i].oy = 0.0;
        }
    }
}

struct Yard {
    s: Site,
    ox: f64,
    oy: f64,
    obs: Vec<Obstacle>,
}

impl Yard {
    fn owns(&self, x: f64, y: f64) -> bool {
        let a = self.s.x + x - self.ox;
        let d = self.s.y + y - self.oy;
        a >= 0.0 && d >= 0.0 && a < 1000.0 && d < 1000.0
    }

    fn at(&self, x: f64, y: f64, h: f64) -> Vec3 {
        pt(self.s.x + x - self.ox, self.s.z + h, self.s.y + y - self.oy)
    }

    fn brick(&mut self, b: &mut Batch, x: f64, y: f64, w: f64, d: f64, lo: f64, hi: f64, c: Color, solid: bool) {
        if solid && (self.s.x+x-self.ox-500.0).abs() < w+700.0 && (self.s.y+y-self.oy-500.0).abs() < d+700.0 {
            let mut o = Obstacle::new(KIND_BOX);
            o.x = self.s.x+x;
            o.y = self.s.y+y;
            o.hu = w;
            o.hv = d;
            o.z0 = self.s.z+lo;
            o.top = self.s.z+hi;
            self.obs.push(o);
        }
        if self.owns(x,y) {
            let fr = Frame { x: self.s.x-self.ox, y: self.s.y-self.oy, fx: 0.0, fy: -1.0 };
            fr.cuboid(b, x-w, x+w, -y-d, -y+d, self.s.z+lo, self.s.z+hi, c);
        }
    }

    // Revolve a profile, optionally facing inwards down the throat of a cooler.
    fn ring(&self, b: &mut Batch, x: f64, y: f64, z0: f64, r0: f64, z1: f64, r1: f64, c: Color, inward: bool) {
        if !self.owns(x,y) {
            return;
        }
        let p = |i: i32,r,h| {
            let a = (i % 24) as f32 * 0.2617994;
            self.at(x+cos(a) as f64*r, y+sin(a) as f64*r, h)
        };
        for i in 0..24 {
            let mid = if inward { p(i,(r0+r1)*1.3,(z0+z1)*0.5) } else { self.at(x,y,(z0+z1)*0.5) };
            if r1 == 0.0 {
                tri_pts(b, p(i,r0,z0), p(i+1,r0,z0), p(i,0.0,z1), self.at(x,y,z0-5.0), c);
            } else {
                quad_pts(b, p(i,r0,z0), p(i+1,r0,z0), p(i+1,r1,z1), p(i,r1,z1), mid, c);
            }
        }
    }

    fn cylinder(&mut self, x: f64, y: f64, r: f64, h: f64) {
        if (self.s.x+x-self.ox-500.0).abs().max((self.s.y+y-self.oy-500.0).abs()) < 700.0+r {
            self.obs.push(Obstacle::circle(KIND_POLE, self.s.x+x, self.s.y+y, r, self.s.z-5.0, self.s.z+h));
        }
    }

    fn perimeter(&mut self, b: &mut Batch, pal: &Pal) {
        let prison = self.s.kind == PRISON;
        let r = self.s.half-110.0;
        let wall = if prison { 145.0 } else { 64.0 };
        let grey = pal.hex(0x949587);
        let steel = pal.hex(0x414742);
        b.mat = MAT_CONCRETE;
        for side in [-1.0, 1.0] {
            // A truck-width opening on the south side, a smaller breach to the north.
            for pair in [(r,130.0), (-r,38.0)] {
                let hw = (r-pair.1)*0.5;
                self.brick(b,side*(r-hw),pair.0,hw,8.0,-5.0,wall,grey,true);
            }
            self.brick(b,side*r,0.0,8.0,r,-5.0,wall,grey,true);
            for j in -8..9 {
                let a = j as f64*r/9.0;
                self.brick(b,side*r,a,12.0,7.0,0.0,wall+25.0,steel,false);
                if a.abs() > 130.0 {
                    self.brick(b,a,side*r,7.0,12.0,0.0,wall+25.0,steel,false);
                }
            }
            for h in [wall+9.0,wall+19.0] {
                self.brick(b,side*r,0.0,1.5,r,h,h+2.0,steel,false);
                for edge in [-r,r] {
                    let span = (r-130.0)*0.5;
                    self.brick(b,side*(r-span),edge,span,1.5,h,h+2.0,steel,false);
                }
            }
            for edge in [-r,r] {
                if prison || self.s.kind == BASE && edge == -r {
                    let x = side*r;
                    self.brick(b,x,edge,49.0,49.0,-4.0,228.0,grey,true);
                    self.brick(b,x,edge,75.0,75.0,222.0,236.0,steel,false);
                    self.brick(b,x,edge,58.0,58.0,236.0,292.0,pal.hex(0x243942),false);
                    self.brick(b,x,edge,72.0,72.0,292.0,303.0,steel,false);
                    for a in [-54.0,54.0] {
                        for d in [-54.0,54.0] {
                            self.brick(b,x+a,edge+d,6.0,6.0,235.0,294.0,grey,false);
                        }
                    }
                }
            }
            // Gateposts with faded red and white recognition stripes.
            self.brick(b,side*136.0,r,14.0,15.0,-2.0,112.0,pal.hex(0xe5ddc6),true);
            for k in 0..3 {
                let h = k as f64*33.0;
                self.brick(b,side*136.0,r,15.0,16.0,h,h+16.0,pal.hex(0xb44336),false);
            }
        }
    }

    fn plant(&mut self, b: &mut Batch, pal: &Pal) {
        let concrete = pal.hex(PLANT_CONCRETE);
        let blue = pal.hex(0x466674);
        let red = pal.hex(0x9c4939);
        b.mat = MAT_CONCRETE;
        for x in [-845.0,-15.0] {
            let y = -710.0;
            self.cylinder(x,y,364.0,1270.0);
            // Hyperbolic shells with a deep dark inner lining and an open lip.
            let rings = [(0.0,364.0),(90.0,360.0),(340.0,281.0),(630.0,217.0),(850.0,193.0),(1030.0,190.0),(1210.0,207.0),(1270.0,219.0)];
            for i in 1..rings.len() {
                let (h,r) = rings[i-1];
                let (top,rt) = rings[i];
                self.ring(b,x,y,h,r,top,rt,if i == 1 { blue } else if i == 7 { red } else { concrete },false);
                self.ring(b,x,y,h,r-8.0,top,rt-8.0,pal.hex(0x48433d),true);
            }
            self.ring(b,x,y,1270.0,219.0,1271.0,211.0,concrete,false);
        }
        // A domed containment building and the long, glazed turbine hall.
        self.cylinder(790.0,-550.0,332.0,790.0);
        self.ring(b,790.0,-550.0,0.0,332.0,520.0,332.0,concrete,false);
        self.ring(b,790.0,-550.0,395.0,335.0,445.0,335.0,blue,false);
        for k in 0..6 {
            let a = k as f32*0.2617994;
            let d = a+0.2617994;
            self.ring(b,790.0,-550.0,520.0+270.0*sin(a) as f64,332.0*cos(a) as f64,520.0+270.0*sin(d) as f64,if k == 5 { 0.0 } else { 332.0*cos(d) as f64 },concrete,false);
        }
        self.brick(b,735.0,427.0,361.0,510.0,-4.0,337.0,concrete,true);
        self.brick(b,735.0,427.0,364.0,513.0,175.0,283.0,blue,false);
        self.brick(b,735.0,427.0,372.0,521.0,337.0,349.0,red,false);
        for i in 0..11 {
            self.brick(b,735.0,-62.0+i as f64*98.0,369.0,8.0,0.0,333.0,concrete,false);
        }
        for k in 0..4 {
            self.brick(b,735.0,75.0+k as f64*235.0,248.0,48.0,349.0,397.0,blue,false);
        }
    }

    fn camp(&mut self, b: &mut Batch, pal: &Pal) {
        let olive = pal.hex(0x626347);
        let dark = pal.hex(0x383d31);
        for x in [-840.0,-545.0,-250.0] {
            let y = 716.0;
            b.mat = MAT_CLOTH;
            // Open-ended canvas shelters with a ridge pole and separate cot.
            for side in [-1.0,1.0] {
                self.brick(b,x+side*110.0,y,3.0,172.0,0.0,64.0,olive,true);
                if self.owns(x,y) {
                    let q = |u,v,h| self.at(x+side*u,y+v,h);
                    for back in [0.0,1.0] {
                        let mid = q(45.0,0.0,back*170.0);
                        quad_pts(b,q(0.0,-180.0,121.0),q(0.0,180.0,121.0),q(118.0,180.0,60.0),q(118.0,-180.0,60.0),mid,olive);
                    }
                    for v in [-174.0,0.0,174.0] {
                        link(b,q(0.0,v,122.0),q(118.0,v,61.0),3.0,3.0,dark);
                        link(b,q(110.0,v,63.0),q(110.0,v,0.0),4.0,4.0,dark);
                    }
                }
            }
            self.brick(b,x-68.0,y,21.0,58.0,0.0,18.0,dark,true);
            self.brick(b,x+74.0,y-85.0,23.0,28.0,0.0,41.0,pal.hex(0x917349),true);
        }
        // Four firing lanes, backstop, distance boards and knee-high firing rests.
        b.mat = MAT_CONCRETE;
        self.brick(b,595.0,-890.0,404.0,55.0,-3.0,154.0,pal.hex(0x7c7054),true);
        for x in [185.0,1005.0] {
            self.brick(b,x,-100.0,12.0,845.0,0.0,84.0,dark,true);
        }
        for i in 0..4 {
            let x = 295.0+i as f64*200.0;
            self.brick(b,x,617.0,60.0,22.0,0.0,32.0,olive,true);
            for j in 0..2 {
                let y = -750.0+j as f64*570.0;
                self.brick(b,x,y,4.0,5.0,0.0,71.0,dark,true);
                self.brick(b,x,y,25.0,3.0,37.0,99.0,pal.hex(0xede0bc),false);
                if self.owns(x,y) {
                    for k in 0..3 {
                        let r = 19.0-k as f32*6.0;
                        let v = 4.0+k as f64;
                        disc(b,self.at(x,y+v,68.0),Vec3::new(1.0,0.0,0.0),Vec3::new(0.0,1.0,0.0),self.at(x,y,68.0),r,if k==1 { pal.hex(0xe8dcc0) } else { dark });
                    }
                }
            }
        }
    }
}

pub fn add(b: &mut Batch, obs: &mut Vec<Obstacle>, lift: &mut Vec<u8>, s: Site, pal: &Pal, cx: i32, cy: i32) {
    let ox = cx as f64*1000.0;
    let oy = cy as f64*1000.0;
    if (s.x-ox-500.0).abs().max((s.y-oy-500.0).abs()) > s.half+800.0 || s.kind == WATCH {
        return;
    }
    let mut yard = Yard { s: s, ox: ox, oy: oy, obs: Vec::new() };
    if s.kind == MEMORIAL {
        crate::memorial::add(b, obs, lift, s, pal, ox, oy);
    } else if s.kind == WATER {
        let steel = pal.hex(0x446578);
        let rust = pal.hex(0xa85139);
        b.mat = MAT_ENAMEL;
        yard.cylinder(0.0,0.0,55.0,789.0);
        for seg in [(0.0,55.0,501.0,55.0,steel),(501.0,55.0,581.0,127.0,rust),(581.0,127.0,730.0,127.0,steel),(730.0,127.0,754.0,131.0,rust),(754.0,131.0,789.0,0.0,steel)] {
            yard.ring(b,0.0,0.0,seg.0,seg.1,seg.2,seg.3,seg.4,false);
        }
        for x in [-13.0,13.0] {
            yard.brick(b,x,60.0,2.0,2.0,0.0,511.0,rust,false);
        }
        for k in 1..32 {
            let z = k as f64*16.0;
            yard.brick(b,0.0,60.0,14.0,2.0,z,z+2.0,rust,false);
        }
    } else {
        yard.perimeter(b,pal);
        // Concrete yard and access lane inside the bank.
        let r = s.half-108.0;
        yard.brick(b,0.0,0.0,r,r,-4.0,1.0,pal.hex(0x898980),false);
        yard.brick(b,0.0,0.0,110.0,r+54.0,1.1,2.0,pal.hex(0x646561),false);
        // paved: one stands on it, and nothing grows through it
        let cell = 1000.0/LIFT_N as f64;
        for j in 0..LIFT_N {
            for i in 0..LIFT_N {
                let x = (ox+(i as f64+0.5)*cell-s.x).abs();
                let y = (oy+(j as f64+0.5)*cell-s.y).abs();
                if x < 110.0 && y < r+54.0 {
                    lift[j*LIFT_N+i] = 2;
                } else if x < r && y < r {
                    lift[j*LIFT_N+i] = 1;
                }
            }
        }
        if s.kind == NUCLEAR {
            yard.plant(b,pal);
        } else if s.kind == BASE {
            yard.camp(b,pal);
        } else if s.kind == LAB {
            for x in [-458.0,458.0] {
                let y = 291.0;
                yard.cylinder(x,y,118.0,340.0);
                yard.ring(b,x,y,0.0,118.0,211.0,118.0,pal.hex(0x4f7072),false);
                for k in 0..5 {
                    let a = k as f32*0.314159;
                    let d = a+0.314159;
                    yard.ring(b,x,y,211.0+129.0*sin(a) as f64,118.0*cos(a) as f64,211.0+129.0*sin(d) as f64,if k == 4 { 0.0 } else { 118.0*cos(d) as f64 },pal.hex(0xe2dece),false);
                }
            }
        } else if s.kind == PRISON {
            // Exercise yard with narrow barred partitions and an open end.
            for i in 0..38 {
                yard.brick(b,222.0,95.0+i as f64*17.0,2.5,2.5,0.0,98.0,pal.hex(0x393b37),true);
            }
            yard.brick(b,222.0,410.0,4.0,320.0,90.0,97.0,pal.hex(0x393b37),false);
            for y in [180.0,450.0,720.0] {
                yard.brick(b,751.0,y,89.0,14.0,0.0,18.0,pal.hex(0x494a41),true);
            }
        }
    }
    for k in 0..yard.obs.len() {
        obs.push(yard.obs[k]);
    }
    b.mat = MAT_PLAIN;
}
