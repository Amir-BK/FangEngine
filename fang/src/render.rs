// fang::render - software rasterizer: flat shading, z-buffer, backface culling,
// frustum + near/far/guard-band clipping, linear distance fog.
//
// Conventions: light_dir points FROM the surface TOWARD the light (it need not be
// normalized). Depth buffer holds [0, 1] (0 = near plane, 1 = far plane).
// Fog applies to draw_mesh only; lines and points are never fogged.

use crate::batch::Batch;
use crate::camera::Camera;
use crate::color::{clamp_u8, Color};
use crate::frame::Framebuffer;
use crate::math::{Mat4, Vec3};
use crate::mesh::Mesh;
use crate::skin::{PosedMesh, SkinMesh};

// Clip planes: 0 near, 1 far, 2..5 = +x, -x, +y, -y at GUARD * w (a guard band
// wider than the screen keeps raster coordinates small and precise).
const GUARD: f32 = 4.0;
const PLANES: usize = 6;

#[derive(Clone, Copy)]
struct V4 {
    x: f32,
    y: f32,
    z: f32,
    w: f32,
}

#[derive(Clone, Copy)]
struct Poly {
    v: [V4; 12],
    n: usize,
}

fn v4(a: [f32; 4]) -> V4 {
    V4 { x: a[0], y: a[1], z: a[2], w: a[3] }
}

fn plane_dist(v: V4, plane: usize) -> f32 {
    if plane == 0 {
        return v.z + v.w;
    }
    if plane == 1 {
        return v.w - v.z;
    }
    if plane == 2 {
        return GUARD * v.w - v.x;
    }
    if plane == 3 {
        return GUARD * v.w + v.x;
    }
    if plane == 4 {
        return GUARD * v.w - v.y;
    }
    GUARD * v.w + v.y
}

fn outcode(v: V4) -> u32 {
    let mut c = 0u32;
    for p in 0..PLANES {
        if plane_dist(v, p) < 0.0 {
            c = c | (1u32 << (p as u32));
        }
    }
    c
}

fn lerp4(a: V4, b: V4, t: f32) -> V4 {
    V4 {
        x: a.x + (b.x - a.x) * t,
        y: a.y + (b.y - a.y) * t,
        z: a.z + (b.z - a.z) * t,
        w: a.w + (b.w - a.w) * t,
    }
}

// Intersection of segment a-b with a plane, always computed from the inside vertex
// so neighbouring triangles sharing the edge get bit-identical points.
fn intersect(a: V4, b: V4, da: f32, db: f32) -> V4 {
    if da >= 0.0 {
        return lerp4(a, b, da / (da - db));
    }
    lerp4(b, a, db / (db - da))
}

fn clip_plane(src: Poly, plane: usize) -> Poly {
    let mut out = Poly { v: [V4 { x: 0.0, y: 0.0, z: 0.0, w: 1.0 }; 12], n: 0 };
    for i in 0..src.n {
        let a = src.v[i];
        let mut j = i + 1;
        if j == src.n {
            j = 0;
        }
        let b = src.v[j];
        let da = plane_dist(a, plane);
        let db = plane_dist(b, plane);
        let ina = da >= 0.0;
        let inb = db >= 0.0;
        if ina && out.n < 12 {
            out.v[out.n] = a;
            out.n += 1;
        }
        if ina != inb && out.n < 12 {
            out.v[out.n] = intersect(a, b, da, db);
            out.n += 1;
        }
    }
    out
}

