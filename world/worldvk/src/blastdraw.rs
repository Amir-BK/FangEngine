// blastdraw - what one sees of what goes up (worldlib's survive_blast.rs): the flash and its light, fire, the ring of dust and the column of
// smoke, earth and sparks that fly, the scorched place it leaves; the lamp of a lit charge and the fuse of a pipe bomb; the way a thing will go
// while G is held and where it would be laid; and how the picture shakes for who stands near. All of it is worked out from the Boom (its
// number, kind, place and age) and numbers of its own, so there is no list of particles to step; all that is kept is the colour of the ground
// under each and the scorched places. It reads the game and changes nothing in it. Lengths here are game units (3 cm).

use fang::batch::{Batch, MAT_PLAIN};
use worldlib::mats::{MAT_LAMP, MAT_LIT};
use fang::color::Color;
use fang::math::{cos, sin, Quat, Vec3};
use fangvk::gpu::{Gpu, DAY_HEAD, DAY_LAMPS};
use fangvk::mesh::{push_batch, Puff, Vertex, VERTEX_BYTES};
use survival::{blast, breaking};
use survival::item;
use worldgen::hash::hash2;
use worldgen::noise::smooth;
use worldlib::game::Game;
use worldlib::obstacle::Obstacle;
use worldlib::shapes::{pt, quad_pts, tri_pts};
use worldlib::survive_blast::{Boom, Hull, Lit};
use worldlib::{housechange, ruins, sounding, survive_loot};

use crate::dustdraw::GroundGrid;

const BOOMS: usize = 6;              // drawn at once, the nearest
const FEWER_BEYOND: f64 = 8000.0;    // fewer and larger balls farther off than 240 m,
const HULLS_WITHIN: f64 = 9000.0;    // burnt pumps are drawn so near,
const NONE_BEYOND: f64 = 40000.0;    // and none beyond 1.2 km
const FLASHES: f64 = 0.05;           // seconds the ball of the flash is seen: three frames
const LIGHTS: f64 = 0.35;            // and its light on everything round it fades for so long
const GONE: f64 = 13.8;              // seconds by which all of it has gone (the game keeps the Boom for 14)
const DEBRIS: f64 = 3.5;             // seconds what flew lies before it goes
const SPARKS: f64 = 0.45;            // and so long the sparks fly
const AT_THE_EYE: f32 = 0.45;        // (1.35 m) no stone is drawn so near the eye, where it would fill the picture
const SCORCHES: usize = 16;          // at most; the oldest goes
const SCORCH_SEEN: f64 = 5000.0;     // so near one is drawn (150 m)
const AROUND: usize = 24;            // corners of a scorched place's edge
const SHAKES: f64 = 0.8;             // seconds the picture shakes
const DOTS: f64 = 40.0;              // between two dots of the way a thing will go
const ROOM: usize = 1 << 20;         // left in the dynamic buffer for what is drawn after

// What each kind looks like.
struct Look {
    flash: f64,     // radius of the white ball
    ball: f64,      // radius of the ball of fire,
    burns: f64,     // and for how long it is one
    rolls: bool,    // it rises and turns over, yellow to dark red to smoke
    dust: f64,      // how far the ring runs
    column: f64,    // how wide the smoke over it is
    chunks: usize,  // earth and stones that fly,
    sparks: usize,  // and sparks
    throws: f64,    // how fast
    light: f64,     // of the flash
    scorch: f64,    // radius on the ground
    shake: f64,     // degrees at most
}

fn look(kind: u8) -> Look {
    match kind {
        blast::GRENADE => Look { flash: 48.0, ball: 28.0, burns: 0.15, rolls: false, dust: 150.0, column: 36.0, chunks: 26, sparks: 16, throws: 270.0, light: 2.6, scorch: 34.0, shake: 0.7 },
        blast::PIPE_BOMB => Look { flash: 62.0, ball: 42.0, burns: 0.22, rolls: false, dust: 175.0, column: 42.0, chunks: 28, sparks: 22, throws: 290.0, light: 3.0, scorch: 42.0, shake: 0.85 },
        blast::CHARGE => Look { flash: 100.0, ball: 52.0, burns: 0.3, rolls: false, dust: 330.0, column: 80.0, chunks: 36, sparks: 24, throws: 370.0, light: 5.0, scorch: 80.0, shake: 1.2 },
        blast::GAS => Look { flash: 90.0, ball: 78.0, burns: 1.2, rolls: true, dust: 230.0, column: 70.0, chunks: 24, sparks: 20, throws: 300.0, light: 4.0, scorch: 80.0, shake: 1.0 },
        blast::FUEL => Look { flash: 100.0, ball: 98.0, burns: 1.2, rolls: true, dust: 240.0, column: 92.0, chunks: 20, sparks: 24, throws: 290.0, light: 4.5, scorch: 100.0, shake: 0.9 },
        _ => Look { flash: 140.0, ball: 98.0, burns: 1.2, rolls: true, dust: 380.0, column: 110.0, chunks: 36, sparks: 24, throws: 390.0, light: 5.0, scorch: 130.0, shake: 1.2 },
    }
}

// 0 up to `from`, 1 from `to` on, softly between.
fn rise(t: f64, from: f64, to: f64) -> f64 {
    smooth(((t - from) / (to - from)).max(0.0).min(1.0))
}

// 1 - e^(-t / slow): fast at first, then slower and slower, towards 1.
fn eased(t: f64, slow: f64) -> f64 {
    1.0 - fang::math::exp2((-t / slow * 1.4427) as f32) as f64
}

fn flat(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    ((ax - bx) * (ax - bx) + (ay - by) * (ay - by)).sqrt()
}

// A number of its own for thing `n` of what has number `id`, 0 to 1.
fn draws(id: u32, n: usize, k: i32) -> f64 {
    hash2(id as i32, n as i32, 1201 + k)
}

// Empties a batch to be filled again.
fn emptied(b: &mut Batch) {
    b.positions.clear();
    b.indices.clear();
    b.colors.clear();
    b.normals.clear();
    b.mats.clear();
    b.grains.clear();
}

// What a game's place is to the renderer.
fn place(game: &Game, x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(((x - game.ox) * 0.01) as f32, (z * 0.01) as f32, ((y - game.oy) * 0.01) as f32)
}

// What is kept of a boom from when it was first seen.
struct Seen {
    id: u32,
    dust: Color, // of what it went off on
    indoors: bool,
    there: bool,
    grid: GroundGrid, // cached ground heights for puff placement
}

struct Scorch {
    at: [f64; 3],
    ring: Vec<[f64; 3]>, // three rings of AROUND corners, from the inside out
}

