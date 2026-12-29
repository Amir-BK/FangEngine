// Compound furniture in site-local coordinates. One chunk owns each mesh.
// Neighbour chunks collect the same solids for walking, driving and flight.
use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CLOTH, MAT_CONCRETE, MAT_ENAMEL};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::hash::hash2;
use worldgen::isleroads::IsleRoads;
use worldgen::outposts::{Site, BASE, LAB, MEMORIAL, NUCLEAR, PRISON, WATCH, WATER};
use crate::chunk::LIFT_N;
use crate::gfx::Pal;
use crate::roompaint::aged;
use crate::obstacle::{Obstacle, KIND_BOX, KIND_POLE};
use crate::shapes::{disc, link, pt, quad_pts, tri_pts};
use crate::town::Frame;

const PLANT_CONCRETE: u32 = 0xb9b4a7;

const FINE: f64 = 10.0; // from afar a rod or wire thinner than this (30 cm, under half a pixel there) is left out: it would only glitter

struct Yard {
    s: Site,
    ox: f64,
    oy: f64,
    obs: Vec<Obstacle>,
    far: bool,
    rich: bool,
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
        let slim = (w*2.0).min(d*2.0).max((w*2.0).max(d*2.0).min(hi-lo)); // the middle one of its three sizes
        if self.owns(x,y) && !(self.far && slim < FINE) {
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
            // (what the rain has washed down it, in the richer look)
            let c = if self.rich { c.scaled(0.92 + 0.08 * hash2(i, x as i32, 7471) as f32) } else { c };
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
        let grey = aged(pal, 0x949587);
        let steel = aged(pal, 0x414742);
        // concrete posts and barbed wire in the richer look
        let (post, wide, wire) = if self.rich { (aged(pal, 0x83817a), 10.0, 0.5) } else { (steel, 12.0, 1.5) };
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
                self.brick(b,side*r,a,wide,7.0,0.0,wall+25.0,post,false);
                if a.abs() > 130.0 {
                    self.brick(b,a,side*r,7.0,wide,0.0,wall+25.0,post,false);
                }
            }
            for h in [wall+9.0,wall+19.0] {
                self.brick(b,side*r,0.0,wire,r,h,h+2.0*wire/1.5,steel,false);
                for edge in [-r,r] {
                    let span = (r-130.0)*0.5;
                    self.brick(b,side*(r-span),edge,span,wire,h,h+2.0*wire/1.5,steel,false);
                }
            }
            for edge in [-r,r] {
                if prison || self.s.kind == BASE && edge == -r {
                    let x = side*r;
                    self.brick(b,x,edge,49.0,49.0,-4.0,228.0,grey,true);
                    self.brick(b,x,edge,75.0,75.0,222.0,236.0,steel,false);
                    self.brick(b,x,edge,58.0,58.0,236.0,292.0,aged(pal, 0x243942),false);
                    self.brick(b,x,edge,72.0,72.0,292.0,303.0,steel,false);
                    for a in [-54.0,54.0] {
                        for d in [-54.0,54.0] {
                            self.brick(b,x+a,edge+d,6.0,6.0,235.0,294.0,grey,false);
                        }
                    }
                }
            }
            // Gateposts with faded red and white recognition stripes.
            self.brick(b,side*136.0,r,14.0,15.0,-2.0,112.0,aged(pal, 0xe5ddc6),true);
            for k in 0..3 {
                let h = k as f64*33.0;
                self.brick(b,side*136.0,r,15.0,16.0,h,h+16.0,aged(pal, 0xb44336),false);
            }
        }
    }

    fn plant(&mut self, b: &mut Batch, pal: &Pal) {
        let concrete = aged(pal, PLANT_CONCRETE);
        let blue = aged(pal, 0x466674);
        let red = if pal.rich { pal.hex(0x7d6054) } else { pal.hex(0x9c4939) };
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
                self.ring(b,x,y,h,r-8.0,top,rt-8.0,aged(pal, 0x48433d),true);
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
        let olive = aged(pal, 0x626347);
        let dark = aged(pal, 0x383d31);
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
            self.brick(b,x+74.0,y-85.0,23.0,28.0,0.0,41.0,aged(pal, 0x917349),true);
        }
        // Four firing lanes, backstop, distance boards and knee-high firing rests.
        b.mat = MAT_CONCRETE;
        self.brick(b,595.0,-890.0,404.0,55.0,-3.0,154.0,aged(pal, 0x7c7054),true);
        for x in [185.0,1005.0] {
            self.brick(b,x,-100.0,12.0,845.0,0.0,84.0,dark,true);
        }
        for i in 0..4 {
            let x = 295.0+i as f64*200.0;
            self.brick(b,x,617.0,60.0,22.0,0.0,32.0,olive,true);
            for j in 0..2 {
                let y = -750.0+j as f64*570.0;
                self.brick(b,x,y,4.0,5.0,0.0,71.0,dark,true);
                self.brick(b,x,y,25.0,3.0,37.0,99.0,aged(pal, 0xede0bc),false);
                if self.owns(x,y) {
                    for k in 0..3 {
                        let r = 19.0-k as f32*6.0;
                        let v = 4.0+k as f64;
                        disc(b,self.at(x,y+v,68.0),Vec3::new(1.0,0.0,0.0),Vec3::new(0.0,1.0,0.0),self.at(x,y,68.0),r,if k==1 { aged(pal, 0xe8dcc0) } else { dark });
                    }
                }
            }
        }
    }
}

