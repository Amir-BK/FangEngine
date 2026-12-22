// The drawing calls of App: each adds one entry to the frame's draw list. Mistakes in the arguments are said at once.

use crate::app::App;
use crate::geom;
use crate::image::Extras;
use crate::list::{Cmd, Kind};
use crate::report::*;
use crate::types::{Color, Vec3};

// A mesh made by app.mesh.
#[derive(Clone, Copy)]
pub struct MeshId(pub usize);

const BIG: i32 = 1_000_000; // pixel arguments are held within this, so that no sum of them can overflow
const MAX_CALLS: usize = 20000;
const MAX_MESHES: usize = 4096;

fn finite(v: f32) -> bool {
    v - v == 0.0
}

fn finite3(v: Vec3) -> bool {
    finite(v.x) && finite(v.y) && finite(v.z)
}

fn held(v: i32) -> i32 {
    v.max(-BIG).min(BIG)
}

impl App {
    // Every drawing call takes &self, so that its arguments may ask the app things: app.name("x").rect(app.width() / 2, ...).

    fn warn(&self, kind: &'static str, name: &str, detail: &str) {
        self.report.borrow_mut().warn(self.frame, kind, name, detail);
    }

    // ---- the frame ----

    // Paints the whole screen one colour. It erases whatever was drawn before it in this frame, so it comes first in the loop.
    pub fn clear(&self, color: Color) {
        let mut rec = self.rec.borrow_mut();
        if !rec.cleared && !rec.list.cmds.is_empty() {
            let detail = format!("{} was drawn before clear() and is erased by it; call clear first in the loop", rec.list.cmds[0].kind.word());
            self.warn(WARN_CLEAR, &rec.list.cmds[0].name, &detail);
        }
        rec.cleared = true;
        rec.list.clear = color;
        rec.list.cmds.clear();
        rec.names.clear();
    }

    // ---- names and turning, for the next draw call ----

    pub fn name(&self, name: &str) -> &App {
        let mut rec = self.rec.borrow_mut();
        if !rec.name.is_empty() {
            let detail = format!("name(\"{}\") was not followed by a draw call before name(\"{}\")", rec.name, name);
            self.warn(WARN_ARGUMENT, &rec.name, &detail);
        }
        let mut clean = String::new();
        for ch in name.chars() {
            clean.push(if ch.is_whitespace() || ch == '=' || ch == '"' { '_' } else { ch });
        }
        if clean != name {
            let detail = format!("name(\"{}\") has a space, = or \" in it; it is written {}", name, clean);
            self.warn(WARN_ARGUMENT, &clean, &detail);
        }
        rec.name = clean;
        self
    }

    // name("coin") with a number: coin0, coin1, ... for things drawn in a loop.
    pub fn name_i(&self, name: &str, number: i32) -> &App {
        let full = format!("{}{}", name, number);
        self.name(&full)
    }

    // Turns the next 3D shape about its centre: yaw about +y, pitch about +x, roll about +z, in radians.
    pub fn turn(&self, yaw: f32, pitch: f32, roll: f32) -> &App {
        self.rec.borrow_mut().turn = Some(Vec3::new(yaw, pitch, roll));
        self
    }