pub struct BlastDraw {
    seen: Vec<Seen>,
    scorches: Vec<Scorch>,
    lived: f64, // Survival::seconds a frame ago
    pub calm: bool,
    batch: Batch,
    verts: Vec<Vertex>,
    scratch: Vec<Obstacle>,
}

// Where the balls go.
struct Out<'a> {
    game: &'a Game,
    puffs: &'a mut Vec<Puff>,
    grid: &'a GroundGrid,
}

impl<'a> Out<'a> {
    // A ball of dust or smoke at (x, y, z) with radius `wide`; it fades out towards the cached ground height under it.
    fn ball(&mut self, x: f64, y: f64, z: f64, _from: f64, wide: f64, col: Color, thick: f64, seed: f64, turn: f64) {
        if thick <= 0.004 {
            return;
        }
        let ground = self.grid.at(x, y);
        let at = place(self.game, x, y, z.max(ground + 0.25 * wide));
        self.puffs.push(Puff::cloud(at, (wide * 0.01) as f32, col, thick as f32, (seed * 997.0) as f32, turn as f32, (ground * 0.01) as f32));
    }

    // A ball of dust or smoke at (x, y, z) with radius `wide`, with optional internal fire/ember under-glow.
    fn hot_ball(&mut self, x: f64, y: f64, z: f64, _from: f64, wide: f64, col: Color, thick: f64, seed: f64, turn: f64, ember: f64) {
        if thick <= 0.004 {
            return;
        }
        let ground = self.grid.at(x, y);
        let at = place(self.game, x, y, z.max(ground + 0.25 * wide));
        self.puffs.push(Puff::hot_smoke(at, (wide * 0.01) as f32, col, thick as f32, (seed * 997.0) as f32, turn as f32, (ground * 0.01) as f32, ember as f32));
    }

    // A tongue of flame whose foot is at (x, y, z): half its width, its height, and optional horizontal lean.
    fn flame_lean(&mut self, x: f64, y: f64, z: f64, wide: f64, high: f64, much: f64, seed: f64, lx: f64, lz: f64) {
        if much <= 0.02 {
            return;
        }
        self.puffs.push(Puff::flame_wind(place(self.game, x, y, z), (wide * 0.01) as f32, (high * 0.01) as f32, much as f32, (seed * 997.0) as f32, lx as f32, lz as f32));
    }

    // The fire of one that bursts and is over: tongues every way out of a ball that grows at once, with a brief incandescent soot core.
    fn burst(&mut self, b: &Boom, l: &Look, share: f64) {
        let a = b.age;
        if a < 0.45 {
            let r = l.ball * (0.45 + 0.55 * eased(a, 0.04));
            let thick = 0.85 * (1.0 - rise(a, 0.14, 0.45));
            let ember = 0.85 * (1.0 - rise(a, 0.0, 0.45));
            self.hot_ball(b.at[0], b.at[1], b.at[2] + r * 0.25, b.ground + 30.0, r * 0.9, Color::rgb(36, 30, 27), thick, draws(b.id, 90, 1), a * 0.8, ember);
        }
        if a >= l.burns {
            return;
        }
        let part = a / l.burns;
        let much = 1.0 - part * part;
        let r = l.ball * (0.55 + 0.45 * eased(a, 0.03));
        let many = ((l.ball * 0.3) * share) as usize + 6;
        for k in 0..many {
            // over the ball, the golden way round
            let up = 1.0 - 1.6 * (k as f64 + 0.5) / many as f64;
            let flat = (1.0 - up * up).max(0.0).sqrt();
            let turn = (k as f32 * 2.39996 + (b.id % 97) as f32) as f32;
            let far = 0.25 + 0.55 * draws(b.id, k, 1);
            let (ox, oy) = (cos(turn) as f64 * flat, sin(turn) as f64 * flat);
            let (x, y) = (b.at[0] + ox * r * far, b.at[1] + oy * r * far);
            let z = b.at[2] + up * r * far - r * 0.45;
            let wide = r * (0.3 + 0.22 * draws(b.id, k, 2));
            self.flame_lean(x, y, z, wide, r * (0.85 + 0.6 * draws(b.id, k, 3)), much, draws(b.id, k, 4), ox * 0.35, oy * 0.35);
        }
    }

    // The ball of fire of gas and petrol: it rises and turns over, glowing hotly through dark rolling smoke folds as it cools.
    fn rolling(&mut self, b: &Boom, l: &Look, share: f64, larger: f64) {
        let a = b.age;
        if a >= 2.6 {
            return;
        }
        let r = l.ball * (0.4 + 0.6 * eased(a, 0.12)) + 12.0 * a;
        let mid = b.at[2] + l.ball * 0.45 + 115.0 * eased(a, 0.8);
        let many = (30.0 * share) as usize + 4;
        for k in 0..many {
            // each goes up the outside from below, over the top and in again
            let round = draws(b.id, k, 11) + a * (0.55 + 0.3 * draws(b.id, k, 12));
            let round = round - round.floor();
            let lat = (-1.1 + 2.6 * round) as f32;
            let turn = (k as f64 * 2.39996 + (b.id % 97) as f64) as f32;
            let (ct, st) = (cos(turn) as f64, sin(turn) as f64);
            let far = r * (0.45 + 0.35 * draws(b.id, k, 13));
            let (x, y) = (b.at[0] + ct * cos(lat) as f64 * far, b.at[1] + st * cos(lat) as f64 * far);
            let z = mid + sin(lat) as f64 * far * 0.85;
            // the fire
            let much = 1.0 - rise(a, 0.35 + 0.45 * draws(b.id, k, 14), 0.8 + 0.45 * draws(b.id, k, 14));
            let wide = r * (0.32 + 0.22 * draws(b.id, k, 15)) * larger;
            self.flame_lean(x, y, z - wide * 0.55, wide, wide * 1.5, much, draws(b.id, k, 16), ct * 0.28, st * 0.28); // (squat: many of them make one round ball)
            // churning dark soot glowing incandescently from inside, then cooling
            let soot = 0.85 * rise(a, 0.18, 0.55) * (1.0 - rise(a, 0.95, 1.8));
            let core_ember = 0.95 * (1.0 - rise(a, 0.30, 1.7));
            if k % 2 == 0 {
                self.hot_ball(x, y, z, b.ground + 60.0, wide * 1.18, Color::rgb(36, 30, 27), soot, draws(b.id, k, 17), a * 1.3 + k as f64, core_ember);
            }
            let black = 0.95 * rise(a, 0.45 + 0.4 * draws(b.id, k, 18), 1.2) * (1.0 - rise(a, 1.5, 2.6));
            let cool_ember = 0.55 * (1.0 - rise(a, 0.40, 1.8));
            self.hot_ball(x, y, z + 14.0 * a, b.ground + 60.0, r * (0.42 + 0.14 * a) * larger, Color::rgb(34, 29, 26), black, draws(b.id, k, 19), k as f64 + 0.6 * a, cool_ember);
        }
    }

