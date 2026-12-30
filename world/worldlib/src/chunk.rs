// chunk - one 1000-unit chunk of the world turned into a fang Batch: terrain on the 100-unit relief nodes (one fang unit per
// node), water, roads, buildings, trees and rocks. Also the height of the mesh itself, which the camera collides with.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_GROUND, MAT_WATER};
use fang::color::Color;
use fang::math::Vec3;
use worldgen::airfield::Airfield;
use worldgen::biome::{biome_weights, Weights};
use worldgen::colour::{land_colour, mix3, mountain_colour, relief_colour, snow_of, wet_shore, Look, LAKE_SAND, WET_BAND};
use worldgen::hash::Seed;
use worldgen::relief;
use worldgen::noise::{smooth, vnoise2};
use worldgen::roads::ROAD_HALF;
use worldgen::terrain::{height_scale, Cache, Ctx};
use worldgen::zones::{zone_for_chunk, Lobes, ZONE_FOREST};

use crate::airfield;
use crate::doors::Doors;
use crate::gfx::Pal;
use crate::housewalk::{HouseWalk, PlanSlot};
use crate::nightlights::Lamp;
use crate::obstacle::Obstacle;
use crate::scatter;
use crate::shapes::{pt, tri_out};
use crate::farmap;
use crate::grove::{self, Grove};
use crate::sites::Ask;
use crate::town::{self, HouseSpec};
use crate::townprops;
use crate::screens::{self, Screen};
use crate::townsign;

pub const WATER_Y: f64 = -1.5; // game units
pub const CELLS: usize = 10;
pub const NODES: usize = 11;

pub struct Chunk {
    pub live: bool,
    pub cx: i32,
    pub cy: i32,
    pub land: Batch,
    pub water: Batch, // the see-through water of the richer look with a sea (empty otherwise: the water is in `land`)
    pub hn: [f32; 121], // mesh height of every node, game units
    pub wn: [f32; 121], // the height of the water's surface at every node: WATER_Y but for the lakes and rivers of the rolling land (World::water)
    pub falls: Vec<crate::falls::Brink>, // where that water comes down over a ledge (falls.rs)
    pub ways: Vec<crate::statuepark_stairs::Way>, // the park's stairs in it: exact ground (statuepark_stairs.rs)
    pub rn: [f32; 121], // the mesh the roads are laid on: hn, but for a bridge (bridge.rs)
    pub lift: Vec<u8>,  // how far the road surface stands above the terrain in each 20-unit cell (LIFT_N x LIFT_N), 0 off the roads
    pub obs: Vec<Obstacle>, // what stops a walker or an aeroplane here: houses that reach into the chunk, trees, rocks, the hangar
    pub detail: bool, // built with everything (false: the far variant: simple trees and rocks, asphalt only)
    pub tris: u32, // triangles of `land` when it was built (it may be dropped after an upload)
    // Walk-in houses (all empty and false with the switch off): the houses this chunk draws that may be opened, those it was built with
    // rooms, and whether it was built as the variant with rooms. Mesh and walls change together because both are here.
    pub lots: Vec<HouseSpec>,
    pub open: Vec<HouseWalk>,
    pub inner: bool,
    pub sheds: u32, // how many sheds it draws closed that could have a room (sites.rs)
    pub ajar: u32, // how many of its closed houses show an open front door (doors.rs)
    pub made: u32,   // which build of its world this is (World::build_at): a chunk built again in its place has another
    pub stale: bool, // an edit has touched it since: to be built again, and drawn as it is until then
    // what the ground cover needs after `land` has gone to the GPU; only filled for a detailed chunk of the richer look (groundcover.rs)
    pub gcol: Vec<Color>,   // the ground's colour at every node
    pub forest: bool,       // a forest chunk
    pub air: Vec<Airfield>, // the airfields near enough to keep clear of
    pub sock: Option<[f64; 3]>, // the foot of the windsock's mast that stands in it (the richer look: the sock is drawn on it, windsock.rs)
    pub keep: Vec<[f64; 6]>, // ground the towns' dressing covers (townprops.rs): x, y, direction, half its length and half its width
    pub beds: Vec<crate::beds::Bed>, // and what grows in it: fields, vegetables, flowers (beds.rs); a detailed chunk only
    pub grove: Grove,        // its branching trees, far variant included (Pal::forest only; without it the trees are in `land`)
    pub trod: Vec<(f64, f64)>, // the low shrubs of its ground cover that are flat (brush.rs), by their places in it
    pub lamps: Vec<Lamp>,    // the street and porch lamps of the chunk (nightlights.rs), far variant included; the richer look only
    pub signs: Vec<crate::signfall::Stood>, // its road signs, to be knocked over whole; a detailed chunk only
    pub screens: Vec<Screen>, // what the cameras keep before (screens.rs); a detailed chunk only
    // a shared world's vehicles (fleet.rs): whether `obs` has them, at its end, and the seed's own once worked out
    pub felled: Vec<(u32, Obstacle)>, // what cars have knocked down here, with its place in `obs` as it was made (felled.rs)
    pub repaint: bool, // and its picture still has some of that, or has not some that stands again
    pub fleeted: bool,
    pub seeds: Option<Vec<crate::fleet::Own>>,
}

