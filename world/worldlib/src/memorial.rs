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
use crate::shapes::{link, prism, pt, quad_pts, tri_pts};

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
        let p = |x,y,h| self.at(x,y,h);
        let figure = crate::statues::Cast {
            pose: crate::statues::SWORD, origin: p(0.0,0.0,0.0),
            front: Vec3::new(self.face.0 as f32,0.0,self.face.1 as f32), scale: 0.1,
            base: pal.hex(0xdcd6c6), shadow: pal.hex(0x696456),
        };
        figure.draw(b);
        // Pleats sweep round the leading boot and gather under the belt.
        self.cast(b, &[
            [-6.0,-7.0,-0.2,36.0,22.0,0.19,-0.32],
            [-5.0,-4.0,12.0,36.0,24.0,0.22,-0.23],
            [-4.0,-1.0,31.0,34.0,26.0,0.23,-0.12],
            [-2.0,2.0,48.0,32.0,25.0,0.23,0.0],
            [-2.0,0.0,66.0,29.0,20.0,0.17,0.14],
            [-1.0,-1.0,81.0,24.0,18.0,0.15,0.22],
            [-1.0,0.0,95.0,18.5,15.5,0.09,0.36],
            [-1.0,0.0,100.0,17.5,14.8,0.07,0.42],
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
        self.cast(b,&[
            [-1.0,0.0,96.0,19.4,16.2,0.02,0.0],
            [-1.0,0.0,100.0,18.4,15.5,0.02,0.0],
            [-1.0,0.0,102.0,17.5,15.0,0.02,0.0],
        ],fold);
        // A single continuous sheet doubled back at the shoulder. Each
        // section is the centre, half width and projection of a fold.
        let sash = [
            [-18.0,-11.0,133.0,9.0,3.0], [-17.0,-3.0,144.0,9.0,2.0],
            [-16.0,6.0,140.0,9.0,2.0], [-12.0,12.0,131.0,9.0,3.8],
            [-6.0,14.0,123.0,10.0,3.0], [1.5,14.0,115.0,9.0,3.0],
            [8.0,11.0,106.0,7.0,2.3], [12.0,7.0,98.0,4.5,1.0],
        ];
        let pleat = |r: [f64;5], i: i32| {
            let u = (i as f64-4.0)/4.0;
            let h = if i % 2 == 0 { -1.0 } else { r[4] };
            p(r[0]+u*r[3],r[1]+h-u*u*3.6,r[2]+u*3.0)
        };
        for j in 1..sash.len() {
            let (a,d) = (sash[j-1],sash[j]);
            for i in 0..8 {
                quad_pts(b,pleat(a,i),pleat(a,i+1),pleat(d,i+1),pleat(d,i),
                    p(a[0],-3.0,118.0),if i % 2 == 0 { stone } else { fold });
            }
        }
        self.cast(b,&[
            [-72.0,-29.0,83.0,2.0,1.0,0.2,0.0],
            [-61.0,-29.0,89.0,14.0,6.0,0.30,0.12],
            [-48.0,-24.0,99.0,31.0,10.0,0.32,0.21],
            [-40.0,-22.0,109.0,35.0,12.0,0.28,0.30],
            [-36.0,-17.0,118.0,29.0,11.0,0.24,0.41],
            [-28.0,-12.0,128.0,20.0,10.0,0.2,0.49],
            [-22.0,-5.0,141.0,9.0,8.0,0.14,0.58],
        ],fold);
        // A long ribbon flows out from the knot in the hair.
        self.cast(b,&[
            [-33.0,-12.0,140.0,2.0,2.0,0.05,0.0],
            [-26.0,-11.0,148.0,7.0,4.0,0.25,0.1],
            [-21.0,-10.0,154.0,8.0,5.0,0.18,0.2],
            [-15.0,-10.0,161.0,6.0,4.0,0.12,0.3],
            [-11.0,-9.0,164.0,3.0,2.0,0.08,0.4],
        ],fold);
        // A tapered steel blade with a central ridge on each face.
        b.mat = MAT_PLAIN;
        let steel = pal.hex(0xc3c6bf);
        let edge = pal.hex(0xe8ebe2);
        let grip = pal.hex(0x736c5c);
        let blade = |x:f64,y:f64,h:f64| p(-47.0+x-(h-192.0)*0.085,10.0+y,h);
        link(b,blade(0.0,0.0,179.0),blade(0.0,0.0,203.0),22.0,22.0,grip);
        link(b,blade(0.0,0.0,178.0),blade(0.0,0.0,181.0),28.0,33.0,steel);
        link(b,blade(0.0,0.0,181.0),blade(0.0,0.0,183.0),33.0,22.0,grip);
        link(b,blade(-13.0,0.0,202.0),blade(13.0,0.0,204.0),23.0,23.0,grip);
        link(b,blade(0.0,0.0,200.0),blade(0.0,0.0,206.0),34.0,42.0,steel);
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
