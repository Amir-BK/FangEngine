// fangray::model - textured models: those that tools/bake-model.py made from GLB files and surfaces (.fmdl), and shapes put together in code.
// Nothing here knows the graphics card.
use fang::math::Vec3;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vertex {
    pub at: [f32; 3],
    pub uv: [f32; 2],
    pub normal: [i16; 2], // octahedral
    pub tangent: [i16; 2],
    pub side: f32, // of the bitangent
}

#[derive(Clone, Copy)]
pub struct Group {
    pub first: u32,
    pub count: u32,
    pub mat: u32,
}

pub const NO_TEXTURE: i32 = -1;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Material {
    pub base: [f32; 4],
    pub emission: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub transmission: f32,
    pub ior: f32,
    pub bumps: f32,
    pub base_tex: i32,
    pub normal_tex: i32,
    pub orm_tex: i32,
    pub flags: u32,
}

impl Material {
    pub fn plain(color: [f32; 3], roughness: f32, metallic: f32) -> Material {
        Material { base: [color[0], color[1], color[2], 1.0], emission: [0.0; 3], metallic, roughness, transmission: 0.0, ior: 1.5, bumps: 1.0, base_tex: NO_TEXTURE, normal_tex: NO_TEXTURE, orm_tex: NO_TEXTURE, flags: 0 }
    }
    pub fn lamp(light: [f32; 3]) -> Material {
        Material { emission: light, ..Material::plain([0.8, 0.8, 0.8], 0.5, 0.0) }
    }
}

#[derive(Clone)]
pub struct Texture {
    pub format: u32, // 1 BC7 colour, 2 BC7 data, 3 BC5
    pub width: u32,
    pub height: u32,
    pub mips: u32,
    pub data: Vec<u8>,
}

#[derive(Clone, Default)]
pub struct Model {
    pub verts: Vec<Vertex>,
    pub index: Vec<u32>,
    pub groups: Vec<Group>,
    pub mats: Vec<Material>,
    pub texs: Vec<Texture>,
    pub lo: [f32; 3],
    pub hi: [f32; 3],
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.b.len()).ok_or("the file is cut short")?;
        let s = &self.b[self.at..end];
        self.at = end;
        Ok(s)
    }
    fn u(&mut self) -> Result<u32, String> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn f(&mut self) -> Result<f32, String> {
        Ok(f32::from_bits(self.u()?))
    }
    fn f3(&mut self) -> Result<[f32; 3], String> {
        Ok([self.f()?, self.f()?, self.f()?])
    }
}

fn pack(v: Vec3) -> [i16; 2] {
    let s = v.x.abs() + v.y.abs() + v.z.abs();
    let (x, y, z) = if s > 0.0 { (v.x / s, v.y / s, v.z / s) } else { (0.0, 0.0, 1.0) };
    let sign = |a: f32| if a >= 0.0 { 1.0 } else { -1.0 };
    let (x, y) = if z >= 0.0 { (x, y) } else { ((1.0 - y.abs()) * sign(x), (1.0 - x.abs()) * sign(y)) };
    [(x * 32767.0).round() as i16, (y * 32767.0).round() as i16]
}

impl Model {
    pub fn load(path: &str) -> Result<Model, String> {
        let b = std::fs::read(path).map_err(|e| format!("{}: {}", path, e))?;
        Model::read(&b).map_err(|e| format!("{}: {}", path, e))
    }

