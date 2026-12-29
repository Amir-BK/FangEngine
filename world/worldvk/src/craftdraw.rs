// craftdraw - Vulkan rendering and screen-space drop-zone overlay for diegetic C1 world blueprints (survive_craft.rs).
// Unfilled blueprint sub-parts (and the ready-to-assemble output silhouette) draw through draw_dynamic_blend after opaque geometry.
// When the grid inventory window is open (State A), a compact Craft Sketches sidebar sits in the right margin clear of invwin::Layout.
// When a blueprint is focused (State B), CraftHud draws screen-space drop brackets, a part checklist, action chips, and a bottom-docked
// strip of carried items rendered with invpics so players can drag components straight onto the 3D blueprint.

use fang::batch::Batch;
use fang::color::Color;
use fang::host::{Input, BUTTON_LEFT, KEY_E, KEY_LEFT, KEY_RESTART, KEY_RIGHT};
use fang::math::{cos, sin, tan, PI};
use fangvk::gpu::Gpu;
use fangvk::mesh::{push_batch, Vertex, VERTEX_BYTES};
use survival::bag::{Cell, Entry, HANDS, INSIDE, SIDE, SHOULDER};
use survival::craft::{self, SURFACE_BENCH};
use survival::item;
use worldlib::game::Game;
use worldlib::invwin;
use worldlib::survive::{Action, Survival};
use worldlib::survive_craft::Blueprint;

use crate::ink::{fitting, DIM, GREY, PLATE, SOFT, WHITE};
use crate::invpics::Pictures;
use crate::survhud::{Layout, Rect};
use crate::survhud_draw::pointer;

const GHOST_ALPHA: u8 = 148;
const HUD_ROOM: usize = 1 << 20;
const FOV_Y: f32 = 60.0;
const CHIP_HIGH: f32 = 26.0; // the buttons under a blueprint,
const CHIP_GAP: f32 = 8.0; // and the room over and under them
const DOUBLE_CLICK: f32 = 0.35;

// After opaque geometry & pointerdraw::ghost: translucent cyan/amber blueprint sub-parts.
pub fn ghost(gpu: &mut Gpu, game: &Game, verts: &mut Vec<Vertex>) {
    let s = match &game.survival {
        Some(s) => s,
        None => return,
    };
    if s.craft.blueprints.is_empty() {
        return;
    }
    let mut batch = Batch::new();
    s.craft_ghost_batch(game.ox, game.oy, &mut batch);
    if batch.triangle_count() == 0 {
        return;
    }
    verts.clear();
    push_batch(&batch, verts);
    if verts.len() * VERTEX_BYTES + HUD_ROOM <= gpu.dynamic_free() {
        gpu.draw_dynamic_blend(verts, GHOST_ALPHA);
    }
}

// Projects a world point (game units) to screen pixels using the camera's FOV_Y = 60 deg.
pub fn project(game: &Game, w: i32, h: i32, p: [f64; 3]) -> Option<(i32, i32)> {
    let (sy, cy) = (sin(game.cam.yaw) as f64, cos(game.cam.yaw) as f64);
    let (sp, cp) = (sin(game.cam.pitch) as f64, cos(game.cam.pitch) as f64);
    let focal = 0.5 * (h as f64) / (tan(FOV_Y * PI / 360.0) as f64);
    let (dx, dy, dz) = (p[0] - game.cam.x, p[1] - game.cam.y, p[2] - game.cam.alt);
    let level = -dx * sy - dy * cy;
    let ahead = level * cp + dz * sp;
    if ahead < 5.0 {
        return None;
    }
    let x = 0.5 * (w as f64) + (dx * cy - dy * sy) / ahead * focal;
    let y = 0.5 * (h as f64) - (dz * cp - level * sp) / ahead * focal;
    Some((x as i32, y as i32))
}

