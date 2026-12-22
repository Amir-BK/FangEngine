// Pictures: made from rows of characters, from colours or from a PNG file, drawn as sprites (2D) or worn by a cube, plane or mesh.
// The software renderer and rattlib-vk both take where each pixel reads its picture from the functions here, so that the two agree.

use fang::math::{cos, sin};

use crate::app::App;
use crate::draw::MeshId;
use crate::list::{Cmd, Kind};
use crate::png;
use crate::report::*;
use crate::types::{Color, Vec2, Vec3};

pub const MAX_SIDE: i32 = 2048; // of a picture, in pixels
const MAX_IMAGES: usize = 1024;
const MAX_PIXELS: usize = 1 << 24; // of all pictures together
const MAX_FILE: u64 = 1 << 26; // of a PNG file, in bytes
const MAX_REPEATS: f32 = 1000.0; // of a picture across a mesh

// A picture made by app.image, app.image_text or app.load_image.
#[derive(Clone, Copy)]
pub struct ImageId(pub usize);

// The pixels of a picture, rows from the top: red, green, blue, alpha. Alpha below 128 is clear.
pub struct Image {
    pub width: i32,
    pub height: i32,
    pub rgba: Vec<u8>,
}

impl Image {
    fn blank(width: i32, height: i32) -> Image {
        Image { width: width, height: height, rgba: vec![0; (width * height) as usize * 4] }
    }

    fn put(&mut self, x: i32, y: i32, c: Color) {
        let o = ((y * self.width + x) * 4) as usize;
        self.rgba[o] = c.r;
        self.rgba[o + 1] = c.g;
        self.rgba[o + 2] = c.b;
        self.rgba[o + 3] = 255;
    }

    // The colour of pixel (x, y), which is inside the picture; None where it is clear.
    pub fn texel(&self, x: i32, y: i32) -> Option<Color> {
        let o = ((y * self.width + x) * 4) as usize;
        if self.rgba[o + 3] < 128 {
            return None;
        }
        Some(Color::rgb(self.rgba[o], self.rgba[o + 1], self.rgba[o + 2]))
    }
}

// What was said before the next draw call.
#[derive(Clone, Copy)]
pub(crate) struct Extras {
    part: Option<[i32; 4]>,
    flip: Option<[bool; 2]>,
    angle: Option<f32>,
    tint: Option<Color>,
    texture: Option<usize>,
}

impl Extras {
    pub(crate) fn none() -> Extras {
        Extras { part: None, flip: None, angle: None, tint: None, texture: None }
    }

    // The calls that are waiting, by name.
    pub(crate) fn waiting(&self) -> Vec<&'static str> {
        let mut v: Vec<&'static str> = Vec::new();
        if self.part.is_some() {
            v.push("part");
        }
        if self.flip.is_some() {
            v.push("flip");
        }
        if self.angle.is_some() {
            v.push("rotate");
        }
        if self.tint.is_some() {
            v.push("tint");
        }
        if self.texture.is_some() {
            v.push("texture");
        }
        v
    }
}

// ---------------------------------------------------------------- where each pixel of a sprite reads from

// A sprite on the screen: the box of pixels x0..x1, y0..y1 it may cover; the place in the picture (in picture pixels) that screen
// pixel (x, y) reads, (u + ux * x + uy * y, v + vx * x + vy * y); and the rectangle u0, v0, u1, v1 of the picture outside which
// nothing is drawn. picture.frag does the same sum, in the same order, so that the two renderers read the same picture pixel.
#[derive(Clone, Copy)]
pub struct SpriteMap {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
    pub u: f32,
    pub v: f32,
    pub ux: f32,
    pub uy: f32,
    pub vx: f32,
    pub vy: f32,
    pub rect: [i32; 4],
}

impl SpriteMap {
    // The picture pixel that screen pixel (x, y) of the box shows, if any.
    pub fn at(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        let u = self.u + self.ux * x as f32 + self.uy * y as f32;
        let v = self.v + self.vx * x as f32 + self.vy * y as f32;
        if u < self.rect[0] as f32 || v < self.rect[1] as f32 || u >= self.rect[2] as f32 || v >= self.rect[3] as f32 {
            return None;
        }
        Some((u.floor() as i32, v.floor() as i32))
    }
}