    // Takes the name and the turn that wait for this call, and adds it to the list.
    pub(crate) fn add(&self, mut cmd: Cmd) {
        let mut rec = self.rec.borrow_mut();
        cmd.name = std::mem::take(&mut rec.name);
        if self.frame == 0 {
            // the first next() would wipe it
            let detail = format!("{} was called before the first app.next() and is not drawn; draw inside `while app.next()`", cmd.kind.word());
            self.warn(WARN_ARGUMENT, &cmd.name, &detail);
            rec.turn = None;
            rec.extras = Extras::none();
            return;
        }
        if let Some(turn) = rec.turn.take() {
            if cmd.kind.is_3d() {
                cmd.turn = turn;
            } else {
                let more = if cmd.kind == Kind::Sprite { " (app.rotate(angle) turns a sprite)" } else { "" };
                let detail = format!("turn() before {}: only 3D shapes turn{}", cmd.kind.word(), more);
                self.warn(WARN_ARGUMENT, &cmd.name, &detail);
            }
        }
        let extras = std::mem::replace(&mut rec.extras, Extras::none());
        self.dress(extras, &mut cmd);
        if !finite3(cmd.turn) || !finite3(cmd.pos) || !finite3(cmd.size) {
            let detail = format!(
                "{} got position ({}, {}, {}), size ({}, {}, {}) and turn ({}, {}, {}); it is not drawn; look for a division by zero",
                cmd.kind.word(),
                cmd.pos.x,
                cmd.pos.y,
                cmd.pos.z,
                cmd.size.x,
                cmd.size.y,
                cmd.size.z,
                cmd.turn.x,
                cmd.turn.y,
                cmd.turn.z
            );
            self.warn(WARN_NAN, &cmd.name, &detail);
            return;
        }
        if rec.list.cmds.len() >= MAX_CALLS {
            let detail = format!("more than {} draw calls in one frame; the rest are dropped (is clear() called in the loop?)", MAX_CALLS);
            self.warn(WARN_ARGUMENT, "", &detail);
            return;
        }
        if !cmd.name.is_empty() {
            let frame = self.frame;
            if rec.names.insert(cmd.name.clone(), frame).is_some() {
                let detail = format!("two draw calls in one frame are named \"{}\"; use name_i(\"{}\", i) to number them", cmd.name, cmd.name);
                self.warn(WARN_TWICE, &cmd.name, &detail);
            }
        }
        rec.list.cmds.push(cmd);
    }

    // A call that is not drawn: the name and the turn that waited for it are used up.
    pub(crate) fn refuse(&self, detail: &str) {
        let mut rec = self.rec.borrow_mut();
        let name = std::mem::take(&mut rec.name);
        rec.turn = None;
        rec.extras = Extras::none();
        self.warn(WARN_ARGUMENT, &name, detail);
    }

    fn add_2d(&self, kind: Kind, p: [i32; 6], color: Color) {
        let mut cmd = Cmd::new(kind, color);
        for i in 0..6 {
            cmd.p[i] = held(p[i]);
        }
        self.add(cmd);
    }

    pub(crate) fn waiting(&self) -> String {
        self.rec.borrow().name.clone()
    }

    // ---- 2D: pixels, x to the right, y down, from the top left corner ----

    pub fn rect(&self, x: i32, y: i32, w: i32, h: i32, color: Color) {
        if w < 0 || h < 0 {
            let d = format!("rect(x={}, y={}, w={}, h={}): width and height are not below 0; x, y is the top left corner", x, y, w, h);
            return self.refuse(&d);
        }
        self.add_2d(Kind::Rect, [x, y, w, h, 0, 0], color);
    }

    pub fn rect_outline(&self, x: i32, y: i32, w: i32, h: i32, color: Color) {
        if w < 0 || h < 0 {
            let d = format!("rect_outline(x={}, y={}, w={}, h={}): width and height are not below 0", x, y, w, h);
            return self.refuse(&d);
        }
        self.add_2d(Kind::RectOutline, [x, y, w, h, 0, 0], color);
    }

    pub fn line(&self, x1: i32, y1: i32, x2: i32, y2: i32, color: Color) {
        self.add_2d(Kind::Line, [x1, y1, x2, y2, 0, 0], color);
    }

    pub fn circle(&self, x: i32, y: i32, radius: i32, color: Color) {
        if radius < 0 {
            let d = format!("circle(x={}, y={}, radius={}): the radius is not below 0", x, y, radius);
            return self.refuse(&d);
        }
        self.add_2d(Kind::Circle, [x, y, radius, 0, 0, 0], color);
    }

    pub fn triangle(&self, x1: i32, y1: i32, x2: i32, y2: i32, x3: i32, y3: i32, color: Color) {
        self.add_2d(Kind::Triangle, [x1, y1, x2, y2, x3, y3], color);
    }

