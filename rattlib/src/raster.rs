// The software renderer of a draw list. Beside the picture it keeps, for every pixel, which call owns it, so that what `see` says
// is counted and not estimated: a call's pixels are those it covers when nothing else is there, its visible pixels those it owns
// in the finished picture.

use fang::frame::Framebuffer;
use fang::math::tan;

use crate::geom;
use crate::geom::{Segment, Span, TexTri, Tri};
use crate::image::{sprite_map, tinted, wrapped, Image};
use crate::list::{Assets, Cmd, DrawList, Kind};
use crate::types::{Color, Vec2, Vec3};

// What one call came to on the screen.
#[derive(Clone, Copy)]
pub struct Shape {
    pub pixels: u32, // covered when drawn alone
    pub shown: u32,  // owned in the finished picture
    pub x0: i32,     // the box of `pixels` (x1, y1 not included); zero when there are none
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
    pub depth: f32,     // 3D: distance to the centre along the camera's forward axis
    pub cut: bool,      // part of it is outside the screen or behind the camera
    pub behind: bool,   // 3D: all of it is behind the camera
    pub off: bool,      // all of it is outside the screen (or beyond the far limit)
    pub inside: bool,   // 3D: nothing of a solid faces the camera: the camera is inside it
    pub clear: bool,    // a picture: it has pixels on the screen and every one of them is clear
    // the box it would have on a boundless screen, in pixels; used to say where an invisible thing is
    pub wx0: i32,
    pub wy0: i32,
    pub wx1: i32,
    pub wy1: i32,
}

impl Shape {
    fn new() -> Shape {
        Shape { pixels: 0, shown: 0, x0: 0, y0: 0, x1: 0, y1: 0, depth: 0.0, cut: false, behind: false, off: false, inside: false, clear: false, wx0: 0, wy0: 0, wx1: 0, wy1: 0 }
    }
}

struct View {
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    eye: Vec3,
    tan_x: f32,
    tan_y: f32,
}

#[derive(Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
    inv: f32, // 1 / distance: linear across the screen, larger is nearer
}

pub struct Screen {
    pub fb: Framebuffer, // fb.depth holds 1 / distance, 0 where nothing 3D is
    pub owner: Vec<u32>, // the number of the call that owns each pixel, 0 for the background
    stamp: Vec<u32>,     // the last call that covered each pixel, so that a call counts a pixel once
    tris: Vec<Tri>,
    segs: Vec<Segment>,
    spans: Vec<Span>,
    textured: Vec<TexTri>,
    // of the call being drawn
    holes: bool, // a clear pixel of a picture was met
    tag: u32,
    probe: bool,
    found: Vec<u32>, // probing: the owners met
    count: u32,
    bx0: i32,
    by0: i32,
    bx1: i32,
    by1: i32,
    // the projected extent of the call being drawn
    ext: [f32; 4],
}

impl Screen {
    pub fn new(width: i32, height: i32) -> Screen {
        let n = (width * height) as usize;
        Screen {
            fb: Framebuffer::new(width, height),
            owner: vec![0; n],
            stamp: vec![0; n],
            tris: Vec::new(),
            segs: Vec::new(),
            spans: Vec::new(),
            textured: Vec::new(),
            holes: false,
            tag: 0,
            probe: false,
            found: Vec::new(),
            count: 0,
            bx0: 0,
            by0: 0,
            bx1: 0,
            by1: 0,
            ext: [0.0; 4],
        }
    }

