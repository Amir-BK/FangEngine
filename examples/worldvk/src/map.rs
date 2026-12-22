// map - toggleable tactical world map overlay (KEY_M, FANG_MAP=1, or console `map`).
// Shows cached terrain biomes, forests, lakes, mountain relief, road links, airfields,
// player position/heading arrow, and English transliterated town names (with overlap rejection).
// Zero external dependencies; renders purely through fangvk's HUD quads and triangles.

use fang::color::Color;
use fang::host::{Input, KEY_LESS, KEY_M, KEY_MORE};
use fang::math::{cos, sin};
use fangvk::gpu::Gpu;
use worldgen::biome::biome_weights;
use worldgen::relief;
use worldgen::roads::{town_at, OMT_F, TOWN, TOWN_REGION, VILLAGE};
use worldgen::townname::{town_name, FEAT_AIRFIELD, FEAT_INDUSTRIAL, FEAT_POWER};
use worldgen::zones::{candidate, CAND_FOREST, CAND_LAKE, REGION};
use worldlib::game::{Game, SEEDS};

const GRID: usize = 72; // 72 * 72 = 5184 quads (31,104 verts, leaves ~29k for roads/dots/labels under HUD_MAX_VERTICES=60000)
const ZOOM_METERS: [f64; 3] = [4000.0, 8000.0, 16000.0]; // half-width in meters
const UNITS_PER_METER: f64 = 1.0 / 0.03; // 33.33 game units = 1 m

const BG_DARK: Color = Color { r: 16, g: 20, b: 18 };
const BORDER_COL: Color = Color { r: 170, g: 176, b: 168 };
const GRID_LINE: Color = Color { r: 220, g: 230, b: 220 };
const ROAD_COL: Color = Color { r: 196, g: 184, b: 152 };
const AIRFIELD_COL: Color = Color { r: 224, g: 214, b: 172 };
const TOWN_COL: Color = Color { r: 245, g: 220, b: 130 };
const VILLAGE_COL: Color = Color { r: 235, g: 235, b: 225 };
const HAMLET_COL: Color = Color { r: 195, g: 200, b: 195 };
const POWER_COL: Color = Color { r: 255, g: 150, b: 70 };
const PLAYER_COL: Color = Color { r: 235, g: 64, b: 56 };
const WHITE: Color = Color { r: 255, g: 255, b: 255 };
const GREY: Color = Color { r: 205, g: 210, b: 205 };