// Rasterizes one triangle given in clip space (already clipped to the guard band).
// `alpha` is 0 for an opaque fill (writes colour and depth). Otherwise the fill is blended over what is there, colour =
// (src * alpha + dst * (255 - alpha) + 127) / 255 in integers, with the same depth test and no depth write.
fn fill_triangle(fb: &mut Framebuffer, a: V4, b: V4, c: V4, cr: u8, cg: u8, cb: u8, alpha: u32) {
    if a.w < 1.0e-6 || b.w < 1.0e-6 || c.w < 1.0e-6 {
        return;
    }
    let fw = fb.width as f32;
    let fh = fb.height as f32;
    let ia = 1.0 / a.w;
    let ib = 1.0 / b.w;
    let ic = 1.0 / c.w;
    let x0 = (a.x * ia * 0.5 + 0.5) * fw;
    let y0 = (0.5 - a.y * ia * 0.5) * fh;
    // Depth is stored as (z - w) / 2w: -1 at the near plane, 0 at the far plane. It orders like the usual 0..1 depth, but far
    // values sit near zero, where a float is precise, so surfaces a hair apart stay apart in the distance.
    let z0 = (a.z - a.w) * ia * 0.5;
    let mut x1 = (b.x * ib * 0.5 + 0.5) * fw;
    let mut y1 = (0.5 - b.y * ib * 0.5) * fh;
    let mut z1 = (b.z - b.w) * ib * 0.5;
    let mut x2 = (c.x * ic * 0.5 + 0.5) * fw;
    let mut y2 = (0.5 - c.y * ic * 0.5) * fh;
    let mut z2 = (c.z - c.w) * ic * 0.5;

    let mut det = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0);
    if det.is_nan() {
        return;
    }
    if det < 0.0 {
        let tx = x1;
        let ty = y1;
        let tz = z1;
        x1 = x2;
        y1 = y2;
        z1 = z2;
        x2 = tx;
        y2 = ty;
        z2 = tz;
        det = -det;
    }
    if det < 1.0e-6 {
        return;
    }

    // bounding box in pixels
    let minx = x0.min(x1).min(x2);
    let maxx = x0.max(x1).max(x2);
    let miny = y0.min(y1).min(y2);
    let maxy = y0.max(y1).max(y2);
    if maxx < 0.0 || maxy < 0.0 || minx > fw || miny > fh {
        return;
    }
    let mut xlo = (minx - 0.5).floor() as i32;
    let mut xhi = (maxx + 0.5).ceil() as i32;
    let mut ylo = (miny - 0.5).floor() as i32;
    let mut yhi = (maxy + 0.5).ceil() as i32;
    if xlo < 0 {
        xlo = 0;
    }
    if ylo < 0 {
        ylo = 0;
    }
    if xhi > fb.width - 1 {
        xhi = fb.width - 1;
    }
    if yhi > fb.height - 1 {
        yhi = fb.height - 1;
    }

    // edge functions e_k(px, py) = ea[k] * (px - ex[k]) + eb[k] * (py - ey[k]);
    // edge 0 = v1->v2, edge 1 = v2->v0, edge 2 = v0->v1; inside when all >= tol.
    let ex = [x1, x2, x0];
    let ey = [y1, y2, y0];
    let ea = [y1 - y2, y2 - y0, y0 - y1];
    let eb = [x2 - x1, x0 - x2, x1 - x0];
    let tol = -1.0e-4 * det;

    // depth plane
    let dx1 = x1 - x0;
    let dy1 = y1 - y0;
    let dx2 = x2 - x0;
    let dy2 = y2 - y0;
    let dz1 = z1 - z0;
    let dz2 = z2 - z0;
    let zdx = (dz1 * dy2 - dz2 * dy1) / det;
    let zdy = (dx1 * dz2 - dx2 * dz1) / det;

    let width = fb.width;
    let mut y = ylo;
    while y <= yhi {
        let py = (y as f32) + 0.5;
        let mut lo = xlo;
        let mut hi = xhi;
        let mut rest = [0.0f32; 3];
        for k in 0..3 {
            rest[k] = eb[k] * (py - ey[k]);
            let a_k = ea[k];
            if a_k > 1.0e-9 {
                // a_k*(px-ex) + rest >= tol  =>  px >= ex + (tol-rest)/a_k
                let lim = ex[k] + (tol - rest[k]) / a_k - 0.5;
                let l = lim.floor() as i32;
                if l > lo {
                    lo = l;
                }
            } else if a_k < -1.0e-9 {
                let lim = ex[k] + (tol - rest[k]) / a_k - 0.5;
                let h = lim.ceil() as i32;
                if h < hi {
                    hi = h;
                }
            }
        }
        if lo < 0 {
            lo = 0;
        }
        if hi > width - 1 {
            hi = width - 1;
        }
        if lo <= hi {
            let pxs = (lo as f32) + 0.5;
            let mut e0 = ea[0] * (pxs - ex[0]) + rest[0];
            let mut e1 = ea[1] * (pxs - ex[1]) + rest[1];
            let mut e2 = ea[2] * (pxs - ex[2]) + rest[2];
            let a0 = ea[0];
            let a1 = ea[1];
            let a2 = ea[2];
            let mut z = z0 + zdx * (pxs - x0) + zdy * (py - y0);
            let mut x = lo;
            while x <= hi {
                if e0 >= tol && e1 >= tol && e2 >= tol && z >= -1.0 {
                    let idx = (y * width + x) as usize;
                    if z < fb.depth[idx] {
                        let o = idx * 4;
                        if alpha == 0 {
                            fb.depth[idx] = z;
                            fb.color[o] = cr;
                            fb.color[o + 1] = cg;
                            fb.color[o + 2] = cb;
                            fb.color[o + 3] = 255;
                        } else {
                            let ia = 255 - alpha;
                            fb.color[o] = ((cr as u32 * alpha + fb.color[o] as u32 * ia + 127) / 255) as u8;
                            fb.color[o + 1] = ((cg as u32 * alpha + fb.color[o + 1] as u32 * ia + 127) / 255) as u8;
                            fb.color[o + 2] = ((cb as u32 * alpha + fb.color[o + 2] as u32 * ia + 127) / 255) as u8;
                        }
                    }
                }
                e0 += a0;
                e1 += a1;
                e2 += a2;
                z += zdx;
                x += 1;
            }
        }
        y += 1;
    }
}