    // One pixel of the call being drawn. `inv` below 0 marks a 2D pixel, which is always on top and leaves the depth alone.
    fn pixel(&mut self, x: i32, y: i32, inv: f32, c: Color) {
        let i = (y * self.fb.width + x) as usize;
        if self.stamp[i] != self.tag {
            self.stamp[i] = self.tag;
            self.count += 1;
            self.bx0 = self.bx0.min(x);
            self.by0 = self.by0.min(y);
            self.bx1 = self.bx1.max(x + 1);
            self.by1 = self.by1.max(y + 1);
            if self.probe {
                let o = self.owner[i];
                if !self.found.contains(&o) {
                    self.found.push(o);
                }
            }
        }
        if self.probe {
            return;
        }
        if inv >= 0.0 {
            if inv <= self.fb.depth[i] {
                return;
            }
            self.fb.depth[i] = inv;
        }
        self.owner[i] = self.tag;
        let o = i * 4;
        self.fb.color[o] = c.r;
        self.fb.color[o + 1] = c.g;
        self.fb.color[o + 2] = c.b;
        self.fb.color[o + 3] = 255;
    }

    fn extend(&mut self, x: f32, y: f32) {
        self.ext[0] = self.ext[0].min(x);
        self.ext[1] = self.ext[1].min(y);
        self.ext[2] = self.ext[2].max(x);
        self.ext[3] = self.ext[3].max(y);
    }

    // view space: x right, y up, z = distance along the forward axis
    fn to_view(v: &View, p: Vec3) -> Vec3 {
        let d = p - v.eye;
        Vec3::new(d.dot(v.right), d.dot(v.up), d.dot(v.forward))
    }

    fn project(&self, v: &View, q: Vec3) -> Point {
        let inv = 1.0 / q.z;
        Point {
            x: (q.x * inv / v.tan_x * 0.5 + 0.5) * (self.fb.width as f32),
            y: (0.5 - q.y * inv / v.tan_y * 0.5) * (self.fb.height as f32),
            inv: inv,
        }
    }

    // A triangle already in front of the near plane: depth is a plane over the screen.
    fn fill(&mut self, a: Point, b: Point, c: Point, color: Color) {
        let x1 = (b.x - a.x) as f64;
        let y1 = (b.y - a.y) as f64;
        let x2 = (c.x - a.x) as f64;
        let y2 = (c.y - a.y) as f64;
        let det = x1 * y2 - x2 * y1;
        if det.abs() < 1.0e-9 {
            return;
        }
        let z1 = (b.inv - a.inv) as f64;
        let z2 = (c.inv - a.inv) as f64;
        let dzx = (z1 * y2 - z2 * y1) / det;
        let dzy = (x1 * z2 - x2 * z1) / det;
        let mut spans = std::mem::take(&mut self.spans);
        spans.clear();
        geom::triangle_spans([a.x, b.x, c.x], [a.y, b.y, c.y], self.fb.width, self.fb.height, &mut spans);
        let far = 1.0 / geom::FAR;
        for s in 0..spans.len() {
            let sp = spans[s];
            let dy = (sp.y as f64) + 0.5 - (a.y as f64);
            for x in sp.x0..sp.x1 {
                let dx = (x as f64) + 0.5 - (a.x as f64);
                let inv = ((a.inv as f64) + dzx * dx + dzy * dy) as f32;
                if inv >= far {
                    self.pixel(x, sp.y, inv, color);
                }
            }
        }
        self.spans = spans;
    }

    fn triangle(&mut self, v: &View, t: &Tri) {
        let light = geom::LIGHT.normalized();
        let lit = (geom::AMBIENT + (1.0 - geom::AMBIENT) * t.n.dot(light).max(0.0)).min(1.0);
        let color = Color::rgb((t.color.r as f32 * lit + 0.5) as u8, (t.color.g as f32 * lit + 0.5) as u8, (t.color.b as f32 * lit + 0.5) as u8);
        let q = [Screen::to_view(v, t.a), Screen::to_view(v, t.b), Screen::to_view(v, t.c)];
        // clip against the near plane: at most four corners are left
        let mut poly = [Vec3::ZERO; 4];
        let mut n = 0;
        for i in 0..3 {
            let a = q[i];
            let b = q[(i + 1) % 3];
            let ina = a.z >= geom::NEAR;
            let inb = b.z >= geom::NEAR;
            if ina && n < 4 {
                poly[n] = a;
                n += 1;
            }
            if ina != inb && n < 4 {
                let k = (geom::NEAR - a.z) / (b.z - a.z);
                poly[n] = a + (b - a) * k;
                n += 1;
            }
        }
        if n < 3 {
            return;
        }
        let mut s = [Point { x: 0.0, y: 0.0, inv: 0.0 }; 4];
        for i in 0..n {
            s[i] = self.project(v, poly[i]);
            let (x, y) = (s[i].x, s[i].y);
            self.extend(x, y);
        }
        for i in 1..n - 1 {
            self.fill(s[0], s[i], s[i + 1], color);
        }
    }

