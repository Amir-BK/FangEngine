// fortifydraw - what the window shows of making a house fast (survive_fortify.rs): the plans, see-through, on the openings they are for;
// the list of the pieces beside the bag, under the one of crafting (craftdraw.rs); and what T does here. The pieces that stand are drawn
// with the doors (World::draw_doors).

use fang::batch::Batch;
use fang::color::Color;
use fangvk::gpu::Gpu;
use fangvk::mesh::{push_batch, Vertex, VERTEX_BYTES};
use survival::framing;
use survival::structure::{self, Stage};
use worldlib::game::Game;
use worldlib::invwin;
use worldlib::survive::Survival;
use worldlib::survive_raise;

use crate::craftdraw;
use crate::survhud::{Layout, Rect};
use crate::screen::prompt;
use crate::survhud_draw::word;

const GHOST_ALPHA: u8 = 150;
const HUD_ROOM: usize = 1 << 20;
const BLACK: Color = Color { r: 0, g: 0, b: 0 };
const WHITE: Color = Color { r: 255, g: 255, b: 255 };
const GREY: Color = Color { r: 205, g: 210, b: 216 };
const GREEN: Color = Color { r: 120, g: 228, b: 148 };
const AMBER: Color = Color { r: 255, g: 215, b: 105 };

// After everything opaque.
pub fn ghost(gpu: &mut Gpu, game: &Game, verts: &mut Vec<Vertex>) {
    let s = match &game.survival {
        Some(s) => s,
        None => return,
    };
    if !s.building.on && game.world.blocks.plans.is_empty() && !game.world.doors.forts.iter().any(|f| f.planned) {
        return;
    }
    let mut batch = Batch::new();
    game.world.draw_fort_plans(game.ox, game.oy, &mut batch);
    s.draw_raise_spot(game.ox, game.oy, &mut batch);
    if batch.triangle_count() == 0 {
        return;
    }
    verts.clear();
    push_batch(&batch, verts);
    if verts.len() * VERTEX_BYTES + HUD_ROOM <= gpu.dynamic_free() {
        gpu.draw_dynamic_blend(verts, GHOST_ALPHA);
    }
}

// The rows of the list: what goes on an opening, and then what a house of one's own is built from.
const ROWS: u8 = structure::KINDS + framing::PLACED;

// What a row asks for, what it is called, and its first stage.
fn entry(k: u8) -> (u8, &'static str, Stage) {
    if k < structure::KINDS {
        return (k, structure::name(k), structure::stage(k, 0));
    }
    let kind = framing::placed(k - structure::KINDS);
    (survive_raise::ASK + kind, framing::name(kind), framing::stage(kind, 0))
}

fn unit(inv: &invwin::Layout) -> f32 {
    ((inv.h as f32) / 720.0).min((inv.w as f32) / 1100.0).max(0.7)
}

// The list: under that of crafting, or over it where there is no room below. None: there is none for it at all.
fn list_rect(s: &Survival, inv: &invwin::Layout) -> Option<Rect> {
    let over = craftdraw::sketches_rect(inv, s.recipes())?;
    let u = unit(inv);
    let high = (6.0 * u) as i32 * 2 + inv.title + (ROWS as i32) * (24.0 * u) as i32;
    let y = if over.y + over.h + 6 + high <= inv.h - 4 { over.y + over.h + 6 } else { over.y - 6 - high };
    if y < 4 { None } else { Some(Rect { x: over.x, y: y, w: over.w, h: high }) }
}

fn row(panel: Rect, inv: &invwin::Layout, k: u8) -> Rect {
    let u = unit(inv);
    let pad = (6.0 * u) as i32;
    let high = (24.0 * u) as i32;
    Rect { x: panel.x + pad, y: panel.y + pad + inv.title + (k as i32) * high, w: panel.w - 2 * pad, h: high - 2 }
}

// The kind whose row is at (x, y), if there is a list.
pub fn clicked(s: &Survival, inv: &invwin::Layout, x: i32, y: i32) -> Option<u8> {
    if !s.mode.blueprint_build {
        return None;
    }
    let panel = list_rect(s, inv)?;
    for k in 0..ROWS {
        if row(panel, inv, k).has(x, y) {
            return Some(entry(k).0);
        }
    }
    None
}