    // The crack of it: dirty balls shot out and up, fast at first.
    fn crack(&mut self, b: &Boom, l: &Look, col: Color, share: f64, larger: f64, room: f64) {
        let a = b.age;
        if a >= 2.2 {
            return;
        }
        let many = (14.0 * share) as usize + 3;
        for k in 0..many {
            let n = k + 100;
            let turn = (k as f64 * 2.39996 + 6.3 * draws(b.id, 0, 2)) as f32;
            let up = (0.2 + 1.2 * draws(b.id, n, 1)) as f32;
            let out = l.dust * room * (0.18 + 0.3 * draws(b.id, n, 2)) * eased(a, 0.12);
            let (x, y) = (b.at[0] + (cos(turn) * cos(up)) as f64 * out, b.at[1] + (sin(turn) * cos(up)) as f64 * out);
            let z = b.at[2] + sin(up) as f64 * out * 1.1 - 14.0 * a * a;
            let wide = l.column * (0.2 + 0.45 * eased(a, 0.18) + 0.14 * a) * (0.7 + 0.6 * draws(b.id, n, 3)) * larger;
            let thick = 0.92 * rise(a, 0.0, 0.035) * (1.0 - rise(a, 0.35, 1.0 + 1.2 * draws(b.id, n, 4)));
            self.ball(x, y, z, b.at[2] + 30.0, wide, col, thick, draws(b.id, n, 5), 6.3 * draws(b.id, n, 6));
        }
    }

    // A ring of dust that runs out along the ground, slower and slower.
    fn ring(&mut self, b: &Boom, l: &Look, col: Color, share: f64, larger: f64, room: f64, wind: (f64, f64)) {
        let a = b.age;
        if a >= 4.5 || b.at[2] - b.ground > l.dust * 0.6 {
            return;
        }
        let many = ((12.0 + l.dust * 0.04) * share) as usize + 4;
        let gone = (a - 1.0).max(0.0);
        for k in 0..many {
            let n = k + 200;
            let turn = ((k as f64 + 0.6 * draws(b.id, n, 1)) / many as f64 * 6.2831853) as f32;
            let out = l.dust * room * (0.75 + 0.35 * draws(b.id, n, 2)) * eased(a, 0.3) + 7.0 * a;
            let (x, y) = (b.at[0] + cos(turn) as f64 * out + wind.0 * gone, b.at[1] + sin(turn) as f64 * out + wind.1 * gone);
            let wide = (l.dust * room * (0.1 + 0.1 * eased(a, 0.4)) + 5.0 * a) * larger;
            let ground = self.grid.at(x, y);
            let thick = 0.7 * rise(a, 0.0, 0.05) * (1.0 - rise(a, 0.4, 2.2 + 1.4 * draws(b.id, n, 3)));
            self.ball(x, y, ground + 0.4 * wide + 6.0 * a, b.ground + 40.0, wide, col, thick, draws(b.id, n, 4), 6.3 * draws(b.id, n, 5) + 0.3 * a);
        }
    }

    // The dark column over it: it rises, drifts with the wind, thins out and is gone.
    fn column(&mut self, b: &Boom, l: &Look, col: Color, share: f64, larger: f64, wind: (f64, f64), room: f64) {
        let many = ((if l.rolls { 34.0 } else if l.column > 60.0 { 24.0 } else { 20.0 }) * share) as usize + 4;
        let lasts = if l.rolls { 6.0 } else if l.column > 60.0 { 2.6 } else { 2.2 }; // seconds smoke still comes: so long it is a column
        for k in 0..many {
            let n = k + 300;
            let start = if l.rolls { 0.5 } else { 0.06 } + lasts * (k as f64 + draws(b.id, n, 1)) / many as f64;
            let s = b.age - start;
            if s <= 0.0 {
                continue;
            }
            let speed = 33.0 + 33.0 * draws(b.id, n, 2); // 1 to 2 m a second
            let low = if l.rolls { l.ball * 0.6 } else { 12.0 + l.column * 0.3 };
            let up = low + speed * s * (0.55 + 0.45 * (1.0 - eased(s, 6.0))) + 40.0 * eased(s, 0.35) * draws(b.id, n, 3);
            let drift = (s - 1.2 * eased(s, 1.2)).max(0.0);
            let sway = l.column * 0.35 * (0.3 + eased(s, 3.0));
            let turn = (6.3 * draws(b.id, n, 4) + 0.25 * s) as f32;
            let (x, y) = (b.at[0] + wind.0 * drift + cos(turn) as f64 * sway, b.at[1] + wind.1 * drift + sin(turn) as f64 * sway);
            let wide = l.column * room * (0.42 + 0.35 * eased(s, 0.9) + 0.085 * s) * (0.8 + 0.4 * draws(b.id, n, 5)) * larger;
            let ends = (GONE - start) * (0.55 + 0.45 * draws(b.id, n, 6));
            let thick = (if l.rolls { 0.82 } else { 0.44 }) * rise(s, 0.0, 0.3) * (1.0 - 0.45 * rise(s, 1.5, 5.0)) * (1.0 - rise(s, 0.35 * ends, ends));
            let ember = if l.rolls && b.age < 3.5 && s < 2.2 { 0.45 * (1.0 - b.age / 3.5) * (1.0 - s / 2.2) } else { 0.0 };
            self.hot_ball(x, y, b.at[2] + up, b.at[2] + 30.0, wide, col, thick, draws(b.id, n, 7), 6.3 * draws(b.id, n, 8) + 0.12 * s, ember);
        }
    }
}

// How the wind takes smoke, units a second (dustdraw.rs has the same).
fn wind_of(game: &Game) -> (f64, f64) {
    match &game.skies {
        Some(s) => {
            let a = s.wind.dir as f32;
            let speed = 18.0 + 130.0 * s.blow;
            (cos(a) as f64 * speed, sin(a) as f64 * speed)
        }
        None => (24.0, 16.0),
    }
}