// The largest font pixel up to `scale` at which the words are no wider than `width`.
// Generous screen-space drop-zone Rect enclosing a blueprint in the 3D world.
pub fn blueprint_rect(game: &Game, w: i32, h: i32, bp: &Blueprint) -> Option<Rect> {
    let u = ((h as f32) / 720.0).min((w as f32) / 1100.0).max(0.7);
    let min_w = (150.0 * u) as i32;
    let min_h = (110.0 * u) as i32;
    let mid = project(game, w, h, [bp.x, bp.y, bp.z + 4.0]);
    let (mut x0, mut y0, mut x1, mut y1) = match mid {
        Some((mx, my)) => (mx, my, mx, my),
        None => {
            // Fallback centered drop box when the camera is pointed slightly away from the active blueprint.
            let bx = (w - min_w) / 2;
            let by = (h * 40) / 100 - min_h / 2;
            return Some(Rect { x: bx, y: by, w: min_w, h: min_h });
        }
    };
    let span = 24.0;
    for sx in [-span, span] {
        for sy in [-span, span] {
            for sz in [0.0, 14.0] {
                if let Some((px, py)) = project(game, w, h, [bp.x + sx, bp.y + sy, bp.z + sz]) {
                    x0 = x0.min(px);
                    x1 = x1.max(px);
                    y0 = y0.min(py);
                    y1 = y1.max(py);
                }
            }
        }
    }
    let pad = (18.0 * u) as i32;
    x0 -= pad;
    y0 -= pad;
    x1 += pad;
    y1 += pad;
    let cx = (x0 + x1) / 2;
    let cy = (y0 + y1) / 2;
    let rw = (x1 - x0).max(min_w).min(w - 40);
    let rh = (y1 - y0).max(min_h).min(h - 140);
    let rx = (cx - rw / 2).max(20).min((w - rw - 20).max(20));
    let ry = (cy - rh / 2).max(48).min((h - rh - 120).max(48));
    Some(Rect { x: rx, y: ry, w: rw, h: rh })
}

// ---- State A: Craft Sketches sidebar in the right margin outside invwin::Layout --------------------------------------