// Of a sprite call: p = x, y, scale; src = the part of the picture.
pub fn sprite_map(cmd: &Cmd) -> SpriteMap {
    let scale = cmd.p[2] as f32;
    let (sx, sy, sw, sh) = (cmd.src[0], cmd.src[1], cmd.src[2] as f32, cmd.src[3] as f32);
    let mut c = cos(cmd.angle);
    let mut s = sin(cmd.angle);
    // a quarter turn is exact
    if c.abs() < 1.0e-4 {
        c = 0.0;
        s = if s < 0.0 { -1.0 } else { 1.0 };
    } else if s.abs() < 1.0e-4 {
        s = 0.0;
        c = if c < 0.0 { -1.0 } else { 1.0 };
    }
    let quarter = c == 0.0 || s == 0.0;
    let wide = (c.abs() * sw + s.abs() * sh) * scale;
    let high = (s.abs() * sw + c.abs() * sh) * scale;
    let mut cx = cmd.p[0] as f32 + sw * scale * 0.5;
    let mut cy = cmd.p[1] as f32 + sh * scale * 0.5;
    let x0 = (cx - wide * 0.5).floor() as i32;
    let y0 = (cy - high * 0.5).floor() as i32;
    let x1;
    let y1;
    if quarter {
        // the box starts on a whole pixel, so that no pixel centre falls between two picture pixels
        x1 = x0 + wide as i32;
        y1 = y0 + high as i32;
        cx = x0 as f32 + wide * 0.5;
        cy = y0 as f32 + high * 0.5;
    } else {
        x1 = -((-(cx + wide * 0.5)).floor() as i32);
        y1 = -((-(cy + high * 0.5)).floor() as i32);
    }
    // worked out at the first pixel of the box that can be on the screen, so that the numbers stay small
    let ax = x0.max(0);
    let ay = y0.max(0);
    let dx = ax as f32 + 0.5 - cx;
    let dy = ay as f32 + 0.5 - cy;
    // the turn is counterclockwise on the screen; this is its undoing, then the flips
    let mut lu = (dx * c - dy * s) / scale + sw * 0.5;
    let mut lv = (dx * s + dy * c) / scale + sh * 0.5;
    let mut ux = c / scale;
    let mut uy = -s / scale;
    let mut vx = s / scale;
    let mut vy = c / scale;
    if cmd.flip[0] {
        lu = sw - lu;
        ux = -ux;
        uy = -uy;
    }
    if cmd.flip[1] {
        lv = sh - lv;
        vx = -vx;
        vy = -vy;
    }
    let u = sx as f32 + lu - ux * ax as f32 - uy * ay as f32;
    let v = sy as f32 + lv - vx * ax as f32 - vy * ay as f32;
    SpriteMap { x0: x0, y0: y0, x1: x1, y1: y1, u: u, v: v, ux: ux, uy: uy, vx: vx, vy: vy, rect: [sx, sy, sx + cmd.src[2], sy + cmd.src[3]] }
}

// The picture pixel at (u, v) on a triangle whose corners span lo..hi: held inside the triangle's own range (a pixel centre on an edge
// may read a hair outside it), then repeated over the picture.
pub fn wrapped(u: f32, lo: f32, hi: f32, size: i32) -> i32 {
    let low = lo + 0.001;
    let high = (hi - 0.001).max(low);
    (u.max(low).min(high).floor() as i32).rem_euclid(size)
}

// A colour of a picture times a tint: white keeps it.
pub fn tinted(c: Color, tint: Color) -> Color {
    Color::rgb(((c.r as u32 * tint.r as u32 + 127) / 255) as u8, ((c.g as u32 * tint.g as u32 + 127) / 255) as u8, ((c.b as u32 * tint.b as u32 + 127) / 255) as u8)
}

impl App {
    fn picture_warn(&self, kind: &'static str, name: &str, detail: &str) {
        self.report.borrow_mut().warn(self.frame, kind, name, detail);
    }

    // ---- making pictures, before the loop ----