pub const LIFT_N: usize = 50;

impl Chunk {
    pub fn empty() -> Chunk {
        Chunk { live: false, cx: 0, cy: 0, land: Batch::new(), water: Batch::new(), hn: [0.0f32; 121], wn: [WATER_Y as f32; 121], falls: Vec::new(), ways: Vec::new(), rn: [0.0f32; 121], lift: Vec::new(), obs: Vec::new(), detail: true, tris: 0, lots: Vec::new(), open: Vec::new(), inner: false, sheds: 0, ajar: 0, made: 0, stale: false, gcol: Vec::new(), forest: false, air: Vec::new(), sock: None, keep: Vec::new(), beds: Vec::new(), grove: Grove::empty(), trod: Vec::new(), lamps: Vec::new(), signs: Vec::new(), screens: Vec::new(), felled: Vec::new(), repaint: false, fleeted: false, seeds: None }
    }
}

// The height of the terrain mesh at (lx, ly), game units local to the chunk (0..1000): the two triangles of each cell.
pub fn surf(hn: &[f32; 121], lx: f64, ly: f64) -> f64 {
    let fx = lx / 100.0;
    let fy = ly / 100.0;
    let mut i = fx.floor() as i32;
    let mut j = fy.floor() as i32;
    if i < 0 {
        i = 0;
    }
    if i > 9 {
        i = 9;
    }
    if j < 0 {
        j = 0;
    }
    if j > 9 {
        j = 9;
    }
    let mut u = fx - (i as f64);
    let mut v = fy - (j as f64);
    if u < 0.0 {
        u = 0.0;
    }
    if u > 1.0 {
        u = 1.0;
    }
    if v < 0.0 {
        v = 0.0;
    }
    if v > 1.0 {
        v = 1.0;
    }
    let k = (j as usize) * NODES + (i as usize);
    let h00 = hn[k] as f64;
    let h10 = hn[k + 1] as f64;
    let h01 = hn[k + NODES] as f64;
    let h11 = hn[k + NODES + 1] as f64;
    if u + v <= 1.0 {
        h00 + u * (h10 - h00) + v * (h01 - h00)
    } else {
        h11 + (1.0 - u) * (h01 - h11) + (1.0 - v) * (h10 - h11)
    }
}

pub fn ground_colour(ctx: &Ctx, look: &Look, pal: &Pal, x: f64, y: f64, h: f64, slope: f64, w: Weights, wood: f64) -> Color {
    let rn = ctx.road_near(x, y);
    let mut dirt = 0.0;
    if rn < ROAD_HALF + 210.0 {
        let mut e = rn - ROAD_HALF;
        if e < 0.0 {
            e = 0.0;
        }
        dirt = (1.0 - e / 210.0) * 0.55;
    }
    let mut c0 = land_colour(&ctx.seed, x, y, w, dirt, look);
    if wood > 0.0 && !ctx.on_pad(x, y) && ctx.air_clear(x, y, 900.0) {
        c0 = grove::floor(look, x, y, c0, wood * (1.0 - dirt / 0.55) * (1.0 - ((h - 4500.0) / 2000.0).max(0.0).min(1.0)), true);
    }
    let mut sl = slope;
    let mut mount = -1.0;
    if ctx.seed.relief {
        mount = relief::slope(&ctx.seed, x, y);
        if mount >= 0.0 {
            sl = mount;
        }
    }
    let mut c1 = relief_colour(c0, h, sl, look, height_scale(&ctx.seed));
    if mount >= 0.0 {
        c1 = mountain_colour(c1, h, mount, vnoise2(x / 800.0, y / 800.0, 41), vnoise2(x / 130.0, y / 130.0, 42), look, &snow_of(&ctx.seed));
    }
    // coastal sandy beach and wet surf edge (island mode)
    if ctx.seed.island > 0 {
        let sd = worldgen::island::sea_depth(&ctx.seed, x, y);
        if sd > -worldgen::island::BEACH {
            let jitter = (vnoise2(x / 350.0, y / 350.0, 43) - 0.5) * 260.0;
            let bt = 1.0 - smooth(((-sd + jitter - worldgen::island::BEACH * 0.3) / (worldgen::island::BEACH * 0.7)).max(0.0).min(1.0));
            let bt = bt * (1.0 - worldgen::island::cliff_share(&ctx.seed, x, y)); // no sand under the cliffs
            c1 = mix3(c1, worldgen::colour::grass_colour(&ctx.seed, x, y, &look.beach), bt);
            if sd > -160.0 {
                c1 = wet_shore(c1, sd, 140.0, look.wet, vnoise2(x / 90.0, y / 90.0, 40));
                return pal.c(c1);
            }
        }
    }
    // wet bank and lake / river bed
    let g = ctx.depth(x, y);
    if g > -WET_BAND {
        let bank = if !ctx.fresh.none {
            let n = vnoise2(x / 180.0, y / 180.0, 44);
            let cobble = [0.36 + 0.06 * n, 0.34 + 0.05 * n, 0.28 + 0.04 * n];
            mix3(LAKE_SAND, cobble, 0.65 + 0.25 * (1.0 - n))
        } else {
            LAKE_SAND
        };
        let c2 = wet_shore(c1, g, 60.0, bank, vnoise2(x / 90.0, y / 90.0, 40));
        return pal.c(c2);
    }
    pal.c(c1)
}