// The list beside the window: what can be made here first, then what needs something, under its name; and the pieces of a house
// (fortifydraw.rs) under a head of their own.
pub struct List {
    pub at: Rect,
    pub title: Rect,
    pub heads: Vec<(Rect, &'static str)>,
    pub rows: Vec<(Rect, usize, bool)>, // each recipe's place in Survival::recipe, and whether it can be made here
    pub note: Rect,
    pub build: Option<Rect>, // the head of the pieces,
    pub pieces: Vec<Rect>,   // and theirs
}

// None: there is no room beside the window.
pub fn list(inv: &invwin::Layout, s: &Survival) -> Option<List> {
    let x = inv.panel.x + inv.panel.w + inv.cell * 3 / 4;
    let wide = inv.w - inv.panel.x.min(inv.cell) - x;
    if wide < 75 * inv.text {
        return None;
    }
    let mut groups: [(&'static str, Vec<usize>); 4] = [("", Vec::new()), ("Needs a table", Vec::new()), ("Needs a workbench", Vec::new()), ("Outdoors only", Vec::new())];
    for i in 0..s.recipes() {
        let r = craft::def(s.recipe(i));
        let g = if !craft::surface_ok(s.craft.surface, r.surface) {
            if r.surface == SURFACE_BENCH { 2 } else { 1 }
        } else if r.outdoor_only && s.player.indoors {
            3
        } else {
            0
        };
        groups[g].1.push(i);
    }
    let pieces = if s.mode.blueprint_build { crate::fortifydraw::ROWS as i32 } else { 0 };
    // in halves of a row
    let mut halves = 2 * s.recipes() as i32 + 2;
    for g in groups.iter().skip(1).filter(|g| !g.1.is_empty()) {
        halves += if g.0.is_empty() { 0 } else { 3 };
    }
    if pieces > 0 {
        halves += 3 + 2 * pieces;
    }
    let title = inv.titles[1];
    let top = title.y + title.h + inv.cell / 5;
    let row = (12 * inv.text).min((inv.h - 6 * inv.text - top) * 2 / halves);
    if row < 8 * inv.text {
        return None;
    }
    let mut out = List { at: Rect { x: x, y: title.y, w: wide, h: 0 }, title: Rect { x: x, y: title.y, w: wide, h: title.h }, heads: Vec::new(), rows: Vec::new(), note: Rect { x: x, y: 0, w: wide, h: row }, build: None, pieces: Vec::new() };
    let mut y = top;
    for (k, g) in groups.iter().enumerate() {
        if g.1.is_empty() {
            continue;
        }
        let under = if k > 0 { 6 * inv.text } else { 0 };
        if k > 0 {
            y += row / 2;
            out.heads.push((Rect { x: x, y: y, w: wide, h: row }, g.0));
            y += row;
        }
        for &i in g.1.iter() {
            out.rows.push((Rect { x: x + under, y: y, w: wide - under, h: row }, i, k == 0));
            y += row;
        }
    }
    out.note.y = y;
    y += row;
    if pieces > 0 {
        y += row / 2;
        out.build = Some(Rect { x: x, y: y, w: wide, h: row });
        y += row;
        for _k in 0..pieces {
            out.pieces.push(Rect { x: x, y: y, w: wide, h: row });
            y += row;
        }
    }
    out.at.h = y - out.at.y;
    Some(out)
}

// A line of the list: its name, and at its other end what it takes. White lettering turned round under the pointer.
pub fn line(gpu: &mut Gpu, at: Rect, size: i32, name: &str, note: &str, c: Color, chosen: bool) {
    if chosen {
        gpu.hud_panel(at.x - 3 * size, at.y, at.w + 3 * size, at.h, WHITE, 0.95);
    }
    let nw = if note.is_empty() { 0 } else { gpu.hud_words_width(size, note) + 2 * size };
    let s = fitting(gpu, size, name, at.w - nw - 2 * size);
    let y = at.y + (at.h - 7 * size) / 2;
    gpu.hud_words(at.x, y, s, if chosen { PLATE } else { c }, 1.0, name);
    if nw > 0 {
        gpu.hud_words(at.x + at.w - nw, y, size, if chosen { PLATE } else { DIM }, 1.0, note);
    }
}

pub fn draw_sketches(gpu: &mut Gpu, game: &Game, s: &Survival, win: &invwin::Window, inv: &invwin::Layout) {
    let list = match list(inv, s) {
        Some(p) => p,
        None => return,
    };
    let size = inv.small;
    gpu.hud_words(list.title.x, list.title.y + (list.title.h - 7 * inv.text) / 2, inv.text, WHITE, 1.0, "Craft");
    for (at, words) in list.heads.iter() {
        line(gpu, *at, size, words, "", SOFT, false);
    }
    for &(at, i, here) in list.rows.iter() {
        let r = craft::def(s.recipe(i));
        let c = if here && s.craft_can_afford(&game.world, r.id) { WHITE } else if here { GREY } else { DIM };
        line(gpu, at, size, r.name, "", c, win.by_mouse && at.has(win.px, win.py));
    }
    // (how many stand, so that the most there can be comes as no surprise)
    let built = format!("Built {} of {}", s.craft.props.len(), craft::MAX_PROPS);
    let told = s.craft.notice_left > 0.0;
    let tip = if told { s.craft.notice } else if s.craft.props.is_empty() { "" } else { &built[..] };
    line(gpu, list.note, size, tip, "", if told { WHITE } else { DIM }, false);
    if win.by_mouse && list.at.has(win.px, win.py) {
        pointer(gpu, win.px, win.py, (inv.cell / 24).max(1) + 1);
    }
}

// ---- State B: Focused active 3D blueprint with docked invpics strip --------------------------------------------------

pub fn dock_entries(s: &Survival) -> Vec<(Cell, Entry)> {
    let mut out: Vec<(Cell, Entry)> = Vec::new();
    for e in s.bag.list.iter() {
        if e.place >= INSIDE || e.place == HANDS || e.place == SHOULDER || e.place == SIDE {
            out.push((Cell::of(e), *e));
        }
    }
    out.sort_by_key(|(c, _)| (c.place, c.y, c.x));
    out
}

pub fn docked_bag_rect(w: i32, h: i32, count: usize) -> Rect {
    let u = ((h as f32) / 720.0).min((w as f32) / 1100.0).max(0.7);
    let shown = count.max(1).min(20);
    let cols = shown.min(10).max(5) as i32;
    let rows = ((shown as i32 + cols - 1) / cols).max(1);
    let cell = (54.0 * u) as i32;
    let gap = (5.0 * u) as i32;
    let pad = (10.0 * u) as i32;
    let title = (18.0 * u) as i32;
    let rw = cols * cell + (cols - 1) * gap + 2 * pad;
    let rh = title + rows * cell + (rows - 1) * gap + 2 * pad;
    Rect { x: (w - rw) / 2, y: (h - rh - (16.0 * u) as i32).max(0), w: rw, h: rh }
}

pub fn docked_slot(w: i32, h: i32, count: usize, i: usize) -> Rect {
    let u = ((h as f32) / 720.0).min((w as f32) / 1100.0).max(0.7);
    let shown = count.max(1).min(20);
    let cols = shown.min(10).max(5) as i32;
    let cell = (54.0 * u) as i32;
    let gap = (5.0 * u) as i32;
    let pad = (10.0 * u) as i32;
    let title = (18.0 * u) as i32;
    let r = docked_bag_rect(w, h, count);
    let col = (i as i32) % cols;
    let row = (i as i32) / cols;
    Rect { x: r.x + pad + col * (cell + gap), y: r.y + pad + title + row * (cell + gap), w: cell, h: cell }
}

// The drop zone with room for its chips between it and the strip of what is carried, which is two rows high with much of it.
fn over_dock(drop: Rect, dock: Rect, u: f32) -> Rect {
    let low = dock.y - ((CHIP_GAP + CHIP_HIGH + CHIP_GAP) * u) as i32;
    if drop.y + drop.h <= low {
        return drop;
    }
    let h = (low - drop.y).max((80.0 * u) as i32).min(drop.h);
    Rect { x: drop.x, y: (low - h).max(0), w: drop.w, h: h }
}

pub struct Chips {
    pub assemble: Rect,
    pub pull: Rect,
    pub refund: Rect,
    pub back: Rect,
}

pub fn chips(drop: Rect, u: f32) -> Chips {
    let h = (CHIP_HIGH * u) as i32;
    let gap = (6.0 * u) as i32;
    let w_ass = (88.0 * u) as i32;
    let w_pull = (90.0 * u) as i32;
    let w_ref = (66.0 * u) as i32;
    let w_back = (76.0 * u) as i32;
    let total = w_ass + w_pull + w_ref + w_back + gap * 3;
    let mut x = drop.x + (drop.w - total) / 2;
    if x < 10 {
        x = 10;
    }
    let y = drop.y + drop.h + (CHIP_GAP * u) as i32;
    let assemble = Rect { x: x, y: y, w: w_ass, h: h };
    x += w_ass + gap;
    let pull = Rect { x: x, y: y, w: w_pull, h: h };
    x += w_pull + gap;
    let refund = Rect { x: x, y: y, w: w_ref, h: h };
    x += w_ref + gap;
    let back = Rect { x: x, y: y, w: w_back, h: h };
    Chips { assemble: assemble, pull: pull, refund: refund, back: back }
}

pub struct CraftHud {
    pub open: bool,
    pub px: i32,
    pub py: i32,
    pub by_mouse: bool,
    pub drag: Option<Cell>,
    pub sel: usize,
    clicked_at: Option<Cell>,
    since_click: f32,
    prev_keys: u64,
    prev_buttons: u8,
}

impl CraftHud {
    pub fn new() -> CraftHud {
        CraftHud {
            open: false,
            px: 0,
            py: 0,
            by_mouse: false,
            drag: None,
            sel: 0,
            clicked_at: None,
            since_click: 10.0,
            prev_keys: 0,
            prev_buttons: 0,
        }
    }

    pub fn shut(&mut self, input: &Input) {
        self.open = false;
        self.drag = None;
        self.clicked_at = None;
        self.prev_keys = input.keys;
        self.prev_buttons = input.buttons;
    }

    pub fn update(&mut self, input: &Input, game: &mut Game, w: i32, h: i32, bp_id: u32) {
        let pressed = input.keys & !self.prev_keys;
        let clicked = (input.buttons & BUTTON_LEFT != 0) && (self.prev_buttons & BUTTON_LEFT == 0);
        let released = (input.buttons & BUTTON_LEFT == 0) && (self.prev_buttons & BUTTON_LEFT != 0);
        self.prev_keys = input.keys;
        self.prev_buttons = input.buttons;
        self.since_click += input.dt;
        let u = ((h as f32) / 720.0).min((w as f32) / 1100.0).max(0.7);
        let (bp_drop, entries, ready) = {
            let s = match game.survival.as_ref() {
                Some(s) => s,
                None => return,
            };
            let bp = match s.craft.bp(bp_id) {
                Some(b) => *b,
                None => return,
            };
            let r = craft::def(bp.recipe);
            let entries = dock_entries(s);
            let dock = docked_bag_rect(w, h, entries.len());
            (blueprint_rect(game, w, h, &bp).map(|d| over_dock(d, dock, u)), entries, craft::all_filled(&bp.filled, &r))
        };
        let shown = entries.len().min(20);
        if !self.open {
            self.open = true;
            self.drag = None;
            self.clicked_at = None;
            self.sel = 0;
            self.by_mouse = false;
            let dock = docked_bag_rect(w, h, entries.len());
            self.px = dock.x + dock.w / 2;
            self.py = dock.y + dock.h / 2;
            return;
        }
        if self.sel >= shown && shown > 0 {
            self.sel = shown - 1;
        }
        if let Some(dc) = self.drag {
            if !entries.iter().any(|(c, _)| *c == dc) {
                self.drag = None;
            }
        }
        if input.dx != 0 || input.dy != 0 {
            self.px = (self.px + input.dx).max(0).min(w - 1);
            self.py = (self.py + input.dy).max(0).min(h - 1);
            self.by_mouse = true;
            if self.drag.is_none() {
                for i in 0..shown {
                    if docked_slot(w, h, entries.len(), i).has(self.px, self.py) {
                        self.sel = i;
                        break;
                    }
                }
            }
        }
        let s = match game.survival.as_mut() {
            Some(s) => s,
            None => return,
        };
        if clicked {
            self.by_mouse = true;
            let mut hit_slot: Option<(usize, Cell)> = None;
            for i in 0..shown {
                if docked_slot(w, h, entries.len(), i).has(self.px, self.py) {
                    hit_slot = Some((i, entries[i].0));
                    break;
                }
            }
            if let Some((idx, cell)) = hit_slot {
                self.sel = idx;
                if self.clicked_at == Some(cell) && self.since_click <= DOUBLE_CLICK {
                    s.act(Action::CraftFeedCell(bp_id, cell));
                    self.clicked_at = None;
                    self.drag = None;
                } else {
                    self.clicked_at = Some(cell);
                    self.since_click = 0.0;
                    self.drag = Some(cell);
                }
            } else if let Some(drop) = bp_drop {
                let ch = chips(drop, u);
                if ch.assemble.has(self.px, self.py) {
                    s.act(Action::CraftAssemble(bp_id));
                } else if ch.pull.has(self.px, self.py) {
                    s.act(Action::CraftFeedLoose(bp_id));
                } else if ch.refund.has(self.px, self.py) {
                    s.act(Action::CraftRefund(bp_id));
                } else if ch.back.has(self.px, self.py) {
                    s.act(Action::CraftFocus(None));
                }
            }
        }
        if released {
            if let (Some(from), Some(drop)) = (self.drag, bp_drop) {
                if drop.has(self.px, self.py) {
                    s.act(Action::CraftFeedCell(bp_id, from));
                    self.clicked_at = None;
                }
            }
            self.drag = None;
        }
        if pressed & KEY_LEFT != 0 && shown > 0 {
            self.by_mouse = false;
            self.sel = if self.sel == 0 { shown - 1 } else { self.sel - 1 };
        }
        if pressed & KEY_RIGHT != 0 && shown > 0 {
            self.by_mouse = false;
            self.sel = (self.sel + 1) % shown;
        }
        if pressed & (KEY_RESTART | KEY_E) != 0 {
            if ready {
                s.act(Action::CraftAssemble(bp_id));
            } else if self.sel < shown {
                s.act(Action::CraftFeedCell(bp_id, entries[self.sel].0));
            }
        }
    }

    pub fn draw(&self, gpu: &mut Gpu, game: &Game, s: &Survival, pics: &Pictures, l: &Layout, bp_id: u32) {
        let bp = match s.craft.bp(bp_id) {
            Some(b) => *b,
            None => return,
        };
        let r = craft::def(bp.recipe);
        let drop = match blueprint_rect(game, l.w, l.h, &bp) {
            Some(d) => over_dock(d, docked_bag_rect(l.w, l.h, dock_entries(s).len()), l.u),
            None => return,
        };
        let ready = craft::all_filled(&bp.filled, &r);
        let dragging_match = match self.drag {
            Some(cell) => s.bag.get(cell).map_or(false, |e| craft::can_feed_item(&bp.filled, &r, e.item).is_some()),
            None => false,
        };
        let over_drop = self.by_mouse && drop.has(self.px, self.py);

        if dragging_match {
            gpu.hud_panel(drop.x, drop.y, drop.w, drop.h, WHITE, if over_drop { 0.22 } else { 0.08 });
        }
        let thick = ((2.0 * l.u) as i32).max(2);
        let arm = (drop.w.min(drop.h) / 5).max(14).min((28.0 * l.u) as i32);
        for k in 0..4 {
            let left = k % 2 == 0;
            let top = k / 2 == 0;
            gpu.hud_panel(if left { drop.x } else { drop.x + drop.w - arm }, if top { drop.y } else { drop.y + drop.h - thick }, arm, thick, WHITE, 0.92);
            gpu.hud_panel(if left { drop.x } else { drop.x + drop.w - thick }, if top { drop.y + thick } else { drop.y + drop.h - arm }, thick, arm - thick, WHITE, 0.92);
        }

        let sm = l.text;
        let head = if ready { format!("{}, ready", r.name) } else { r.name.to_string() };
        let hw = gpu.hud_words_width(l.text, &head);
        let line_h = 7 * sm + 6;
        let panel_h = 7 * l.text + 8 + (r.part_count as i32) * line_h + 6;
        let bar_y = (drop.y - panel_h - (8.0 * l.u) as i32).max(8);
        let panel_w = hw.max((210.0 * l.u) as i32) + 18;
        let panel_x = (drop.x + drop.w / 2 - panel_w / 2).max(8).min((l.w - panel_w - 8).max(8));
        gpu.hud_panel(panel_x, bar_y, panel_w, panel_h, PLATE, 0.8);
        gpu.hud_words(panel_x + 9, bar_y + 5, l.text, WHITE, 1.0, &head);
        for k in 0..r.part_count {
            let p = r.parts[k];
            let done = bp.filled[k] >= p.count;
            let py = bar_y + 7 * l.text + 10 + (k as i32) * line_h;
            let label = format!("{} {} of {}", item::def(p.item).name, bp.filled[k], p.count);
            gpu.hud_words(panel_x + 12, py, sm, if done { DIM } else { WHITE }, 1.0, &label);
        }

        if s.craft.assembling == Some(bp_id) {
            if let Some(done) = s.craft_progress() {
                let bw = (drop.w - 24).max(80);
                let bx = drop.x + (drop.w - bw) / 2;
                let by = drop.y + drop.h - (14.0 * l.u) as i32;
                gpu.hud_panel(bx, by, bw, (3.0 * l.u) as i32, PLATE, 0.8);
                gpu.hud_panel(bx, by, ((bw as f64) * done) as i32, (3.0 * l.u) as i32, WHITE, 1.0);
            }
        } else if dragging_match {
            let msg = if over_drop { "Let go to put it on" } else { "Drop it here" };
            let mw = gpu.hud_words_width(sm, msg);
            gpu.hud_words(drop.x + (drop.w - mw) / 2, drop.y + drop.h - 7 * sm - 8, sm, WHITE, 1.0, msg);
        }

        let ch = chips(drop, l.u);
        let draw_chip = |gpu: &mut Gpu, r: Rect, label: &str, enabled: bool| {
            let hov = enabled && self.by_mouse && r.has(self.px, self.py);
            gpu.hud_panel(r.x, r.y, r.w, r.h, if hov { WHITE } else { PLATE }, if hov { 0.95 } else { 0.8 });
            let s = fitting(gpu, sm, label, r.w - 4);
            let lw = gpu.hud_words_width(s, label);
            gpu.hud_words(r.x + (r.w - lw) / 2, r.y + (r.h - 7 * s) / 2, s, if hov { PLATE } else if enabled { WHITE } else { DIM }, 1.0, label);
        };
        draw_chip(gpu, ch.assemble, "Assemble", ready);
        draw_chip(gpu, ch.pull, "Pull near", !ready);
        draw_chip(gpu, ch.refund, "Refund", true);
        draw_chip(gpu, ch.back, "Sketches", true);

        // Bottom-docked strip of carried items using invpics.
        let entries = dock_entries(s);
        let shown = entries.len().min(20);
        let dock = docked_bag_rect(l.w, l.h, entries.len());
        gpu.hud_panel(dock.x, dock.y, dock.w, dock.h, PLATE, 0.8);
        let tip = if s.craft.notice_left > 0.0 { s.craft.notice } else if entries.is_empty() { "Nothing carried. Pull near takes what lies about" } else { "Drag parts onto the sketch, or double click, or E" };
        let ts = fitting(gpu, sm, tip, dock.w - 20);
        gpu.hud_words(dock.x + 10, dock.y + 7, ts, WHITE, 1.0, tip);
        for i in 0..shown {
            let (cell, e) = entries[i];
            let slot = docked_slot(l.w, l.h, entries.len(), i);
            let needed = craft::can_feed_item(&bp.filled, &r, e.item).is_some();
            let hov = self.by_mouse && slot.has(self.px, self.py);
            gpu.hud_panel(slot.x, slot.y, slot.w, slot.h, WHITE, if hov { 0.3 } else if needed { 0.2 } else { 0.06 });
            if i == self.sel {
                let (col, a, t) = (WHITE, 1.0, 2);
                gpu.hud_panel(slot.x, slot.y, slot.w, t, col, a);
                gpu.hud_panel(slot.x, slot.y + slot.h - t, slot.w, t, col, a);
                gpu.hud_panel(slot.x, slot.y + t, t, slot.h - 2 * t, col, a);
                gpu.hud_panel(slot.x + slot.w - t, slot.y + t, t, slot.h - 2 * t, col, a);
            }
            let inner = Rect { x: slot.x + 4, y: slot.y + 4, w: slot.w - 8, h: slot.h - 8 };
            let alpha = if self.drag == Some(cell) { 0.3 } else if needed { 1.0 } else { 0.45 };
            pics.item_within(gpu, e.item, inner, (slot.w / 2).max(16), alpha);
            if e.count > 1 {
                let n = e.count.to_string();
                gpu.hud_words(slot.x + slot.w - gpu.hud_words_width(sm, &n) - 3, slot.y + slot.h - 7 * sm - 3, sm, WHITE, alpha, &n);
            }
        }
        if let Some(dc) = self.drag {
            if let Some(e) = s.bag.get(dc) {
                let side = (46.0 * l.u) as i32;
                let r = Rect { x: self.px - side / 2, y: self.py - side / 2, w: side, h: side };
                pics.item_within(gpu, e.item, r, side / 2, 0.9);
            }
        }
        if self.by_mouse {
            pointer(gpu, self.px, self.py, (l.text).max(2));
        }
    }
}

// Non-blocking floating label over the targeted world blueprint when the bag is closed.
pub fn world_label(gpu: &mut Gpu, game: &Game, s: &Survival, l: &Layout) {
    let bp_id = match s.craft.target {
        Some(id) => id,
        None => return,
    };
    let bp = match s.craft.bp(bp_id) {
        Some(b) => *b,
        None => return,
    };
    let (px, py) = match project(game, l.w, l.h, [bp.x, bp.y, bp.z + 18.0]) {
        Some(p) => p,
        None => return,
    };
    let r = craft::def(bp.recipe);
    let ready = craft::all_filled(&bp.filled, &r);
    let sm = l.text;
    let txt = if ready { format!("{}, ready", r.name) } else { r.name.to_string() };
    let tw = gpu.hud_words_width(sm, &txt);
    let x = (px - tw / 2).max(8).min((l.w - tw - 8).max(8));
    let y = (py - 12).max(8).min((l.h - 40).max(8));
    gpu.hud_words(x, y, sm, WHITE, 1.0, &txt);
}
