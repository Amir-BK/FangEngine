// Mid-century prints. The page is 100 by 60, measured from the bottom left.
// Stack the inks just clear of one another within the depth of a picture frame.
use crate::gfx::Pal;
use crate::shapes::{quad_pts, tri_pts};
use fang::batch::Batch;
use fang::math::Vec3;

const PAPER: u32 = 0xe4d5ac;
const INK: u32 = 0x20354a;
const RED: u32 = 0xb53929;
const GOLD: u32 = 0xdea442;
const TEAL: u32 = 0x347673;
const SKY: u32 = 0x91b9ba;
const SNOW: u32 = 0xf2ead3;

struct Page<'a> {
    b: &'a mut Batch,
    pal: &'a Pal,
    o: Vec3,
    x: Vec3,
    y: Vec3,
    step: Vec3,
    inside: Vec3,
}

impl Page<'_> {
    fn at(&self, x: i32, y: i32) -> Vec3 {
        self.o + self.x * x as f32 + self.y * y as f32
    }

    fn tri(&mut self, c: u32, x: i32, y: i32, u: i32, v: i32, a: i32, h: i32) {
        let pts = (self.at(x, y), self.at(u, v), self.at(a, h));
        tri_pts(self.b, pts.0, pts.1, pts.2, self.inside, self.pal.hex(c));
        self.o = self.o + self.step;
    }

    fn quad(&mut self, c: u32, x: i32, y: i32, u: i32, v: i32, a: i32, h: i32, s: i32, t: i32) {
        let pts = (self.at(x, y), self.at(u, v), self.at(a, h), self.at(s, t));
        quad_pts(self.b, pts.0, pts.1, pts.2, pts.3, self.inside, self.pal.hex(c));
        self.o = self.o + self.step;
    }

    fn rect(&mut self, c: u32, x: i32, y: i32, u: i32, v: i32) {
        self.quad(c, x, y, u, y, u, v, x, v);
    }

    fn disc(&mut self, c: u32, x: i32, y: i32, r: i32) {
        let d = r * 2 / 5;
        let start = self.o;
        self.quad(c, x-r, y-d, x+r, y-d, x+r, y+d, x-r, y+d);
        self.o = start;
        self.quad(c, x-r, y+d, x+r, y+d, x+d, y+r, x-d, y+r);
        self.o = start;
        self.quad(c, x-d, y-r, x+d, y-r, x+r, y-d, x-r, y-d);
    }

    fn star(&mut self, c: u32, x: i32, y: i32) {
        self.tri(c, x-14, y+4, x+14, y+4, x, y-6);
        self.tri(c, x-9, y-12, x, y+14, x+4, y-2);
        self.tri(c, x+9, y-12, x, y+14, x-4, y-2);
    }
}