// What of a site stands in one chunk, for a view from afar (its buildings are the distant houses': farhouses.rs).
pub struct Piece {
    pub cx: i32,
    pub cy: i32,
    pub batch: Batch,
}

// Where the memorial looks: down its park, where the island has one (statuepark.rs: only with Seed::civic), else south.
pub fn facing(net: Option<&IsleRoads>) -> (f64, f64) {
    match net {
        Some(n) if n.civic => match &n.places.park {
            Some(p) => (p.at.ux, p.at.uy),
            None => (0.0, 1.0),
        },
        _ => (0.0, 1.0),
    }
}

// All of a site as the chunks would draw it, chunk by chunk, so that each piece can be drawn exactly while its chunk is not.
pub fn pieces(s: Site, pal: &Pal) -> Vec<Piece> {
    pieces_facing(s, pal, (0.0, 1.0))
}

pub fn pieces_facing(s: Site, pal: &Pal, face: (f64, f64)) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut obs: Vec<Obstacle> = Vec::new();
    let mut lift = vec![0u8; LIFT_N * LIFT_N];
    let at = |v: f64| (v / 1000.0).floor() as i32;
    let reach = s.half + 1300.0; // every chunk that `lay` does not turn away
    for cy in at(s.y - reach)..(at(s.y + reach) + 1) {
        for cx in at(s.x - reach)..(at(s.x + reach) + 1) {
            let mut b = Batch::new();
            lay(&mut b, &mut obs, &mut lift, s, pal, cx, cy, true, face);
            if b.positions.len() > 0 {
                out.push(Piece { cx: cx, cy: cy, batch: b });
            }
        }
    }
    out
}

pub fn add(b: &mut Batch, obs: &mut Vec<Obstacle>, lift: &mut Vec<u8>, s: Site, pal: &Pal, cx: i32, cy: i32, face: (f64, f64)) {
    lay(b, obs, lift, s, pal, cx, cy, false, face);
}

fn lay(b: &mut Batch, obs: &mut Vec<Obstacle>, lift: &mut Vec<u8>, s: Site, pal: &Pal, cx: i32, cy: i32, far: bool, face: (f64, f64)) {
    let ox = cx as f64*1000.0;
    let oy = cy as f64*1000.0;
    if (s.x-ox-500.0).abs().max((s.y-oy-500.0).abs()) > s.half+800.0 || s.kind == WATCH {
        return;
    }
    let first = b.colors.len();
    let own = crate::upkeep::own(pal, s.x, s.y);
    let pal = own.as_ref().unwrap_or(pal);
    let mut yard = Yard { s: s, ox: ox, oy: oy, obs: Vec::new(), far: far, rich: pal.rich };
    if s.kind == MEMORIAL {
        crate::memorial::add(b, obs, lift, s, pal, ox, oy, face);
    } else if s.kind == WATER {
        let steel = aged(pal, 0x446578);
        let rust = aged(pal, 0xa85139);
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
        yard.brick(b,0.0,0.0,r,r,-4.0,1.0,aged(pal, 0x898980),false);
        yard.brick(b,0.0,0.0,110.0,r+54.0,1.1,2.0,aged(pal, 0x646561),false);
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
                yard.ring(b,x,y,0.0,118.0,211.0,118.0,if pal.rich { pal.hex(0x7b8279) } else { pal.hex(0x4f7072) },false);
                for k in 0..5 {
                    let a = k as f32*0.314159;
                    let d = a+0.314159;
                    yard.ring(b,x,y,211.0+129.0*sin(a) as f64,118.0*cos(a) as f64,211.0+129.0*sin(d) as f64,if k == 4 { 0.0 } else { 118.0*cos(d) as f64 },aged(pal, 0xe2dece),false);
                }
            }
        } else if s.kind == PRISON {
            // Exercise yard with narrow barred partitions and an open end.
            for i in 0..38 {
                yard.brick(b,222.0,95.0+i as f64*17.0,2.5,2.5,0.0,98.0,aged(pal, 0x393b37),true);
            }
            yard.brick(b,222.0,410.0,4.0,320.0,90.0,97.0,aged(pal, 0x393b37),false);
            for y in [180.0,450.0,720.0] {
                yard.brick(b,751.0,y,89.0,14.0,0.0,18.0,aged(pal, 0x494a41),true);
            }
        }
    }
    for k in 0..yard.obs.len() {
        obs.push(yard.obs[k]);
    }
    b.mat = MAT_PLAIN;
    crate::upkeep::mark(b, first, pal);
}