// Shallow to deep by lakeDeepness of the water-field (positive = deep), blended over about 250 units.
fn water_colour(pal: &Pal, deepness: f64) -> Color {
    let mut t = 0.5 + deepness / 250.0;
    if t < 0.0 {
        t = 0.0;
    }
    if t > 1.0 {
        t = 1.0;
    }
    pal.c(mix3(pal.water_shallow, pal.water_deep, smooth(t)))
}

// What the richer look's water shader needs at a corner of a water quad, sent as the corner's colour (the shader takes its colour from
// this and draws the shore itself): red the depth of the water over the mesh's own bed (-4 to 44 units; it is below zero on land, and
// as the quad and the ground share their triangles it is exactly zero where the two cut), green the distance into the lake from its
// shore (-200 to 800), blue the shallow to deep share of water_colour. All three blend across the triangles.
fn water_data(ctx: &Ctx, x: f64, y: f64, h: f64, level: f64) -> Color {
    let depth = (level - h + 4.0) / 48.0;
    let shore = (ctx.depth(x, y) + 200.0) / 1000.0;
    let deep = 0.5 + ctx.deepness(x, y) / 250.0;
    Color::rgb((depth.max(0.0).min(1.0) * 255.0 + 0.5) as u8, (shore.max(0.0).min(1.0) * 255.0 + 0.5) as u8, (smooth(deep.max(0.0).min(1.0)) * 255.0 + 0.5) as u8)
}

// The same for the see-through water (fangvk's water.vert). The colour: red the depth of the still water over the mesh's bed (-12 to 52
// units), green the distance into the water from the shore (-200 to 800), blue the share of the swell (World::openness). The "normal":
// x the depth beyond 52 units (in 384ths), z 1 for water above the sea's level, which look.frag does not colour from below.
//
// Where the water runs (Seed::flow) there is more in the same bytes, which water.vert takes apart: y is the flow to the east; z, still 0 or 1 at
// rest, has the flow to the south in its size, 1 to 126 of 127 with 63.5 for none, and is below zero at the sea's level; blue above the lake's share is how white the water is.
fn sea_data(ctx: &Ctx, x: f64, y: f64, h: f64, level: f64, white: f64) -> (Color, Vec3) {
    let depth = level - h;
    let fine = (depth + 12.0) / 64.0;
    let shore = (ctx.depth(x, y) + 200.0) / 1000.0;
    // (dry nodes of the beach are the sea's too, or the sheet would end in a straight line; no swell moves them, having no depth)
    let s = worldgen::island::sea_depth(&ctx.seed, x, y);
    let open = if s > 0.0 || (depth <= 0.0 && level < WATER_Y + 0.5 && s > -FILM_REACH - 200.0) { 1.0 } else { crate::waves::LAKE };
    let mut c = Color::rgb((fine.max(0.0).min(1.0) * 255.0 + 0.5) as u8, (shore.max(0.0).min(1.0) * 255.0 + 0.5) as u8, (open * 255.0 + 0.5) as u8);
    let deep = ((depth - 52.0) / 384.0).max(0.0).min(1.0);
    let fresh = if level > WATER_Y + 0.5 { 1.0 } else { 0.0 };
    if ctx.seed.flow && open < 1.0 && !ctx.fresh.none {
        let f = ctx.fresh.flow(x, y);
        if f.x != 0.0 || f.y != 0.0 || white > 0.0 {
            let most = worldgen::islerivers::FASTEST;
            let south = (63.5 + 62.5 * (f.y / most).max(-1.0).min(1.0)).round() / 127.0;
            c.b = (c.b as f64 + 200.0 * f.white.max(white) + 0.5) as u8;
            return (c, Vec3::new(deep as f32, (f.x / most) as f32, if fresh > 0.0 { south as f32 } else { -south as f32 }));
        }
    }
    (c, Vec3::new(deep as f32, 0.0, fresh))
}