    // Reads a .fmdl file. Every count and index in it is checked, so a damaged file is an error and not a crash.
    pub fn read(b: &[u8]) -> Result<Model, String> {
        let mut r = Reader { b, at: 0 };
        if r.take(4)? != b"FMDL" || r.u()? != 1 {
            return Err("not a model this version reads".to_string());
        }
        let (nv, ni, ng, nm, nt) = (r.u()? as usize, r.u()? as usize, r.u()? as usize, r.u()? as usize, r.u()? as usize);
        r.u()?;
        // before anything is made that large
        let least = nv as u64 * 32 + ni as u64 * 4 + ng as u64 * 12 + nm as u64 * 64 + nt as u64 * 32;
        if least > b.len() as u64 {
            return Err("the file is cut short".to_string());
        }
        let mut m = Model { lo: r.f3()?, hi: r.f3()?, ..Model::default() };
        for _ in 0..ng {
            let g = Group { first: r.u()?, count: r.u()?, mat: r.u()? };
            if g.first as u64 + g.count as u64 > ni as u64 || g.mat as usize >= nm || g.count % 3 != 0 {
                return Err("a group outside the model".to_string());
            }
            m.groups.push(g);
        }
        for _ in 0..nm {
            let t = Material { base: [r.f()?, r.f()?, r.f()?, r.f()?], emission: r.f3()?, metallic: r.f()?, roughness: r.f()?, transmission: r.f()?, ior: r.f()?, bumps: r.f()?, base_tex: r.u()? as i32, normal_tex: r.u()? as i32, orm_tex: r.u()? as i32, flags: r.u()? };
            for x in [t.base_tex, t.normal_tex, t.orm_tex] {
                if x < -1 || x >= nt as i32 {
                    return Err("a material with a texture that is not there".to_string());
                }
            }
            m.mats.push(t);
        }
        for _ in 0..nt {
            let (format, width, height, mips) = (r.u()?, r.u()?, r.u()?, r.u()?);
            let at = r.u()? as u64 | (r.u()? as u64) << 32;
            let size = r.u()? as u64 | (r.u()? as u64) << 32;
            let end = at.checked_add(size).filter(|&e| e <= b.len() as u64).ok_or("a texture outside the file")?;
            if !(1..=3).contains(&format) || width == 0 || height == 0 || width > 16384 || height > 16384 || mips == 0 || mips > 15 {
                return Err("a texture of a kind not known".to_string());
            }
            m.texs.push(Texture { format, width, height, mips, data: b[at as usize..end as usize].to_vec() });
        }
        m.verts.reserve(nv);
        for _ in 0..nv {
            let (at, uv) = (r.f3()?, [r.f()?, r.f()?]);
            let (n, t) = (r.u()?, r.u()?);
            let two = |w: u32| [w as u16 as i16, (w >> 16) as u16 as i16];
            m.verts.push(Vertex { at, uv, normal: two(n), tangent: two(t), side: r.f()? });
        }
        m.index.reserve(ni);
        for _ in 0..ni {
            let i = r.u()?;
            if i as usize >= nv {
                return Err("a triangle with a corner that is not there".to_string());
            }
            m.index.push(i);
        }
        Ok(m)
    }

    // Leaves out the largest size of every texture over 512 pixels: a quarter of the memory.
    pub fn halve(&mut self) {
        for t in self.texs.iter_mut() {
            let first = (t.width.div_ceil(4) * t.height.div_ceil(4) * 16) as usize;
            if t.width.min(t.height) > 512 && t.mips > 1 && t.data.len() > first {
                t.data.drain(..first);
                (t.width, t.height, t.mips) = (t.width / 2, t.height / 2, t.mips - 1);
            }
        }
    }

    pub fn material(&mut self, m: Material) -> u32 {
        self.mats.push(m);
        self.mats.len() as u32 - 1
    }

    // Takes over the first material of a baked surface with its textures; tint, roughness, bumps and metallic multiply what the textures say.
    pub fn surface(&mut self, s: &Model, tint: [f32; 3], roughness: f32, bumps: f32, metallic: f32) -> Result<u32, String> {
        let mut m = *s.mats.first().ok_or("a surface without a material")?;
        let base = self.texs.len() as i32;
        self.texs.extend(s.texs.iter().cloned());
        for x in [&mut m.base_tex, &mut m.normal_tex, &mut m.orm_tex] {
            if *x >= 0 {
                *x += base;
            }
        }
        m.base = [tint[0], tint[1], tint[2], 1.0];
        m.roughness = roughness;
        m.bumps = bumps;
        m.metallic = metallic;
        Ok(self.material(m))
    }

    fn group(&mut self, mat: u32, first: u32) {
        let count = self.index.len() as u32 - first;
        match self.groups.last_mut() {
            Some(g) if g.mat == mat && g.first + g.count == first => g.count += count,
            _ => self.groups.push(Group { first, count, mat }),
        }
    }

    // A flat four-sided face: a corner, its two sides (seen from the front, u to the right and v up); the texture is laid in metres, tile metres a picture.
    pub fn face(&mut self, a: Vec3, u: Vec3, v: Vec3, mat: u32, tile: f32, shift: [f32; 2]) {
        let n = u.cross(v).normalized();
        let (t, base, first) = (u.normalized(), self.verts.len() as u32, self.index.len() as u32);
        let (w, h) = (u.length() / tile, v.length() / tile);
        for (p, x, y) in [(a, 0.0, 0.0), (a + u, w, 0.0), (a + u + v, w, h), (a + v, 0.0, h)] {
            self.verts.push(Vertex { at: [p.x, p.y, p.z], uv: [x + shift[0], shift[1] - y], normal: pack(n), tangent: pack(t), side: 1.0 });
        }
        for i in [0, 1, 2, 0, 2, 3] {
            self.index.push(base + i);
        }
        self.group(mat, first);
    }