    fn keep(&mut self, image: Image) -> ImageId {
        let mut pixels = (image.width * image.height) as usize;
        for i in 0..self.assets.images.len() {
            pixels += (self.assets.images[i].width * self.assets.images[i].height) as usize;
        }
        if self.assets.images.len() >= MAX_IMAGES || (pixels > MAX_PIXELS && !self.assets.images.is_empty()) {
            let d = format!("more than {} pictures or {} pixels of pictures: make each picture once, before the loop", MAX_IMAGES, MAX_PIXELS);
            self.picture_warn(WARN_ARGUMENT, "pictures", &d);
            return ImageId(self.assets.images.len() - 1);
        }
        self.assets.images.push(image);
        ImageId(self.assets.images.len() - 1)
    }

    // What a call that cannot make its picture gives instead: one magenta pixel.
    fn broken_picture(&mut self, detail: &str) -> ImageId {
        let name = format!("image{}", self.assets.images.len());
        self.picture_warn(WARN_ARGUMENT, &name, detail);
        let mut image = Image::blank(1, 1);
        image.put(0, 0, Color::rgb(255, 0, 255));
        self.keep(image)
    }

    // A picture of width x height pixels, row by row from the top; None is clear.
    pub fn image(&mut self, width: i32, height: i32, pixels: &[Option<Color>]) -> ImageId {
        if width < 1 || height < 1 || width > MAX_SIDE || height > MAX_SIDE {
            let d = format!("image({}, {}, ...): the width and the height are each from 1 to {}", width, height, MAX_SIDE);
            return self.broken_picture(&d);
        }
        if pixels.len() != (width * height) as usize {
            let d = format!("image({}, {}, ...) got {} pixels; it needs width * height = {}, row by row from the top", width, height, pixels.len(), width * height);
            return self.broken_picture(&d);
        }
        let mut image = Image::blank(width, height);
        for y in 0..height {
            for x in 0..width {
                if let Some(c) = pixels[(y * width + x) as usize] {
                    image.put(x, y, c);
                }
            }
        }
        self.keep(image)
    }

    // A picture drawn in text: one character a pixel, one string a row. '.' and space are clear; every other character has its
    // colour in `colors`.
    pub fn image_text(&mut self, rows: &[&str], colors: &[(char, Color)]) -> ImageId {
        let name = format!("image{}", self.assets.images.len());
        let mut width = 0i32;
        for y in 0..rows.len() {
            width = width.max(rows[y].chars().count().min(100000) as i32);
        }
        if rows.is_empty() || width == 0 || width > MAX_SIDE || rows.len() > MAX_SIDE as usize {
            let d = format!("image_text got {} rows, the longest of {} characters: give 1 to {} rows of 1 to {} characters", rows.len(), width, MAX_SIDE, MAX_SIDE);
            return self.broken_picture(&d);
        }
        for i in 0..colors.len() {
            if colors[i].0 == '.' || colors[i].0 == ' ' {
                let d = format!("image_text: '{}' is always clear; give the colour another character", colors[i].0);
                self.picture_warn(WARN_ARGUMENT, &name, &d);
            }
            for k in 0..i {
                if colors[k].0 == colors[i].0 {
                    let d = format!("image_text: '{}' is given two colours", colors[i].0);
                    self.picture_warn(WARN_ARGUMENT, &name, &d);
                }
            }
        }
        let height = rows.len() as i32;
        let mut image = Image::blank(width, height);
        for y in 0..height {
            let mut x = 0;
            for ch in rows[y as usize].chars() {
                if ch != '.' && ch != ' ' {
                    let mut found = false;
                    for i in 0..colors.len() {
                        if colors[i].0 == ch {
                            image.put(x, y, colors[i].1);
                            found = true;
                            break;
                        }
                    }
                    if !found {
                        let d = format!("image_text: row {} has '{}', which is not in the list of colours; add ('{}', color) or use '.' for clear", y, ch, ch);
                        self.picture_warn(WARN_ARGUMENT, &name, &d);
                    }
                }
                x += 1;
            }
            if x != width {
                let d = format!("image_text: row {} has {} characters and the longest has {}; make the rows the same length ('.' is clear)", y, x, width);
                self.picture_warn(WARN_ARGUMENT, &name, &d);
            }
        }
        self.keep(image)
    }