    // ---- pictures: their own path, so that a program without them does none of this ----

    // A triangle in front of the near plane with a picture: 1 / distance and the picture position over distance are planes over
    // the screen. `lo` and `hi` are the corners' range in the picture, `light` what each channel is multiplied by.
    fn fill_textured(&mut self, p: [Point; 3], uv: [Vec2; 3], lo: Vec2, hi: Vec2, image: &Image, light: [f32; 3]) {
        let (a, b, c) = (p[0], p[1], p[2]);
        let x1 = (b.x - a.x) as f64;
        let y1 = (b.y - a.y) as f64;
        let x2 = (c.x - a.x) as f64;
        let y2 = (c.y - a.y) as f64;
        let det = x1 * y2 - x2 * y1;
        if det.abs() < 1.0e-9 {
            return;
        }
        let mut at_a = [0.0f64; 3];
        let mut dzx = [0.0f64; 3];
        let mut dzy = [0.0f64; 3];
        for k in 0..3 {
            let mut v = [0.0f64; 3];
            for i in 0..3 {
                let over = if k == 0 { 1.0 } else if k == 1 { uv[i].x } else { uv[i].y };
                v[i] = (p[i].inv as f64) * (over as f64);
            }
            let z1 = v[1] - v[0];
            let z2 = v[2] - v[0];
            at_a[k] = v[0];
            dzx[k] = (z1 * y2 - z2 * y1) / det;
            dzy[k] = (x1 * z2 - x2 * z1) / det;
        }
        let mut spans = std::mem::take(&mut self.spans);
        spans.clear();
        geom::triangle_spans([a.x, b.x, c.x], [a.y, b.y, c.y], self.fb.width, self.fb.height, &mut spans);
        let far = 1.0 / geom::FAR;
        for s in 0..spans.len() {
            let sp = spans[s];
            let dy = (sp.y as f64) + 0.5 - (a.y as f64);
            for x in sp.x0..sp.x1 {
                let dx = (x as f64) + 0.5 - (a.x as f64);
                let inv = at_a[0] + dzx[0] * dx + dzy[0] * dy;
                if (inv as f32) < far {
                    continue;
                }
                let u = ((at_a[1] + dzx[1] * dx + dzy[1] * dy) / inv) as f32;
                let v = ((at_a[2] + dzx[2] * dx + dzy[2] * dy) / inv) as f32;
                match image.texel(wrapped(u, lo.x, hi.x, image.width), wrapped(v, lo.y, hi.y, image.height)) {
                    Some(t) => {
                        let color = Color::rgb((t.r as f32 * light[0] + 0.5) as u8, (t.g as f32 * light[1] + 0.5) as u8, (t.b as f32 * light[2] + 0.5) as u8);
                        self.pixel(x, sp.y, inv as f32, color);
                    }
                    None => self.holes = true,
                }
            }
        }
        self.spans = spans;
    }