// Is it indoors, and the colour of the dust of what a boom goes off on: a wall's, a floor's plaster, or the ground's.
fn ground_of(game: &Game, b: &Boom, scratch: &mut Vec<Obstacle>) -> (bool, Color) {
    let w = &game.world;
    let indoors = w.indoors(b.at[0], b.at[1], b.at[2] + 2.0);
    // against a wall: a ray meets it close by
    let mut walled = false;
    for k in 0..8 {
        let a = k as f32 * 0.7853982;
        let to = [b.at[0] + cos(a) as f64 * 14.0, b.at[1] + sin(a) as f64 * 14.0, b.at[2]];
        walled = walled || w.sight_blocked(b.at, to, scratch).is_some();
    }
    if walled {
        let (cx, cy) = (worldgen::edits::chunk_of(b.at[0]), worldgen::edits::chunk_of(b.at[1]));
        for dy in -1..2 {
            for dx in -1..2 {
                if let Some(i) = w.get(cx + dx, cy + dy) {
                    if let Some(h) = w.slots[i].lots.iter().find(|h| housechange::over(h, b.at[0], b.at[1], 24.0)) {
                        let c = match ruins::stuff_of(h).unwrap_or(breaking::RENDER) {
                            breaking::SIDING => Color::rgb(174, 160, 138),
                            breaking::BRICK => Color::rgb(168, 128, 112),
                            _ => Color::rgb(190, 184, 174),
                        };
                        return (indoors, c);
                    }
                }
            }
        }
    }
    if indoors {
        return (true, Color::rgb(188, 182, 170));
    }
    if game.skies.as_ref().map_or(false, |s| s.snow > 0.25) {
        return (false, Color::rgb(222, 226, 232));
    }
    let (road, sand, mud) = sounding::ground(w, b.at[0], b.at[1]);
    let c = if road > 0.5 {
        Color::rgb(140, 134, 126)
    } else if sand > 0.5 {
        Color::rgb(188, 162, 118)
    } else if mud > 0.5 {
        Color::rgb(96, 82, 62)
    } else {
        Color::rgb(134, 112, 84)
    };
    (false, c)
}

// Earth and stones on their curves, and the sparks, into `batch`.
fn flying(game: &Game, b: &Boom, l: &Look, col: Color, share: f64, eye: Vec3, batch: &mut Batch) {
    let a = b.age;
    if a >= DEBRIS {
        return;
    }
    // where each is `t` seconds on
    let path = |n: usize, t: f64, speed: f64| -> [f64; 3] {
        let turn = (6.2831853 * draws(b.id, n, 1)) as f32;
        let up = (0.25 + 1.2 * draws(b.id, n, 2)) as f32;
        let flat = cos(up) as f64 * speed;
        [b.at[0] + cos(turn) as f64 * flat * t, b.at[1] + sin(turn) as f64 * flat * t, b.at[2] + sin(up) as f64 * speed * t - 0.5 * blast::GRAVITY * t * t]
    };
    let many = (l.chunks as f64 * share) as usize;
    // on a roof or an upper floor: what flies beyond its edge falls on to what is there
    let aloft = b.ground > game.world.bare_ground(b.at[0], b.at[1], b.ground) + 30.0;
    batch.mat = MAT_PLAIN;
    for k in 0..many {
        let n = k + 400;
        let speed = l.throws * (0.35 + 0.65 * draws(b.id, n, 3));
        let size = (1.4 + 3.8 * draws(b.id, n, 4) * draws(b.id, n, 4)) * if share < 1.0 { 1.6 } else { 1.0 };
        // when it comes down again on a level
        let up = sin((0.25 + 1.2 * draws(b.id, n, 2)) as f32) as f64 * speed;
        let falls = |level: f64| -> f64 {
            let high = (b.at[2] - level - size * 0.4).max(0.0);
            (up + (up * up + 2.0 * blast::GRAVITY * high).sqrt()) / blast::GRAVITY
        };
        let mut level = b.ground;
        let mut lands = falls(level);
        if aloft && a >= lands {
            let at = path(n, lands, speed);
            level = game.world.stand(at[0], at[1], b.ground).min(b.ground);
            lands = falls(level);
        }
        let t = a.min(lands);
        let mut p = path(n, t, speed);
        if a >= lands {
            p[2] = level + size * 0.4;
        }
        let size = size * (1.0 - rise(a, DEBRIS - 0.6, DEBRIS));
        if size < 0.1 {
            continue;
        }
        let spin = (t * (4.0 + 9.0 * draws(b.id, n, 5)) + 6.3 * draws(b.id, n, 6)) as f32;
        let dark = 0.75 + 0.25 * draws(b.id, n, 7); // (darker, and its side away from the sun is black before the sky)
        let c = Color::rgb((col.r as f64 * dark) as u8, (col.g as f64 * dark) as u8, (col.b as f64 * dark) as u8);
        let corner = |i: usize| -> Vec3 {
            let (dx, dy, dz) = [(1.0, 1.0, 1.0), (-1.0, -0.6, 0.7), (-0.5, 0.9, -1.0), (0.8, -0.9, -0.8)][i];
            let (s, co) = (sin(spin) as f64, cos(spin) as f64);
            place(game, p[0] + (dx * co - dy * s) * size, p[1] + (dx * s + dy * co) * size, p[2] + dz * size * 0.8)
        };
        let inside = place(game, p[0], p[1], p[2]);
        if (inside - eye).length_sq() < AT_THE_EYE * AT_THE_EYE {
            continue;
        }
        for f in [(0, 1, 2), (0, 1, 3), (0, 2, 3), (1, 2, 3)] {
            tri_pts(batch, corner(f.0), corner(f.1), corner(f.2), inside, c);
        }
    }
    if a >= SPARKS {
        return;
    }
    batch.mat = MAT_LAMP | MAT_LIT;
    for k in 0..(l.sparks as f64 * share) as usize {
        let n = k + 500;
        let lives = SPARKS * (0.45 + 0.55 * draws(b.id, n, 3));
        if a >= lives {
            continue;
        }
        let speed = l.throws * (1.6 + 1.6 * draws(b.id, n, 4));
        let (p, q) = (path(n, a, speed), path(n, (a - 0.022).max(0.0), speed));
        let (p, q) = (place(game, p[0], p[1], p[2]), place(game, q[0], q[1], q[2]));
        let to = p - eye;
        let far = to.length_sq().sqrt().max(0.1);
        let side = (p - q).cross(to);
        if side.length_sq() < 1.0e-12 {
            continue;
        }
        let side = side.normalized() * (0.0042f32.max(far * 0.0009) * (1.0 - (a / lives) as f32 * 0.6));
        let warm = a / lives;
        let c = Color::rgb(255, (232.0 - 110.0 * warm) as u8, (150.0 - 110.0 * warm) as u8);
        quad_pts(batch, q - side * 0.3, p - side, p + side, q + side * 0.3, p + to * (1.0 / far), c);
    }
}

// A ball of eight times sixteen faces round `mid`, for the see-through flash.
fn globe(batch: &mut Batch, mid: Vec3, r: f32, col: Color) {
    const RINGS: usize = 8;
    const SIDES: usize = 16;
    batch.mat = MAT_LAMP | MAT_LIT;
    let at = |i: usize, k: usize| -> Vec3 {
        let lat = -1.5707963 + 3.1415927 * i as f32 / RINGS as f32;
        let lon = 6.2831853 * k as f32 / SIDES as f32;
        mid + Vec3::new(cos(lat) * cos(lon), sin(lat), cos(lat) * sin(lon)) * r
    };
    for i in 0..RINGS {
        for k in 0..SIDES {
            quad_pts(batch, at(i, k), at(i, k + 1), at(i + 1, k + 1), at(i + 1, k), mid, col);
        }
    }
}

