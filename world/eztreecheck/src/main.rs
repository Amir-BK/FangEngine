// eztreecheck - the contract of docs/design/forest.md ("The generator") for every variant of worldlib::eztree, a hash of all of them,
// and pictures of them. Headless, with rustc only: `bash tools/wsl.sh EXAMPLES=eztreecheck tools/build-rustc.sh`, then run
// build/eztreecheck-rustc [DIR] in WSL. With DIR it also writes, as PPM, a side view of every variant (DIR/SPECIES-N.ppm) and a contact
// sheet (DIR/sheet.ppm): the variants across, and downwards every blade, then 1/4, 1/16 and 1/64 of them, enlarged as the game will.
// The blades are decoded here from the mesh alone, as the shader will decode them, and the needle blades are drawn at half their width, as
// the game draws them. It prints the outline and shade of every species as measured, ready to paste into eztree.rs as FAR and FAR_SHADE.

use worldlib::mats::{MAT_BARK, MAT_LEAF};
use fang::math::{atan2, Vec3, PI};
use worldlib::eztree::{self, TreeMesh, Vert, BARKS, BARK_REACH, BIRCH, CROWN_BASE, CROWN_R, FAR, FAR_SHADE, LEAF_REACH, PINE, RINGS};
use worldlib::eztree::{SPECIES, SPRUCE, TIMBER, TRUNK_R, VARIANTS};

const NAMES: [&str; SPECIES] = ["pine", "oak", "spruce", "birch", "alder", "aspen", "timber", "hazel"];
const BARK_MAX: [usize; BARKS] = [6000, 1200, 60];
const BLADES: [(usize, usize); SPECIES] = [(5000, 7000), (6000, 9000), (7000, 9000), (5000, 7000), (6000, 9000), (5000, 7000), (3500, 5000), (3000, 4000)];

struct Checks {
    names: Vec<String>,
    bad: Vec<String>, // for each check, the variants that failed it
}

impl Checks {
    fn check(&mut self, name: &str, ok: bool, who: &str) {
        let mut at = self.names.len();
        for i in 0..self.names.len() {
            if self.names[i] == name {
                at = i;
            }
        }
        if at == self.names.len() {
            self.names.push(String::from(name));
            self.bad.push(String::new());
        }
        if !ok {
            self.bad[at].push_str(" ");
            self.bad[at].push_str(who);
        }
    }
}

fn mix(h: u64, v: u64) -> u64 {
    (h ^ v).wrapping_mul(0x100000001b3)
}

fn hash_verts(mut h: u64, v: &[Vert]) -> u64 {
    h = mix(h, v.len() as u64);
    for p in v.iter() {
        h = mix(mix(mix(h, p.pos.x.to_bits() as u64), p.pos.y.to_bits() as u64), p.pos.z.to_bits() as u64);
        h = mix(mix(mix(h, p.normal.x.to_bits() as u64), p.normal.y.to_bits() as u64), p.normal.z.to_bits() as u64);
        h = mix(mix(h, u32::from_le_bytes(p.color) as u64), p.mat as u64);
    }
    h
}

fn hash_tree(mut h: u64, t: &TreeMesh) -> u64 {
    for k in 0..BARKS {
        h = hash_verts(h, &t.bark[k]);
    }
    hash_verts(h, &t.leaves)
}

fn offset(v: &Vert) -> Vec3 {
    let f = |b: u8| ((b as f32) / 255.0 * 2.0 - 1.0) * LEAF_REACH;
    Vec3::new(f(v.color[0]), f(v.color[1]), f(v.color[2]))
}