struct MapLabel {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

fn overlaps(placed: &[MapLabel], x: i32, y: i32, w: i32, h: i32) -> bool {
    for i in 0..placed.len() {
        let p = &placed[i];
        if x < p.x + p.w && x + w > p.x && y < p.y + p.h && y + h > p.y {
            return true;
        }
    }
    false
}

fn clamp_u8(v: f64) -> u8 {
    if v < 0.0 {
        0
    } else if v > 255.0 {
        255
    } else {
        v as u8
    }
}

pub struct MapView {
    pub open: bool,
    zoom: usize,
    prev_keys: u64,
    // Terrain tile cache
    cells: Vec<Color>,
    cache_x: f64,
    cache_y: f64,
    cache_sh: u32,
    cache_relief: bool,
    cache_zoom: usize,
    cache_valid: bool,
}

impl MapView {
    pub fn new() -> MapView {
        let open = match std::env::var("FANG_MAP") {
            Ok(v) => v == "1",
            Err(_) => false,
        };
        MapView {
            open: open,
            zoom: 1, // default 16 km x 16 km
            prev_keys: 0,
            cells: Vec::new(),
            cache_x: 0.0,
            cache_y: 0.0,
            cache_sh: 0,
            cache_relief: false,
            cache_zoom: 1,
            cache_valid: false,
        }
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    pub fn update(&mut self, input: &Input, blocked: bool) {
        let pressed = input.keys & !self.prev_keys;
        self.prev_keys = input.keys;
        if blocked {
            return;
        }
        if pressed & KEY_M != 0 {
            self.open = !self.open;
        }
        if self.open {
            if pressed & KEY_MORE != 0 && self.zoom > 0 {
                self.zoom -= 1;
            }
            if pressed & KEY_LESS != 0 && self.zoom + 1 < ZOOM_METERS.len() {
                self.zoom += 1;
            }
            if input.wheel > 0 && self.zoom > 0 {
                self.zoom -= 1;
            } else if input.wheel < 0 && self.zoom + 1 < ZOOM_METERS.len() {
                self.zoom += 1;
            }
        }
    }

    fn rebuild_cache(&mut self, game: &Game, cx: f64, cy: f64) {
        let half_u = ZOOM_METERS[self.zoom] * UNITS_PER_METER;
        let span = 2.0 * half_u;
        let step = span / (GRID as f64);
        let seed = &game.world.seed;
        self.cells.clear();
        for gy in 0..GRID {
            let wy = cy - half_u + ((gy as f64) + 0.5) * step;
            for gx in 0..GRID {
                let wx = cx - half_u + ((gx as f64) + 0.5) * step;
                let w = biome_weights(seed, wx, wy);
                // Muted DayZ topographic palette
                let mut r = w.temperate * 98.0 + w.swamp * 70.0 + w.desert * 148.0;
                let mut g = w.temperate * 118.0 + w.swamp * 94.0 + w.desert * 130.0;
                let mut b = w.temperate * 78.0 + w.swamp * 78.0 + w.desert * 94.0;

                // Smooth woodland & lake coverage from nearby zone candidates
                let zrx0 = (wx / REGION).floor() as i32;
                let zry0 = (wy / REGION).floor() as i32;
                let mut lake_f: f64 = 0.0;
                let mut forest_f: f64 = 0.0;
                for zry in (zry0 - 1)..(zry0 + 2) {
                    for zrx in (zrx0 - 1)..(zrx0 + 2) {
                        let c = candidate(seed, zrx, zry);
                        let dx = c.x - wx;
                        let dy = c.y - wy;
                        let d = (dx * dx + dy * dy).sqrt();
                        if c.kind == CAND_LAKE {
                            let rad = c.r * 1.15;
                            if d < rad && !relief::range_near(seed, c.x, c.y, c.r + relief::LAKE_MARGIN) {
                                let t = (1.0 - d / rad).min(1.0);
                                if t > lake_f { lake_f = t; }
                            }
                        } else if c.kind == CAND_FOREST {
                            let rad = c.r * 1.35;
                            if d < rad {
                                let t = (1.0 - d / rad).min(1.0);
                                forest_f = (forest_f + t * 0.85).min(1.0);
                            }
                        }
                    }
                }
                if lake_f > 0.22 {
                    let lt = ((lake_f - 0.22) / 0.35).min(1.0);
                    r = r * (1.0 - lt) + 54.0 * lt;
                    g = g * (1.0 - lt) + 104.0 * lt;
                    b = b * (1.0 - lt) + 148.0 * lt;
                } else {
                    let ft = forest_f * 0.32;
                    r = r * (1.0 - ft) + 56.0 * ft;
                    g = g * (1.0 - ft) + 84.0 * ft;
                    b = b * (1.0 - ft) + 52.0 * ft;
                    if seed.relief {
                        let h = relief::height_at(seed.sh, wx, wy);
                        if h > 10.0 {
                            let t = (h / 32000.0).min(1.0);
                            // Contour bands + ridge brightening
                            let band = (((h / 3500.0).floor() as i32) & 1) as f64;
                            let shade = 0.88 + 0.12 * band;
                            r = (r * (1.0 - t) + 165.0 * t) * shade;
                            g = (g * (1.0 - t) + 148.0 * t) * shade;
                            b = (b * (1.0 - t) + 128.0 * t) * shade;
                        }
                    }
                }
                self.cells.push(Color::rgb(clamp_u8(r), clamp_u8(g), clamp_u8(b)));
            }
        }
        self.cache_x = cx;
        self.cache_y = cy;
        self.cache_sh = seed.sh;
        self.cache_relief = seed.relief;
        self.cache_zoom = self.zoom;
        self.cache_valid = true;
    }

    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game) {
        if !self.open {
            return;
        }
        let (px, py, yaw) = game.at();
        let half_u = ZOOM_METERS[self.zoom] * UNITS_PER_METER;
        let span = 2.0 * half_u;
        let move_lim = span * 0.08;
        let need_rebuild = !self.cache_valid
            || self.cache_sh != game.world.seed.sh
            || self.cache_relief != game.world.seed.relief
            || self.cache_zoom != self.zoom
            || (px - self.cache_x).abs() > move_lim
            || (py - self.cache_y).abs() > move_lim;
        if need_rebuild {
            self.rebuild_cache(game, px, py);
        }

        let fw = gpu.width();
        let fh = gpu.height();
        let u = ((fh as f32) / 720.0).max(0.7);
        let side = ((fh * 80) / 100).min((fw * 68) / 100);
        let pad = (10.0 * u) as i32;
        let head_h = (28.0 * u) as i32;
        let foot_h = (22.0 * u) as i32;
        let total_w = side + 2 * pad;
        let total_h = side + head_h + foot_h + 2 * pad;
        let ox = (fw - total_w) / 2;
        let oy = (fh - total_h) / 2;
        let mx = ox + pad;
        let my = oy + pad + head_h;

        // Dim backdrop + panel border
        gpu.hud_panel(0, 0, fw, fh, Color::rgb(0, 0, 0), 0.45);
        gpu.hud_panel(ox - 2, oy - 2, total_w + 4, total_h + 4, BORDER_COL, 0.85);
        gpu.hud_panel(ox, oy, total_w, total_h, BG_DARK, 0.96);

        // Cached terrain grid
        let cell_f = (side as f32) / (GRID as f32);
        for gy in 0..GRID {
            let y0 = my + ((gy as f32) * cell_f) as i32;
            let y1 = my + (((gy + 1) as f32) * cell_f) as i32;
            let ch = (y1 - y0).max(1);
            for gx in 0..GRID {
                let x0 = mx + ((gx as f32) * cell_f) as i32;
                let x1 = mx + (((gx + 1) as f32) * cell_f) as i32;
                let cw = (x1 - x0).max(1);
                gpu.hud_rect(x0, y0, cw, ch, self.cells[gy * GRID + gx]);
            }
        }

        // Faint coordinate grid lines (4x4)
        for i in 1..4 {
            let gx = mx + (side * i) / 4;
            let gy = my + (side * i) / 4;
            gpu.hud_panel(gx, my, 1, side, GRID_LINE, 0.18);
            gpu.hud_panel(mx, gy, side, 1, GRID_LINE, 0.18);
        }

        // Gather visible towns
        let seed = &game.world.seed;
        let reg_u = (TOWN_REGION as f64) * OMT_F;
        let rmin_x = ((self.cache_x - half_u) / reg_u).floor() as i32 - 1;
        let rmax_x = ((self.cache_x + half_u) / reg_u).ceil() as i32 + 1;
        let rmin_y = ((self.cache_y - half_u) / reg_u).floor() as i32 - 1;
        let rmax_y = ((self.cache_y + half_u) / reg_u).ceil() as i32 + 1;

        let mut towns: Vec<(i32, i32, i32, f64, f64, u32, String)> = Vec::new();
        let mut nearest_d: f64 = 1.0e18;
        let mut nearest_name = String::new();
        let mut nearest_dir = "";
        for ty in rmin_y..(rmax_y + 1) {
            for tx in rmin_x..(rmax_x + 1) {
                let t = town_at(seed, tx, ty);
                if !t.ok {
                    continue;
                }
                let wx = (t.cx as f64) * OMT_F;
                let wy = (t.cy as f64) * OMT_F;
                let nm = town_name(seed, tx, ty);
                let eng = nm.to_english();
                let d = ((wx - px) * (wx - px) + (wy - py) * (wy - py)).sqrt();
                if d < nearest_d {
                    nearest_d = d;
                    nearest_name = eng.clone();
                    nearest_dir = compass_short(wx - px, wy - py);
                }
                towns.push((tx, ty, t.class, wx, wy, nm.flags, eng));
            }
        }

        // Sort largest towns first (so their labels win overlap checks)
        for i in 0..towns.len() {
            let mut best = i;
            for j in (i + 1)..towns.len() {
                if towns[j].2 > towns[best].2 {
                    best = j;
                }
            }
            if best != i {
                let tmp = towns[i].clone();
                towns[i] = towns[best].clone();
                towns[best] = tmp;
            }
        }

        // Faint connector lines between adjacent towns
        for i in 0..towns.len() {
            let (ax, ay, _, awx, awy, _, _) = &towns[i];
            let sx0 = (mx as f64) + ((*awx - (self.cache_x - half_u)) / span) * (side as f64);
            let sy0 = (my as f64) + ((*awy - (self.cache_y - half_u)) / span) * (side as f64);
            for j in (i + 1)..towns.len() {
                let (bx, by, _, bwx, bwy, _, _) = &towns[j];
                let dtx = (*bx - *ax).abs();
                let dty = (*by - *ay).abs();
                if dtx + dty == 1 {
                    let sx1 = (mx as f64) + ((*bwx - (self.cache_x - half_u)) / span) * (side as f64);
                    let sy1 = (my as f64) + ((*bwy - (self.cache_y - half_u)) / span) * (side as f64);
                    draw_line_clipped(gpu, sx0 as f32, sy0 as f32, sx1 as f32, sy1 as f32, 1.5 * u, mx as f32, my as f32, (mx + side) as f32, (my + side) as f32, ROAD_COL, 175);
                }
            }
        }

        // Draw town markers + English labels with overlap rejection
        let text_scale = ((1.35 * u) + 0.5) as i32;
        let text_scale = if text_scale < 1 { 1 } else { text_scale };
        let mut placed: Vec<MapLabel> = Vec::new();
        for i in 0..towns.len() {
            let (_, _, cls, wx, wy, flags, ref eng) = towns[i];
            let fx = (mx as f64) + ((wx - (self.cache_x - half_u)) / span) * (side as f64);
            let fy = (my as f64) + ((wy - (self.cache_y - half_u)) / span) * (side as f64);
            let sx = fx as i32;
            let sy = fy as i32;
            if sx < mx + 4 || sx >= mx + side - 4 || sy < my + 4 || sy >= my + side - 4 {
                continue;
            }
            let r = if cls >= TOWN {
                ((5.0 * u) as i32).max(4)
            } else if cls == VILLAGE {
                ((3.5 * u) as i32).max(3)
            } else {
                ((2.5 * u) as i32).max(2)
            };
            let dot_col = if (flags & FEAT_POWER) != 0 {
                POWER_COL
            } else if cls >= TOWN {
                TOWN_COL
            } else if cls == VILLAGE {
                VILLAGE_COL
            } else {
                HAMLET_COL
            };
            // Subtle dark halo behind dot
            gpu.hud_rect(sx - r - 1, sy - r - 1, 2 * r + 2, 2 * r + 2, BG_DARK);
            gpu.hud_rect(sx - r, sy - r, 2 * r, 2 * r, dot_col);
            // Tiny runway mark if town has an airfield
            if (flags & FEAT_AIRFIELD) != 0 {
                gpu.hud_rect(sx + r + 2, sy - 1, (6.0 * u) as i32, 2, AIRFIELD_COL);
            }
            // Small power/industrial square marker
            if (flags & (FEAT_POWER | FEAT_INDUSTRIAL)) != 0 {
                gpu.hud_rect(sx - r - 5, sy - 2, 3, 4, POWER_COL);
            }

            // Label pill
            let sc = if cls >= TOWN { text_scale } else { 1.max(text_scale) };
            let lw = gpu.hud_label_width(sc, eng);
            let lh = 7 * sc;
            let lx = sx - lw / 2;
            let ly = sy - r - lh - 4;
            if lx >= mx + 2 && lx + lw < mx + side - 2 && ly >= my + 2 && ly + lh < my + side - 2 {
                if !overlaps(&placed, lx - 3, ly - 2, lw + 6, lh + 4) {
                    gpu.hud_panel(lx - 2, ly - 1, lw + 4, lh + 2, BG_DARK, 0.72);
                    gpu.hud_label(lx, ly, sc, if cls >= TOWN { TOWN_COL } else { WHITE }, 1.0, eng);
                    placed.push(MapLabel { x: lx - 3, y: ly - 2, w: lw + 6, h: lh + 4 });
                }
            }
        }

        // Player arrow (yaw=0 looks along -Z north in Fang)
        let pfx = ((mx as f64) + ((px - (self.cache_x - half_u)) / span) * (side as f64)) as f32;
        let pfy = ((my as f64) + ((py - (self.cache_y - half_u)) / span) * (side as f64)) as f32;
        if pfx >= (mx as f32) && pfx <= ((mx + side) as f32) && pfy >= (my as f32) && pfy <= ((my + side) as f32) {
            let fwd_x = -(sin(yaw));
            let fwd_y = -(cos(yaw));
            let side_x = -fwd_y;
            let side_y = fwd_x;
            let sz = 8.5 * u;
            let tip = [pfx + fwd_x * sz, pfy + fwd_y * sz];
            let left = [pfx - fwd_x * (sz * 0.55) - side_x * (sz * 0.55), pfy - fwd_y * (sz * 0.55) - side_y * (sz * 0.55)];
            let right = [pfx - fwd_x * (sz * 0.55) + side_x * (sz * 0.55), pfy - fwd_y * (sz * 0.55) + side_y * (sz * 0.55)];
            let w_rgba = [255, 255, 255, 255];
            let r_rgba = [PLAYER_COL.r, PLAYER_COL.g, PLAYER_COL.b, 255];
            gpu.hud_triangle(
                [
                    [pfx + fwd_x * (sz + 1.8), pfy + fwd_y * (sz + 1.8)],
                    [left[0] - side_x * 1.4, left[1] - side_y * 1.4],
                    [right[0] + side_x * 1.4, right[1] + side_y * 1.4],
                ],
                [w_rgba, w_rgba, w_rgba],
            );
            gpu.hud_triangle([tip, left, right], [r_rgba, r_rgba, r_rgba]);
        }

        // North compass badge
        let ns = text_scale;
        gpu.hud_panel(mx + side - (26.0 * u) as i32, my + (6.0 * u) as i32, (20.0 * u) as i32, (20.0 * u) as i32, BG_DARK, 0.78);
        gpu.hud_label(mx + side - (19.0 * u) as i32, my + (10.0 * u) as i32, ns, WHITE, 1.0, "N");

        // Header bar
        let seed_name = SEEDS[game.world.seed_idx];
        let title = if nearest_name.is_empty() {
            format!("MAP   SEED: {}", seed_name)
        } else if nearest_d * 0.00003 < 0.15 {
            format!("MAP   {}   SEED: {}", nearest_name, seed_name)
        } else {
            let km = (nearest_d * 0.00003 * 10.0).round() / 10.0;
            format!("MAP   {} ({} KM {})   SEED: {}", nearest_name, km, nearest_dir, seed_name)
        };
        gpu.hud_label(mx, oy + pad + (6.0 * u) as i32, ns, WHITE, 1.0, &title);

        // Footer bar + scale
        let span_km = (ZOOM_METERS[self.zoom] * 2.0 / 1000.0) as i32;
        let foot = format!("M CLOSE   - / + ZOOM   VIEW: {} KM   LEGEND: GOLD TOWN  ORANGE POWER/IND  - AIRFIELD", span_km);
        gpu.hud_label(mx, my + side + (8.0 * u) as i32, 1.max(ns), GREY, 0.9, &foot);
    }
}

fn draw_line_clipped(gpu: &mut Gpu, x0: f32, y0: f32, x1: f32, y1: f32, thick: f32, min_x: f32, min_y: f32, max_x: f32, max_y: f32, col: Color, alpha: u8) {
    // Liang-Barsky parametric segment clip against the map rectangle.
    let dx0 = x1 - x0;
    let dy0 = y1 - y0;
    let mut t0: f32 = 0.0;
    let mut t1: f32 = 1.0;
    let ps = [-dx0, dx0, -dy0, dy0];
    let qs = [x0 - min_x, max_x - x0, y0 - min_y, max_y - y0];
    for i in 0..4 {
        let p = ps[i];
        let q = qs[i];
        if p.abs() < 1e-6 {
            if q < 0.0 {
                return;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 { return; }
                if r > t0 { t0 = r; }
            } else {
                if r < t0 { return; }
                if r < t1 { t1 = r; }
            }
        }
    }
    let ax = x0 + t0 * dx0;
    let ay = y0 + t0 * dy0;
    let bx = x0 + t1 * dx0;
    let by = y0 + t1 * dy0;
    let dx = bx - ax;
    let dy = by - ay;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1.0 {
        return;
    }
    let nx = -dy / len * (0.5 * thick);
    let ny = dx / len * (0.5 * thick);
    let c = [col.r, col.g, col.b, alpha];
    gpu.hud_triangle([[ax - nx, ay - ny], [ax + nx, ay + ny], [bx + nx, by + ny]], [c, c, c]);
    gpu.hud_triangle([[ax - nx, ay - ny], [bx + nx, by + ny], [bx - nx, by - ny]], [c, c, c]);
}

fn compass_short(dx: f64, dy: f64) -> &'static str {
    let ew = dx.abs() > 0.41 * dy.abs();
    let ns = dy.abs() > 0.41 * dx.abs();
    if ns && ew {
        return if dy < 0.0 { if dx > 0.0 { "NE" } else { "NW" } } else if dx > 0.0 { "SE" } else { "SW" };
    }
    if ns {
        return if dy < 0.0 { "N" } else { "S" };
    }
    if dx > 0.0 { "E" } else { "W" }
}