    // As triangle, for one with a picture.
    fn textured_triangle(&mut self, v: &View, t: &TexTri, image: &Image) {
        let lit = geom::shade(t.n);
        let light = [t.color.r as f32 / 255.0 * lit, t.color.g as f32 / 255.0 * lit, t.color.b as f32 / 255.0 * lit];
        let lo = Vec2::new(t.uv[0].x.min(t.uv[1].x).min(t.uv[2].x), t.uv[0].y.min(t.uv[1].y).min(t.uv[2].y));
        let hi = Vec2::new(t.uv[0].x.max(t.uv[1].x).max(t.uv[2].x), t.uv[0].y.max(t.uv[1].y).max(t.uv[2].y));
        let q = [Screen::to_view(v, t.a), Screen::to_view(v, t.b), Screen::to_view(v, t.c)];
        let mut poly = [Vec3::ZERO; 4];
        let mut places = [Vec2::new(0.0, 0.0); 4];
        let mut n = 0;
        for i in 0..3 {
            let a = q[i];
            let b = q[(i + 1) % 3];
            let ina = a.z >= geom::NEAR;
            let inb = b.z >= geom::NEAR;
            if ina && n < 4 {
                poly[n] = a;
                places[n] = t.uv[i];
                n += 1;
            }
            if ina != inb && n < 4 {
                let k = (geom::NEAR - a.z) / (b.z - a.z);
                poly[n] = a + (b - a) * k;
                places[n] = t.uv[i] + (t.uv[(i + 1) % 3] - t.uv[i]) * k;
                n += 1;
            }
        }
        if n < 3 {
            return;
        }
        let mut s = [Point { x: 0.0, y: 0.0, inv: 0.0 }; 4];
        for i in 0..n {
            s[i] = self.project(v, poly[i]);
            let (x, y) = (s[i].x, s[i].y);
            self.extend(x, y);
        }
        for i in 1..n - 1 {
            self.fill_textured([s[0], s[i], s[i + 1]], [places[0], places[i], places[i + 1]], lo, hi, image, light);
        }
    }

    fn sprite(&mut self, cmd: &Cmd, image: &Image) {
        let m = sprite_map(cmd);
        for y in m.y0.max(0)..m.y1.min(self.fb.height) {
            for x in m.x0.max(0)..m.x1.min(self.fb.width) {
                if let Some((u, v)) = m.at(x, y) {
                    match image.texel(u, v) {
                        Some(t) => self.pixel(x, y, -1.0, tinted(t, cmd.color)),
                        None => self.holes = true,
                    }
                }
            }
        }
    }

    fn segment(&mut self, v: &View, seg: &Segment, color: Color) {
        let mut a = Screen::to_view(v, seg.a);
        let mut b = Screen::to_view(v, seg.b);
        if a.z < geom::NEAR && b.z < geom::NEAR {
            return;
        }
        if a.z < geom::NEAR {
            a = a + (b - a) * ((geom::NEAR - a.z) / (b.z - a.z));
        }
        if b.z < geom::NEAR {
            b = b + (a - b) * ((geom::NEAR - b.z) / (a.z - b.z));
        }
        let p = self.project(v, a);
        let q = self.project(v, b);
        self.extend(p.x, p.y);
        self.extend(q.x, q.y);
        // cut to the screen (with a margin) before walking the pixels, so that a long line costs no more than a short one
        let w = self.fb.width as f32;
        let h = self.fb.height as f32;
        let mut t0 = 0.0f32;
        let mut t1 = 1.0f32;
        let d = [q.x - p.x, q.y - p.y];
        let edges = [(-d[0], p.x + 1.0), (d[0], w + 1.0 - p.x), (-d[1], p.y + 1.0), (d[1], h + 1.0 - p.y)];
        for i in 0..4 {
            let (den, num) = edges[i];
            if den == 0.0 {
                if num < 0.0 {
                    return;
                }
            } else {
                let t = num / den;
                if den < 0.0 {
                    t0 = t0.max(t);
                } else {
                    t1 = t1.min(t);
                }
            }
        }
        if !(t0 <= t1) {
            return;
        }
        let len = (d[0].abs().max(d[1].abs()) * (t1 - t0)).min(20000.0);
        let steps = geom::ceil_i(len).max(1);
        for i in 0..steps + 1 {
            let t = t0 + (t1 - t0) * (i as f32) / (steps as f32);
            let x = geom::floor_i(p.x + d[0] * t);
            let y = geom::floor_i(p.y + d[1] * t);
            let inv = p.inv + (q.inv - p.inv) * t;
            if x >= 0 && y >= 0 && x < self.fb.width && y < self.fb.height && inv >= 1.0 / geom::FAR {
                // a little nearer than it is, so that a line drawn on a face is not lost in it
                self.pixel(x, y, inv * 1.002, color);
            }
        }
    }

