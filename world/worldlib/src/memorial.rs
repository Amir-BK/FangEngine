// The sword memorial. Sculpt in 30 cm units, facing +y (south), or down its park where it has one (statuepark.rs). The figure is
// drawn once by the plinth's chunk. Neighbours also need its flight obstacles.
use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::MAT_CONCRETE;
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::outposts::Site;
use crate::chunk::LIFT_N;
use crate::gfx::Pal;
use crate::obstacle::{Obstacle, KIND_POLE};
use crate::shapes::{link, prism, pt, quad_pts, tri_pts, Local};

struct Figure {
    x: f64,
    y: f64,
    z: f64,
    face: (f64, f64), // the unit vector its own +y looks along
}

// The cast's own (x, y) turned so that +y looks along `face`: a rotation, so nothing is mirrored; (0, 1) leaves every number as it is.
fn turned(face: (f64, f64), x: f64, y: f64) -> (f64, f64) {
    if face.0 == 0.0 && face.1 == 1.0 {
        return (x, y);
    }
    (x * face.1 + y * face.0, y * face.1 - x * face.0)
}

impl Figure {
    fn at(&self, x: f64, y: f64, h: f64) -> Vec3 {
        let (x, y) = turned(self.face, x, y);
        pt(self.x+x*10.0, self.z+h*10.0, self.y+y*10.0)
    }

    // Horizontal sections of the cast. Phase advances with height to twist
    // the flutes in the drapery from the trailing hem to the raised shoulder.
    fn cast(&self, b: &mut Batch, rows: &[[f64; 7]], col: Color) {
        let ring = |r: [f64; 7], i: i32| {
            let t = (i % 24) as f32 * 0.2617994 + r[6] as f32;
            let k = if i % 2 == 0 { 1.0 } else { 1.0 - r[5] };
            self.at(r[0] + r[3]*k*cos(t) as f64, r[1] + r[4]*k*sin(t) as f64, r[2])
        };
        for j in 1..rows.len() {
            let lo = rows[j-1];
            let hi = rows[j];
            let mid = self.at((lo[0]+hi[0])*0.5, (lo[1]+hi[1])*0.5, (lo[2]+hi[2])*0.5);
            for i in 0..24 {
                // Keep the ring winding even in concave folds. Facing the
                // triangles away from a centre would turn some inside out.
                let a = ring(lo,i);
                let c = ring(hi,i+1);
                b.add_tri_pts(a, ring(hi,i), c, col);
                b.add_tri_pts(a, c, ring(lo,i+1), col);
                if j == 1 {
                    tri_pts(b, ring(lo,i), ring(lo,i+1), self.at(lo[0],lo[1],lo[2]), mid, col);
                }
                if j+1 == rows.len() {
                    tri_pts(b, ring(hi,i), ring(hi,i+1), self.at(hi[0],hi[1],hi[2]), mid, col);
                }
            }
        }
    }

