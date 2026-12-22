// Loose food and supplies. The same mesh appears in the wild and when a stack is dropped.
use fang::batch::Batch;
use fang::color::Color;
use fang::math::{sin, cos};
use survival::item::{self, ItemId};
use crate::shapes::{link, prism, quad_pts, Local};

pub fn draw(b: &mut Batch, x: f64, y: f64, z: f64, turn: f32, id: ItemId) {
    let f = Local::new(x, y, z, turn);
    let at = |a, h, d| f.at(a, h, d);
    let ivory = Color::rgb(245, 224, 172);
    let dark = Color::rgb(51, 48, 46);
    let red = Color::rgb(180, 46, 51);
    let leaf = Color::rgb(77, 138, 51);
    let copper = Color::rgb(217, 126, 51);
    let silver = Color::rgb(177, 186, 192);
    match id {
        item::BREAD => {
            f.oval(b, at(0.0, 2.95, 0.0), 7.4, 3.0, 4.0, Color::rgb(202, 122, 46));
            for a in [-3.2f32, 0.0, 3.2] {
                link(b, at(a - 0.7, 5.0, -1.9), at(a, 5.96, 0.0), 0.22, 0.43, ivory);
                link(b, at(a, 5.96, 0.0), at(a + 0.7, 5.0, 1.9), 0.43, 0.22, ivory);
            }
        }
        item::CHEESE => {
            let inside = at(0.0, 2.0, 0.0);
            let yellow = Color::rgb(252, 199, 53);
            for s in [-1.0f32, 1.0] {
                quad_pts(b, at(-4.4, 0.0, s * 3.9), at(5.0, 0.0, s * 0.28), at(5.0, 4.5, s * 0.28), at(-4.4, 4.5, s * 3.9), inside, yellow);
                let a = 2.25 + s * 2.25;
                quad_pts(b, at(-4.4, a, -3.9), at(-4.4, a, 3.9), at(5.0, a, 0.28), at(5.0, a, -0.28), inside, yellow);
            }
            quad_pts(b, at(-4.4, 0.0, -3.9), at(-4.4, 4.5, -3.9), at(-4.4, 4.5, 3.9), at(-4.4, 0.0, 3.9), inside, copper);
            quad_pts(b, at(5.0, 0.0, -0.28), at(5.0, 4.5, -0.28), at(5.0, 4.5, 0.28), at(5.0, 0.0, 0.28), inside, ivory);
            for a in [-2.5f32, 0.7] {
                f.oval(b, at(a, 4.5, a * 0.4), 0.95, 0.1, 0.87, copper);
            }
        }
        item::PEAR => {
            let green = Color::rgb(172, 193, 52);
            f.oval(b, at(0.0, 2.75, 0.0), 3.45, 2.8, 3.64, green);
            link(b, at(0.0, 3.2, 0.0), at(0.5, 6.7, 0.0), 3.1, 1.27, green);
            link(b, at(0.5, 6.4, 0.0), at(0.1, 8.2, 0.0), 0.37, 0.21, dark);
            f.oval(b, at(1.7, 7.4, 0.0), 1.7, 0.35, 0.89, leaf);
        }
        item::JAM => {
            prism(b, x, y, z, 3.3, 6.2, 9, true, Color::rgb(139, 32, 61));
            prism(b, x, y, z + 1.4, 3.4, 3.1, 9, false, ivory);
            prism(b, x, y, z + 6.2, 3.5, 0.95, 9, true, red);
            for s in [-1.0f32, 1.0] {
                f.oval(b, at(0.0, 3.0, 3.35 * s), 1.13, 1.12, 0.36, red);
            }
        }
        item::BERRIES => {
            for i in 0..5 {
                let a = i as f32 * 1.25664;
                let p = at(3.1 * cos(a), 1.0, 3.1 * sin(a));
                f.tilt(p, 0.32).oval(b, p, 2.7, 0.73, 1.6, leaf);
                f.oval(b, at(2.45 * cos(a), 2.3, 2.45 * sin(a)), 1.6, 1.7, 1.81, red);
            }
            f.oval(b, at(0.0, 3.8, 0.0), 1.8, 1.7, 1.8, Color::rgb(223, 58, 45));
        }
        item::MUSHROOMS => {
            for i in 0..3 {
                let a = i as f32 * 2.0944;
                let h = 5.2 - i as f32 * 1.1;
                let top = at(3.0 * cos(a), h, 3.0 * sin(a));
                link(b, at(2.5 * cos(a), 0.0, 2.5 * sin(a)), top, 1.2, 0.79, ivory);
                f.oval(b, top, 2.92, 1.1, 3.17, Color::rgb(163, 81, 39));
                f.oval(b, top + f.up * 0.007, 2.1, 1.19, 2.31, copper);
            }
        }
        item::TWINE => {
            prism(b, x, y, z, 3.9, 0.6, 8, true, dark);
            for i in 0..6 {
                prism(b, x, y, z + 0.6 + i as f64, 3.25, 1.0, 8, false, if i % 2 == 0 { ivory } else { Color::rgb(197, 154, 94) });
            }
            prism(b, x, y, z + 6.6, 3.9, 0.6, 8, true, dark);
            prism(b, x, y, z + 7.2, 1.35, 0.42, 8, true, copper);
        }
        item::TAPE => {
            // Annulus with an exposed cardboard core.
            for i in 0..10 {
                let a = i as f32 * 0.628319;
                let e = a + 0.628319;
                let p = |ang: f32, r: f32, h: f32| at(r * cos(ang), h, r * sin(ang));
                let core = p(a + 0.314, 3.3, 1.4);
                for r in [2.45f32, 4.75] {
                    quad_pts(b, p(a,r,0.0), p(e,r,0.0), p(e,r,3.0), p(a,r,3.0), core, if r < 3.0 { ivory } else { Color::rgb(79, 98, 112) });
                }
                quad_pts(b, p(a,2.45,3.0), p(e,2.45,3.0), p(e,4.75,3.0), p(a,4.75,3.0), core, silver);
            }
        }
        item::BATTERIES => {
            for s in [-1.0f32, 1.0] {
                let p = |a| at(a * s, 1.5, s * 1.64);
                link(b, p(-4.3), p(2.1), 1.55, 1.55, dark);
                link(b, p(2.1), p(4.1), 1.56, 1.56, copper);
                link(b, p(4.1), p(4.6), 0.66, 0.66, silver);
            }
        }
        _ => {
            f.oval(b, at(0.0, 1.73, 0.0), 5.1, 1.81, 3.74, Color::rgb(108, 198, 192));
            f.oval(b, at(0.0, 3.51, 0.0), 2.54, 0.18, 1.21, ivory);
        }
    }
}
