// Compound furniture in site-local coordinates. One chunk owns each mesh.
// Neighbour chunks collect the same solids for walking, driving and flight.
use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CLOTH, MAT_CONCRETE, MAT_ENAMEL, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::hash::hash2;
use worldgen::isleroads::IsleRoads;
use worldgen::outposts::{Site, BASE, LAB, MEMORIAL, NUCLEAR, PRISON, WATCH, WATER};
use crate::chunk::LIFT_N;
use crate::gfx::Pal;
use crate::roompaint::aged;
use crate::obstacle::{Obstacle, KIND_BOX, KIND_POLE};
use crate::shapes::{disc, pt, quad_pts, tri_pts};
use crate::solids::{sheet, tube};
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

// A tent's canvas: widths from end to end, six between two frames; from the ridge to the eave; the folds of a wall.
const TENT_ALONG: usize = 12;
const TENT_DOWN: usize = 5;
const TENT_FOLDS: usize = 36;

// 0 at both ends and 1 in the middle.
fn hump(t: f64) -> f64 {
    sin(t as f32*std::f32::consts::PI) as f64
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

    // What one walks and shoots against, with nothing to be seen of it.
    fn stop(&mut self, x: f64, y: f64, w: f64, d: f64, lo: f64, hi: f64) {
        if (self.s.x+x-self.ox-500.0).abs() < w+700.0 && (self.s.y+y-self.oy-500.0).abs() < d+700.0 {
            let mut o = Obstacle::new(KIND_BOX);
            o.x = self.s.x+x;
            o.y = self.s.y+y;
            o.hu = w;
            o.hv = d;
            o.z0 = self.s.z+lo;
            o.top = self.s.z+hi;
            self.obs.push(o);
        }
    }

    fn brick(&mut self, b: &mut Batch, x: f64, y: f64, w: f64, d: f64, lo: f64, hi: f64, c: Color, solid: bool) {
        if solid {
            self.stop(x, y, w, d, lo, hi);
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

    fn tent_far(&self, b: &mut Batch, x: f64, y: f64, olive: Color) {
        b.mat = MAT_CLOTH;
        for side in [-1.0,1.0] {
            let roof = |i: usize, j: usize| self.tent_roof(x,y,side,i,j,0.0);
            let fold = |k: usize, h: f64| self.tent_fold(x,y,side,k,h);
            sheet(b,[roof(0,0),roof(TENT_ALONG,0),roof(TENT_ALONG,TENT_DOWN),roof(0,TENT_DOWN)],olive);
            sheet(b,[fold(0,0.0),fold(TENT_FOLDS,0.0),fold(TENT_FOLDS,62.0),fold(0,62.0)],olive.scaled(0.86));
        }
    }

    // A point of a tent's roof: `i` along, `j` down, `off` out of the cloth. (From afar the tent is the outermost ones: civiccheck.)
    fn tent_roof(&self, x: f64, y: f64, side: f64, i: usize, j: usize, off: f64) -> Vec3 {
        let (v,t) = (-180.0+360.0*i as f64/TENT_ALONG as f64, j as f64/TENT_DOWN as f64);
        let bay = hump((i % 6) as f64/6.0);
        self.at(x+side*(118.0*t+off*0.45), y+v, 121.0-61.0*t-(2.5+3.5*hump(t))*bay-2.0*hump(t)+off)
    }

    // And of its wall, which hangs in folds.
    fn tent_fold(&self, x: f64, y: f64, side: f64, k: usize, h: f64) -> Vec3 {
        let v = -174.0+348.0*k as f64/TENT_FOLDS as f64;
        self.at(x+side*(111.0+if k % 2 == 0 { -1.6 } else { 1.6 }*(0.4+0.6*(1.0-h/62.0))+1.5*(1.0-h/62.0)), y+v, h)
    }

    // An army tent, open at both ends: canvas that hangs a little between three wooden frames, walls in folds with a muddy hem, curtains tied back at the corners, ropes
    // to pegs, and in it a cot and a crate. What stops anybody is `camp`'s.
    fn tent(&self, b: &mut Batch, pal: &Pal, x: f64, y: f64) {
        const ALONG: usize = TENT_ALONG;
        const DOWN: usize = TENT_DOWN;
        const FOLDS: usize = TENT_FOLDS;
        let seed = (x*7.0+y) as i32;
        let cloth = aged(pal, 0x676a4a);
        let mud = aged(pal, 0x5a5140);
        let dark = aged(pal, 0x2c3027);
        let wood = aged(pal, 0x7d6546);
        let rope = aged(pal, 0xa89b7c);
        let tone = |i: usize, j: usize| 0.93+0.11*hash2(i as i32+seed, j as i32, 7473) as f32;
        for side in [-1.0,1.0] {
            let q = |u: f64, v: f64, h: f64| self.at(x+side*u,y+v,h);
            let roof = |i: usize, j: usize, off: f64| self.tent_roof(x,y,side,i,j,off);
            b.mat = MAT_CLOTH;
            for i in 0..ALONG {
                for j in 0..DOWN {
                    let patch = side > 0.0 && i == ((seed & 3) + 3) as usize && j == 2;
                    let c = if patch { aged(pal, 0x7d7650) } else { cloth.scaled(tone(i,if side > 0.0 { 1 } else { 2 })*(1.0-0.018*j as f32)) };
                    sheet(b,[roof(i,j,0.0),roof(i+1,j,0.0),roof(i+1,j+1,0.0),roof(i,j+1,0.0)],c);
                }
                // the edge that hangs over the wall
                let (p,r) = (roof(i,DOWN,0.0),roof(i+1,DOWN,0.0));
                let low = |k: usize| Vec3::new(0.0,-(0.085+0.03*hash2(k as i32,seed,7474) as f32),0.0);
                sheet(b,[p,r,r+low(i+1),p+low(i)],cloth.scaled(0.84*tone(i,3)));
            }
            for i in 0..ALONG+1 {
                let seam: Vec<Vec3> = (0..DOWN+1).map(|j| roof(i,j,0.5)).collect();
                tube(b,&seam,&vec![if i % 6 == 0 { 1.3 } else { 0.6 };DOWN+1],4,cloth.scaled(0.70));
            }
            let hem: Vec<Vec3> = (0..ALONG+1).map(|i| roof(i,DOWN,0.3)).collect();
            tube(b,&hem,&vec![0.9;ALONG+1],4,cloth.scaled(0.72));
            // the wall in its folds, with two windows whose blinds are rolled up
            let fold = |k: usize, h: f64| self.tent_fold(x,y,side,k,h);
            for k in 0..FOLDS {
                let c = cloth.scaled(0.86*tone(k,4)*if k % 2 == 0 { 0.95 } else { 1.03 });
                sheet(b,[fold(k,9.0),fold(k+1,9.0),fold(k+1,62.0),fold(k,62.0)],c);
                sheet(b,[fold(k,0.0),fold(k+1,0.0),fold(k+1,9.0),fold(k,9.0)],mud.scaled(tone(k,5)));
            }
            for v in [-88.0,88.0] {
                for u in [107.5,114.5] {
                    sheet(b,[q(u,v-17.0,24.0),q(u,v+17.0,24.0),q(u,v+17.0,44.0),q(u,v-17.0,44.0)],dark);
                }
                tube(b,&[q(115.0,v-19.0,46.0),q(115.0,v+19.0,46.0)],&[2.3,2.3],6,cloth.scaled(0.95));
            }
            for end in [-1.0,1.0] {
                let e = |u: f64, out: f64, h: f64| q(u,end*(179.0+out),h);
                // half of the gable, its lower edge drawn up in the middle, and the curtain gathered at the corner
                sheet(b,[e(0.0,0.0,120.0),e(0.0,1.0,88.0),e(62.0,1.0,80.0),e(62.0,0.0,88.5)],cloth.scaled(0.90));
                sheet(b,[e(62.0,0.0,88.5),e(62.0,1.0,80.0),e(96.0,1.0,66.0),e(116.0,0.0,60.5)],cloth.scaled(0.87));
                let tie = [e(101.0,2.0,34.0),e(113.0,2.0,34.0)];
                let mut last = [e(74.0,0.0,76.0),tie[0],e(94.0,5.0,1.0)];
                for k in 1..6 {
                    let t = k as f64/5.0;
                    let bulge = if k % 2 == 0 { 0.0 } else { 4.5 };
                    let next = [e(74.0+42.0*t,bulge,76.0-15.0*t),e(101.0+12.0*t,2.0+bulge*0.4,34.0),e(94.0+21.0*t,5.0+bulge,1.0)];
                    let c = cloth.scaled(if k % 2 == 0 { 0.80 } else { 0.95 });
                    sheet(b,[last[0],next[0],next[1],last[1]],c);
                    sheet(b,[last[1],next[1],next[2],last[2]],c.scaled(0.94));
                    last = next;
                }
                tube(b,&[tie[0],tie[1]],&[2.0,2.0],5,rope);
                tube(b,&[e(117.0,0.0,60.0),e(131.0,30.0,1.0)],&[0.55,0.55],4,rope);
                tube(b,&[e(130.5,29.0,4.0),e(132.0,32.0,-3.0)],&[1.1,0.8],5,wood);
            }
            // frames and the ropes at the side
            b.mat = MAT_WOOD;
            for v in [-174.0,0.0,174.0] {
                tube(b,&[q(0.0,v,113.0),q(112.0,v,54.5)],&[2.2,2.0],6,wood);
                tube(b,&[q(107.0,v,60.0),q(107.0,v,-2.0)],&[2.4,2.4],6,wood);
                tube(b,&[q(0.0,v,88.0),q(60.0,v,88.0)],&[1.7,1.7],6,wood);
            }
            for v in [-116.0,-58.0,0.0,58.0,116.0] {
                tube(b,&[q(118.0,v,58.5),q(139.0,v,1.0)],&[0.55,0.55],4,rope);
                tube(b,&[q(138.0,v,4.0),q(140.5,v,-3.0)],&[1.1,0.8],5,wood);
            }
        }
        let q = |u: f64, v: f64, h: f64| self.at(x+u,y+v,h);
        let ridge: Vec<Vec3> = (0..ALONG+1).map(|i| q(0.0,-180.0+30.0*i as f64,121.3-2.5*hump((i % 6) as f64/6.0))).collect();
        tube(b,&ridge,&vec![2.0;ALONG+1],6,cloth.scaled(0.66));
        // the groundsheet, and the cot with its blanket turned back
        b.mat = MAT_CLOTH;
        sheet(b,[q(-106.0,-172.0,1.5),q(106.0,-172.0,1.5),q(106.0,172.0,1.5),q(-106.0,172.0,1.5)],aged(pal, 0x4a4b3c));
        let block = |b: &mut Batch, u: (f64,f64), v: (f64,f64), h: (f64,f64), c: Color| {
            let fr = Frame { x: self.s.x-self.ox, y: self.s.y-self.oy, fx: 0.0, fy: -1.0 };
            fr.cuboid(b,x+u.0,x+u.1,-(y+v.1),-(y+v.0),self.s.z+h.0,self.s.z+h.1,c);
        };
        block(b,(-88.0,-48.0),(-57.0,57.0),(12.0,14.5),aged(pal, 0x8a8362));
        block(b,(-88.5,-47.5),(-20.0,57.5),(14.0,17.0),aged(pal, 0x5b4a40));
        block(b,(-88.8,-47.2),(-28.0,-17.0),(14.0,18.0),aged(pal, 0xa39a84));
        block(b,(-83.0,-53.0),(-54.0,-36.0),(14.5,20.0),aged(pal, 0xb0a890));
        b.mat = MAT_WOOD;
        for v in [-50.0,0.0,50.0] {
            for s in [-1.0,1.0] {
                tube(b,&[q(-68.0-18.0*s,v-6.0,1.0),q(-68.0+18.0*s,v+6.0,13.0)],&[1.1,1.1],5,wood);
            }
        }
        // the crate: boards with gaps, two battens, a lid that lies askew
        let plank = aged(pal, 0x917349);
        for k in 0..4 {
            block(b,(51.5,96.5),(-112.5,-57.5),(0.5+9.4*k as f64,9.3+9.4*k as f64),plank.scaled(tone(k,6)));
        }
        block(b,(53.0,95.0),(-111.0,-59.0),(0.5,37.0),dark);
        for v in [-104.0,-70.0] {
            block(b,(50.5,97.5),(v,v+5.0),(0.5,38.3),plank.scaled(0.82));
        }
        let lid = |u: f64, v: f64, h: f64| q(74.0+u+0.09*v,-85.0+v-0.09*u,h);
        for k in 0..4 {
            let u = -24.0+12.0*k as f64;
            let c = plank.scaled(1.03*tone(k,7));
            sheet(b,[lid(u,-29.0,41.0),lid(u+11.3,-29.0,41.0),lid(u+11.3,29.0,41.0),lid(u,29.0,41.0)],c);
            for v in [-29.0,29.0] {
                sheet(b,[lid(u,v,41.0),lid(u+11.3,v,41.0),lid(u+11.3,v,38.4),lid(u,v,38.4)],c.scaled(0.85));
            }
        }
    }

    fn camp(&mut self, b: &mut Batch, pal: &Pal) {
        let olive = aged(pal, 0x626347);
        let dark = aged(pal, 0x383d31);
        for x in [-840.0,-545.0,-250.0] {
            let y = 716.0;
            for side in [-1.0,1.0] {
                self.stop(x+side*110.0,y,3.0,172.0,0.0,64.0);
            }
            self.stop(x-68.0,y,21.0,58.0,0.0,18.0);
            self.stop(x+74.0,y-85.0,23.0,28.0,0.0,41.0);
            if self.owns(x,y) {
                if self.far {
                    self.tent_far(b,x,y,olive);
                } else {
                    self.tent(b,pal,x,y);
                }
            }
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