    // A PNG file, by a path from the folder the program is run from. One that is missing or cannot be read ends the run (status 2).
    pub fn load_image(&mut self, path: &str) -> ImageId {
        match read_png(path) {
            Ok(image) => self.keep(image),
            Err(e) => {
                let problem = format!("load_image({}): {}", quoted(path), e);
                self.give_up(&problem);
                self.keep(Image::blank(1, 1))
            }
        }
    }

    // The width and height of a picture in pixels.
    pub fn image_size(&self, image: ImageId) -> (i32, i32) {
        if image.0 >= self.assets.images.len() {
            let d = format!("image_size({}): there is no such picture; use what app.image, image_text or load_image returned", image.0);
            self.picture_warn(WARN_ARGUMENT, "", &d);
            return (0, 0);
        }
        (self.assets.images[image.0].width, self.assets.images[image.0].height)
    }

    // ---- what is said before a draw call ----

    // The next sprite draws only the w x h pixels of its picture from (x, y): one frame or tile of a sheet.
    pub fn part(&self, x: i32, y: i32, w: i32, h: i32) -> &App {
        self.rec.borrow_mut().extras.part = Some([x, y, w, h]);
        self
    }

    // The next sprite is mirrored left to right (x), upside down (y), or both.
    pub fn flip(&self, x: bool, y: bool) -> &App {
        self.rec.borrow_mut().extras.flip = Some([x, y]);
        self
    }

    // The next sprite is turned about its middle, counterclockwise on the screen, in radians.
    pub fn rotate(&self, angle: f32) -> &App {
        self.rec.borrow_mut().extras.angle = Some(angle);
        self
    }

    // The next sprite's colours are multiplied by this one.
    pub fn tint(&self, color: Color) -> &App {
        self.rec.borrow_mut().extras.tint = Some(color);
        self
    }

    // The next cube, plane or draw_mesh wears the picture; the colour of that call multiplies it (WHITE keeps it).
    pub fn texture(&self, image: ImageId) -> &App {
        if image.0 >= self.assets.images.len() {
            let d = format!("texture({}): there is no such picture; use what app.image, image_text or load_image returned", image.0);
            self.picture_warn(WARN_ARGUMENT, "", &d);
            return self;
        }
        self.rec.borrow_mut().extras.texture = Some(image.0);
        self
    }

    // ---- drawing ----

    // The picture with its top left corner at x, y, each of its pixels scale x scale pixels of the screen.
    pub fn sprite(&self, image: ImageId, x: i32, y: i32, scale: i32) {
        let extras = {
            let mut rec = self.rec.borrow_mut();
            let e = rec.extras;
            rec.extras = Extras::none();
            rec.extras.texture = e.texture; // add() says that this one is in the wrong place
            e
        };
        if image.0 >= self.assets.images.len() {
            let d = format!("sprite({}, ...): there is no such picture; use what app.image, image_text or load_image returned", image.0);
            return self.refuse(&d);
        }
        if scale < 1 || scale > 64 {
            let d = format!("sprite(scale={}): the scale is from 1 to 64 (screen pixels per picture pixel)", scale);
            self.picture_warn(WARN_ARGUMENT, &self.waiting(), &d);
        }
        let w = self.assets.images[image.0].width;
        let h = self.assets.images[image.0].height;
        let src = match extras.part {
            Some(p) => p,
            None => [0, 0, w, h],
        };
        if src[0] < 0 || src[1] < 0 || src[2] < 1 || src[3] < 1 || src[0] > w - src[2] || src[1] > h - src[3] {
            let d = format!("part({}, {}, {}, {}) is not inside the picture, which is {}x{}: part takes x, y, width, height in picture pixels", src[0], src[1], src[2], src[3], w, h);
            return self.refuse(&d);
        }
        let angle = match extras.angle {
            Some(a) => a,
            None => 0.0,
        };
        if !(angle - angle == 0.0) {
            // one warning, not a bad argument as well: the call is dropped here as refuse() drops one
            let name = {
                let mut rec = self.rec.borrow_mut();
                rec.turn = None;
                rec.extras = Extras::none();
                std::mem::take(&mut rec.name)
            };
            self.picture_warn(WARN_NAN, &name, "rotate() got an angle that is not a number, so the sprite is not drawn; look for a division by zero");
            return;
        }
        let mut cmd = Cmd::new(Kind::Sprite, match extras.tint {
            Some(c) => c,
            None => Color::WHITE,
        });
        cmd.p = [x.max(-1_000_000).min(1_000_000), y.max(-1_000_000).min(1_000_000), scale.max(1).min(64), 0, 0, 0];
        cmd.image = image.0 as i32;
        cmd.src = src;
        cmd.flip = match extras.flip {
            Some(f) => f,
            None => [false, false],
        };
        cmd.angle = angle;
        self.add(cmd);
    }