// A burnt-out petrol pump: a black, rusty, torn casing, a little larger than the pump, so that it hides it.
fn hull(batch: &mut Batch, h: &Hull, ox: f64, oy: f64) {
    let (x, y, z, ux, uy, hu, hv, high) = (h.x - ox, h.y - oy, h.z, h.ux, h.uy, h.hu, h.hv, h.high);
    let at = |u: f64, v: f64, h: f64| pt(x + ux * u - uy * v, z + h, y + uy * u + ux * v);
    let (hu, hv) = (hu + 0.8, hv + 0.8);
    let black = Color::rgb(30, 27, 25);
    let soot = Color::rgb(47, 40, 35);
    let rust = Color::rgb(108, 60, 36);
    let was = batch.mat;
    batch.mat = MAT_PLAIN;
    // the four sides in strips, each with its own height, torn at the top, some rusty
    const STRIPS: usize = 4;
    let inside = at(0.0, 0.0, high * 0.4);
    let seed = (h.x.abs() % 8191.0) as i32 + (h.y.abs() % 4093.0) as i32;
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    for side in 0..4 {
        let (a, b) = (corners[side], corners[(side + 1) % 4]);
        for k in 0..STRIPS {
            let part = |i: usize| -> (f64, f64) {
                let t = i as f64 / STRIPS as f64;
                ((a.0 + (b.0 - a.0) * t) * hu, (a.1 + (b.1 - a.1) * t) * hv)
            };
            let top = |i: usize| high * (0.62 + 0.45 * hash2(seed, (side * STRIPS + i % STRIPS) as i32, 71));
            let (p, q) = (part(k), part(k + 1));
            let (tp, tq) = (top(k), top(k + 1));
            let belt = high * (0.22 + 0.18 * hash2(seed, (side * STRIPS + k) as i32, 72));
            let c = if hash2(seed, (side * STRIPS + k) as i32, 73) < 0.35 { rust } else { black };
            quad_pts(batch, at(p.0, p.1, 0.0), at(q.0, q.1, 0.0), at(q.0, q.1, belt), at(p.0, p.1, belt), inside, soot);
            quad_pts(batch, at(p.0, p.1, belt), at(q.0, q.1, belt), at(q.0, q.1, tq), at(p.0, p.1, tp), inside, c);
        }
    }
    // the floor of it, and what is left of the lid, bent off to one side
    quad_pts(batch, at(-hu, -hv, high * 0.45), at(hu, -hv, high * 0.45), at(hu, hv, high * 0.45), at(-hu, hv, high * 0.45), at(0.0, 0.0, -10.0), black);
    quad_pts(batch, at(-hu, -hv, high * 1.02), at(hu * 0.2, -hv * 1.1, high * 0.95), at(hu * 0.4, hv * 0.5, high * 0.6), at(-hu * 1.25, hv * 0.3, high * 0.82), inside, rust);
    batch.mat = was;
}

// FANG_REDUCE_FLASHES=1 (weather.rs has the lightning's side of it): no white ball, a weak light, and the picture stays still.
pub fn calm() -> bool {
    match std::env::var("FANG_REDUCE_FLASHES") {
        Ok(v) => v.trim() == "1",
        Err(_) => false,
    }
}

// How the picture is turned for who stands near a blast or is still dazed by one: added to the camera's own turn. None: not at all.
pub fn shake(game: &Game) -> Option<Quat> {
    let s = game.survival.as_ref()?;
    let (mut pitch, mut yaw, mut roll) = (0.0f32, 0.0f32, 0.0f32);
    let mut any = false;
    for b in s.blasts.booms.iter() {
        if b.age >= SHAKES {
            continue;
        }
        let def = blast::def(b.kind);
        let far = flat(b.at[0], b.at[1], s.player.x, s.player.y);
        let near = 1.0 - (far - def.kills * 0.5) / (def.hurts * 3.0 - def.kills * 0.5);
        if near <= 0.0 {
            continue;
        }
        let most = look(b.kind).shake;
        let degrees = 0.3 + (most - 0.3).max(0.0) * near.min(1.0);
        let left = 1.0 - b.age / SHAKES;
        let amp = (degrees * left * left * rise(near, 0.0, 0.15) * 0.0174533) as f32;
        let t = b.age as f32;
        let p = (b.id % 61) as f32;
        pitch += amp * sin(t * 71.0 + p);
        yaw += amp * 0.7 * sin(t * 53.0 + p * 2.0);
        roll += amp * 0.8 * sin(t * 43.0 + p * 3.0);
        any = true;
    }
    if s.blasts.dazed > 0.0 && !s.dead {
        // a slow sway
        let amp = (s.blasts.dazed * 0.0174533) as f32;
        let t = s.seconds as f32;
        pitch += amp * 0.55 * sin(t * 2.9);
        yaw += amp * 0.8 * sin(t * 1.9 + 1.0);
        roll += amp * 1.2 * sin(t * 1.3);
        any = true;
    }
    if !any {
        return None;
    }
    let x = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), pitch);
    let y = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), yaw);
    let z = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), roll);
    Some(x.mul(y).mul(z))
}

// The lamps of what goes up and what is lit, into the light's block from lamp `n` on (night_scene.glsl: from 6 a fire's light, from 2 a red one,
// below 2 a warm white one). Returns the next free one.
pub fn lamps(game: &Game, block: &mut [f32], n: usize, calm: bool) -> usize {
    let s = match &game.survival {
        Some(s) => s,
        None => return n,
    };
    let mut n = n;
    let mut put = |x: f64, y: f64, z: f64, w: f64| {
        if n < DAY_LAMPS {
            let at = place(game, x, y, z);
            let o = (DAY_HEAD + n) * 4;
            block[o] = at.x;
            block[o + 1] = at.y;
            block[o + 2] = at.z;
            block[o + 3] = w as f32;
            n += 1;
        }
    };
    for b in s.blasts.booms.iter() {
        if flat(b.at[0], b.at[1], game.cam.x, game.cam.y) > NONE_BEYOND {
            continue;
        }
        let l = look(b.kind);
        if b.age < LIGHTS {
            let k = 1.0 - b.age / LIGHTS;
            let k = k * k * if calm { 0.2 } else { 1.0 };
            put(b.at[0], b.at[1], b.at[2] + 60.0, 6.0 + l.light * k);
            // whiter at first: a second lamp, high over it, that sends its light down
            put(b.at[0], b.at[1], b.at[2] + 260.0, 1.45 * k);
        }
        if l.rolls && b.age < 1.5 {
            let k = (1.0 - b.age / 1.5) * (0.85 + 0.15 * sin(b.age as f32 * 31.0) as f64);
            put(b.at[0], b.at[1], b.at[2] + l.ball + 60.0 * eased(b.age, 0.8), 6.0 + l.light * 0.6 * k);
        }
    }
    for l in s.blasts.lit.iter() {
        if flat(l.at[0], l.at[1], game.cam.x, game.cam.y) > SCORCH_SEEN {
            continue;
        }
        if l.what == item::CHARGE && blinks(l) {
            let p = survive_loot::lit_point(l, 0.6, 9.0);
            put(p[0], p[1], p[2], 2.09);
        } else if l.what == item::PIPE_BOMB {
            let p = survive_loot::lit_point(l, 7.0, 7.0);
            put(p[0], p[1], p[2], 6.1 + 0.04 * sin(l.age as f32 * 40.0) as f64);
        }
    }
    n
}