    fn sculpt(&self, b: &mut Batch, pal: &Pal) {
        let stone = pal.hex(0xd2ccbb);
        let fold = pal.hex(0xb7b2a4);
        let shade = pal.hex(0x979383);
        let p = |x,y,h| self.at(x,y,h);
        let (fx, fy) = (self.face.0 as f32, self.face.1 as f32);
        let frame = Local { origin: p(0.0,0.0,0.0), front: Vec3::new(fx,0.0,fy),
            side: Vec3::new(fy,0.0,-fx), up: Vec3::new(0.0,1.0,0.0) };
        // A stride, the front knee just breaking through the folds.
        for (x,y) in [(-21.0,-11.0),(22.0,12.0)] {
            frame.oval(b, p(x,y+4.0,3.0), 146.0, 48.0, 61.0, stone);
            link(b, p(x,y,3.0), p(x*0.82,y+3.0,39.0), 46.0, 77.0, stone);
            frame.oval(b, p(x*0.82,y+3.0,39.0), 82.0, 84.0, 77.0, stone);
            link(b, p(x*0.82,y+3.0,39.0), p(x*0.36,1.0,81.0), 78.0, 117.0, stone);
        }
        self.cast(b, &[
            [-7.0,-7.0,-0.2,36.0,21.0,0.27,-0.32],
            [-8.0,-8.0,20.0,38.0,23.0,0.28,-0.17],
            [-6.0,-5.0,42.0,35.0,24.0,0.23,0.0],
            [-4.0,-3.0,61.0,28.0,20.0,0.18,0.14],
            [-1.0,-1.0,81.0,22.0,16.0,0.12,0.25],
            [-2.0,0.0,98.0,15.0,11.0,0.09,0.42],
            [-3.0,1.0,111.0,18.0,13.0,0.06,0.49],
            [-4.0,3.0,124.0,22.0,15.0,0.05,0.58],
            [-5.0,1.0,134.0,25.0,11.0,0.06,0.66],
            [-6.0,0.0,140.0,17.0,9.0,0.08,0.70],
            [-5.0,1.0,142.0,8.0,6.0,0.0,0.72],
        ],stone);
        // A windblown train. The lower edge lifts away from the back heel.
        self.cast(b, &[
            [-27.0,-14.0,10.0,8.0,6.0,0.18,-0.3],
            [-32.0,-16.0,27.0,23.0,11.0,0.19,-0.2],
            [-45.0,-21.0,42.0,35.0,15.0,0.21,0.0],
            [-43.0,-21.0,51.0,42.0,17.0,0.27,0.16],
            [-36.0,-20.0,61.0,33.0,16.0,0.23,0.32],
            [-26.0,-15.0,72.0,25.0,13.0,0.24,0.45],
            [-11.0,-9.0,89.0,14.0,8.0,0.18,0.58],
            [-6.0,-6.0,99.0,7.0,4.0,0.10,0.64],
        ],fold);
        // Diagonal sash and the mantle sweeping back from the sword arm.
        for i in 0..4 {
            let k = i as f64 * 3.7;
            link(b,p(-22.0+k,6.0,139.0),p(-7.0+k,16.5,123.0),26.0,22.0,fold);
            link(b,p(-7.0+k,16.5,123.0),p(11.0,5.0,96.0+k),22.0,14.0,fold);
        }
        self.cast(b,&[
            [-61.0,-31.0,82.0,4.0,4.0,0.2,0.0],
            [-49.0,-24.0,98.0,27.0,11.0,0.31,0.18],
            [-42.0,-20.0,112.0,31.0,13.0,0.27,0.32],
            [-30.0,-12.0,124.0,24.0,13.0,0.2,0.49],
            [-23.0,-4.0,144.0,10.0,9.0,0.18,0.58],
        ],fold);
        // Raised right arm, elbow, wrist and hand closed around the hilt.
        frame.oval(b,p(-37.0,3.0,161.0),65.0,65.0,65.0,stone);
        link(b,p(-20.0,0.0,133.0),p(-37.0,3.0,161.0),103.0,65.0,stone);
        link(b,p(-36.0,3.0,158.0),p(-46.0,9.0,189.0),67.0,39.0,stone);
        frame.oval(b,p(-47.0,10.0,192.0),52.0,70.0,52.0,stone);
        for i in 0..4 {
            let h = 188.0+i as f64*2.6;
            link(b,p(-51.0,11.0,h),p(-46.0,15.0,h+0.5),15.0,15.0,stone);
        }
        // Open left hand with splayed fingers.
        frame.oval(b,p(16.0,1.0,132.0),92.0,90.0,98.0,stone);
        frame.oval(b,p(43.0,5.0,126.0),60.0,61.0,60.0,stone);
        link(b,p(13.0,1.0,133.0),p(43.0,5.0,126.0),91.0,59.0,stone);
        link(b,p(41.0,5.0,126.0),p(72.0,12.0,135.0),60.0,32.0,stone);
        link(b,p(71.0,12.0,135.0),p(80.0,13.0,139.0),34.0,43.0,stone);
        for i in 0..4 {
            let k = i as f64;
            link(b,p(79.0,13.0,136.0+k*1.9),p(89.0-k,14.0,137.0+k*3.1),14.0,8.5,stone);
        }
        link(b,p(75.0,14.0,137.0),p(77.0,17.0,146.0),19.0,11.0,stone);
        // Head turned towards the open hand, chin lifted.
        link(b,p(-5.0,0.0,137.0),p(-3.0,4.0,152.0),74.0,60.0,stone);
        self.cast(b,&[
            [1.0,9.0,146.0,4.0,4.0,0.0,0.0],
            [-1.0,6.0,151.0,8.1,8.4,0.0,0.0],
            [-3.0,4.0,158.0,9.7,10.7,0.0,0.0],
            [-4.0,3.0,165.0,9.6,10.0,0.0,0.0],
            [-5.0,2.0,169.0,6.0,7.0,0.0,0.0],
        ],stone);
        let face = |x:f64,y:f64,h| p(-3.0+0.8*x+0.6*y,4.0-0.6*x+0.8*y,h);
        for side in [-1.0,1.0] {
            link(b,face(side,10.0,159.0),face(side*7.3,7.3,161.0),15.0,9.0,fold);
            link(b,face(side*1.7,10.1,157.6),face(side*6.2,8.3,158.5),6.5,4.0,shade);
        }
        link(b,face(0.0,9.4,160.0),face(0.0,13.5,155.0),10.0,17.0,stone);
        link(b,face(-3.0,10.3,151.8),face(3.0,10.3,151.8),10.0,10.0,shade);
        frame.oval(b,p(-6.0,0.0,163.0),111.0,91.0,107.0,fold);
        for k in 0..6 {
            let d = k as f64;
            link(b,p(-9.0,-1.0,166.0-d*1.5),p(-22.0,-8.0,165.0-d*3.0),45.0,32.0,fold);
            link(b,p(-22.0,-8.0,165.0-d*3.0),p(-37.0+d,-10.0,159.0-d*2.0),32.0,4.0,fold);
        }
        // A tapered steel blade with a central ridge on each face.
        b.mat = MAT_PLAIN;
        let steel = pal.hex(0xc3c6bf);
        let edge = pal.hex(0xe8ebe2);
        let grip = pal.hex(0x736c5c);
        let blade = |x:f64,y:f64,h:f64| p(-47.0+x-(h-192.0)*0.085,10.0+y,h);
        link(b,blade(0.0,0.0,179.0),blade(0.0,0.0,203.0),22.0,22.0,grip);
        link(b,blade(-13.0,0.0,202.0),blade(13.0,0.0,204.0),23.0,23.0,grip);
        for s in [-1.0,1.0] {
            for r in [-1.0,1.0] {
                let a = blade(0.0,s*1.9,202.0);
                let c = blade(0.0,s*1.1,264.0);
                let d = blade(r*3.3,0.0,264.0);
                let mid = blade(0.0,0.0,242.0);
                let tint = if s*r > 0.0 { edge } else { steel };
                quad_pts(b,a,blade(r*5.0,0.0,202.0),d,c,mid,tint);
                tri_pts(b,c,d,blade(0.0,0.0,283.0),blade(0.0,0.0,268.0),tint);
            }
        }
    }
}