// The camera's view volume for culling spheres before any other work is done on them (the same test the renderer's own draw calls
// make): a frustum of near and far planes and the four sides, from a Camera and the frame's aspect ratio. A game that draws a
// crowd uses it to leave out whatever cannot be seen (and to know which poses it needs) before it builds anything.
#[derive(Clone, Copy)]
pub struct CullView {
    view: Mat4,
    pos: Vec3,
    near: f32,
    far: f32,
    tan_x: f32,
    tan_y: f32,
    sec_x: f32,
    sec_y: f32,
}

impl CullView {
    pub fn new(camera: &Camera, aspect: f32) -> CullView {
        let proj = camera.projection(aspect);
        let mut tan_y = proj.m[5];
        if tan_y.abs() > 1.0e-9 {
            tan_y = 1.0 / tan_y;
        }
        let tan_x = tan_y * aspect;
        CullView {
            view: camera.view_matrix(),
            pos: camera.position,
            near: camera.near,
            far: camera.far,
            tan_x: tan_x,
            tan_y: tan_y,
            sec_x: (1.0 + tan_x * tan_x).sqrt(),
            sec_y: (1.0 + tan_y * tan_y).sqrt(),
        }
    }

    pub fn camera_position(&self) -> Vec3 {
        self.pos
    }

    // Is a sphere (centre and radius in world space) at least partly inside the frustum and, when max_dist is positive, not
    // entirely farther than that from the camera (the fog's end: past it everything is fog colour)?
    pub fn sphere_visible(&self, c: Vec3, rad: f32, max_dist: f32) -> bool {
        let cv = self.view.transform_point(c);
        let depth = -cv.z;
        if depth + rad < self.near || depth - rad > self.far {
            return false;
        }
        if cv.x.abs() - self.tan_x * depth > rad * self.sec_x {
            return false;
        }
        if cv.y.abs() - self.tan_y * depth > rad * self.sec_y {
            return false;
        }
        if max_dist > 0.0 && (c - self.pos).length() - rad > max_dist {
            return false;
        }
        true
    }
}

pub struct Renderer {
    pub fb: Framebuffer,
    pub camera: Camera,
    pub light_dir: Vec3,
    pub ambient: f32,
    pub fog_color: Color,
    pub fog_start: f32,
    pub fog_end: f32,
    // triangles that reached the rasterizer since begin_frame (drawn, not culled)
    pub tris_drawn: u32,
    view: Mat4,
    vp: Mat4,
    cam_pos: Vec3,
    light_n: Vec3,
    tan_x: f32,
    tan_y: f32,
    sec_x: f32,
    sec_y: f32,
    world: Vec<Vec3>,
    clip: Vec<V4>,
    codes: Vec<u32>,
    skin_mats: Vec<Mat4>,
}

impl Renderer {
    pub fn new(width: i32, height: i32) -> Renderer {
        Renderer {
            fb: Framebuffer::new(width, height),
            camera: Camera::new(),
            light_dir: Vec3::new(0.4, 0.8, 0.5),
            ambient: 0.25,
            fog_color: Color::BLACK,
            fog_start: 60.0,
            fog_end: 300.0,
            tris_drawn: 0,
            view: Mat4::IDENTITY,
            vp: Mat4::IDENTITY,
            cam_pos: Vec3::ZERO,
            light_n: Vec3::new(0.0, 1.0, 0.0),
            tan_x: 1.0,
            tan_y: 1.0,
            sec_x: 1.0,
            sec_y: 1.0,
            world: Vec::new(),
            clip: Vec::new(),
            codes: Vec::new(),
            skin_mats: Vec::new(),
        }
    }

    pub fn aspect(&self) -> f32 {
        (self.fb.width as f32) / (self.fb.height as f32)
    }

    // Clears the framebuffer + depth and caches camera matrices. Call once per frame.
    pub fn begin_frame(&mut self, clear: Color) {
        self.fb.clear(clear);
        self.tris_drawn = 0;
        let aspect = self.aspect();
        self.view = self.camera.view_matrix();
        let proj = self.camera.projection(aspect);
        self.vp = proj.mul(&self.view);
        self.cam_pos = self.camera.position;
        self.light_n = self.light_dir.normalized();
        self.tan_y = proj.m[5];
        // m[5] = 1/tan(fov/2); convert to tan
        if self.tan_y.abs() > 1.0e-9 {
            self.tan_y = 1.0 / self.tan_y;
        }
        self.tan_x = self.tan_y * aspect;
        self.sec_x = (1.0 + self.tan_x * self.tan_x).sqrt();
        self.sec_y = (1.0 + self.tan_y * self.tan_y).sqrt();
    }

