// Articulated quadrupeds. +X points down the muzzle, +Y up, +Z across the flanks.
// Feet follow distance travelled. Breathing, ears and tails have a separate idle phase.
use fang::batch::Batch;
use fang::color::Color;
use fang::math::{cos, sin, PI};
use crate::shapes::{link, Local};
use crate::wildlife::{Animal, DEER, FOX};

const INK: Color = Color { r: 39, g: 33, b: 33 };
const CREAM: Color = Color { r: 248, g: 229, b: 192 };
const CHESTNUT: Color = Color { r: 156, g: 89, b: 48 };
const FAWN: Color = Color { r: 184, g: 115, b: 63 };
const RUSSET: Color = Color { r: 207, g: 82, b: 30 };
const GREY: Color = Color { r: 153, g: 132, b: 111 };

pub fn draw(b: &mut Batch, a: &Animal, ox: f64, oy: f64) {
    let f = Local::new(a.x - ox, a.y - oy, a.z, a.yaw);
    let moving = (a.speed / 25.0).min(1.0);
    let bob = moving * sin(a.stride * 2.0) + (1.0 - moving) * sin(a.idle) * 0.25;
    if a.kind == DEER {
        deer(b, a, f, bob, moving);
    } else if a.kind == FOX {
        fox(b, a, f, bob, moving);
    } else {
        rabbit(b, a, f, moving);
    }
}

// Diagonal pairs take opposite phases. The hocks bend back and the forelegs fold forward.
fn legs(b: &mut Batch, a: &Animal, f: Local, h: f32, span: f32, width: f32, moving: f32, coat: Color) {
    let long = a.kind == DEER;
    let radius = if long { 2.72 } else { 1.72 };
    for side in [-1.0f32, 1.0] {
        for end in [-1.0f32, 1.0] {
            let phase = if side == end { a.stride } else { a.stride + PI };
            let swing = sin(phase) * moving * (if long { 8.3 } else { 5.1 });
            let lift = cos(phase).max(0.0) * moving * (if long { 5.4 } else { 3.0 });
            let x = span * end;
            let z = width * side;
            let hip = f.at(x, h, z);
            let knee = f.at(x + 0.42 * swing + end * (1.9 + 0.34 * lift), h * 0.52 + lift * 0.4, z);
            let foot = f.at(x + swing, 1.2 + lift, z);
            link(b, hip, knee, radius, radius * 0.51, coat);
            link(b, knee, foot, radius * 0.52, radius * 0.31, if long { CHESTNUT } else { INK });
            f.oval(b, f.at(x + swing + 0.53, 1.08 + lift, z), 1.83, 1.11, 1.18, INK);
        }
    }
}

fn deer(b: &mut Batch, a: &Animal, f: Local, bob: f32, moving: f32) {
    let h = 27.0 + bob;
    legs(b, a, f, h, 12.4, 3.85, moving, CHESTNUT);
    f.oval(b, f.at(0.0, h, 0.0), 21.2, 8.6, 7.8, FAWN);
    f.oval(b, f.at(-11.2, h, 0.0), 9.5, 8.9, 7.9, CHESTNUT);
    f.oval(b, f.at(12.0, h, 0.0), 7.3, 8.35, 7.44, FAWN);
    f.oval(b, f.at(1.0, h - 5.1, 0.0), 14.7, 4.3, 5.9, CREAM);
    let flag = if a.alarm > 0.0 { 7.0 } else { -3.7 };
    link(b, f.at(-18.0,h + 2.7,0.0), f.at(-22.1,h + 2.7 + flag,0.0), 2.7, 1.25, CREAM);
    let graze = (1.0 - moving) * (0.56 + 0.69 * cos(a.idle)).max(0.0).min(1.0);
    let neck = f.tilt(f.at(12.7,h + 1.8,0.0), 1.03 - 2.13 * graze);
    let head = f.tilt(neck.at(19.5,0.0,0.0), -0.24 - 0.95 * graze);
    link(b, neck.origin, head.origin, 6.25, 3.62, CHESTNUT);
    head.oval(b, head.origin, 6.15, 5.15, 4.8, FAWN);
    link(b, head.at(1.6,-0.7,0.0), head.at(8.7,-1.7,0.0), 3.98, 2.24, FAWN);
    head.oval(b, head.at(8.8,-1.2,0.0), 1.46, 1.48, 2.62, INK);
    for s in [-1.0f32, 1.0] {
        head.oval(b, head.at(2.2,0.66,s * 4.02), 1.0, 1.15, 0.69, INK);
        link(b, head.at(-2.3,2.0,s * 2.6), head.at(-6.2,6.6,s * 8.3), 2.02, 0.44, FAWN);
        let root = head.at(-0.7,3.2,s * 2.1);
        let fork = head.at(-3.2,9.7,s * 5.25);
        let horn = Color::rgb(204, 172, 124);
        link(b, root, fork, 1.0, 0.78, horn);
        link(b, fork, head.at(-2.6,15.0,s * 7.3), 0.78, 0.14, horn);
        link(b, fork, head.at(1.4,13.2,s * 5.6), 0.68, 0.13, horn);
        link(b, head.at(-1.9,6.5,s * 3.64), head.at(2.4,8.8,s * 4.2), 0.58, 0.12, horn);
    }
}