// Where the sea's surface is drawn at a node: at the still level, but where the beach stands a little above it, just over the sand, so that
// the sheet that runs up the beach has something to be drawn on (the shader says how far it comes).
fn film_level(ctx: &Ctx, x: f64, y: f64, h: f64, level: f64) -> f64 {
    let s = worldgen::island::sea_depth(&ctx.seed, x, y);
    // (farther than the quads go: a corner beyond the reach must stay over the sand too, or the quad dips under it in a straight line)
    if level < WATER_Y + 0.5 && s > -FILM_REACH - 200.0 && h + FILM_LIFT > level && h < level + FILM_HIGH {
        h + FILM_LIFT
    } else {
        level
    }
}

const FILM_REACH: f64 = 200.0; // how far inland of the shore line the film's quads go, units
const FILM_LIFT: f64 = 0.8;
const FILM_HIGH: f64 = 14.0; // no film on ground that stands higher over the sea than this

// The ground nodes' own colours and normals, for a renderer that blends them across the triangles. Both are functions of the place, so
// the chunks on either side of an edge nearly agree: Ctx::ground answers beyond the chunk with the height at its border, so there the slope
// across the edge comes out about half as steep, on each side from its own ground (streetcheck's `seam` says how much that shows).
fn smooth_ground(b: &mut Batch, ctx: &Ctx, look: &Look, pal: &Pal, hn: &[f32; 121], ox: f64, oy: f64) {
    let n = NODES as i32;
    // the share of forest at the corners, which the neighbours have too, and between them for the colour of the floor
    let mut woods = [0.0f64; 4];
    if pal.forest {
        let mut lobes = Lobes::new();
        for k in 0..4 {
            let (x, y) = (ox + ((k & 1) as f64) * 1000.0, oy + ((k >> 1) as f64) * 1000.0);
            woods[k] = farmap::forest_share(&ctx.seed, &mut lobes, x, y) * (1.0 - worldgen::clearings::open(&ctx.seed, x, y));
        }
    }
    for j in 0..n {
        for i in 0..n {
            let x = ox + (i as f64) * 100.0;
            let y = oy + (j as f64) * 100.0;
            let (fu, fv) = ((i as f64) * 0.1, (j as f64) * 0.1);
            let wood = (woods[0] * (1.0 - fu) + woods[1] * fu) * (1.0 - fv) + (woods[2] * (1.0 - fu) + woods[3] * fu) * fv;
            let mut h = [0.0f64; 4];
            for k in 0..4 {
                let ii = i + if k == 0 { -1 } else if k == 1 { 1 } else { 0 };
                let jj = j + if k == 2 { -1 } else if k == 3 { 1 } else { 0 };
                if ii >= 0 && ii < n && jj >= 0 && jj < n {
                    h[k] = hn[(jj * n + ii) as usize] as f64;
                } else {
                    let px = ox + (ii as f64) * 100.0;
                    let py = oy + (jj as f64) * 100.0;
                    h[k] = ((ctx.ground(px, py) + ctx.bed(px, py)) as f32) as f64;
                    if ctx.seed.flow && !ctx.fresh.none {
                        // the steep sides of a river would show the seam: there the land goes on as it is inside, and the river as it is
                        let here = hn[(j * n + i) as usize] as f64;
                        let inner = hn[((2 * j - jj) * n + 2 * i - ii) as usize] as f64;
                        if let Some(g) = ctx.fresh.beyond(px, py, 2.0 * here - inner) {
                            h[k] = g;
                        }
                    }
                }
            }
            let gx = (h[1] - h[0]) / 200.0;
            let gy = (h[3] - h[2]) / 200.0;
            b.smooth_normals.push(Vec3::new(-gx as f32, 1.0, -gy as f32).normalized());
            let w = biome_weights(&ctx.seed, x, y);
            b.smooth_colors.push(ground_colour(ctx, look, pal, x, y, hn[(j * n + i) as usize] as f64, (gx * gx + gy * gy).sqrt(), w, wood));
        }
    }
}