    // World point -> (screen x, screen y, depth 0..1); None if outside the near/far range.
    // The point may still be off-screen sideways.
    pub fn project(&self, p: Vec3) -> Option<(f32, f32, f32)> {
        let c = v4(self.vp.transform_point4(p));
        if c.w < 1.0e-6 || c.z + c.w < 0.0 || c.w - c.z < 0.0 {
            return None;
        }
        let iw = 1.0 / c.w;
        let sx = (c.x * iw * 0.5 + 0.5) * (self.fb.width as f32);
        let sy = (0.5 - c.y * iw * 0.5) * (self.fb.height as f32);
        Some((sx, sy, c.z * iw * 0.5 + 0.5))
    }

    // Flat-shaded, z-buffered, backface-culled, near-plane-clipped triangles.
    pub fn draw_mesh(&mut self, mesh: &Mesh, model: &Mat4, color: Color) {
        let nv = mesh.positions.len();
        let ni = mesh.indices.len();
        if nv == 0 || ni < 3 {
            return;
        }
        // bounding sphere vs frustum
        let center = model.transform_point(Vec3::ZERO);
        let s0 = model.transform_dir(Vec3::new(1.0, 0.0, 0.0)).length();
        let s1 = model.transform_dir(Vec3::new(0.0, 1.0, 0.0)).length();
        let s2 = model.transform_dir(Vec3::new(0.0, 0.0, 1.0)).length();
        let scale = s0.max(s1).max(s2);
        let rad = mesh.bounding_radius * scale;
        let cv = self.view.transform_point(center);
        let depth = -cv.z;
        if depth + rad < self.camera.near || depth - rad > self.camera.far {
            return;
        }
        if cv.x.abs() - self.tan_x * depth > rad * self.sec_x {
            return;
        }
        if cv.y.abs() - self.tan_y * depth > rad * self.sec_y {
            return;
        }

        // transform vertices (scratch buffers only grow)
        while self.world.len() < nv {
            self.world.push(Vec3::ZERO);
            self.clip.push(V4 { x: 0.0, y: 0.0, z: 0.0, w: 1.0 });
        }
        for i in 0..nv {
            let w = model.transform_point(mesh.positions[i]);
            self.world[i] = w;
            self.clip[i] = v4(self.vp.transform_point4(w));
        }

        let fog_range = self.fog_end - self.fog_start;
        let ntri = ni / 3;
        for t in 0..ntri {
            let ia = mesh.indices[t * 3] as usize;
            let ib = mesh.indices[t * 3 + 1] as usize;
            let ic = mesh.indices[t * 3 + 2] as usize;
            if ia >= nv || ib >= nv || ic >= nv {
                continue;
            }
            let pa = self.world[ia];
            let pb = self.world[ib];
            let pc = self.world[ic];
            let n = (pb - pa).cross(pc - pa);
            // backface culling in world space
            if n.dot(self.cam_pos - pa) <= 0.0 {
                continue;
            }
            let ca = self.clip[ia];
            let cb = self.clip[ib];
            let cc = self.clip[ic];
            let oa = outcode(ca);
            let ob = outcode(cb);
            let oc = outcode(cc);
            if oa & ob & oc != 0 {
                continue;
            }

            // shading + fog (per triangle)
            let nn = n.normalized();
            let mut diff = nn.dot(self.light_n);
            if diff < 0.0 {
                diff = 0.0;
            }
            let mut lit = self.ambient + (1.0 - self.ambient) * diff;
            if lit > 1.0 {
                lit = 1.0;
            }
            let mut col = color.scaled(lit);
            if fog_range > 0.0 {
                let mid = (pa + pb + pc) * (1.0 / 3.0);
                let d = (mid - self.cam_pos).length();
                let mut f = (d - self.fog_start) / fog_range;
                if f > 0.0 {
                    if f > 1.0 {
                        f = 1.0;
                    }
                    col = col.mix(self.fog_color, f);
                }
            }

            self.emit_tri(ca, cb, cc, oa, ob, oc, col, 0);
        }
    }