fn finite(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

// The cell (of 6 heights and 6 directions) a blade's root is in.
fn cell(p: Vec3, base: f32) -> usize {
    let h = (((p.y - base) / (1.0 - base) * 6.0).max(0.0) as usize).min(5);
    let a = (((atan2(p.z, p.x) + PI) / (2.0 * PI) * 6.0).max(0.0) as usize).min(5);
    h * 6 + a
}

// The share of the whole crown's blades that lie in cells the first n blades reach.
fn covered(t: &TreeMesh, n: usize, base: f32) -> f32 {
    let blades = t.leaves.len() / 6;
    let mut full = [0usize; 36];
    let mut hit = [false; 36];
    for i in 0..blades {
        let c = cell(t.leaves[i * 6].pos, base);
        full[c] += 1;
        if i < n {
            hit[c] = true;
        }
    }
    let mut sum = 0;
    for c in 0..36 {
        if hit[c] {
            sum += full[c];
        }
    }
    (sum as f32) / (blades.max(1) as f32)
}

// What the check found out about a variant, for the table.
struct Facts {
    radius: f32,
    top: f32,
    below: f32, // share of blades under the crown's foot
    cover: [f32; 3],
}

// A branch of the bark as read back from the mesh: where its axis begins and ends, and whether it goes before the next coarser bark.
struct Limb {
    from: Vec3,
    to: Vec3,
    goes: bool,
}

// Where the branch's axis is at a vertex: the vertex is at axis + normal * radius, and color[3] tells the radius.
fn axis(v: &Vert) -> Vec3 {
    let code = (v.color[3] & 127) as f32 / 127.0;
    v.pos - v.normal * (code * code * BARK_REACH)
}

fn same_pos(a: &Vert, b: &Vert) -> bool {
    a.pos.x.to_bits() == b.pos.x.to_bits() && a.pos.y.to_bits() == b.pos.y.to_bits() && a.pos.z.to_bits() == b.pos.z.to_bits()
}

// The tubes of a bark, one a branch. A tube is rings of quads (six vertices, a b c a c d): the first ring closes where a quad's b is the
// first quad's a, and the tube goes on while the next ring's first quad starts where this one's ended. Also: every ring's vertices agree
// on one axis, and a branch has one `goes`.
fn limbs(b: &[Vert], on_axis: &mut bool, whole: &mut bool) -> Vec<Limb> {
    let quads = b.len() / 6;
    let mut out = Vec::new();
    let mut start = 0;
    while start < quads {
        let mut sides = 1;
        while start + sides < quads && !same_pos(&b[(start + sides - 1) * 6 + 1], &b[start * 6]) {
            sides += 1;
        }
        let mut rings = 1;
        while start + sides * (rings + 1) <= quads && same_pos(&b[(start + sides * rings) * 6], &b[(start + sides * (rings - 1)) * 6 + 5]) {
            rings += 1;
        }
        let end = (start + sides * rings).min(quads);
        let goes = b[start * 6].color[3] >= 128;
        for r in 0..rings {
            let q = start + r * sides;
            // the lower ring's a and the upper ring's d, all round
            for corner in [0usize, 5] {
                let first = axis(&b[q * 6 + corner]);
                for s in 1..sides {
                    if q + s < quads {
                        *on_axis = *on_axis && (axis(&b[(q + s) * 6 + corner]) - first).length() < 0.0012;
                    }
                }
            }
        }
        for i in start * 6..end * 6 {
            *whole = *whole && (b[i].color[3] >= 128) == goes;
        }
        out.push(Limb { from: axis(&b[start * 6]), to: axis(&b[(start + sides * (rings - 1)) * 6 + 5]), goes: goes });
        start = end;
    }
    out
}

// The branches that stay (goes 0) are exactly those of the next coarser bark.
fn consistent(fine: &Vec<Limb>, coarse: &Vec<Limb>) -> bool {
    let near = |a: &Limb, b: &Limb| (a.from - b.from).length() < 0.0016 && (a.to - b.to).length() < 0.0016;
    let mut ok = true;
    let mut stay = 0;
    for a in fine.iter() {
        let mut found = false;
        for b in coarse.iter() {
            found = found || near(a, b);
        }
        ok = ok && found != a.goes;
        if !a.goes {
            stay += 1;
        }
    }
    ok && stay == coarse.len()
}

// The colour factors of the bark: what each species promises.
fn bark_colours(b: &[Vert], species: usize) -> bool {
    let mut ok = true;
    let mut dark = false;
    let mut light = false;
    let mut thin = false;
    for v in b.iter() {
        let (r, g, bl) = (v.color[0], v.color[1], v.color[2]);
        if species == PINE {
            // warm or grey: below the trunk's bright part the red is taken down the most
            ok = ok && r <= g && g <= bl && r >= 90 && bl <= 200;
            dark = dark || (v.pos.y < 0.30 && r < 130);
            light = light || (v.pos.y > 0.47 && r == 200 && g == 200 && bl == 200);
        } else {
            ok = ok && r == g && g == bl;
            if species == BIRCH {
                dark = dark || (v.pos.y < 0.049 && r <= 70);
                light = light || (v.pos.y > 0.07 && v.pos.y < 0.6 && r >= 190);
                thin = thin || (v.pos.y > 0.3 && r <= 75);
                ok = ok && (v.pos.y >= 0.049 || r <= 75) && r >= 45 && r <= 200;
            } else {
                ok = ok && r >= 140 && r <= 215;
            }
        }
    }
    if species == PINE {
        ok = ok && dark && light;
    }
    if species == BIRCH {
        // the coarsest bark has no twigs to be thin
        ok = ok && dark && light && (thin || b.len() <= 180);
    }
    ok
}

fn examine(c: &mut Checks, t: &TreeMesh, species: usize, who: &str) -> Facts {
    let base = CROWN_BASE[species] as f32;
    let crown = CROWN_R[species] as f32;
    let mut top = 0.0f32;
    for k in 0..BARKS {
        let b = &t.bark[k];
        c.check("bark is whole triangles, not empty", b.len() % 3 == 0 && b.len() > 0, who);
        c.check("bark triangles at most 6000, 1200, 60", b.len() / 3 <= BARK_MAX[k], who);
        let mut ok = true;
        let mut units = true;
        let mut mat = true;
        let mut low = 10.0f32;
        for v in b.iter() {
            ok = ok && finite(v.pos) && finite(v.normal);
            units = units && (v.normal.length() - 1.0).abs() < 0.001;
            mat = mat && v.mat == MAT_BARK;
            low = low.min(v.pos.y);
            top = top.max(v.pos.y);
        }
        let mut wound = true;
        let mut i = 0;
        while i + 2 < b.len() {
            let n = (b[i + 1].pos - b[i].pos).cross(b[i + 2].pos - b[i].pos);
            // slivers where a twig ends in a point have no side
            if n.length() > 1.0e-10 && n.dot(b[i].normal + b[i + 1].normal + b[i + 2].normal) <= 0.0 {
                wound = false;
            }
            i += 3;
        }
        c.check("values are finite", ok, who);
        c.check("normals are unit length", units, who);
        c.check("bark is MAT_BARK", mat, who);
        c.check("bark colour factors are the species'", bark_colours(b, species), who);
        c.check("bark is wound outwards", wound, who);
        c.check("the trunk goes down to y = -0.03", (low + 0.03).abs() < 0.004, who);
        // the trunk's radius at breast height: the bark's nearest to the trunk's axis band there
        let mut r = 0.0f32;
        let mut i = 0;
        while i + 2 < b.len() {
            // where an edge of the trunk's faces crosses breast height
            for e in 0..3 {
                let p = b[i + e].pos;
                let q = b[i + (e + 1) % 3].pos;
                if (p.y - 0.075) * (q.y - 0.075) < 0.0 {
                    let s = (0.075 - p.y) / (q.y - p.y);
                    let x = p.lerp(q, s);
                    let d = (x.x * x.x + x.z * x.z).sqrt();
                    if d < 0.06 {
                        r = r.max(d);
                    }
                }
            }
            i += 3;
        }
        // the coarsest trunk has few rings, so its foot's flare reaches higher
        let slack = if k == 2 { 0.35 } else { 0.20 };
        c.check("trunk radius at breast height is TRUNK_R", (r / (TRUNK_R[species] as f32) - 1.0).abs() < slack, who);
    }

    let mut on_axis = true;
    let mut whole = true;
    let fine = limbs(&t.bark[0], &mut on_axis, &mut whole);
    let middle = limbs(&t.bark[1], &mut on_axis, &mut whole);
    let coarse = limbs(&t.bark[2], &mut on_axis, &mut whole);
    c.check("a ring is at axis + normal * the radius in color[3]", on_axis, who);
    c.check("a branch goes wholly or not at all", whole, who);
    c.check("goes: bark 0 against bark 1", consistent(&fine, &middle), who);
    c.check("goes: bark 1 against bark 2", consistent(&middle, &coarse), who);
    let mut last = true;
    for a in coarse.iter() {
        last = last && !a.goes;
    }
    c.check("goes: nothing goes from the coarsest bark", last, who);

    let l = &t.leaves;
    let blades = l.len() / 6;
    c.check("leaves are six vertices a blade", l.len() % 6 == 0, who);
    let (fewest, most) = BLADES[species];
    c.check("blades: pine, birch, aspen 5000-7000, oak, alder 6000-9000, spruce 7000-9000, timber 3500-5000, hazel 3000-4000", blades >= fewest && blades <= most, who);
    let mut fin = true;
    let mut unit = true;
    let mut mat = true;
    let mut same = true;
    let mut shared = true;
    let mut reach = true;
    let mut clip = true;
    let mut long = true;
    let mut radii: Vec<u32> = Vec::new();
    let mut below = 0;
    for i in 0..blades {
        let first = l[i * 6];
        let mut far = 0.0f32;
        let mut len = 0.0f32;
        for k in 0..6 {
            let v = l[i * 6 + k];
            fin = fin && finite(v.pos) && finite(v.normal);
            unit = unit && (v.normal.length() - 1.0).abs() < 0.001;
            mat = mat && v.mat == MAT_LEAF;
            same = same && v.pos.x == first.pos.x && v.pos.y == first.pos.y && v.pos.z == first.pos.z;
            same = same && v.normal.x == first.normal.x && v.normal.y == first.normal.y && v.normal.z == first.normal.z;
            same = same && v.color[3] == first.color[3];
            let o = offset(&v);
            reach = reach && o.length() <= LEAF_REACH + 0.001;
            clip = clip && v.color[0] > 0 && v.color[0] < 255 && v.color[1] > 0 && v.color[1] < 255 && v.color[2] > 0 && v.color[2] < 255;
            let p = v.pos + o;
            top = top.max(p.y);
            far = far.max((p.x * p.x + p.z * p.z).sqrt());
            len = len.max(o.length());
        }
        // (all else is the same in the six: the two triangles share the root and the tip)
        shared = shared && l[i * 6 + 3].color == first.color && l[i * 6 + 4].color == l[i * 6 + 2].color;
        long = long && len > (if species == TIMBER { 0.014 } else { 0.018 }) && len < 0.052;
        radii.push((far * 100000.0) as u32);
        if first.pos.y < base - 0.02 {
            below += 1;
        }
    }
    c.check("values are finite", fin, who);
    c.check("normals are unit length", unit, who);
    c.check("leaves are MAT_LEAF", mat, who);
    c.check("one root, normal and shade a blade", same, who);
    c.check("four corners a blade: 0 1 2 and 0 2 3 (groves.rs four_a_blade)", shared, who);
    c.check("corners are within LEAF_REACH", reach, who);
    c.check("corner offsets are not clipped", clip, who);
    c.check("blades are 0.018 (timber 0.014) to 0.052 long", long, who);
    radii.sort();
    let radius = if blades > 0 { (radii[blades * 95 / 100] as f32) / 100000.0 } else { 0.0 };
    c.check("the top is at y = 1", (top - 1.0).abs() < 0.005, who);
    c.check("95% of the blades are within CROWN_R", (radius / crown - 1.0).abs() < 0.02, who);
    let share = (below as f32) / (blades.max(1) as f32);
    c.check("the crown begins at CROWN_BASE (under 2% below)", share < 0.02, who);
    let cover = [covered(t, 30, base), covered(t, 100, base), covered(t, 300, base)];
    c.check("first 30 blades outline the crown (cells with 65%)", cover[0] > 0.65, who);
    c.check("first 100 blades cover it (90%)", cover[1] > 0.90, who);
    c.check("first 300 blades cover it (98%)", cover[2] > 0.98, who);
    Facts { radius: radius, top: top, below: share, cover: cover }
}

// ---------------------------------------------------------------- the far stand-in

// The outline and shade at the rings' heights of FAR, on the average of the species' variants: for the blades between the middles to the
// neighbouring rings, the radius that holds 85% of their middles, and the mean shade of those in its outer half.
fn measure(trees: &[TreeMesh], species: usize) -> ([f32; RINGS], [f32; RINGS]) {
    let mut radius = [0.0f32; RINGS];
    let mut shade = [0.0f32; RINGS];
    for ring in 0..RINGS {
        let y = FAR[species][ring][0];
        let lo = if ring == 0 { CROWN_BASE[species] as f32 } else { (FAR[species][ring - 1][0] + y) * 0.5 };
        let hi = if ring + 1 == RINGS { (y + 1.0) * 0.5 } else { (FAR[species][ring + 1][0] + y) * 0.5 };
        let mut shaded = 0; // variants with blades there, for the shade
        for v in 0..VARIANTS {
            let l = &trees[species * VARIANTS + v].leaves;
            let mut far: Vec<u32> = Vec::new();
            let mut at: Vec<(f32, u8)> = Vec::new();
            for i in 0..l.len() / 6 {
                let mut mid = Vec3::ZERO;
                for k in 0..6 {
                    mid = mid + offset(&l[i * 6 + k]) * (1.0 / 6.0);
                }
                let p = l[i * 6].pos + mid;
                if p.y >= lo && p.y < hi {
                    let d = (p.x * p.x + p.z * p.z).sqrt();
                    far.push((d * 100000.0) as u32);
                    at.push((d, l[i * 6].color[3]));
                }
            }
            if far.is_empty() {
                continue;
            }
            far.sort();
            let r = (far[far.len() * 85 / 100] as f32) / 100000.0;
            radius[ring] += r / (VARIANTS as f32);
            let mut sum = 0.0;
            let mut n = 0;
            for k in 0..at.len() {
                let (d, s) = at[k];
                if d > r * 0.5 {
                    sum += (s as f32) / 200.0;
                    n += 1;
                }
            }
            if n > 0 {
                shade[ring] += sum / (n as f32);
                shaded += 1;
            }
        }
        shade[ring] /= shaded.max(1) as f32;
    }
    (radius, shade)
}

fn check_far(c: &mut Checks, trees: &[TreeMesh]) {
    let mut radii = String::new();
    let mut shades = String::new();
    for s in 0..SPECIES {
        let (radius, shade) = measure(trees, s);
        let who = NAMES[s];
        let mut rising = FAR[s][0][0] >= CROWN_BASE[s] as f32 && FAR[s][RINGS - 1][0] < 1.0;
        let mut near = true;
        let mut lit = true;
        radii.push_str("    [");
        shades.push_str("    [");
        for i in 0..RINGS {
            if i > 0 {
                rising = rising && FAR[s][i][0] > FAR[s][i - 1][0];
                radii.push_str(", ");
                shades.push_str(", ");
            }
            near = near && (FAR[s][i][1] - radius[i]).abs() < 0.03;
            lit = lit && (FAR_SHADE[s][i] - shade[i]).abs() < 0.06;
            radii.push_str(&format!("[{:.2}, {:.3}]", FAR[s][i][0], radius[i]));
            shades.push_str(&format!("{:.2}", shade[i]));
        }
        radii.push_str("],\n");
        shades.push_str("],\n");
        c.check("FAR: the rings rise from the crown's foot to under the top", rising, who);
        c.check("FAR is within 0.03 of the measured outline", near, who);
        c.check("FAR_SHADE is within 0.06 of the measured shade", lit, who);
    }
    println!("measured FAR:\n{}measured FAR_SHADE:\n{}", radii, shades);
}

// ---------------------------------------------------------------- pictures

struct Picture {
    w: usize,
    h: usize,
    rgb: Vec<u8>,
    depth: Vec<f32>,
}

const SKY: [u8; 3] = [178, 200, 224];

impl Picture {
    fn new(w: usize, h: usize) -> Picture {
        let mut rgb = Vec::with_capacity(w * h * 3);
        for _i in 0..w * h {
            rgb.extend_from_slice(&SKY);
        }
        Picture { w: w, h: h, rgb: rgb, depth: vec![-1.0e9; w * h] }
    }

    // A triangle in pixels, z towards the viewer.
    fn triangle(&mut self, p: [Vec3; 3], col: [u8; 3]) {
        let area = (p[1].x - p[0].x) * (p[2].y - p[0].y) - (p[1].y - p[0].y) * (p[2].x - p[0].x);
        if area.abs() < 1.0e-6 {
            return;
        }
        let x0 = p[0].x.min(p[1].x).min(p[2].x).floor().max(0.0) as usize;
        let y0 = p[0].y.min(p[1].y).min(p[2].y).floor().max(0.0) as usize;
        let x1 = (p[0].x.max(p[1].x).max(p[2].x).ceil().max(0.0) as usize).min(self.w);
        let y1 = (p[0].y.max(p[1].y).max(p[2].y).ceil().max(0.0) as usize).min(self.h);
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let w0 = ((p[1].x - px) * (p[2].y - py) - (p[1].y - py) * (p[2].x - px)) / area;
                let w1 = ((p[2].x - px) * (p[0].y - py) - (p[2].y - py) * (p[0].x - px)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let z = w0 * p[0].z + w1 * p[1].z + w2 * p[2].z;
                let i = y * self.w + x;
                if z > self.depth[i] {
                    self.depth[i] = z;
                    self.rgb[i * 3] = col[0];
                    self.rgb[i * 3 + 1] = col[1];
                    self.rgb[i * 3 + 2] = col[2];
                }
            }
        }
    }

    // Copies this picture, halved in size, into `to` at (left, top).
    fn halve_into(&self, to: &mut Picture, left: usize, top: usize) {
        for y in 0..self.h / 2 {
            for x in 0..self.w / 2 {
                if left + x >= to.w || top + y >= to.h {
                    continue;
                }
                for k in 0..3 {
                    let at = |dx: usize, dy: usize| self.rgb[((2 * y + dy) * self.w + 2 * x + dx) * 3 + k] as u32;
                    to.rgb[((top + y) * to.w + left + x) * 3 + k] = ((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)) / 4) as u8;
                }
            }
        }
    }

    fn write(&self, path: &str) {
        let mut data = format!("P6\n{} {}\n255\n", self.w, self.h).into_bytes();
        data.extend_from_slice(&self.rgb);
        std::fs::write(path, data).expect("cannot write a picture");
    }
}