// Three corners of the paper and a point one game unit out from the first.
pub(crate) fn print(b: &mut Batch, pal: &Pal, design: u32, o: Vec3, right: Vec3, top: Vec3, front: Vec3) {
    let mut p = Page { b, pal, o, x: (right - o) * 0.01, y: (top - o) * (1.0 / 60.0),
        step: (front - o) * 0.045, inside: o - (front - o) * 10.0 };
    match design {
        0 => { // High Tatras
            p.rect(SKY, 0, 0, 100, 60);
            p.disc(GOLD, 77, 43, 11);
            p.tri(TEAL, 0, 9, 31, 47, 72, 9);
            p.tri(INK, 20, 6, 58, 55, 100, 6);
            p.tri(SNOW, 42, 34, 58, 55, 72, 39);
            p.tri(INK, 58, 55, 78, 13, 59, 36);
            p.rect(SNOW, 0, 0, 100, 10);
            p.tri(TEAL, 0, 0, 0, 19, 86, 0);
        }
        1 => { // Winter forest
            p.rect(PAPER, 0, 0, 100, 60);
            p.disc(RED, 34, 38, 16);
            p.tri(SKY, 0, 6, 100, 38, 100, 0);
            p.rect(SNOW, 0, 0, 100, 12);
            p.tri(TEAL, 6, 10, 21, 41, 36, 10);
            p.tri(INK, 24, 5, 45, 55, 66, 5);
            p.tri(TEAL, 59, 12, 73, 44, 87, 12);
            p.tri(INK, 71, 7, 83, 33, 95, 7);
        }
        2 => { // Village roofs
            p.rect(GOLD, 0, 0, 100, 60);
            p.disc(PAPER, 26, 42, 12);
            p.tri(TEAL, 0, 0, 100, 40, 100, 0);
            p.rect(SNOW, 54, 21, 65, 40);
            p.tri(INK, 51, 40, 60, 56, 68, 40);
            p.rect(PAPER, 15, 9, 49, 25);
            p.quad(RED, 9, 24, 20, 36, 41, 36, 53, 24);
            p.rect(INK, 22, 9, 29, 19);
            p.rect(TEAL, 35, 15, 42, 21);
            p.rect(SNOW, 49, 6, 82, 20);
            p.tri(RED, 44, 20, 65, 32, 87, 20);
            p.rect(INK, 61, 6, 69, 16);
        }
        3 => { // Regatta
            p.rect(SKY, 0, 0, 100, 60);
            p.disc(GOLD, 25, 39, 13);
            p.rect(TEAL, 0, 0, 100, 21);
            p.tri(SNOW, 18, 24, 51, 54, 51, 24);
            p.tri(RED, 54, 24, 54, 48, 74, 24);
            p.quad(INK, 14, 21, 80, 21, 70, 14, 26, 14);
            p.rect(SKY, 29, 9, 59, 11);
            p.rect(PAPER, 65, 5, 86, 7);
        }
        4 => { // Beacon
            p.rect(INK, 0, 0, 100, 60);
            p.tri(GOLD, 61, 42, 0, 54, 0, 21);
            p.rect(TEAL, 0, 0, 100, 14);
            p.tri(SKY, 0, 6, 100, 0, 100, 10);
            p.tri(INK, 33, 0, 68, 23, 100, 0);
            p.quad(SNOW, 55, 14, 74, 14, 69, 39, 60, 39);
            p.quad(RED, 57, 24, 72, 24, 71, 30, 58, 30);
            p.rect(RED, 56, 37, 73, 41);
            p.rect(PAPER, 60, 41, 69, 48);
            p.tri(RED, 54, 48, 65, 55, 75, 48);
        }
        5 => { // Mill
            p.rect(PAPER, 0, 0, 100, 60);
            p.tri(GOLD, 0, 5, 100, 32, 100, 0);
            p.tri(TEAL, 0, 0, 0, 24, 100, 0);
            p.quad(INK, 33, 9, 61, 9, 54, 38, 41, 38);
            p.tri(RED, 35, 35, 47, 46, 60, 35);
            p.quad(SNOW, 20, 51, 25, 56, 75, 21, 70, 16);
            p.quad(RED, 25, 16, 20, 21, 70, 56, 75, 51);
            p.disc(GOLD, 47, 36, 5);
        }
        6 => { // Pears and jug
            p.rect(TEAL, 0, 0, 100, 60);
            p.rect(INK, 0, 0, 100, 17);
            p.disc(PAPER, 62, 31, 16);
            p.disc(TEAL, 62, 31, 10);
            p.quad(SNOW, 25, 11, 55, 11, 60, 37, 29, 37);
            p.rect(SKY, 32, 36, 55, 49);
            p.tri(SNOW, 32, 39, 20, 49, 39, 49);
            p.disc(GOLD, 60, 15, 10);
            p.disc(RED, 78, 18, 12);
            p.tri(INK, 76, 28, 92, 37, 87, 29);
        }
        7 => { // May tulips
            p.rect(PAPER, 0, 0, 100, 60);
            p.rect(TEAL, 48, 17, 52, 43);
            p.tri(TEAL, 50, 13, 15, 35, 41, 28);
            p.tri(TEAL, 50, 13, 88, 35, 62, 29);
            p.quad(RED, 39, 33, 61, 33, 68, 54, 32, 54);
            p.tri(PAPER, 32, 54, 50, 54, 42, 44);
            p.tri(PAPER, 50, 54, 68, 54, 58, 44);
            p.quad(INK, 39, 6, 61, 6, 67, 20, 33, 20);
            p.rect(GOLD, 41, 11, 59, 14);
        }
        8 => { // Collective farm
            p.rect(GOLD, 0, 0, 100, 60);
            p.disc(SNOW, 76, 44, 12);
            p.rect(TEAL, 0, 0, 100, 14);
            p.rect(INK, 70, 27, 74, 44);
            p.rect(RED, 17, 17, 84, 33);
            p.rect(RED, 24, 30, 51, 49);
            p.rect(SKY, 29, 33, 46, 45);
            p.rect(INK, 20, 47, 55, 51);
            p.disc(INK, 30, 16, 14);
            p.disc(PAPER, 30, 16, 7);
            p.disc(INK, 75, 12, 9);
            p.disc(PAPER, 75, 12, 4);
        }
        9 => { // Harvest
            p.rect(RED, 0, 0, 100, 60);
            p.disc(GOLD, 72, 36, 19);
            p.quad(INK, 0, 0, 100, 0, 100, 16, 0, 7);
            p.quad(PAPER, 19, 4, 24, 4, 58, 54, 54, 54);
            p.tri(GOLD, 27, 15, 20, 34, 34, 25);
            p.tri(GOLD, 36, 28, 34, 47, 43, 38);
            p.tri(PAPER, 28, 14, 55, 21, 37, 24);
            p.tri(PAPER, 39, 30, 64, 37, 47, 40);
        }
        10 => { // Evening tram
            p.rect(INK, 0, 0, 100, 60);
            p.disc(PAPER, 78, 44, 11);
            p.rect(TEAL, 0, 15, 26, 42);
            p.rect(TEAL, 67, 11, 100, 28);
            p.tri(SKY, 18, 0, 53, 26, 84, 0);
            p.tri(RED, 28, 0, 53, 26, 72, 0);
            p.rect(INK, 44, 36, 47, 53);
            p.rect(GOLD, 0, 52, 100, 54);
            p.rect(RED, 22, 10, 67, 40);
            p.rect(PAPER, 25, 21, 64, 36);
            p.rect(INK, 43, 20, 46, 37);
            p.rect(GOLD, 29, 13, 36, 17);
            p.rect(GOLD, 54, 13, 61, 17);
        }
        11 => { // Railway
            p.rect(SKY, 0, 0, 100, 60);
            p.disc(RED, 23, 38, 16);
            p.tri(TEAL, 0, 12, 100, 40, 100, 12);
            p.rect(INK, 0, 0, 100, 14);
            p.quad(PAPER, 0, 13, 0, 25, 69, 40, 69, 13);
            p.quad(INK, 0, 19, 0, 22, 69, 35, 69, 26);
            p.rect(RED, 57, 13, 89, 40);
            p.rect(INK, 60, 24, 86, 35);
            p.disc(GOLD, 73, 18, 4);
            p.tri(SNOW, 38, 0, 63, 12, 69, 12);
            p.tri(SNOW, 100, 0, 82, 12, 77, 12);
        }
        12 => { // Cosmonautics
            p.rect(INK, 0, 0, 100, 60);
            p.disc(RED, 15, 9, 9);
            p.tri(GOLD, 3, 2, 40, 14, 33, 25);
            p.tri(RED, 22, 25, 50, 37, 46, 26);
            p.tri(RED, 51, 8, 65, 37, 51, 34);
            p.quad(SNOW, 31, 23, 45, 14, 79, 44, 67, 52);
            p.tri(RED, 67, 52, 88, 55, 79, 44);
            p.disc(TEAL, 59, 36, 6);
            p.rect(PAPER, 18, 41, 26, 43);
            p.rect(PAPER, 21, 38, 23, 46);
        }
        13 => { // First satellite
            p.rect(TEAL, 0, 0, 100, 60);
            p.disc(INK, 44, 29, 25);
            p.tri(PAPER, 16, 7, 65, 33, 72, 32);
            p.tri(PAPER, 31, 2, 68, 27, 70, 32);
            p.tri(GOLD, 10, 19, 69, 38, 66, 42);
            p.disc(SNOW, 70, 39, 13);
            p.tri(SKY, 57, 44, 77, 26, 60, 30);
            p.disc(RED, 72, 43, 4);
        }
        14 => { // Library
            p.rect(RED, 0, 0, 100, 60);
            p.disc(GOLD, 50, 37, 18);
            p.quad(INK, 6, 9, 50, 4, 94, 9, 50, 19);
            p.quad(PAPER, 10, 13, 50, 7, 50, 33, 10, 41);
            p.quad(SNOW, 51, 7, 90, 13, 90, 41, 51, 33);
            p.quad(TEAL, 16, 28, 43, 23, 43, 26, 16, 31);
            p.quad(TEAL, 16, 21, 37, 17, 37, 20, 16, 24);
        }
        15 => { // Geometry
            p.rect(PAPER, 0, 0, 100, 60);
            p.disc(RED, 25, 38, 16);
            p.tri(INK, 17, 7, 87, 7, 87, 54);
            p.tri(PAPER, 43, 14, 79, 14, 79, 38);
            p.quad(GOLD, 5, 8, 11, 3, 59, 48, 53, 54);
            p.tri(INK, 53, 54, 59, 48, 65, 57);
        }
        16 => { // Botany
            p.rect(TEAL, 0, 0, 100, 60);
            p.rect(PAPER, 48, 6, 51, 48);
            p.quad(GOLD, 50, 22, 29, 24, 13, 42, 37, 39);
            p.quad(SKY, 50, 14, 61, 31, 88, 37, 72, 17);
            p.quad(SNOW, 50, 32, 40, 46, 50, 57, 60, 46);
            p.tri(RED, 50, 32, 72, 51, 60, 35);
        }
        17 => { // Planetarium
            p.rect(INK, 0, 0, 100, 60);
            p.disc(GOLD, 51, 30, 22);
            p.quad(RED, 5, 12, 10, 7, 96, 45, 90, 51);
            p.quad(PAPER, 10, 7, 13, 5, 96, 42, 96, 45);
            p.disc(SKY, 16, 47, 6);
            p.disc(SNOW, 84, 13, 4);
        }
        18 => { // Pedestrian crossing
            p.rect(TEAL, 0, 0, 100, 60);
            p.quad(INK, 5, 0, 95, 0, 63, 60, 37, 60);
            p.quad(PAPER, 18, 6, 82, 6, 78, 13, 22, 13);
            p.quad(PAPER, 27, 19, 73, 19, 70, 25, 30, 25);
            p.quad(PAPER, 34, 30, 66, 30, 64, 35, 36, 35);
            p.tri(RED, 31, 35, 50, 58, 69, 35);
            p.tri(SNOW, 39, 38, 50, 52, 61, 38);
        }
        19 => { // Traffic signals
            p.rect(PAPER, 0, 0, 100, 60);
            p.tri(RED, 0, 60, 47, 60, 0, 5);
            p.tri(TEAL, 100, 0, 53, 0, 100, 55);
            p.rect(INK, 37, 3, 63, 57);
            p.disc(RED, 50, 47, 7);
            p.disc(GOLD, 50, 30, 7);
            p.disc(TEAL, 50, 13, 7);
        }
        20 => { // Duty shield
            p.rect(INK, 0, 0, 100, 60);
            p.quad(GOLD, 24, 51, 76, 51, 69, 19, 50, 4);
            p.tri(GOLD, 24, 51, 50, 4, 31, 19);
            p.quad(TEAL, 30, 46, 70, 46, 64, 22, 50, 10);
            p.tri(TEAL, 30, 46, 50, 10, 36, 22);
            p.star(PAPER, 50, 32);
        }
        21 => { // Night patrol
            p.rect(SKY, 0, 0, 100, 60);
            p.disc(PAPER, 25, 42, 13);
            p.rect(INK, 0, 0, 100, 15);
            p.rect(TEAL, 65, 15, 93, 40);
            p.rect(INK, 76, 15, 100, 32);
            p.rect(GOLD, 80, 22, 87, 27);
            p.quad(PAPER, 13, 10, 76, 10, 62, 31, 29, 31);
            p.rect(PAPER, 8, 9, 88, 21);
            p.rect(INK, 32, 21, 59, 28);
            p.rect(TEAL, 8, 13, 88, 17);
            p.rect(RED, 41, 31, 50, 36);
            p.disc(INK, 24, 9, 7);
            p.disc(INK, 70, 9, 7);
        }
        22 => { // Watchful eye
            p.rect(RED, 0, 0, 100, 60);
            p.quad(PAPER, 4, 30, 50, 52, 96, 30, 50, 8);
            p.disc(INK, 50, 30, 20);
            p.disc(SKY, 50, 30, 14);
            p.disc(INK, 50, 30, 9);
            p.disc(SNOW, 44, 36, 4);
        }
        23 => { // Traffic patrol
            p.rect(GOLD, 0, 0, 100, 60);
            p.quad(INK, 0, 0, 32, 0, 86, 60, 70, 60);
            p.quad(INK, 64, 0, 100, 0, 89, 60, 86, 60);
            p.tri(RED, 17, 13, 42, 56, 67, 13);
            p.tri(PAPER, 25, 17, 42, 48, 59, 17);
            p.rect(INK, 40, 27, 44, 40);
            p.rect(INK, 40, 20, 44, 24);
        }
        24 => { // Transmission
            p.rect(SKY, 0, 0, 100, 60);
            p.disc(GOLD, 27, 41, 14);
            p.rect(TEAL, 0, 0, 100, 10);
            p.tri(INK, 26, 4, 50, 57, 74, 4);
            p.tri(SKY, 34, 4, 50, 43, 66, 4);
            p.rect(INK, 21, 28, 79, 32);
            p.rect(INK, 29, 40, 71, 44);
            p.quad(RED, 42, 10, 50, 28, 57, 28, 51, 18);
            p.tri(RED, 46, 20, 40, 2, 59, 20);
        }
        25 => { // Cooling towers
            p.rect(INK, 0, 0, 100, 60);
            p.quad(SKY, 29, 36, 11, 60, 85, 60, 49, 36);
            p.rect(TEAL, 0, 0, 100, 14);
            p.quad(PAPER, 46, 10, 91, 10, 82, 26, 54, 26);
            p.quad(PAPER, 54, 26, 82, 26, 86, 44, 51, 44);
            p.quad(RED, 9, 5, 57, 5, 47, 18, 19, 18);
            p.quad(RED, 19, 18, 47, 18, 51, 36, 15, 36);
            p.rect(GOLD, 12, 33, 54, 37);
        }
        26 => { // Hydroelectric
            p.rect(TEAL, 0, 0, 100, 60);
            p.disc(GOLD, 77, 42, 13);
            p.tri(INK, 0, 0, 0, 54, 84, 0);
            p.quad(PAPER, 12, 44, 92, 32, 92, 10, 12, 10);
            p.quad(SKY, 20, 36, 33, 34, 47, 4, 28, 4);
            p.quad(SKY, 44, 32, 57, 30, 70, 4, 52, 4);
            p.quad(SKY, 67, 28, 79, 26, 92, 4, 75, 4);
            p.rect(SNOW, 0, 0, 100, 6);
        }
        27 => { // Chemistry
            p.rect(SKY, 0, 0, 100, 60);
            p.disc(TEAL, 28, 36, 18);
            p.quad(INK, 23, 6, 79, 6, 58, 35, 44, 35);
            p.rect(INK, 44, 34, 58, 52);
            p.rect(INK, 40, 50, 62, 54);
            p.quad(GOLD, 30, 10, 72, 10, 63, 23, 39, 23);
            p.disc(PAPER, 49, 18, 4);
            p.disc(SNOW, 55, 28, 3);
            p.disc(SNOW, 50, 39, 3);
        }
        28 => { // Microscope
            p.rect(PAPER, 0, 0, 100, 60);
            p.disc(GOLD, 62, 36, 18);
            p.disc(INK, 61, 28, 20);
            p.disc(GOLD, 61, 28, 12);
            p.rect(PAPER, 28, 23, 61, 32);
            p.quad(TEAL, 21, 46, 31, 55, 54, 34, 44, 25);
            p.quad(INK, 17, 44, 31, 58, 35, 54, 21, 40);
            p.rect(RED, 26, 19, 60, 23);
            p.rect(INK, 28, 5, 82, 12);
            p.disc(RED, 65, 37, 5);
        }
        29 => { // Cell culture
            p.rect(INK, 0, 0, 100, 60);
            p.disc(SKY, 50, 30, 27);
            p.disc(TEAL, 50, 30, 23);
            p.disc(GOLD, 41, 40, 7);
            p.disc(PAPER, 56, 21, 9);
            p.disc(RED, 62, 40, 5);
            p.disc(SKY, 38, 24, 4);
            p.disc(INK, 37, 41, 3);
            p.disc(INK, 58, 22, 4);
        }
        30 => { // Fire engine
            p.rect(GOLD, 0, 0, 100, 60);
            p.rect(INK, 0, 0, 100, 12);
            p.rect(RED, 9, 12, 90, 33);
            p.rect(RED, 60, 32, 86, 42);
            p.rect(PAPER, 65, 28, 83, 39);
            p.rect(PAPER, 14, 17, 55, 29);
            p.rect(INK, 14, 22, 55, 24);
            p.quad(INK, 10, 35, 61, 44, 61, 48, 10, 39);
            p.disc(INK, 24, 12, 9);
            p.disc(INK, 72, 12, 9);
            p.disc(PAPER, 24, 12, 4);
            p.disc(PAPER, 72, 12, 4);
        }
        31 => { // Forest fire
            p.rect(PAPER, 0, 0, 100, 60);
            p.tri(TEAL, 3, 5, 22, 50, 41, 5);
            p.tri(INK, 57, 5, 77, 45, 97, 5);
            p.tri(RED, 18, 5, 40, 39, 58, 5);
            p.tri(RED, 29, 5, 59, 58, 78, 5);
            p.tri(GOLD, 37, 5, 52, 33, 65, 5);
            p.rect(INK, 0, 0, 100, 7);
        }
        32 => { // Water brigade
            p.rect(TEAL, 0, 0, 100, 60);
            p.disc(INK, 50, 27, 23);
            p.disc(SKY, 50, 22, 16);
            p.tri(SKY, 34, 25, 50, 55, 66, 25);
            p.tri(SNOW, 38, 25, 47, 39, 42, 19);
            p.rect(PAPER, 5, 5, 95, 8);
            p.rect(SKY, 21, 1, 74, 3);
        }
        33 => { // Air corps
            p.rect(SKY, 0, 0, 100, 60);
            p.disc(GOLD, 30, 36, 19);
            p.tri(PAPER, 0, 1, 53, 20, 46, 26);
            p.tri(RED, 0, 10, 44, 24, 41, 29);
            p.tri(INK, 21, 25, 92, 49, 42, 19);
            p.tri(INK, 45, 27, 50, 4, 66, 36);
            p.tri(INK, 27, 24, 24, 39, 43, 31);
        }
        34 => { // Fleet
            p.rect(INK, 0, 0, 100, 60);
            p.disc(RED, 66, 40, 16);
            p.rect(TEAL, 0, 0, 100, 15);
            p.quad(PAPER, 12, 24, 91, 24, 78, 13, 27, 13);
            p.rect(SKY, 32, 24, 68, 31);
            p.rect(PAPER, 42, 31, 56, 39);
            p.rect(PAPER, 48, 38, 51, 54);
            p.tri(RED, 50, 54, 71, 49, 50, 44);
            p.tri(SKY, 0, 1, 100, 7, 100, 0);
        }
        35 => { // Banner
            p.rect(PAPER, 0, 0, 100, 60);
            p.tri(GOLD, 0, 0, 100, 60, 100, 0);
            p.quad(INK, 11, 3, 16, 3, 32, 56, 27, 56);
            p.quad(RED, 30, 55, 62, 46, 52, 15, 20, 24);
            p.quad(RED, 62, 46, 94, 54, 84, 23, 52, 15);
            p.star(GOLD, 42, 35);
        }
        _ => {}
    }
}