    // Draws call `cmd` as number `tag`. Returns what it covers; `shown` is filled in later.
    fn call(&mut self, view: &View, cmd: &Cmd, assets: &Assets, tag: u32) -> Shape {
        self.tag = tag;
        self.count = 0;
        self.bx0 = self.fb.width;
        self.by0 = self.fb.height;
        self.bx1 = 0;
        self.by1 = 0;
        self.holes = false;
        let mut out = Shape::new();
        let w = self.fb.width;
        let h = self.fb.height;
        if cmd.kind.is_3d() {
            self.ext = [1.0e30, 1.0e30, -1.0e30, -1.0e30];
            let mut tris = std::mem::take(&mut self.tris);
            let mut segs = std::mem::take(&mut self.segs);
            tris.clear();
            segs.clear();
            let mut textured = std::mem::take(&mut self.textured);
            textured.clear();
            if cmd.image >= 0 {
                geom::textured_triangles(cmd, assets, view.eye, &mut textured);
            } else {
                geom::triangles(cmd, assets, view.eye, &mut tris);
            }
            geom::segments(cmd, &mut segs);
            let mut any_front = false;
            let mut any_behind = false;
            for t in 0..textured.len() {
                let q = [Screen::to_view(view, textured[t].a), Screen::to_view(view, textured[t].b), Screen::to_view(view, textured[t].c)];
                for k in 0..3 {
                    if q[k].z >= geom::NEAR {
                        any_front = true;
                    } else {
                        any_behind = true;
                    }
                }
                self.textured_triangle(view, &textured[t], &assets.images[cmd.image as usize]);
            }
            for t in 0..tris.len() {
                let q = [Screen::to_view(view, tris[t].a), Screen::to_view(view, tris[t].b), Screen::to_view(view, tris[t].c)];
                for k in 0..3 {
                    if q[k].z >= geom::NEAR {
                        any_front = true;
                    } else {
                        any_behind = true;
                    }
                }
                self.triangle(view, &tris[t]);
            }
            for s in 0..segs.len() {
                let qa = Screen::to_view(view, segs[s].a);
                let qb = Screen::to_view(view, segs[s].b);
                any_front = any_front || qa.z >= geom::NEAR || qb.z >= geom::NEAR;
                any_behind = any_behind || qa.z < geom::NEAR || qb.z < geom::NEAR;
                self.segment(view, &segs[s], cmd.color);
            }
            let center = if cmd.kind == Kind::Line3d { (cmd.pos + cmd.size) * 0.5 } else { cmd.pos };
            out.depth = Screen::to_view(view, center).z;
            // a solid with a size and no face towards the camera: the camera is inside it
            let solid = match cmd.kind {
                Kind::Cube => cmd.size.x > 0.0 && cmd.size.y > 0.0 && cmd.size.z > 0.0,
                Kind::Sphere => cmd.size.x > 0.0,
                Kind::Cylinder | Kind::Cone => cmd.size.x > 0.0 && cmd.size.y > 0.0,
                _ => false,
            };
            out.inside = solid && tris.is_empty() && textured.is_empty();
            self.textured = textured;
            out.behind = !out.inside && !any_front;
            out.cut = any_behind;
            if any_front && self.ext[0] <= self.ext[2] {
                let lim = 1.0e6f32;
                out.wx0 = geom::floor_i(self.ext[0].max(-lim).min(lim));
                out.wy0 = geom::floor_i(self.ext[1].max(-lim).min(lim));
                out.wx1 = geom::ceil_i(self.ext[2].max(-lim).min(lim));
                out.wy1 = geom::ceil_i(self.ext[3].max(-lim).min(lim));
                if self.ext[0] < 0.0 || self.ext[1] < 0.0 || self.ext[2] > w as f32 || self.ext[3] > h as f32 {
                    out.cut = true;
                }
                out.off = self.ext[2] <= 0.0 || self.ext[3] <= 0.0 || self.ext[0] >= w as f32 || self.ext[1] >= h as f32 || out.depth > geom::FAR;
            }
            self.tris = tris;
            self.segs = segs;
        } else {
            let mut spans = std::mem::take(&mut self.spans);
            spans.clear();
            geom::spans(cmd, w, h, &mut spans);
            for s in 0..spans.len() {
                let sp = spans[s];
                for x in sp.x0..sp.x1 {
                    self.pixel(x, sp.y, -1.0, cmd.color);
                }
            }
            self.spans = spans;
            if cmd.kind == Kind::Sprite {
                self.sprite(cmd, &assets.images[cmd.image as usize]);
            }
            let (x0, y0, x1, y1) = geom::bounds_2d(cmd);
            out.wx0 = x0;
            out.wy0 = y0;
            out.wx1 = x1;
            out.wy1 = y1;
            out.cut = x0 < 0 || y0 < 0 || x1 > w || y1 > h;
            out.off = x1 > x0 && y1 > y0 && (x1 <= 0 || y1 <= 0 || x0 >= w || y0 >= h);
        }
        out.pixels = self.count;
        out.clear = self.count == 0 && self.holes;
        if self.count > 0 {
            out.x0 = self.bx0;
            out.y0 = self.by0;
            out.x1 = self.bx1;
            out.y1 = self.by1;
        }
        out
    }