    // As mesh, with the place in the picture of every corner: (0, 0) is the picture's top left, (1, 1) its bottom right; beyond
    // that it repeats.
    pub fn mesh_uv(&mut self, corners: &[Vec3], uvs: &[Vec2]) -> MeshId {
        let id = self.mesh(corners);
        if uvs.len() != corners.len() {
            let d = format!("mesh_uv() got {} corners and {} picture positions: give one for each corner", corners.len(), uvs.len());
            self.picture_warn(WARN_ARGUMENT, "", &d);
            return id;
        }
        for i in 0..uvs.len() {
            if !(uvs[i].x.abs() <= MAX_REPEATS && uvs[i].y.abs() <= MAX_REPEATS) {
                let d = format!("mesh_uv() position {} is ({}, {}): they are numbers from -{} to {}", i, uvs[i].x, uvs[i].y, MAX_REPEATS, MAX_REPEATS);
                self.picture_warn(WARN_ARGUMENT, "", &d);
                return id;
            }
        }
        let mut v: Vec<Vec2> = Vec::new();
        v.extend_from_slice(uvs);
        self.assets.uvs[id.0] = v;
        id
    }

    // Takes what was said before this call. What does not fit the call is warned about and dropped.
    pub(crate) fn dress(&self, extras: Extras, cmd: &mut Cmd) {
        let words = extras.waiting();
        for i in 0..words.len() {
            if words[i] != "texture" {
                let d = format!("{}() before {}: it goes before app.sprite", words[i], cmd.kind.word());
                self.picture_warn(WARN_ARGUMENT, &cmd.name, &d);
            }
        }
        let id = match extras.texture {
            Some(id) => id,
            None => return,
        };
        match cmd.kind {
            Kind::Cube | Kind::Plane => cmd.image = id as i32,
            Kind::Mesh => {
                let mesh = cmd.n as usize;
                if mesh < self.assets.uvs.len() && !self.assets.uvs[mesh].is_empty() {
                    cmd.image = id as i32;
                } else {
                    self.picture_warn(WARN_ARGUMENT, &cmd.name, "texture() before draw_mesh of a mesh without picture positions: make it with app.mesh_uv(&corners, &uvs)");
                }
            }
            Kind::Sprite => self.picture_warn(WARN_ARGUMENT, &cmd.name, "texture() before sprite: sprite takes its picture as its first argument"),
            _ => {
                let d = format!("texture() before {}: only cube, plane and draw_mesh wear a picture (2D: app.sprite)", cmd.kind.word());
                self.picture_warn(WARN_ARGUMENT, &cmd.name, &d);
            }
        }
    }
}

// A PNG file as a picture. A thing that is not an ordinary file, or a very large one, is not read at all.
pub fn read_png(path: &str) -> Result<Image, String> {
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) => return Err(format!("cannot read the file: {} (a path is from the folder the program is run from)", e)),
    };
    if !meta.is_file() {
        return Err("it is not a file".to_string());
    }
    if meta.len() > MAX_FILE {
        return Err(format!("the file has more than {} bytes", MAX_FILE));
    }
    match std::fs::read(path) {
        Ok(data) => png::decode(&data),
        Err(e) => Err(format!("cannot read the file: {}", e)),
    }
}