// Is a charge's lamp on: for a moment after each beat (survive_blast.rs has the beats: once a second, four times in each of the last two).
fn blinks(l: &Lit) -> bool {
    let beat = if l.left < 2.0 { 0.25 } else { 1.0 };
    let part = l.left / beat;
    part - part.floor() > 1.0 - 0.11 / beat
}

// A small square that faces the eye, `half` wide from its middle, as far off as it says.
fn dot(batch: &mut Batch, at: Vec3, eye: Vec3, half: f32, col: Color) {
    let to = at - eye;
    let far = to.length_sq().sqrt().max(0.05);
    let look = to * (1.0 / far);
    let side = look.cross(Vec3::new(0.0, 1.0, 0.0));
    let side = if side.length_sq() > 1.0e-6 { side.normalized() } else { Vec3::new(1.0, 0.0, 0.0) };
    let up = side.cross(look);
    quad_pts(batch, at - side * half, at - up * half, at + side * half, at + up * half, at + look, col);
    let (s, u) = (side * (half * 0.72), up * (half * 0.72));
    quad_pts(batch, at - s - u, at + s - u, at + s + u, at - s + u, at + look, col);
}

impl BlastDraw {
    pub fn new() -> BlastDraw {
        BlastDraw { seen: Vec::new(), scorches: Vec::new(), lived: 0.0, calm: calm(), batch: Batch::new(), verts: Vec::new(), scratch: Vec::new() }
    }

    fn put(&mut self, gpu: &mut Gpu, alpha: u8) {
        if self.batch.triangle_count() > 0 {
            self.verts.clear();
            push_batch(&self.batch, &mut self.verts);
            if self.verts.len() * VERTEX_BYTES + ROOM <= gpu.dynamic_free() {
                if alpha == 255 {
                    gpu.draw_dynamic(&self.verts);
                } else {
                    gpu.draw_dynamic_blend(&self.verts, alpha);
                }
            }
        }
        emptied(&mut self.batch);
    }