fn fitting(gpu: &Gpu, scale: i32, text: &str, width: i32) -> i32 {
    let mut s = scale;
    while s > 1 && gpu.hud_label_width(s, text) > width {
        s -= 1;
    }
    s
}

pub fn draw_list(gpu: &mut Gpu, s: &Survival, win: &invwin::Window, inv: &invwin::Layout) {
    if !s.mode.blueprint_build {
        return;
    }
    let panel = match list_rect(s, inv) {
        Some(p) => p,
        None => return,
    };
    let pad = (6.0 * unit(inv)) as i32;
    gpu.hud_panel(panel.x, panel.y, panel.w, panel.h, BLACK, 0.72);
    let (head, col) = if s.fort.notice_left > 0.0 { (s.fort.notice, AMBER) } else { ("BUILD", WHITE) };
    let hs = fitting(gpu, if s.fort.notice_left > 0.0 { inv.small } else { inv.text }, head, panel.w - 2 * pad - 4);
    gpu.hud_label(panel.x + pad + 2, panel.y + pad + (inv.title - 7 * hs) / 2, hs, col, 1.0, head);
    gpu.hud_panel(panel.x + pad, panel.y + pad + inv.title - 3, panel.w - 2 * pad, 2, WHITE, 0.45);
    for k in 0..ROWS {
        let r = row(panel, inv, k);
        let (_asks, name, first) = entry(k);
        // (a house is begun anywhere)
        let here = k >= structure::KINDS || s.fort.offers[k as usize];
        let have = first.parts.iter().all(|p| s.bag.count(p.item) >= p.count as u32);
        let hover = win.by_mouse && r.has(win.px, win.py);
        gpu.hud_panel(r.x, r.y, r.w, r.h, WHITE, if hover { 0.24 } else { 0.08 });
        // what its first stage takes, by the first letters
        let mut cost = String::new();
        for p in first.parts.iter() {
            if p.count > 0 {
                if cost.len() > 0 {
                    cost.push(' ');
                }
                cost.push_str(&p.count.to_string());
                cost.push_str(&survival::item::def(p.item).name.to_uppercase()[..1]);
            }
        }
        let cs = fitting(gpu, inv.small, &cost, r.w / 2);
        let cw = gpu.hud_label_width(cs, &cost);
        let ns = fitting(gpu, inv.small, name, r.w - cw - 12);
        let alpha = if here { 1.0 } else { 0.62 };
        gpu.hud_label(r.x + 4, r.y + (r.h - 7 * ns) / 2, ns, if !here { GREY } else if have { GREEN } else { WHITE }, alpha, name);
        gpu.hud_label(r.x + r.w - cw - 4, r.y + (r.h - 7 * cs) / 2, cs, if have { GREEN } else { GREY }, alpha, &cost);
    }
}

// With the bag shut: what T does at the opening before the player, over what the other keys do there; and why something could not be done.
pub fn hint(gpu: &mut Gpu, s: &Survival, l: &Layout, base: i32) {
    if s.dead {
        return;
    }
    if s.fort.notice_left > 0.0 {
        // (over what is said of a door or a wall that is beaten on: survhud_draw.rs)
        let b = &s.breaking;
        let below = s.door_told > 0.0 || (b.told > 0.0 && (b.at.is_some() || b.hard || (b.left <= 0.0 && b.low)));
        let y = if below { base - (108.0 * l.u) as i32 - 21 * l.text } else { base - (128.0 * l.u) as i32 };
        word(gpu, l, l.w / 2, y, s.fort.notice, AMBER, 1.0);
    }
    if s.building.on || s.beset || s.search_progress().is_some() || s.bar_progress().is_some() {
        return;
    }
    if let Some(words) = s.fort_hint() {
        let mut up = 0.0;
        if s.use_prompt().is_some() {
            up += 30.0;
        }
        if s.fort_bar_prompt().is_some() || s.bar_prompt() || s.hide_at.is_some() {
            up += 30.0;
        }
        if s.leap_at.is_some() {
            up += 30.0;
        }
        prompt(gpu, base - (up * l.u) as i32, l.u, "T", words);
    }
}