// `detail` false builds the far variant: the same terrain, water and airfields, trees in a few faces of the same silhouette and mean
// colour, rocks as four-sided pyramids, roads asphalt only (no kerbs or dashes). Houses are plain
// boxes with roofs (the richer look: with their windows).
pub fn build(seed: &Seed, cache: &mut Cache, look: &Look, pal: &Pal, cx: i32, cy: i32, detail: bool) -> Chunk {
    build_with(seed, cache, look, pal, cx, cy, detail, false, false, &Vec::new(), &Doors::none())
}

// As build, with walk-in houses when `houses`: `inner` asks for the variant with rooms, which is built only if `plans` has the plan of
// every house of the chunk that may be opened (no plan is made here). `doors`: whether doors work, and how they were left.
pub fn build_with(seed: &Seed, cache: &mut Cache, look: &Look, pal: &Pal, cx: i32, cy: i32, detail: bool, houses: bool, inner: bool, plans: &Vec<PlanSlot>, doors: &Doors) -> Chunk {
    let ctx = Ctx::new(seed, cache, cx, cy);
    let ox = (cx as f64) * 1000.0;
    let oy = (cy as f64) * 1000.0;
    let mut ch = Chunk::empty();
    ch.live = true;
    ch.cx = cx;
    ch.cy = cy;
    ch.detail = detail;
    // node heights (the relief nodes with the lot pads blended in, and the lake bed dug in)
    for j in 0..NODES {
        for i in 0..NODES {
            let x = ox + (i as f64) * 100.0;
            let y = oy + (j as f64) * 100.0;
            let h = ctx.ground(x, y) + ctx.bed(x, y);
            ch.hn[j * NODES + i] = h as f32;
            ch.wn[j * NODES + i] = ctx.water_node(j * NODES + i, h) as f32;
            ch.rn[j * NODES + i] = (h + ctx.fresh.deck[j * NODES + i]) as f32;
        }
    }
    if let Some(net) = cache.laid(seed) {
        if net.civic {
            crate::deck::raise(&mut ch.rn, &net.places, ox, oy);
        }
    }
    let mut b = Batch::new();
    for j in 0..NODES {
        for i in 0..NODES {
            b.add_vertex(pt((i as f64) * 100.0, ch.hn[j * NODES + i] as f64, (j as f64) * 100.0));
        }
    }
    if pal.rich {
        smooth_ground(&mut b, &ctx, look, pal, &ch.hn, ox, oy);
        ch.sock = airfield::sock_foot(&ctx, cx, cy);
        if detail {
            for i in 0..b.smooth_colors.len() {
                ch.gcol.push(b.smooth_colors[i]);
            }
            for k in 0..ctx.air.len() {
                ch.air.push(ctx.air[k]);
            }
            let mut lobes = Lobes::new();
            ch.forest = zone_for_chunk(seed, &ctx.lakes, &mut lobes, cx, cy) == ZONE_FOREST;
        }
    }
    let mouth = if detail { crate::bunker::opening(&ctx, ox, oy) } else { None };
    let ways = match cache.laid(seed) {
        Some(net) if net.civic => crate::statuepark_stairs::near(net.places.park.as_ref(), ox, oy),
        _ => Vec::new(),
    };
    let bare = crate::statuepark_stairs::holes(&ways, ox, oy);
    let up = Vec3::new(0.0, -1.0, 0.0);
    // water_data of the nodes under water quads, each worked out once
    let mut wet = [Color::BLACK; 121];
    let mut known = [false; 121];
    let see = pal.rich && seed.sea;
    let mut sea = Batch::new();
    let falls = crate::falls::near(&ctx, ox, oy);
    for j in 0..CELLS {
        for i in 0..CELLS {
            let k = j * NODES + i;
            let h00 = ch.hn[k] as f64;
            let h10 = ch.hn[k + 1] as f64;
            let h01 = ch.hn[k + NODES] as f64;
            let h11 = ch.hn[k + NODES + 1] as f64;
            let xc = ox + ((i as f64) + 0.5) * 100.0;
            let yc = oy + ((j as f64) + 0.5) * 100.0;
            let w = biome_weights(seed, xc, yc);
            let v00 = k as u32;
            let v10 = (k + 1) as u32;
            let v01 = (k + NODES) as u32;
            let v11 = (k + NODES + 1) as u32;
            b.mat = MAT_GROUND;
            if let Some(m) = mouth.filter(|m| crate::bunker::meets(m, (i as f64) * 100.0, (j as f64) * 100.0)) {
                let bare = ground_colour(&ctx, look, pal, xc, yc, h00, 0.0, w, 0.0);
                for t in [[v00, v01, v10], [v10, v01, v11]] {
                    crate::bunker::less_mouth(&mut b, &m, t, bare);
                }
            } else if pal.rich && b.smooth_colors.len() >= 121 {
                // the richer look draws with the vertices' own colours, so the triangles' face colours are never read
                let c = b.smooth_colors[k];
                for t in [[v00, v01, v10], [v10, v01, v11]] {
                    if bare.is_empty() || !crate::statuepark_stairs::less_ground(&mut b, &bare, t, c) {
                        b.add_tri(t[0], t[1], t[2], c);
                    }
                }
            } else {
                // (v00, v01, v10) and (v10, v01, v11), centroids a third / two thirds into the cell
                let ha = (h00 + h01 + h10) / 3.0;
                let sa = (((h10 - h00) * (h10 - h00) + (h01 - h00) * (h01 - h00)).sqrt()) / 100.0;
                let ca = ground_colour(&ctx, look, pal, ox + ((i as f64) + 0.3333) * 100.0, oy + ((j as f64) + 0.3333) * 100.0, ha, sa, w, 0.0);
                if bare.is_empty() || !crate::statuepark_stairs::less_ground(&mut b, &bare, [v00, v01, v10], ca) {
                    b.add_tri(v00, v01, v10, ca);
                }
                let hb = (h10 + h01 + h11) / 3.0;
                let sb = (((h11 - h01) * (h11 - h01) + (h11 - h10) * (h11 - h10)).sqrt()) / 100.0;
                let cb = ground_colour(&ctx, look, pal, ox + ((i as f64) + 0.6667) * 100.0, oy + ((j as f64) + 0.6667) * 100.0, hb, sb, w, 0.0);
                if bare.is_empty() || !crate::statuepark_stairs::less_ground(&mut b, &bare, [v10, v01, v11], cb) {
                    b.add_tri(v10, v01, v11, cb);
                }
            }
            // water: a quad over every cell with a corner below the surface (the depth test cuts the shore), flat but in a river
            let w4 = [ch.wn[k] as f64, ch.wn[k + NODES] as f64, ch.wn[k + 1] as f64, ch.wn[k + NODES + 1] as f64];
            let mut cut = None;
            for f in 0..falls.len() {
                if falls[f].cuts((i as f64) * 100.0, (j as f64) * 100.0) {
                    cut = Some(f);
                }
            }
            if see {
                let corners = [k, k + NODES, k + 1, k + NODES + 1];
                let mut under = false;
                let mut beach = false;
                let mut high = false;
                for q in 0..4 {
                    let n = corners[q];
                    let h = ch.hn[n] as f64;
                    under = under || h < w4[q];
                    let s = worldgen::island::sea_depth(&ctx.seed, ox + ((n % NODES) as f64) * 100.0, oy + ((n / NODES) as f64) * 100.0);
                    beach = beach || s > -FILM_REACH * 0.8;
                    high = high || h >= w4[q] + FILM_HIGH;
                }
                if let (true, Some(f)) = (under, cut) {
                    // the two levels at a fall, cut along its lip
                    let f = &falls[f];
                    let parts = crate::falls::split(f, (i as f64) * 100.0, (j as f64) * 100.0);
                    sea.mat = MAT_WATER;
                    for s in 0..2 {
                        let at = sea.positions.len() as u32;
                        for q in 0..parts[s].len() {
                            let (x, y) = parts[s][q];
                            let h = surf(&ch.hn, x, y);
                            let z = f.corner(s, x, y, h, &ch.wn);
                            sea.add_vertex(pt(x, z, y));
                            let (c, data) = sea_data(&ctx, ox + x, oy + y, if s == 0 { crate::falls::bed(&falls, x, y, h) } else { h }, z, 0.0);
                            sea.smooth_colors.push(c);
                            sea.smooth_normals.push(data);
                        }
                        for q in 2..parts[s].len() {
                            tri_out(&mut sea, at, at + (q as u32) - 1, at + (q as u32), up, Color::BLACK);
                        }
                    }
                } else if under || (beach && !high && ctx.road_near(xc, yc) > ROAD_HALF + 90.0) {
                    let at = sea.positions.len() as u32;
                    for q in 0..4 {
                        let n = corners[q];
                        let x = ox + ((n % NODES) as f64) * 100.0;
                        let y = oy + ((n / NODES) as f64) * 100.0;
                        let h = ch.hn[n] as f64;
                        let level = ch.wn[n] as f64;
                        sea.add_vertex(pt(((n % NODES) as f64) * 100.0, film_level(&ctx, x, y, h, level), ((n / NODES) as f64) * 100.0));
                        let (c, data) = sea_data(&ctx, x, y, crate::falls::bed(&falls, x - ox, y - oy, h), level, 0.0);
                        sea.smooth_colors.push(c);
                        sea.smooth_normals.push(data);
                    }
                    sea.mat = MAT_WATER;
                    tri_out(&mut sea, at, at + 1, at + 2, up, Color::BLACK);
                    tri_out(&mut sea, at + 2, at + 1, at + 3, up, Color::BLACK);
                }
            } else if h00 < w4[0] || h01 < w4[1] || h10 < w4[2] || h11 < w4[3] {
                let x0 = (i as f64) * 100.0;
                let y0 = (j as f64) * 100.0;
                if let Some(f) = cut {
                    // the same in opaque water
                    let f = &falls[f];
                    let parts = crate::falls::split(f, x0, y0);
                    b.mat = MAT_WATER;
                    let colour = if pal.rich { Color::BLACK } else { water_colour(pal, ctx.deepness(xc, yc)) };
                    for s in 0..2 {
                        let at = b.positions.len() as u32;
                        for q in 0..parts[s].len() {
                            let (x, y) = parts[s][q];
                            let h = surf(&ch.hn, x, y);
                            let z = f.corner(s, x, y, h, &ch.wn);
                            b.add_vertex(pt(x, z, y));
                            if pal.rich {
                                b.smooth_colors.push(water_data(&ctx, ox + x, oy + y, h, z));
                                b.smooth_normals.push(Vec3::new(0.0, 1.0, 0.0));
                            }
                        }
                        for q in 2..parts[s].len() {
                            tri_out(&mut b, at, at + (q as u32) - 1, at + (q as u32), up, colour);
                        }
                    }
                    continue;
                }
                let a = b.add_vertex(pt(x0, w4[0], y0));
                let c = b.add_vertex(pt(x0, w4[1], y0 + 100.0));
                let d = b.add_vertex(pt(x0 + 100.0, w4[2], y0));
                let e = b.add_vertex(pt(x0 + 100.0, w4[3], y0 + 100.0));
                b.mat = MAT_WATER;
                let mut wa = Color::BLACK;
                let mut wb = Color::BLACK;
                if !pal.rich {
                    wa = water_colour(pal, ctx.deepness(ox + x0 + 33.3, oy + y0 + 33.3));
                    wb = water_colour(pal, ctx.deepness(ox + x0 + 66.7, oy + y0 + 66.7));
                }
                tri_out(&mut b, a, c, d, up, wa);
                tri_out(&mut b, d, c, e, up, wb);
                if pal.rich {
                    // Only water adds vertices in this loop, so the lists of own colours stay in step with the positions: a, c, d, e.
                    let corners = [k, k + NODES, k + 1, k + NODES + 1];
                    for q in 0..4 {
                        let n = corners[q];
                        if !known[n] {
                            known[n] = true;
                            wet[n] = water_data(&ctx, ox + ((n % NODES) as f64) * 100.0, oy + ((n / NODES) as f64) * 100.0, ch.hn[n] as f64, ch.wn[n] as f64);
                        }
                        b.smooth_colors.push(wet[n]);
                        b.smooth_normals.push(Vec3::new(0.0, 1.0, 0.0));
                    }
                }
            }
        }
    }
    if see && falls.len() > 0 {
        sea.mat = MAT_WATER;
        crate::falls::add_sheets(&mut sea, &falls, Color::BLACK, |sea, x, y, z, white| {
            let at = sea.add_vertex(pt(x, z, y));
            let (mut c, data) = sea_data(&ctx, ox + x, oy + y, z - 14.0, z, white);
            c.g = 255; // (it has no shore)
            sea.smooth_colors.push(c);
            sea.smooth_normals.push(data);
            at
        });
    }
    b.mat = MAT_PLAIN;
    if !see && falls.len() > 0 {
        crate::falls::add_sheets(&mut b, &falls, Color::rgb(206, 222, 232), |b, x, y, z, _| b.add_vertex(pt(x, z, y)));
    }
    let mut lift = vec![0u8; LIFT_N * LIFT_N];
    let mut obs: Vec<Obstacle> = Vec::new();
    crate::falls::add_ledges(&mut b, &falls, pal, &ch.hn, &mut lift, &mut obs, ox, oy);
    town::add_roads(&mut b, &ctx, pal, &ch.rn, &mut lift, cx, cy, detail);
    town::add_organic_roads(&mut b, &ctx, pal, &ch.rn, &mut lift, cx, cy, detail);
    if !ctx.fresh.none {
        crate::bridge::add(&mut b, &ctx, pal, &ch.hn, &ch.rn, &mut lift, &mut obs, ox, oy, detail);
    }
    if houses && detail {
        town::openable_lots(&ctx, cx, cy, &mut ch.lots);
        airfield::add_lots(&ctx, cx, cy, &mut ch.lots);
        ch.inner = inner && town::all_planned(&ch.lots, plans);
    }
    let ask = Ask { houses: houses, inner: ch.inner, plans: plans, doors: doors };
    airfield::add_airfields(&mut b, &ctx, pal, &ch.hn, &mut lift, &mut obs, cx, cy, &ask, &mut ch.open);
    crate::airbase::add(&mut b, &ctx, &cache.falling, pal, &ch.hn, &mut lift, &mut obs, &mut ch.lamps, &mut ch.signs, cx, cy, detail, &ask, &mut ch.open);
    if let Some(site) = ctx.site {
        let face = crate::outposts::facing(cache.laid(seed).as_deref());
        crate::outposts::add(&mut b, &mut obs, &mut lift, site, pal, cx, cy, face);
    }
    if let Some(net) = cache.laid(seed) {
        if let Some(lift) = &net.lift {
            crate::skilift::add(&mut b, &mut obs, &mut ch.keep, seed, lift, pal, cx, cy);
        }
        if let Some(power) = &net.power {
            crate::powerline::add(&mut b, &mut obs, &mut ch.keep, &ch.hn, seed, power, pal, cx, cy, detail);
        }
        if net.civic {
            crate::landmarks::add(&mut b, &mut obs, &mut lift, &ch.hn, &net.places, pal, cx, cy, detail);
        }
    }
    if seed.civic {
        crate::parks::add(&mut b, &ctx, pal, &mut obs, &mut ch.keep, &mut ch.beds, cx, cy, detail);
    }
    ch.lift = lift;
    town::add_buildings(&mut b, &ctx, pal, &mut obs, cx, cy, detail, ch.inner, plans, doors, &mut ch.open, &mut ch.screens);
    if !doors.list.is_empty() {
        let mut lots: Vec<HouseSpec> = Vec::new(); // `ch.lots` is empty in a far chunk
        town::openable_lots(&ctx, cx, cy, &mut lots);
        if houses {
            airfield::add_lots(&ctx, cx, cy, &mut lots);
        }
        ch.ajar = town::count_ajar(&lots, &ch.open, doors);
    }
    let mut empty: Vec<(i32, i32)> = Vec::new();
    scatter::add_scatter(&mut b, &ctx, pal, &ch.hn, &mut obs, cx, cy, detail, &mut empty, &mut ch.grove);
    if let Some(net) = cache.laid(seed).filter(|n| n.civic) {
        if let Some(park) = &net.places.park {
            let hn = &ch.hn;
            crate::statuepark_trees::add(park, pal, &ctx.edits, &|x, y| surf(hn, x, y), cx, cy, detail, &mut obs, &mut ch.grove);
        }
    }
    if seed.flow && !ctx.fresh.none {
        scatter::add_boulders(&mut b, &ctx, pal, &ch.hn, &ch.wn, &falls, &mut obs, cx, cy, detail);
    }
    if pal.rich {
        // fences, lamps, gardens
        let mut moved = townprops::Moved::new();
        townprops::add_props_lit(&mut b, &ctx, pal, &ch.hn, &mut obs, &mut ch.keep, &mut ch.lamps, &mut moved, cx, cy, detail, &ask, &mut ch.open, &mut ch.screens);
        for i in 0..moved.beds.len() {
            ch.beds.push(moved.beds[i]);
        }
        ch.signs.append(&mut moved.signs);
        for i in 0..moved.sheds.len() {
            ch.sheds += 1;
            ch.ajar += if doors.front_open(&moved.sheds[i]) { 1 } else { 0 };
        }
        if detail {
            let first = b.colors.len();
            townsign::add_signs(&mut b, &ctx, pal, &ch.hn, &mut obs, &mut ch.keep, &mut ch.signs, cx, cy);
            screens::collect(&b, first, ox, oy, None, &mut ch.screens);
            let n = obs.len();
            for i in 0..moved.gone.len() {
                obs.push(moved.gone[i]);
            }
            scatter::add_bushes(&mut b, &ctx, pal, &ch.hn, &obs, &ch.keep, &empty, cx, cy, ch.forest, &mut ch.grove);
            if pal.forest && ch.forest {
                scatter::add_undergrowth(&mut b, &ctx, pal, &ch.hn, &obs, &ch.keep, cx, cy, &mut ch.grove);
            }
            obs.truncate(n);
        }
        for i in 0..moved.placed.len() {
            obs.push(moved.placed[i]);
        }
    }
    b.finish();
    ch.tris = b.triangle_count() as u32;
    ch.obs = obs;
    ch.land = b;
    ch.water = sea;
    ch.falls = falls;
    ch.ways = ways;
    ch
}