pub fn add(b: &mut Batch, obs: &mut Vec<Obstacle>, lift: &mut Vec<u8>, s: Site, pal: &Pal, ox: f64, oy: f64, face: (f64, f64)) {
    let x = s.x - ox;
    let y = s.y - oy;
    // The arms and sword are only solid at altitude. Walkers can approach
    // the pedestal from any direction without running into the silhouette.
    for (a,f,r,lo,hi) in [(0.0,0.0,540.0,-5.0,170.0), (0.0,0.0,295.0,170.0,1560.0),
        (-530.0,-250.0,310.0,445.0,780.0), (-420.0,-200.0,260.0,1070.0,1440.0),
        (500.0,65.0,160.0,1360.0,1560.0), (746.0,125.0,136.0,1450.0,1630.0),
        (-40.0,30.0,124.0,1540.0,1890.0), (-355.0,34.0,120.0,1500.0,1810.0),
        (-462.0,90.0,85.0,1800.0,2210.0), (-517.0,100.0,65.0,2210.0,3000.0)] {
        let (a, f) = turned(face, a, f);
        if (x+a-500.0).abs().max((y+f-500.0).abs()) < r+720.0 {
            obs.push(Obstacle::circle(KIND_POLE, s.x+a, s.y+f, r, s.z+lo, s.z+hi));
        }
    }
    let cell = 1000.0 / LIFT_N as f64;
    for j in 0..LIFT_N {
        for i in 0..LIFT_N {
            let u = (i as f64 + 0.5)*cell - x;
            let v = (j as f64 + 0.5)*cell - y;
            if u*u + v*v < 810.0*810.0 {
                lift[j*LIFT_N+i] = 2;
            }
        }
    }
    if x < 0.0 || x >= 1000.0 || y < 0.0 || y >= 1000.0 {
        return;
    }
    b.mat = MAT_CONCRETE;
    for (r,lo,hi,c) in [(810.0,-8.0,2.0,0x9b968a), (548.0,2.0,15.0,0x554944),
        (521.0,15.0,29.0,0x8e675a), (498.0,29.0,43.0,0x554944), (475.0,43.0,57.0,0x8e675a),
        (449.0,57.0,149.0,0x78483e), (462.0,149.0,160.0,0x483f3c), (455.0,160.0,170.0,0x938b7e)] {
        prism(b,x,y,s.z+lo,r,hi-lo,32,true,pal.hex(c));
    }
    let figure = Figure { x: x, y: y, z: s.z+170.0, face: face };
    figure.sculpt(b,pal);
    b.mat = MAT_PLAIN;
}
