// Village water points. The local front faces the road, with the handle to the right.
use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_ENAMEL, MAT_WOOD};
use fang::math::{cos, sin};
use crate::gfx::Pal;
use crate::shapes::{link, prism, quad_pts};
use crate::town::Frame;

pub fn pump(b: &mut Batch, pal: &Pal, fr: &Frame, z: f64, lever: bool) {
    let p = |a, f, h| fr.at(a, f, z + h);
    let paint = pal.hex(if lever { 0x29668a } else { 0x356450 });
    let rust = pal.hex(0x914e32);
    let iron = pal.hex(0x413c35);
    b.mat = MAT_CONCRETE;
    fr.cuboid(b, -17.0, 17.0, -13.0, 25.0, z - 6.0, z + 2.0, pal.hex(0x918e81));
    b.mat = MAT_ENAMEL;
    fr.cuboid(b, -9.0, 9.0, 9.0, 22.0, z + 2.0, z + 2.4, iron);
    for i in -3..4 {
        let a = i as f64 * 2.5;
        fr.cuboid(b, a - 0.6, a + 0.6, 9.0, 22.0, z + 2.4, z + 2.9, pal.hex(0x716960));
    }
    for (h, r, top, c) in [(2.0, 9.0, 4.0, rust), (4.0, 6.5, 9.0, paint), (9.0, 4.8, 26.0, paint),
        (26.0, 6.7, 27.5, iron), (27.5, 6.2, 39.0, paint), (39.0, 7.1, 41.0, rust)] {
        prism(b, fr.x, fr.y, z + h, r, top - h, 10, true, c);
    }
    link(b, p(0.0, 4.0, 32.0), p(0.0, 15.0, 31.0), 3.2, 2.4, paint);
    link(b, p(0.0, 14.0, 32.0), p(0.0, 16.0, 26.0), 2.6, 2.2, rust);
    link(b, p(0.0, 16.0, 26.0), p(0.0, 16.0, 25.6), 1.7, 1.7, iron);
    if lever {
        prism(b, fr.x, fr.y, z + 41.0, 2.1, 7.0, 8, true, iron);
        link(b, p(4.0, 0.0, 38.0), p(10.0, 0.0, 46.0), 2.0, 2.0, paint);
        link(b, p(-2.0, 0.0, 48.0), p(14.0, 0.0, 46.0), 1.7, 2.0, paint);
        link(b, p(13.0, 0.0, 46.0), p(21.0, 0.0, 29.0), 2.0, 1.2, paint);
        link(b, p(21.0, 0.0, 30.0), p(26.0, 0.0, 23.0), 1.7, 1.8, iron);
        link(b, p(10.0, -2.5, 46.0), p(10.0, 2.5, 46.0), 1.5, 1.5, rust);
    } else {
        prism(b, fr.x, fr.y, z + 41.0, 4.5, 3.0, 10, true, paint);
        prism(b, fr.x, fr.y, z + 44.0, 1.6, 5.0, 6, true, iron);
        let rim = |i: i32| {
            let t = (i % 12) as f32 * 0.5235988;
            p(8.0 * cos(t) as f64, 8.0 * sin(t) as f64, 48.0)
        };
        for i in 0..12 {
            link(b, rim(i), rim(i+1), 1.1, 1.1, pal.hex(0xad3926));
            if i % 4 == 0 {
                link(b, rim(i), p(0.0, 0.0, 48.0), 0.9, 0.9, rust);
            }
        }
    }
    b.mat = MAT_PLAIN;
}