    // Rasterizes one shaded triangle given in clip space, clipping it first when an outcode says it must be.
    fn emit_tri(&mut self, ca: V4, cb: V4, cc: V4, oa: u32, ob: u32, oc: u32, col: Color, alpha: u32) {
        self.tris_drawn += 1;
        if oa | ob | oc == 0 {
            fill_triangle(&mut self.fb, ca, cb, cc, col.r, col.g, col.b, alpha);
        } else {
            let mut poly = Poly { v: [ca; 12], n: 3 };
            poly.v[1] = cb;
            poly.v[2] = cc;
            let any = oa | ob | oc;
            for p in 0..PLANES {
                if (any >> (p as u32)) & 1 != 0 {
                    poly = clip_plane(poly, p);
                    if poly.n < 3 {
                        break;
                    }
                }
            }
            if poly.n >= 3 {
                for i in 1..(poly.n - 1) {
                    fill_triangle(&mut self.fb, poly.v[0], poly.v[i], poly.v[i + 1], col.r, col.g, col.b, alpha);
                }
            }
        }
    }

    // Draws a static batch (see fang::batch) translated by `offset`: per-triangle colours, cached face normals,
    // flat shading, fog and the same clipping as draw_mesh. Only a translation is supported, which is all scenery needs
    // and lets the vertex work stay small. Frustum-culled by the batch's bounding sphere.
    pub fn draw_batch(&mut self, b: &Batch, offset: Vec3) {
        let nv = b.positions.len();
        let nt = b.colors.len();
        if nv == 0 || nt == 0 || b.indices.len() < nt * 3 || b.normals.len() < nt {
            return;
        }
        let cv = self.view.transform_point(b.center + offset);
        let rad = b.radius;
        let depth = -cv.z;
        if depth + rad < self.camera.near || depth - rad > self.camera.far {
            return;
        }
        if cv.x.abs() - self.tan_x * depth > rad * self.sec_x {
            return;
        }
        if cv.y.abs() - self.tan_y * depth > rad * self.sec_y {
            return;
        }
        while self.world.len() < nv {
            self.world.push(Vec3::ZERO);
            self.clip.push(V4 { x: 0.0, y: 0.0, z: 0.0, w: 1.0 });
            self.codes.push(0);
        }
        for i in 0..nv {
            let w = b.positions[i] + offset;
            self.world[i] = w;
            let c = v4(self.vp.transform_point4(w));
            self.clip[i] = c;
            self.codes[i] = outcode(c);
        }
        let fog_range = self.fog_end - self.fog_start;
        let fog_start2 = self.fog_start * self.fog_start;
        for t in 0..nt {
            let ia = b.indices[t * 3] as usize;
            let ib = b.indices[t * 3 + 1] as usize;
            let ic = b.indices[t * 3 + 2] as usize;
            if ia >= nv || ib >= nv || ic >= nv {
                continue;
            }
            let pa = self.world[ia];
            let n = b.normals[t];
            if n.dot(self.cam_pos - pa) <= 0.0 {
                continue;
            }
            let oa = self.codes[ia];
            let ob = self.codes[ib];
            let oc = self.codes[ic];
            if oa & ob & oc != 0 {
                continue;
            }
            let mut diff = n.dot(self.light_n);
            if diff < 0.0 {
                diff = 0.0;
            }
            let mut lit = self.ambient + (1.0 - self.ambient) * diff;
            if lit > 1.0 {
                lit = 1.0;
            }
            let mut col = b.colors[t].scaled(lit);
            if fog_range > 0.0 {
                let mid = (pa + self.world[ib] + self.world[ic]) * (1.0 / 3.0);
                let dv = mid - self.cam_pos;
                let d2 = dv.dot(dv);
                if d2 > fog_start2 {
                    let mut f = (d2.sqrt() - self.fog_start) / fog_range;
                    if f > 1.0 {
                        f = 1.0;
                    }
                    col = col.mix(self.fog_color, f);
                }
            }
            let ca = self.clip[ia];
            let cb = self.clip[ib];
            let cc = self.clip[ic];
            self.emit_tri(ca, cb, cc, oa, ob, oc, col, 0);
        }
    }

    // Draws a rigidly skinned mesh (see fang::skin): `bones` are the model-space matrices of the bones in the current pose
    // (Skeleton::world) and `model` places the model in the world. Per-triangle colours, flat shading from the posed face
    // normals, fog, backface culling and clipping as in draw_mesh. The mesh is rejected when its bounding sphere (about the
    // model origin, scaled by `model`) is outside the frustum.
    pub fn draw_skinned(&mut self, mesh: &SkinMesh, bones: &[Mat4], model: &Mat4) {
        self.skinned(mesh, bones, model, 0);
    }

    // As draw_skinned, but blended over the frame by `alpha` (0 draws nothing, 255 is solid): depth is tested but not written, so it
    // is drawn after everything opaque. Backfaces are culled, so a see-through disc needs both faces in the mesh.
    pub fn draw_skinned_blend(&mut self, mesh: &SkinMesh, bones: &[Mat4], model: &Mat4, alpha: u8) {
        if alpha == 0 {
            return;
        }
        self.skinned(mesh, bones, model, alpha as u32);
    }