fn fox(b: &mut Batch, a: &Animal, f: Local, bob: f32, moving: f32) {
    let h = 12.6 + 0.72 * bob;
    legs(b, a, f, h, 7.2, 2.46, moving, RUSSET);
    f.oval(b, f.at(0.0,h,0.0), 13.3, 5.4, 5.1, RUSSET);
    f.oval(b, f.at(6.9,h - 1.2,0.0), 5.5, 4.79, 4.5, CREAM);
    let sway = sin(a.idle + moving * sin(a.stride)) * 4.0;
    let base = f.at(-9.0,h + 1.3,0.0);
    let mid = f.at(-18.0,h - 2.0,sway * 0.46);
    let end = f.at(-25.0,h - 4.2,sway);
    link(b, base, mid, 2.2, 4.06, RUSSET);
    link(b, mid, end, 4.06, 3.1, RUSSET);
    link(b, end, f.at(-30.0,h - 4.8 + moving * 3.5,sway), 3.14, 0.47, CREAM);
    let sniff = (1.0 - moving) * (0.5 + 0.5 * sin(a.idle * 2.0));
    let head = f.tilt(f.at(10.0,h + 3.46 - 6.0 * sniff,0.0), -0.11 - 0.72 * sniff);
    head.oval(b, head.origin, 6.0, 4.8, 5.5, RUSSET);
    link(b, head.at(1.8,-0.6,0.0), head.at(8.0,-1.0,0.0), 3.9, 1.04, RUSSET);
    head.oval(b, head.at(4.3,-2.1,0.0), 4.0, 1.58, 2.12, CREAM);
    head.oval(b, head.at(8.0,-0.92,0.0), 1.0, 0.92, 1.2, INK);
    for s in [-1.0f32, 1.0] {
        head.oval(b, head.at(2.67,0.74,4.23 * s), 0.93, 0.89, 0.83, INK);
        let tip = head.at(-2.5,9.0,s * 4.4);
        link(b, head.at(-1.8,2.8,s * 2.9), tip, 2.34, 0.21, INK);
        link(b, head.at(-1.2,2.6,s * 2.95), head.at(-1.9,7.68,s * 4.06), 1.73, 0.21, RUSSET);
    }
}

fn rabbit(b: &mut Batch, a: &Animal, f: Local, moving: f32) {
    let hop = moving * sin(a.stride).max(0.0);
    let h = 5.1 + 4.6 * hop;
    let sit = (1.0 - moving) * (0.5 + 0.5 * cos(a.idle));
    let body = f.tilt(f.at(0.0,h,0.0), 0.42 * sit + 0.25 * moving * cos(a.stride));
    body.oval(b, body.origin, 7.8, 4.9, 5.15, GREY);
    f.oval(b, f.at(-7.1,h + 0.4,0.0), 2.33, 2.5, 2.6, CREAM);
    let head = f.tilt(body.at(5.5,2.64,0.0), -0.2);
    head.oval(b, head.origin, 4.6, 3.71, 3.96, Color::rgb(174, 149, 121));
    head.oval(b, head.at(3.2,-1.0,0.0), 2.33, 1.56, 2.38, CREAM);
    head.oval(b, head.at(5.3,-0.55,0.0), 0.55, 0.46, 0.74, INK);
    for s in [-1.0f32, 1.0] {
        f.oval(b, f.at(-3.4,h - 0.78,s * 2.78), 4.03, 4.15, 2.48, GREY);
        for e in [-1.0f32, 1.0] {
            let paw = f.at(e * (4.0 + 2.55 * hop) + 1.03, 0.84 + hop * 4.0, s * 2.62);
            link(b, body.at(e * 3.6,0.0,s * 2.48), paw, 1.22, 0.75, GREY);
            f.oval(b, paw, 2.16, 0.88, 1.28, CREAM);
        }
        head.oval(b, head.at(1.67,0.52,s * 3.26), 0.78, 0.89, 0.72, INK);
        let ear = head.tilt(head.at(-1.3,2.4,s * 1.58), 1.86 + moving * 0.75 + s * 0.15 * sin(a.idle * 2.0));
        ear.oval(b, ear.at(3.86,0.0,0.0), 5.2, 1.45, 1.29, GREY);
        ear.oval(b, ear.at(4.25,-1.1,0.0), 3.5, 0.48, 0.83, Color::rgb(222, 153, 135));
    }
}