pub fn well(b: &mut Batch, pal: &Pal, fr: &Frame, z: f64, roof: bool) {
    let p = |a, f, h| fr.at(a, f, z + h);
    let wood = pal.hex(0x765337);
    let dark = pal.hex(0x48382e);
    let iron = pal.hex(0x524b40);
    let zinc = pal.hex(0x949891);
    b.mat = MAT_CONCRETE;
    prism(b, fr.x, fr.y, z - 9.0, 32.0, 13.0, 16, true, pal.hex(0x807d70));
    prism(b, fr.x, fr.y, z + 4.0, 23.0, 1.0, 16, true, pal.hex(0x211f1a));
    if roof {
        b.mat = MAT_WOOD;
        for i in 0..5 {
            let h = z + 4.0 + 5.0 * i as f64;
            let c = if i % 2 == 0 { wood } else { pal.hex(0x906d47) };
            for s in [-24.0, 24.0] {
                fr.cuboid(b, -31.0, 31.0, s-3.0, s+3.0, h, h+4.8, c);
                fr.cuboid(b, s-3.0, s+3.0, -31.0, 31.0, h+0.3, h+5.0, c);
            }
        }
        // Folded sheet roof, with battens and exposed gable braces.
        for s in [-1.0, 1.0] {
            b.mat = MAT_WOOD;
            for a in [-29.0, 29.0] {
                link(b, p(a, 0.0, 91.0), p(a, s*36.0, 70.0), 3.0, 3.0, dark);
            }
            b.mat = MAT_ENAMEL;
            for i in -4..4 {
                let a = i as f64 * 11.0;
                let c = if i == -2 || i == 3 { pal.hex(0x824735) } else { pal.hex(0x994933) };
                for h in [60.0, 104.0] {
                    quad_pts(b, p(a, 0.0, 94.0), p(a+11.0, 0.0, 94.0), p(a+11.0, s*37.0, 72.0), p(a, s*37.0, 72.0), p(a, 0.0, h), c);
                }
                link(b, p(a, 0.0, 94.0), p(a, s*37.0, 72.0), 0.8, 0.8, iron);
            }
        }
        link(b, p(-45.0, 0.0, 94.0), p(45.0, 0.0, 94.0), 2.0, 2.0, iron);
    } else {
        // Precast concrete rings, with an actual open throat.
        let rim = |i: i32, r: f64, h| {
            let t = (i % 16) as f32 * 0.3926991;
            p(r * cos(t) as f64, r * sin(t) as f64, h)
        };
        for i in 0..16 {
            let mid = (rim(i, 25.0, 18.0) + rim(i+1, 25.0, 18.0)) * 0.5;
            for (r,h,rr,hh,c) in [(27.0,4.0,27.0,24.0,0x989689), (27.0,24.0,31.0,25.0,0x68675c),
                (31.0,25.0,31.0,30.0,0xb5ad99), (31.0,30.0,21.0,30.0,0xc9bea6), (21.0,30.0,21.0,5.0,0x53544c)] {
                quad_pts(b, rim(i,r,h), rim(i+1,r,h), rim(i+1,rr,hh), rim(i,rr,hh), mid, pal.hex(c));
            }
        }
    }
    b.mat = if roof { MAT_WOOD } else { MAT_ENAMEL };
    for a in [-30.0, 30.0] {
        fr.cuboid(b, a-2.6, a+2.6, -3.0, 3.0, z, z+if roof { 92.0 } else { 62.0 }, if roof { dark } else { pal.hex(0x387474) });
    }
    b.mat = MAT_PLAIN;
    link(b, p(-35.0, 0.0, 56.0), p(39.0, 0.0, 56.0), 2.2, 2.2, iron);
    link(b, p(-25.0, 0.0, 56.0), p(25.0, 0.0, 56.0), 5.0, 5.0, wood);
    link(b, p(-8.0, 0.0, 56.0), p(8.0, 0.0, 56.0), 6.0, 6.0, pal.hex(0xb19769));
    link(b, p(38.0, 0.0, 56.0), p(38.0, 6.0, 42.0), 1.7, 1.7, iron);
    link(b, p(38.0, 6.0, 42.0), p(48.0, 6.0, 42.0), 1.9, 1.9, wood);
    link(b, p(0.0, 5.0, 56.0), p(0.0, 5.0, 36.0), 0.65, 0.65, dark);
    for a in [-6.0, 6.0] {
        link(b, p(0.0, 5.0, 36.0), p(a, 5.0, 31.0), 0.55, 0.55, iron);
    }
    link(b, p(0.0, 5.0, 21.0), p(0.0, 5.0, 31.0), 4.6, 6.2, zinc);
    link(b, p(0.0, 5.0, 31.0), p(0.0, 5.0, 31.5), 5.5, 5.5, iron);
}