    // `text` with its top left corner at x, y. A font pixel is `scale` screen pixels; a character is 5 x 7 of them, 6 apart.
    pub fn text(&self, x: i32, y: i32, scale: i32, color: Color, text: &str) {
        if scale < 1 || scale > 64 {
            let d = format!("text(scale={}): the scale is from 1 to 64 (screen pixels per font pixel)", scale);
            self.warn(WARN_ARGUMENT, &self.waiting(), &d);
        }
        if text.is_empty() {
            // nothing to draw; a name says the author expects to see something
            if !self.waiting().is_empty() {
                return self.refuse("text(\"\") draws nothing, so the name is not listed; skip the call when there is nothing to say");
            }
            return;
        }
        for ch in text.chars() {
            if !geom::has_glyph(ch) {
                let d = format!("the font has no '{}' (in {}); it shows as a blank", ch, quoted(text));
                self.warn(WARN_GLYPH, &self.waiting(), &d);
                break;
            }
        }
        let mut cmd = Cmd::new(Kind::Text, color);
        cmd.p = [held(x), held(y), scale.max(1).min(64), 0, 0, 0];
        cmd.text = text.chars().take(1000).collect();
        self.add(cmd);
    }

    // A whole number, as text.
    pub fn number(&self, x: i32, y: i32, scale: i32, color: Color, value: i32) {
        let s = format!("{}", value);
        self.text(x, y, scale, color, &s);
    }

    pub fn text_width(&self, text: &str, scale: i32) -> i32 {
        geom::text_width(text, scale)
    }

    // ---- the camera of the 3D calls (one a frame: the last one set; it stays until set again) ----

    fn set_camera(&mut self, eye: Vec3, target: Vec3) {
        if !finite3(eye) || !finite3(target) {
            let d = format!("the camera got eye ({}, {}, {}) and target ({}, {}, {}); it stays as it was", eye.x, eye.y, eye.z, target.x, target.y, target.z);
            self.warn(WARN_NAN, "camera", &d);
            return;
        }
        if (target - eye).length() < 1.0e-6 {
            let d = format!("the camera's eye and target are the same point ({}, {}, {}); it stays as it was", eye.x, eye.y, eye.z);
            self.warn(WARN_ARGUMENT, "camera", &d);
            return;
        }
        let rec = self.rec.get_mut();
        rec.list.eye = eye;
        rec.list.target = target;
    }

    // The camera at `eye`, looking at `target`.
    pub fn camera_look(&mut self, eye: Vec3, target: Vec3) {
        self.following = false;
        self.set_camera(eye, target);
    }

    // The camera `distance` from `target`, looking at it. yaw 0 looks towards -z, a positive yaw moves the camera to the right
    // (+x); pitch 0 is level, a positive pitch lifts it to look down.
    pub fn camera_orbit(&mut self, target: Vec3, yaw: f32, pitch: f32, distance: f32) {
        let p = pitch.max(-1.5).min(1.5);
        let flat = fang::math::cos(p) * distance;
        let eye = target + Vec3::new(fang::math::sin(yaw) * flat, fang::math::sin(p) * distance, fang::math::cos(yaw) * flat);
        self.following = false;
        self.set_camera(eye, target);
    }

    // A camera that trails: it moves towards target + offset, `speed` of the way a second (5 is a soft follow, 0 does not move),
    // and looks at the target. The first call puts it straight there.
    pub fn camera_follow(&mut self, target: Vec3, offset: Vec3, speed: f32) {
        let want = target + offset;
        let mut eye = want;
        if self.following {
            let k = (speed * self.dt()).max(0.0).min(1.0);
            eye = self.trail + (want - self.trail) * k;
        }
        if finite3(eye) {
            self.following = true;
            self.trail = eye;
        }
        self.set_camera(eye, target);
    }

    // ---- 3D: x to the right, y up, z towards the default camera; positions are centres, sizes full, angles radians ----

    fn add_3d(&self, kind: Kind, pos: Vec3, size: Vec3, color: Color) {
        let mut cmd = Cmd::new(kind, color);
        cmd.pos = pos;
        cmd.size = size;
        self.add(cmd);
    }

    pub fn cube(&self, center: Vec3, size: Vec3, color: Color) {
        if size.x < 0.0 || size.y < 0.0 || size.z < 0.0 {
            let d = format!("cube(size=({}, {}, {})): sizes are full widths and not below 0", size.x, size.y, size.z);
            return self.refuse(&d);
        }
        self.add_3d(Kind::Cube, center, size, color);
    }