    fn view(&self, list: &DrawList) -> View {
        let cam = geom::camera(list.eye, list.target);
        let tan_y = tan(cam.fov_y * 0.5);
        let r = cam.right();
        let u = cam.up();
        let f = cam.forward();
        View {
            right: Vec3::new(r.x, r.y, r.z),
            up: Vec3::new(u.x, u.y, u.z),
            forward: Vec3::new(f.x, f.y, f.z),
            eye: list.eye,
            tan_x: tan_y * (self.fb.width as f32) / (self.fb.height as f32),
            tan_y: tan_y,
        }
    }

    // Draws the whole list: the 3D calls first (by depth), then the 2D calls on top in the order they were made. `shapes` gets one
    // entry a call, in the list's order.
    pub fn draw(&mut self, list: &DrawList, assets: &Assets, shapes: &mut Vec<Shape>) {
        let n = (self.fb.width * self.fb.height) as usize;
        for i in 0..n {
            let o = i * 4;
            self.fb.color[o] = list.clear.r;
            self.fb.color[o + 1] = list.clear.g;
            self.fb.color[o + 2] = list.clear.b;
            self.fb.color[o + 3] = 255;
            self.fb.depth[i] = 0.0;
            self.owner[i] = 0;
            self.stamp[i] = 0;
        }
        shapes.clear();
        for _ in 0..list.cmds.len() {
            shapes.push(Shape::new());
        }
        let view = self.view(list);
        self.probe = false;
        for pass in 0..2 {
            for i in 0..list.cmds.len() {
                if list.cmds[i].kind.is_3d() == (pass == 0) {
                    shapes[i] = self.call(&view, &list.cmds[i], assets, i as u32 + 1);
                }
            }
        }
        for i in 0..n {
            let o = self.owner[i];
            if o != 0 {
                shapes[o as usize - 1].shown += 1;
            }
        }
    }

    // Which calls own the pixels that call `i` covers, as call numbers (0 is the background). Only for the picture just drawn.
    pub fn covering(&mut self, list: &DrawList, assets: &Assets, i: usize) -> Vec<u32> {
        let view = self.view(list);
        self.probe = true;
        self.found.clear();
        // a tag no call has, so that the stamps of the drawing do not count
        self.call(&view, &list.cmds[i], assets, 0x8000_0000 + i as u32);
        self.probe = false;
        std::mem::take(&mut self.found)
    }
}