    fn skinned(&mut self, mesh: &SkinMesh, bones: &[Mat4], model: &Mat4, alpha: u32) {
        let nv = mesh.positions.len();
        let nt = mesh.colors.len();
        if nv == 0 || nt == 0 || mesh.bones.len() < nv || mesh.indices.len() < nt * 3 {
            return;
        }
        let center = model.transform_point(Vec3::ZERO);
        let s0 = model.transform_dir(Vec3::new(1.0, 0.0, 0.0)).length();
        let s1 = model.transform_dir(Vec3::new(0.0, 1.0, 0.0)).length();
        let s2 = model.transform_dir(Vec3::new(0.0, 0.0, 1.0)).length();
        let rad = mesh.radius * s0.max(s1).max(s2);
        let cv = self.view.transform_point(center);
        let depth = -cv.z;
        if depth + rad < self.camera.near || depth - rad > self.camera.far {
            return;
        }
        if cv.x.abs() - self.tan_x * depth > rad * self.sec_x {
            return;
        }
        if cv.y.abs() - self.tan_y * depth > rad * self.sec_y {
            return;
        }
        let nb = bones.len();
        self.skin_mats.clear();
        for b in 0..nb {
            self.skin_mats.push(model.mul(&bones[b]));
        }
        while self.world.len() < nv {
            self.world.push(Vec3::ZERO);
        }
        while self.clip.len() < nv {
            self.clip.push(V4 { x: 0.0, y: 0.0, z: 0.0, w: 1.0 });
        }
        while self.codes.len() < nv {
            self.codes.push(0);
        }
        for i in 0..nv {
            let b = mesh.bones[i] as usize;
            if b >= nb {
                // a vertex whose bone is missing from `bones`: park it behind the camera so its triangles are clipped away
                self.world[i] = self.cam_pos;
                self.clip[i] = V4 { x: 0.0, y: 0.0, z: -1.0, w: -1.0 };
                self.codes[i] = outcode(self.clip[i]);
                continue;
            }
            let w = self.skin_mats[b].transform_point(mesh.positions[i]);
            self.world[i] = w;
            let c = v4(self.vp.transform_point4(w));
            self.clip[i] = c;
            self.codes[i] = outcode(c);
        }
        let fog_range = self.fog_end - self.fog_start;
        let fog_start2 = self.fog_start * self.fog_start;
        for t in 0..nt {
            let ia = mesh.indices[t * 3] as usize;
            let ib = mesh.indices[t * 3 + 1] as usize;
            let ic = mesh.indices[t * 3 + 2] as usize;
            if ia >= nv || ib >= nv || ic >= nv {
                continue;
            }
            let pa = self.world[ia];
            let pb = self.world[ib];
            let pc = self.world[ic];
            let n = (pb - pa).cross(pc - pa);
            if n.dot(self.cam_pos - pa) <= 0.0 {
                continue;
            }
            let oa = self.codes[ia];
            let ob = self.codes[ib];
            let oc = self.codes[ic];
            if oa & ob & oc != 0 {
                continue;
            }
            let nn = n.normalized();
            let mut diff = nn.dot(self.light_n);
            if diff < 0.0 {
                diff = 0.0;
            }
            let mut lit = self.ambient + (1.0 - self.ambient) * diff;
            if lit > 1.0 {
                lit = 1.0;
            }
            let mut col = mesh.colors[t].scaled(lit);
            if fog_range > 0.0 {
                let mid = (pa + pb + pc) * (1.0 / 3.0);
                let dv = mid - self.cam_pos;
                let d2 = dv.dot(dv);
                if d2 > fog_start2 {
                    let mut f = (d2.sqrt() - self.fog_start) / fog_range;
                    if f > 1.0 {
                        f = 1.0;
                    }
                    col = col.mix(self.fog_color, f);
                }
            }
            let ca = self.clip[ia];
            let cb = self.clip[ib];
            let cc = self.clip[ic];
            self.emit_tri(ca, cb, cc, oa, ob, oc, col, alpha);
        }
    }

    // The culling volume of the current camera (see CullView); call after the camera is set.
    pub fn cull_view(&self) -> CullView {
        CullView::new(&self.camera, self.aspect())
    }