    // A box between two corners.
    pub fn block(&mut self, lo: Vec3, hi: Vec3, mat: u32, tile: f32) {
        let d = hi - lo;
        let (x, y, z) = (Vec3::new(d.x, 0.0, 0.0), Vec3::new(0.0, d.y, 0.0), Vec3::new(0.0, 0.0, d.z));
        let s = [lo.x / tile, -lo.y / tile];
        let q = [lo.z / tile, -lo.y / tile];
        self.face(lo + z, x, y, mat, tile, s);
        self.face(lo + x, Vec3::new(-d.x, 0.0, 0.0), y, mat, tile, s);
        self.face(lo, z, y, mat, tile, q);
        self.face(hi - y, Vec3::new(0.0, 0.0, -d.z), y, mat, tile, q);
        self.face(lo + y + z, x, Vec3::new(0.0, 0.0, -d.z), mat, tile, s);
        self.face(lo, x, z, mat, tile, s);
    }

    // A bar with a square section between two places.
    pub fn bar(&mut self, a: Vec3, b: Vec3, half: f32, mat: u32) {
        let d = b - a;
        let up = if d.normalized().y.abs() < 0.9 { Vec3::new(0.0, 1.0, 0.0) } else { Vec3::new(1.0, 0.0, 0.0) };
        let s = d.cross(up).normalized() * half;
        let t = s.cross(d).normalized() * half;
        for (p, q) in [(s, t), (t, s * -1.0), (s * -1.0, t * -1.0), (t * -1.0, s)] {
            // the side whose outward way is p
            self.face(a + p - q, d, q * 2.0, mat, 1.0, [0.0, 0.0]);
        }
        self.face(a - s - t, s * 2.0, t * 2.0, mat, 1.0, [0.0, 0.0]);
        self.face(b - s - t, t * 2.0, s * 2.0, mat, 1.0, [0.0, 0.0]);
    }

    // A plank from a to b, moved by shift: hw half its width, hh half its height (along up, which stands across a-b).
    #[allow(clippy::too_many_arguments)]
    pub fn plank(&mut self, a: Vec3, b: Vec3, up: Vec3, hw: f32, hh: f32, shift: Vec3, mat: u32) {
        let (a, d) = (a + shift, b - a);
        let s = d.cross(up).normalized() * hw;
        let t = up * hh;
        for (p, q) in [(s, t), (t, s * -1.0), (s * -1.0, t * -1.0), (t * -1.0, s)] {
            self.face(a + p - q, d, q * 2.0, mat, 1.0, [0.0, 0.0]);
        }
        self.face(a - s - t, s * 2.0, t * 2.0, mat, 1.0, [0.0, 0.0]);
        self.face(a + d - s - t, t * 2.0, s * 2.0, mat, 1.0, [0.0, 0.0]);
    }

    // A round pipe (or drum, or shade: r1 at the far end) between two places, without its ends.
    pub fn pipe(&mut self, a: Vec3, b: Vec3, r0: f32, r1: f32, sides: u32, mat: u32) {
        let d = b - a;
        let up = if d.normalized().y.abs() < 0.9 { Vec3::new(0.0, 1.0, 0.0) } else { Vec3::new(1.0, 0.0, 0.0) };
        let s = d.cross(up).normalized();
        let t = s.cross(d).normalized();
        let (base, first) = (self.verts.len() as u32, self.index.len() as u32);
        let lean = (r0 - r1) / d.length();
        for i in 0..=sides {
            let g = i as f32 / sides as f32 * fang::math::TWO_PI;
            let o = s * fang::math::cos(g) + t * fang::math::sin(g);
            let way = t * fang::math::cos(g) - s * fang::math::sin(g);
            let n = (o + d.normalized() * lean).normalized();
            for (p, y) in [(a + o * r0, 0.0), (b + o * r1, d.length())] {
                self.verts.push(Vertex { at: [p.x, p.y, p.z], uv: [g * r0, y], normal: pack(n), tangent: pack(way), side: 1.0 });
            }
        }
        for i in 0..sides {
            let k = base + i * 2;
            for j in [k, k + 1, k + 2, k + 1, k + 3, k + 2] {
                self.index.push(j);
            }
        }
        self.group(mat, first);
    }
}