    pub fn sphere(&self, center: Vec3, radius: f32, color: Color) {
        if radius < 0.0 {
            let d = format!("sphere(radius={}): the radius is not below 0", radius);
            return self.refuse(&d);
        }
        self.add_3d(Kind::Sphere, center, Vec3::new(radius, 0.0, 0.0), color);
    }

    // Upright: `height` along y, centred on `center`.
    pub fn cylinder(&self, center: Vec3, radius: f32, height: f32, color: Color) {
        if radius < 0.0 || height < 0.0 {
            let d = format!("cylinder(radius={}, height={}): neither is below 0", radius, height);
            return self.refuse(&d);
        }
        self.add_3d(Kind::Cylinder, center, Vec3::new(radius, height, 0.0), color);
    }

    // As cylinder, with the point at +y.
    pub fn cone(&self, center: Vec3, radius: f32, height: f32, color: Color) {
        if radius < 0.0 || height < 0.0 {
            let d = format!("cone(radius={}, height={}): neither is below 0", radius, height);
            return self.refuse(&d);
        }
        self.add_3d(Kind::Cone, center, Vec3::new(radius, height, 0.0), color);
    }

    // A level rectangle of width_x by depth_z, seen from both sides.
    pub fn plane(&self, center: Vec3, width_x: f32, depth_z: f32, color: Color) {
        if width_x < 0.0 || depth_z < 0.0 {
            let d = format!("plane(width_x={}, depth_z={}): neither is below 0", width_x, depth_z);
            return self.refuse(&d);
        }
        self.add_3d(Kind::Plane, center, Vec3::new(width_x, 0.0, depth_z), color);
    }

    // Lines on a level square of cells x cells, each `spacing` wide.
    pub fn grid(&self, center: Vec3, cells: i32, spacing: f32, color: Color) {
        if cells < 1 || cells > 200 || spacing < 0.0 {
            let d = format!("grid(cells={}, spacing={}): cells is from 1 to 200 and spacing is not below 0", cells, spacing);
            return self.refuse(&d);
        }
        let mut cmd = Cmd::new(Kind::Grid, color);
        cmd.pos = center;
        cmd.size = Vec3::new(spacing, 0.0, 0.0);
        cmd.n = cells;
        self.add(cmd);
    }

    pub fn line3d(&self, from: Vec3, to: Vec3, color: Color) {
        self.add_3d(Kind::Line3d, from, to, color);
    }

    // A shape of triangles, three corners each, about its own origin. Make it once, before the loop. Both sides show, so the
    // order of the corners does not matter.
    pub fn mesh(&mut self, corners: &[Vec3]) -> MeshId {
        if corners.len() % 3 != 0 || corners.is_empty() {
            let d = format!("mesh() got {} corners: give three for each triangle", corners.len());
            self.warn(WARN_ARGUMENT, "", &d);
        }
        for i in 0..corners.len() {
            if !finite3(corners[i]) {
                let d = format!("mesh() corner {} is ({}, {}, {})", i, corners[i].x, corners[i].y, corners[i].z);
                self.warn(WARN_NAN, "", &d);
                break;
            }
        }
        if self.assets.meshes.len() >= MAX_MESHES {
            let d = format!("mesh() was called more than {} times: make each mesh once, before the loop", MAX_MESHES);
            self.warn(WARN_ARGUMENT, "", &d);
            return MeshId(MAX_MESHES - 1);
        }
        let mut v: Vec<Vec3> = Vec::new();
        v.extend_from_slice(corners);
        self.assets.meshes.push(v);
        self.assets.uvs.push(Vec::new());
        MeshId(self.assets.meshes.len() - 1)
    }

    // The mesh with its origin at `position`, its corners multiplied by `scale`.
    pub fn draw_mesh(&self, mesh: MeshId, position: Vec3, scale: f32, color: Color) {
        if mesh.0 >= self.assets.meshes.len() || scale < 0.0 {
            let d = format!("draw_mesh(mesh={}, scale={}): the mesh comes from app.mesh and the scale is not below 0", mesh.0, scale);
            return self.refuse(&d);
        }
        let mut cmd = Cmd::new(Kind::Mesh, color);
        cmd.pos = position;
        cmd.size = Vec3::new(scale, 0.0, 0.0);
        cmd.n = mesh.0 as i32;
        self.add(cmd);
    }
}