    // Draws a posed mesh (SkinMesh::pose_into): the shared geometry of one pose, placed by `model` (a rotation, a translation
    // and one uniform scale), its triangle colours multiplied by `tint`. Made for crowds: nothing is done per vertex or per triangle
    // until the instance's bounding sphere has passed the frustum and the fog's end, the face normals are not recomputed, backfaces
    // and the light are worked out in the model's own space (the camera and the light are brought there once), and the fog is
    // that of the instance's centre, not of each triangle. Flat shading, backface culling and clipping as in draw_mesh.
    pub fn draw_posed(&mut self, mesh: &SkinMesh, posed: &PosedMesh, model: &Mat4, tint: Color) {
        let nv = posed.positions.len();
        let nt = posed.normals.len();
        if nv == 0 || nt == 0 || mesh.indices.len() < nt * 3 || mesh.colors.len() < nt {
            return;
        }
        let m = &model.m;
        let s2 = m[0] * m[0] + m[1] * m[1] + m[2] * m[2];
        if s2 < 1.0e-12 {
            return;
        }
        let s = s2.sqrt();
        let center = model.transform_point(posed.center);
        let rad = posed.radius * s;
        let cv = self.view.transform_point(center);
        let depth = -cv.z;
        if depth + rad < self.camera.near || depth - rad > self.camera.far {
            return;
        }
        if cv.x.abs() - self.tan_x * depth > rad * self.sec_x {
            return;
        }
        if cv.y.abs() - self.tan_y * depth > rad * self.sec_y {
            return;
        }
        let dist = (center - self.cam_pos).length();
        let fog_range = self.fog_end - self.fog_start;
        if fog_range > 0.0 && dist - rad > self.fog_end {
            return;
        }
        let mut fog_f = 0.0f32;
        if fog_range > 0.0 {
            fog_f = ((dist - self.fog_start) / fog_range).max(0.0).min(1.0);
        }
        let mvp = self.vp.mul(model);
        // the camera and the light in the model's space: R^T (p - t) / s^2 and R^T l / s, with R s the matrix's columns
        let c0 = Vec3::new(m[0], m[1], m[2]);
        let c1 = Vec3::new(m[4], m[5], m[6]);
        let c2 = Vec3::new(m[8], m[9], m[10]);
        let rel = self.cam_pos - Vec3::new(m[12], m[13], m[14]);
        let inv_s2 = 1.0 / s2;
        let cam_l = Vec3::new(c0.dot(rel) * inv_s2, c1.dot(rel) * inv_s2, c2.dot(rel) * inv_s2);
        let inv_s = 1.0 / s;
        let light_l = Vec3::new(c0.dot(self.light_n) * inv_s, c1.dot(self.light_n) * inv_s, c2.dot(self.light_n) * inv_s);
        while self.clip.len() < nv {
            self.clip.push(V4 { x: 0.0, y: 0.0, z: 0.0, w: 1.0 });
        }
        while self.codes.len() < nv {
            self.codes.push(0);
        }
        // a sphere wholly inside the view needs no clipping: skip the outcodes
        let inside = depth - rad > self.camera.near && depth + rad < self.camera.far && cv.x.abs() + rad * self.sec_x < self.tan_x * depth && cv.y.abs() + rad * self.sec_y < self.tan_y * depth;
        for i in 0..nv {
            let c = v4(mvp.transform_point4(posed.positions[i]));
            self.clip[i] = c;
            self.codes[i] = if inside { 0 } else { outcode(c) };
        }
        let tr = (tint.r as f32) * (1.0 / 255.0);
        let tg = (tint.g as f32) * (1.0 / 255.0);
        let tb = (tint.b as f32) * (1.0 / 255.0);
        for t in 0..nt {
            let ia = mesh.indices[t * 3] as usize;
            let ib = mesh.indices[t * 3 + 1] as usize;
            let ic = mesh.indices[t * 3 + 2] as usize;
            if ia >= nv || ib >= nv || ic >= nv {
                continue;
            }
            let n = posed.normals[t];
            if n.dot(cam_l - posed.positions[ia]) <= 0.0 {
                continue;
            }
            let oa = self.codes[ia];
            let ob = self.codes[ib];
            let oc = self.codes[ic];
            if oa & ob & oc != 0 {
                continue;
            }
            let mut diff = n.dot(light_l);
            if diff < 0.0 {
                diff = 0.0;
            }
            let mut lit = self.ambient + (1.0 - self.ambient) * diff;
            if lit > 1.0 {
                lit = 1.0;
            }
            let base = mesh.colors[t];
            let mut col = Color::rgb(clamp_u8((base.r as f32) * tr * lit), clamp_u8((base.g as f32) * tg * lit), clamp_u8((base.b as f32) * tb * lit));
            if fog_f > 0.0 {
                col = col.mix(self.fog_color, fog_f);
            }
            let ca = self.clip[ia];
            let cb = self.clip[ib];
            let cc = self.clip[ic];
            self.emit_tri(ca, cb, cc, oa, ob, oc, col, 0);
        }
    }