fn lit(col: [f32; 3], light: f32) -> [u8; 3] {
    [(col[0] * light).min(255.0) as u8, (col[1] * light).min(255.0) as u8, (col[2] * light).min(255.0) as u8]
}

// The colours the game will give the trunks and the crowns.
const BARK_RGB: [[f32; 3]; SPECIES] = [
    [176.0, 112.0, 70.0], [104.0, 90.0, 74.0], [98.0, 78.0, 62.0],
    [214.0, 210.0, 200.0], [84.0, 76.0, 66.0], [150.0, 152.0, 132.0], [106.0, 88.0, 72.0], [110.0, 98.0, 82.0],
];
const LEAF_RGB: [[f32; 3]; SPECIES] = [
    [84.0, 112.0, 78.0], [98.0, 122.0, 62.0], [58.0, 86.0, 62.0],
    [124.0, 146.0, 82.0], [70.0, 98.0, 58.0], [122.0, 140.0, 96.0], [66.0, 92.0, 68.0], [104.0, 126.0, 74.0],
];

// The width of a species' picture, in tree heights.
fn wide(species: usize) -> f32 {
    2.0 * (CROWN_R[species] as f32) + 0.12
}

// The tree from the side into a picture `high` pixels tall (supersampled twice), with the first `keep` share of its blades.
fn view(t: &TreeMesh, species: usize, high: usize, keep: f32) -> Picture {
    let h = high * 2;
    let scale = (h as f32) / 1.10;
    let w = ((wide(species) * scale) as usize) / 2 * 2;
    let mut pic = Picture::new(w, h);
    let to = |p: Vec3| Vec3::new((w as f32) * 0.5 + p.x * scale, (1.055 - p.y) * scale, p.z);
    let sun = Vec3::new(-0.45, 0.70, 0.55).normalized();
    // the ground, for scale
    let g = (1.055 * scale) as usize;
    for y in g.min(h)..h {
        for x in 0..w {
            pic.rgb[(y * w + x) * 3] = 120;
            pic.rgb[(y * w + x) * 3 + 1] = 116;
            pic.rgb[(y * w + x) * 3 + 2] = 92;
        }
    }
    let bark = &t.bark[0];
    let mut i = 0;
    while i + 2 < bark.len() {
        let n = (bark[i].normal + bark[i + 1].normal + bark[i + 2].normal).normalized();
        if n.z > -0.3 {
            let light = 0.40 + 0.75 * n.dot(sun).max(0.0);
            let c = bark[i].color;
            let base = BARK_RGB[species];
            let col = [base[0] * (c[0] as f32) / 200.0, base[1] * (c[1] as f32) / 200.0, base[2] * (c[2] as f32) / 200.0];
            pic.triangle([to(bark[i].pos), to(bark[i + 1].pos), to(bark[i + 2].pos)], lit(col, light));
        }
        i += 3;
    }
    let blades = t.leaves.len() / 6;
    let n = (((blades as f32) * keep) as usize).min(blades);
    let grown = (1.0 / keep.max(0.0001)).sqrt().min(4.0);
    let needles = species == PINE || species == SPRUCE || species == TIMBER;
    for i in 0..n {
        let first = t.leaves[i * 6];
        // some light through and between the leaves, as the game has it
        let light = (0.55 + 0.62 * first.normal.dot(sun).max(0.0)) * (first.color[3] as f32) / 200.0;
        // a little of each blade's own, so that the single leaves show
        let tint = ((i % 7) as f32) * 3.0;
        let base = LEAF_RGB[species];
        let col = lit([base[0] + tint, base[1] + tint, base[2]], light);
        let mut tip = Vec3::ZERO;
        for k in 0..6 {
            let o = offset(&t.leaves[i * 6 + k]);
            if o.length_sq() > tip.length_sq() {
                tip = o;
            }
        }
        let along = tip.normalized();
        for k in 0..2 {
            let mut p = [Vec3::ZERO; 3];
            for c in 0..3 {
                let v = &t.leaves[i * 6 + k * 3 + c];
                let mut o = offset(v);
                if needles {
                    let on = along * o.dot(along);
                    o = on + (o - on) * 0.5;
                }
                p[c] = to(v.pos + o * grown);
            }
            pic.triangle(p, col);
        }
    }
    pic
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = if args.len() > 1 { Some(args[1].clone()) } else { None };
    let started = std::time::Instant::now();
    let mut trees = Vec::new();
    for s in 0..SPECIES {
        for v in 0..VARIANTS {
            trees.push(eztree::tree(s, v));
        }
    }
    let took = started.elapsed().as_secs_f64();

    let mut c = Checks { names: Vec::new(), bad: Vec::new() };
    let mut hash: u64 = 0xcbf29ce484222325;
    println!("variant   blades  bark triangles    top   radius  below  first 30/100/300 cover");
    for s in 0..SPECIES {
        for v in 0..VARIANTS {
            let t = &trees[s * VARIANTS + v];
            let who = format!("{}-{}", NAMES[s], v);
            let f = examine(&mut c, t, s, &who);
            let again = eztree::tree(s, v);
            c.check("the same result twice", hash_tree(0, t) == hash_tree(0, &again), &who);
            let wrapped = eztree::tree(s + SPECIES, v + 3 * VARIANTS);
            c.check("species and variant wrap into range", hash_tree(0, t) == hash_tree(0, &wrapped), &who);
            hash = hash_tree(hash, t);
            println!(
                "{:8} {:7}  {:5} {:5} {:3}  {:.3}   {:.3}   {:.3}  {:.2} {:.2} {:.2}",
                who,
                t.leaves.len() / 6,
                t.bark[0].len() / 3,
                t.bark[1].len() / 3,
                t.bark[2].len() / 3,
                f.top,
                f.radius,
                f.below,
                f.cover[0],
                f.cover[1],
                f.cover[2]
            );
        }
    }
    c.check("all shapes are generated in under a second", took < 1.0, "all");
    check_far(&mut c, &trees);
    let mut failed = 0;
    for i in 0..c.names.len() {
        if c.bad[i].is_empty() {
            println!("PASS  {}", c.names[i]);
        } else {
            println!("FAIL  {}:{}", c.names[i], c.bad[i]);
            failed += 1;
        }
    }
    println!("generation of all {} variants: {:.0} ms", trees.len(), took * 1000.0);
    println!("hash {:016x}", hash);

    if let Some(dir) = dir {
        std::fs::create_dir_all(&dir).expect("cannot make the directory");
        for s in 0..SPECIES {
            for v in 0..VARIANTS {
                let big = view(&trees[s * VARIANTS + v], s, 700, 1.0);
                let mut pic = Picture::new(big.w / 2, big.h / 2);
                big.halve_into(&mut pic, 0, 0);
                pic.write(&format!("{}/{}-{}.ppm", dir, NAMES[s], v));
            }
        }
        let cell_h = 300;
        let mut widths = [0usize; SPECIES];
        let mut across = 0;
        for s in 0..SPECIES {
            widths[s] = (wide(s) / 1.10 * cell_h as f32) as usize;
            across += widths[s] * VARIANTS;
        }
        let mut sheet = Picture::new(across, cell_h * 4);
        let shares = [1.0f32, 0.25, 1.0 / 16.0, 1.0 / 64.0];
        for row in 0..4 {
            let mut left = 0;
            for s in 0..SPECIES {
                for v in 0..VARIANTS {
                    view(&trees[s * VARIANTS + v], s, cell_h, shares[row]).halve_into(&mut sheet, left, row * cell_h);
                    left += widths[s];
                }
            }
        }
        sheet.write(&format!("{}/sheet.ppm", dir));
        println!("pictures in {}", dir);
    }
    if failed > 0 {
        std::process::exit(1);
    }
}