    // After everything opaque and before the puffs are drawn: all of this frame. The balls of dust, smoke and fire go into `puffs`, to be sorted
    // with all others (dustdraw.rs).
    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, eye: Vec3, puffs: &mut Vec<Puff>) {
        let s = match &game.survival {
            Some(s) => s,
            None => return,
        };
        if s.seconds < self.lived {
            // a new life
            self.scorches.clear();
            self.seen.clear();
        }
        self.lived = s.seconds;
        let way = s.blasts.arc.len() > 1 || s.blasts.lays.is_some();
        let hulls: Vec<Hull> = s.blasts.hulls.iter().filter(|h| flat(h.x, h.y, game.cam.x, game.cam.y) < HULLS_WITHIN).copied().collect();
        if s.blasts.booms.is_empty() && s.blasts.lit.is_empty() && self.scorches.is_empty() && hulls.is_empty() && !way {
            self.seen.clear();
            return;
        }
        emptied(&mut self.batch);
        let puffs_before = puffs.len();
        for k in self.seen.iter_mut() {
            k.there = false;
        }
        for b in s.blasts.booms.iter() {
            match self.seen.iter().position(|k| k.id == b.id) {
                Some(i) => self.seen[i].there = true,
                None => {
                    let (indoors, dust) = ground_of(game, b, &mut self.scratch);
                    let reach = look(b.kind).dust + 120.0;
                    let grid = GroundGrid::sample(game, b.at[0], b.at[1], reach, b.at[2] + 60.0);
                    self.seen.push(Seen { id: b.id, dust: dust, indoors: indoors, there: true, grid: grid });
                    if b.age < 1.0 {
                        self.scorch(game, b);
                    }
                }
            }
        }
        self.seen.retain(|k| k.there);
        self.draw_scorches(gpu, game);
        for h in hulls.iter() {
            hull(&mut self.batch, h, game.ox, game.oy);
        }
        self.put(gpu, 255);

        // the nearest few
        let mut near: Vec<(u64, usize)> = Vec::new();
        for i in 0..s.blasts.booms.len() {
            let b = &s.blasts.booms[i];
            let far = flat(b.at[0], b.at[1], game.cam.x, game.cam.y);
            if far <= NONE_BEYOND && b.age < GONE {
                near.push((far as u64, i));
            }
        }
        near.sort_by_key(|n| n.0);
        near.truncate(BOOMS);
        let wind = wind_of(game);
        for n in near.iter() {
            let b = &s.blasts.booms[n.1];
            let l = look(b.kind);
            let kept_idx = match self.seen.iter().position(|k| k.id == b.id) {
                Some(k) => k,
                None => continue,
            };
            let kept_dust = self.seen[kept_idx].dust;
            let kept_indoors = self.seen[kept_idx].indoors;
            let beyond = n.0 as f64 > FEWER_BEYOND;
            let (share, larger) = if beyond { (0.4, 1.45) } else { (1.0, 1.0) };
            // in a room it has no room
            let room = if kept_indoors { 0.45 } else { 1.0 };
            let wind = if kept_indoors { (0.0, 0.0) } else { wind };
            let smoke = if b.kind == blast::GAS || b.kind == blast::FUEL || b.kind == blast::CRASH {
                Color::rgb(40, 34, 30)
            } else {
                // powder smoke, with some of the ground in it
                Color::rgb((80 + kept_dust.r as u32 * 2 / 5) as u8, (76 + kept_dust.g as u32 * 2 / 5) as u8, (72 + kept_dust.b as u32 * 2 / 5) as u8)
            };
            let mut out = Out { game: game, puffs: &mut *puffs, grid: &self.seen[kept_idx].grid };
            if l.rolls {
                out.rolling(b, &l, share, larger);
            } else {
                out.burst(b, &l, share);
            }
            let dirt = Color::rgb((kept_dust.r as u32 * 7 / 8) as u8, (kept_dust.g as u32 * 7 / 8) as u8, (kept_dust.b as u32 * 7 / 8) as u8);
            out.crack(b, &l, if kept_indoors { kept_dust } else { dirt }, share, larger, room);
            out.ring(b, &l, kept_dust, share, larger, room, wind);
            out.column(b, &l, smoke, share, larger, wind, room);
            flying(game, b, &l, kept_dust, share, eye, &mut self.batch);
        }
        self.put(gpu, 255);
        // the flash: a soft radial Puff::flash with the richer look (2 tris), else nested spheres
        if gpu.look_on() {
            for n in near.iter() {
                let b = &s.blasts.booms[n.1];
                if b.age < FLASHES && !self.calm {
                    let r = look(b.kind).flash * (0.85 + 6.0 * b.age);
                    let strength = (1.0 - b.age / FLASHES).max(0.25) as f32;
                    puffs.push(Puff::flash(place(game, b.at[0], b.at[1], b.at[2] + 4.0), (r * 0.01) as f32, Color::rgb(255, 224, 150), strength));
                }
            }
        } else {
            for (part, alpha, col) in [(0.55, 255u8, Color::rgb(250, 246, 252)), (0.75, 105, Color::rgb(246, 240, 250)), (1.0, 40, Color::rgb(255, 214, 130))] { // (the outer shells faint: a hard rim reads as a bubble)
                for n in near.iter() {
                    let b = &s.blasts.booms[n.1];
                    if b.age < FLASHES && !self.calm {
                        let r = look(b.kind).flash * (0.7 + 6.0 * b.age) * part;
                        globe(&mut self.batch, place(game, b.at[0], b.at[1], b.at[2] + 4.0), (r * 0.01) as f32, col);
                    }
                }
                self.put(gpu, alpha);
            }
        }
        self.lit(game, eye, puffs, gpu);
        if !gpu.look_on() {
            puffs.truncate(puffs_before); // (nobody would draw them, or take them away again)
        }
        if way {
            self.way(gpu, game, eye);
        }
    }

    // What is lit: the small red lamp of a charge and the fuse of a pipe bomb, which spits sparks.
    fn lit(&mut self, game: &Game, eye: Vec3, puffs: &mut Vec<Puff>, gpu: &mut Gpu) {
        let s = match &game.survival {
            Some(s) => s,
            None => return,
        };
        self.batch.mat = MAT_LAMP | MAT_LIT;
        for l in s.blasts.lit.iter() {
            let near = |p: [f64; 3]| place(game, p[0], p[1], p[2]);
            if l.what == item::CHARGE && blinks(l) {
                let at = near(survive_loot::lit_point(l, 0.6, 5.3));
                let far = (at - eye).length_sq().sqrt();
                self.batch.mat = MAT_LAMP | MAT_LIT;
                dot(&mut self.batch, at, eye, 0.008f32.max(far * 0.0035), Color::rgb(255, 50, 32));
            } else if l.what == item::PIPE_BOMB {
                let foot = survive_loot::lit_point(l, 6.7, 4.1);
                let at = near(foot);
                let far = (at - eye).length_sq().sqrt();
                let lick = 1.0 + 0.3 * sin(l.age as f32 * 47.0) + 0.2 * sin(l.age as f32 * 31.0);
                self.batch.mat = MAT_LAMP | MAT_LIT;
                dot(&mut self.batch, at, eye, 0.011f32.max(far * 0.0032) * lick, Color::rgb(255, 188, 84));
                puffs.push(Puff::flame(at, 0.012, 0.05, 0.9, l.id as f32 * 13.0));
                for k in 0..7usize {
                    let turns = l.age * 4.3 + k as f64 * 0.37;
                    let (round, part) = (turns.floor(), turns - turns.floor());
                    let n = k + 16 * (round as usize % 64);
                    let turn = (6.2831853 * draws(l.id, n, 21)) as f32;
                    let speed = 30.0 + 45.0 * draws(l.id, n, 22);
                    let spot = |p: f64| [foot[0] + cos(turn) as f64 * speed * p * 0.23, foot[1] + sin(turn) as f64 * speed * p * 0.23, foot[2] + 13.0 * p - 16.0 * p * p * (0.5 + draws(l.id, n, 23))];
                    let (a, b) = (near(spot(part)), near(spot((part - 0.14).max(0.0))));
                    let to = a - eye;
                    let side = (a - b).cross(to);
                    if side.length_sq() < 1.0e-12 {
                        continue;
                    }
                    let side = side.normalized() * 0.0028f32.max(far * 0.0007);
                    quad_pts(&mut self.batch, b - side * 0.3, a - side, a + side, b + side * 0.3, a + to, Color::rgb(255, (220.0 - 90.0 * part) as u8, 90));
                }
            }
        }
        self.put(gpu, 255);
    }

    // The way it will go: dots of one size on the screen, each with a dark rim so that they are seen on snow and at night, fainter towards the
    // hand, and a ring where it first strikes. And a pale copy of what would be laid, where it would be.
    fn way(&mut self, gpu: &mut Gpu, game: &Game, eye: Vec3) {
        let s = match &game.survival {
            Some(s) => s,
            None => return,
        };
        let arc = &s.blasts.arc;
        if arc.len() > 1 {
            // evenly along it
            let mut spots: Vec<[f64; 3]> = Vec::new();
            let mut next = DOTS * 1.5;
            let mut gone = 0.0;
            for i in 1..arc.len() {
                let (a, b) = (arc[i - 1], arc[i]);
                let long = ((b[0] - a[0]) * (b[0] - a[0]) + (b[1] - a[1]) * (b[1] - a[1]) + (b[2] - a[2]) * (b[2] - a[2])).sqrt();
                while next <= gone + long {
                    let t = (next - gone) / long.max(0.001);
                    spots.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]);
                    next += DOTS;
                }
                gone += long;
            }
            // the ring where it comes to lie, or where it strikes if it does not go on: level on the ground, else upright across the way it came
            let on = &s.blasts.on;
            let strikes = arc[arc.len() - 1];
            let end = on.last().copied().unwrap_or(strikes);
            let before = if on.len() > 1 { on[on.len() - 2] } else if on.len() == 1 { strikes } else { arc[arc.len() - 2] };
            // (and the way there from where it strikes)
            let mut last = strikes;
            for q in on.iter() {
                let long = ((q[0] - last[0]) * (q[0] - last[0]) + (q[1] - last[1]) * (q[1] - last[1]) + (q[2] - last[2]) * (q[2] - last[2])).sqrt();
                if long >= DOTS * 0.4 {
                    spots.push(*q);
                    last = *q;
                }
            }
            let low = game.world.stand(end[0], end[1], end[2]);
            let level = end[2] - low < 6.0;
            let (dx, dy) = (end[0] - before[0], end[1] - before[1]);
            let long = (dx * dx + dy * dy).sqrt().max(0.001);
            let far = (place(game, end[0], end[1], end[2]) - eye).length_sq().sqrt() as f64 * 100.0;
            let r = 13.0f64.max(far * 0.016);
            let corner = |k: usize, grow: f64| -> Vec3 {
                let a = k as f32 * 0.2617994;
                let (c, sn) = (cos(a) as f64 * r * grow, sin(a) as f64 * r * grow);
                if level {
                    let (x, y) = (end[0] + c, end[1] + sn);
                    place(game, x, y, game.world.stand(x, y, end[2] + 8.0).max(low - 12.0).min(low + 12.0) + 1.6)
                } else {
                    place(game, end[0] - dy / long * c - dx / long * 1.5, end[1] + dx / long * c - dy / long * 1.5, end[2] + sn)
                }
            };
            // three strengths from the hand out
            for (from, to, alpha) in [(0.0, 0.34, 100u8), (0.34, 0.67, 165), (0.67, 1.01, 240)] {
                let n = spots.len();
                for i in 0..n {
                    let part = i as f64 / n as f64;
                    if part < from || part >= to {
                        continue;
                    }
                    let at = place(game, spots[i][0], spots[i][1], spots[i][2]);
                    let far = (at - eye).length_sq().sqrt();
                    let half = far * 0.0036;
                    self.batch.mat = MAT_PLAIN;
                    dot(&mut self.batch, at + (at - eye) * 0.004, eye, half * 1.7, Color::rgb(30, 24, 20));
                    self.batch.mat = MAT_LAMP | MAT_LIT;
                    dot(&mut self.batch, at, eye, half, Color::rgb(250, 240, 251)); // (bluer than red: it shines by day too)
                }
                self.put(gpu, alpha);
            }
            for (inner, outer, col, mat) in [(0.62, 1.32, Color::rgb(30, 24, 20), MAT_PLAIN), (0.82, 1.14, Color::rgb(250, 240, 251), MAT_LAMP | MAT_LIT)] {
                self.batch.mat = mat;
                let lift = if mat == MAT_PLAIN { Vec3::ZERO } else { Vec3::new(0.0, 0.004, 0.0) };
                let inside = place(game, end[0] + dx / long * 40.0, end[1] + dy / long * 40.0, if level { low - 40.0 } else { end[2] });
                for k in 0..24 {
                    quad_pts(&mut self.batch, corner(k, inner) + lift, corner(k, outer) + lift, corner(k + 1, outer) + lift, corner(k + 1, inner) + lift, inside, col);
                }
                self.put(gpu, 215);
            }
        }
        if let Some(p) = s.blasts.lays {
            let what = s.blasts.chosen;
            let ghost = Lit { id: 0, kind: 0, what: what, at: p.at, v: [0.0; 3], off: p.off, yaw: p.yaw, roll: 0.0, age: 0.0, left: 0.0, by: 0, lies: 0.0 };
            survive_loot::lit_shape(&mut self.batch, game.ox, game.oy, &ghost);
            for c in self.batch.colors.iter_mut() {
                *c = Color::rgb((28 + c.r as u32 / 10) as u8, (62 + c.g as u32 / 10) as u8, 132); // (pale blue: it shines, so the tints are dark)
            }
            for m in self.batch.mats.iter_mut() {
                *m = MAT_LAMP | MAT_LIT;
            }
            let pulse = 110.0 + 40.0 * sin(game.seconds as f32 * 5.0);
            self.put(gpu, pulse as u8);
        }
    }

    // What `b` leaves on the ground or floor under it.
    fn scorch(&mut self, game: &Game, b: &Boom) {
        let r = look(b.kind).scorch;
        if b.at[2] - b.ground > r * 0.6 {
            return; // too high over it
        }
        if game.world.water(b.at[0], b.at[1]) > b.ground {
            return;
        }
        // another so near the same place is one
        self.scorches.retain(|s| flat(s.at[0], s.at[1], b.at[0], b.at[1]) > r * 0.35 || (s.at[2] - b.ground).abs() > 30.0);
        if self.scorches.len() >= SCORCHES {
            self.scorches.remove(0);
        }
        let mut ring = Vec::new();
        for (band, (part, ragged)) in [(0.38, 0.1), (0.68, 0.14), (1.0, 0.26)].iter().copied().enumerate() {
            for k in 0..AROUND {
                let a = (k as f64 / AROUND as f64 * 6.2831853) as f32;
                let jitter = draws(b.id, k + band * 40, 31);
                let out = r * part * (1.0 + ragged * (jitter - 0.45) * 1.6);
                let (x, y) = (b.at[0] + cos(a) as f64 * out, b.at[1] + sin(a) as f64 * out);
                let z = game.world.stand(x, y, b.ground + 14.0);
                let z = if (z - b.ground).abs() > 24.0 { b.ground } else { z };
                // subtle raised dirt rim on the middle ring for shallow crater relief
                let rim = if band == 1 { 1.2 + 1.6 * jitter } else { 0.0 };
                ring.push([x, y, z + 1.6 + rim]);
            }
        }
        self.scorches.push(Scorch { at: [b.at[0], b.at[1], b.ground], ring: ring });
    }

    // Dark in the middle and frayed at the edge: a disc and two rings round it, none over another.
    fn draw_scorches(&mut self, gpu: &mut Gpu, game: &Game) {
        for (band, alpha) in [(0usize, 165u8), (1, 110), (2, 50)] {
            self.batch.mat = MAT_PLAIN;
            for i in 0..self.scorches.len() {
                let sc = &self.scorches[i];
                if flat(sc.at[0], sc.at[1], game.cam.x, game.cam.y) > SCORCH_SEEN {
                    continue;
                }
                let at = |ring: usize, k: usize| -> Vec3 {
                    let p = sc.ring[ring * AROUND + k % AROUND];
                    place(game, p[0], p[1], p[2])
                };
                let below = place(game, sc.at[0], sc.at[1], sc.at[2] - 100.0);
                let col = if band == 0 { Color::rgb(20, 17, 14) } else { Color::rgb(30, 24, 18) };
                for k in 0..AROUND {
                    if band == 0 {
                        tri_pts(&mut self.batch, place(game, sc.at[0], sc.at[1], sc.at[2] + 1.6), at(0, k), at(0, k + 1), below, col);
                    } else {
                        quad_pts(&mut self.batch, at(band - 1, k), at(band, k), at(band, k + 1), at(band - 1, k + 1), below, col);
                    }
                }
            }
            self.put(gpu, alpha);
        }
    }
}