    // Wireframe (each edge once), depth-tested, no culling, no fog.
    pub fn draw_wire(&mut self, mesh: &Mesh, model: &Mat4, color: Color) {
        let nv = mesh.positions.len();
        let ntri = mesh.indices.len() / 3;
        for t in 0..ntri {
            for e in 0..3 {
                let a = mesh.indices[t * 3 + e] as usize;
                let b = mesh.indices[t * 3 + (e + 1) % 3] as usize;
                if a >= nv || b >= nv || a > b {
                    continue;
                }
                let pa = model.transform_point(mesh.positions[a]);
                let pb = model.transform_point(mesh.positions[b]);
                self.draw_line_3d(pa, pb, color);
            }
        }
    }

    // Depth-tested line, clipped against the frustum. Does not write depth, no fog.
    pub fn draw_line_3d(&mut self, a: Vec3, b: Vec3, color: Color) {
        let mut ca = v4(self.vp.transform_point4(a));
        let mut cb = v4(self.vp.transform_point4(b));
        for p in 0..PLANES {
            let da = plane_dist(ca, p);
            let db = plane_dist(cb, p);
            if da < 0.0 && db < 0.0 {
                return;
            }
            if da < 0.0 {
                ca = intersect(ca, cb, da, db);
            } else if db < 0.0 {
                cb = intersect(ca, cb, da, db);
            }
        }
        if ca.w < 1.0e-6 || cb.w < 1.0e-6 {
            return;
        }
        let fw = self.fb.width as f32;
        let fh = self.fb.height as f32;
        let ia = 1.0 / ca.w;
        let ib = 1.0 / cb.w;
        let x0 = (ca.x * ia * 0.5 + 0.5) * fw;
        let y0 = (0.5 - ca.y * ia * 0.5) * fh;
        let z0 = (ca.z - ca.w) * ia * 0.5;
        let x1 = (cb.x * ib * 0.5 + 0.5) * fw;
        let y1 = (0.5 - cb.y * ib * 0.5) * fh;
        let z1 = (cb.z - cb.w) * ib * 0.5;
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = dx.abs().max(dy.abs());
        if len.is_nan() || len > 20000.0 {
            return;
        }
        let steps = len.ceil() as i32;
        let width = self.fb.width;
        let height = self.fb.height;
        let mut i = 0;
        while i <= steps {
            let t = if steps > 0 { (i as f32) / (steps as f32) } else { 0.0 };
            let px = (x0 + dx * t).floor() as i32;
            let py = (y0 + dy * t).floor() as i32;
            if px >= 0 && py >= 0 && px < width && py < height {
                let z = z0 + (z1 - z0) * t - 1.0e-4;
                let idx = (py * width + px) as usize;
                if z < self.fb.depth[idx] {
                    let o = idx * 4;
                    self.fb.color[o] = color.r;
                    self.fb.color[o + 1] = color.g;
                    self.fb.color[o + 2] = color.b;
                    self.fb.color[o + 3] = 255;
                }
            }
            i += 1;
        }
    }

    // Depth-tested square of size_px pixels centered on the projected point
    // (stars, particles, bullets). Does not write depth, no fog.
    pub fn draw_point_3d(&mut self, p: Vec3, size_px: i32, color: Color) {
        let c = v4(self.vp.transform_point4(p));
        if c.w < 1.0e-6 || c.z + c.w < 0.0 || c.w - c.z < 0.0 {
            return;
        }
        if c.x.abs() > c.w * 1.5 || c.y.abs() > c.w * 1.5 {
            return;
        }
        let iw = 1.0 / c.w;
        let sx = ((c.x * iw * 0.5 + 0.5) * (self.fb.width as f32)).floor() as i32;
        let sy = ((0.5 - c.y * iw * 0.5) * (self.fb.height as f32)).floor() as i32;
        let z = (c.z - c.w) * iw * 0.5;
        let mut size = size_px;
        if size < 1 {
            size = 1;
        }
        let half = size / 2;
        let mut x0 = sx - half;
        let mut y0 = sy - half;
        let mut x1 = x0 + size;
        let mut y1 = y0 + size;
        if x0 < 0 {
            x0 = 0;
        }
        if y0 < 0 {
            y0 = 0;
        }
        if x1 > self.fb.width {
            x1 = self.fb.width;
        }
        if y1 > self.fb.height {
            y1 = self.fb.height;
        }
        let width = self.fb.width;
        let mut y = y0;
        while y < y1 {
            let mut x = x0;
            while x < x1 {
                let idx = (y * width + x) as usize;
                if z < self.fb.depth[idx] {
                    let o = idx * 4;
                    self.fb.color[o] = color.r;
                    self.fb.color[o + 1] = color.g;
                    self.fb.color[o + 2] = color.b;
                    self.fb.color[o + 3] = 255;
                }
                x += 1;
            }
            y += 1;
        }
    }
}
