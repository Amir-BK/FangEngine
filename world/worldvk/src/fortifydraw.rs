// fortifydraw - what the window shows of making a house fast (survive_fortify.rs): the plans, see-through, on the openings they are for;
// the list of the pieces beside the bag, under the one of crafting (craftdraw.rs); and what T does here. The pieces that stand are drawn
// with the doors (World::draw_doors).

use fang::batch::Batch;
use fangvk::gpu::Gpu;
use fangvk::mesh::{push_batch, Vertex, VERTEX_BYTES};
use survival::framing;
use survival::structure::{self, Stage};
use worldlib::game::Game;
use worldlib::invwin;
use worldlib::survive::Survival;
use worldlib::survive_raise;

use crate::craftdraw;
use crate::ink::{DIM, GREY, WHITE};
use crate::survhud::Layout;
use crate::screen::prompt;
use crate::survhud_draw::{word, LINE};

const GHOST_ALPHA: u8 = 150;
const HUD_ROOM: usize = 1 << 20;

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
pub const ROWS: u8 = structure::KINDS + framing::PLACED;

// What a row asks for, what it is called, and its first stage with what a click on it plans at once.
fn entry(k: u8) -> (u8, &'static str, Stage) {
    if k < structure::KINDS {
        return (k, structure::name(k), structure::stage(k, 0));
    }
    let kind = framing::placed(k - structure::KINDS);
    let mut first = framing::stage(kind, 0);
    for p in first.parts.iter_mut() {
        p.count *= framing::at_once(kind);
    }
    (survive_raise::ASK + kind, framing::name(kind), first)
}

// The kind whose row is at (x, y), if there is a list.
pub fn clicked(s: &Survival, inv: &invwin::Layout, x: i32, y: i32) -> Option<u8> {
    let list = craftdraw::list(inv, s)?;
    list.pieces.iter().position(|r| r.has(x, y)).map(|k| entry(k as u8).0)
}

pub fn draw_list(gpu: &mut Gpu, s: &Survival, win: &invwin::Window, inv: &invwin::Layout) {
    let list = match craftdraw::list(inv, s) {
        Some(l) => l,
        None => return,
    };
    let head = match list.build {
        Some(r) => r,
        None => return,
    };
    craftdraw::line(gpu, head, inv.small, if s.fort.notice_left > 0.0 { s.fort.notice } else { "Build" }, "", WHITE, false);
    for (k, r) in list.pieces.iter().enumerate() {
        let k = k as u8;
        let (_asks, name, first) = entry(k);
        // (a house is begun anywhere)
        let here = k >= structure::KINDS || s.fort.offers[k as usize];
        let have = first.parts.iter().all(|p| s.bag.count(p.item) >= p.count as u32);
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
        craftdraw::line(gpu, *r, inv.small, name, &cost, if !here { DIM } else if have { WHITE } else { GREY }, win.by_mouse && r.has(win.px, win.py));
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
        let y = if below { base - ((4.0 * LINE + 6.0) * l.u) as i32 - 21 * l.text } else { base - (5.0 * LINE * l.u) as i32 };
        word(gpu, l, l.w / 2, y, s.fort.notice, WHITE, 1.0);
    }
    if s.building.on || s.beset || s.search_progress().is_some() || s.bar_progress().is_some() {
        return;
    }
    if let Some(words) = s.fort_hint() {
        let mut up = 0.0;
        if crate::survhud_draw::lowest_taken(s) {
            up += LINE;
        }
        if s.fort_bar_prompt().is_some() || s.bar_prompt() || s.hide_at.is_some() {
            up += LINE;
        }
        if s.leap_at.is_some() {
            up += LINE;
        }
        prompt(gpu, base - (up * l.u) as i32, l.u, "T", words);
    }
}
