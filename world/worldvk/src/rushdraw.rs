// rushdraw - Onslaught on the screen (worldlib's rush.rs): the level's bar, the clock and the next wave, health, the gun, what is thrown, the three cards, and
// how the run ended. Colours and sizes from ink.rs (docs/design/interface.md).

use fang::color::Color;
use fangvk::gpu::Gpu;
use survival::rush::{self, BOTTLES, GRENADES, THROWN, THROW_NAME};
use worldlib::game::Game;
use worldlib::rush::Rush;
use worldlib::survive::Survival;

use crate::ink::{self, DIM, GREY, PLATE, RED, SOFT, WHITE};
use crate::screen::{banner, keys_at, prompt, size};

const BLACK: Color = Color { r: 0, g: 0, b: 0 };
const EDGE: f32 = 24.0;
const FOOT: f32 = 46.0;
const HINTS: f32 = 14.0; // seconds of a run that its keys are shown
const DEAD_WAIT: f64 = 1.2;

fn bar(gpu: &mut Gpu, x: i32, y: i32, w: i32, h: i32, part: f64, c: Color) {
    gpu.hud_panel(x, y, w, h, PLATE, 0.7);
    gpu.hud_panel(x, y, ((w as f64) * part.max(0.0).min(1.0)) as i32, h, c, 1.0);
}

fn middle(gpu: &mut Gpu, x: i32, y: i32, text: i32, c: Color, words: &str) {
    gpu.hud_words(x - gpu.hud_words_width(text, words) / 2, y, text, c, 1.0, words);
}

fn ends(gpu: &mut Gpu, right: i32, y: i32, text: i32, c: Color, words: &str) {
    gpu.hud_words(right - gpu.hud_words_width(text, words), y, text, c, 1.0, words);
}

fn clock(t: f64) -> String {
    let s = t.max(0.0) as i64;
    format!("{}:{}{}", s / 60, s % 60 / 10, s % 10)
}

pub fn draw(gpu: &mut Gpu, game: &Game, s: &Survival, r: &Rush) {
    let (w, h) = (gpu.width(), gpu.height());
    let u = (h as f32 / 720.0).max(0.7);
    let text = size(14.0 * u);
    let big = ink::big(text);
    let edge = (EDGE * u) as i32;
    if s.dead {
        if s.dead_for >= DEAD_WAIT {
            over(gpu, game, r, u, text);
        }
        return;
    }
    let time = game.onslaught.time as f64;
    // the level across the top, the clock under it
    let high = ((5.0 * u) as i32).max(3);
    bar(gpu, 0, 0, w, high, r.kit.xp as f64 / rush::needed(r.kit.level) as f64, WHITE);
    let y = high + (12.0 * u) as i32;
    gpu.hud_words(edge, y, text, WHITE, 1.0, &format!("Level {}", r.kit.level));
    middle(gpu, w / 2, y, big, WHITE, &clock(time));
    ends(gpu, w - edge, y, text, WHITE, &format!("Kills {}", r.kills));
    let under = y + 7 * big + 6 * text;
    if r.won_told > 0.0 {
        banner(gpu, 0.3 * h as f32, 21.0 * u, WHITE, "You held out for fifteen minutes");
    } else if r.wave_told > 0.0 {
        banner(gpu, 0.3 * h as f32, 21.0 * u, WHITE, &format!("Wave {}", r.wave));
    } else if r.next_wave(time) < 15.0 {
        middle(gpu, w / 2, under, text, SOFT, &format!("Next wave in {:.0}", r.next_wave(time).ceil()));
    }
    // health
    let foot = h - (FOOT * u) as i32;
    let wide = (190.0 * u) as i32;
    let thick = ((6.0 * u) as i32).max(4);
    let part = s.needs.health / 100.0;
    let low = part < 0.3;
    bar(gpu, edge, foot - thick, wide, thick, part, if low { RED } else { WHITE });
    let n = format!("{:.0}", (s.needs.health * r.kit.health() / 100.0).ceil());
    gpu.hud_words(edge, foot - thick - 7 * big - 4 * text, big, if low { RED } else { WHITE }, 1.0, &n);
    let x = edge + gpu.hud_words_width(big, &n) + 4 * text;
    gpu.hud_words(x, foot - thick - 7 * text - 4 * text, text, SOFT, 1.0, "Health");
    // the gun
    let right = w - edge;
    let (loaded, _more) = s.rounds();
    let reloads = s.fight.reload_left > 0.0;
    let part = if reloads { 1.0 - s.fight.reload_left / r.kit.reload() } else { loaded as f64 / r.kit.magazine().max(1) as f64 };
    bar(gpu, right - wide, foot - thick, wide, thick, part, if reloads { DIM } else { WHITE });
    let n = if reloads { "Reloading".to_string() } else { loaded.to_string() };
    let of = if reloads { text } else { big };
    ends(gpu, right, foot - thick - 7 * of - 4 * text, of, if reloads { GREY } else { WHITE }, &n);
    if !reloads {
        gpu.hud_words(right - wide, foot - thick - 11 * text, text, SOFT, 1.0, r.kit.held().name);
    }
    // what is thrown: how soon again
    let mut y = foot - thick - 7 * big - 16 * text;
    for k in 0..THROWN {
        if r.kit.thrown[k] == 0 {
            continue;
        }
        let every = r.kit.throw(k).every;
        let ready = r.cool[k] <= 0.0;
        let short = (70.0 * u) as i32;
        bar(gpu, right - short, y + 5 * text, short, (2 * text).min(thick), 1.0 - r.cool[k] / every, if ready { WHITE } else { GREY });
        ends(gpu, right - short - 5 * text, y, text, if ready { WHITE } else { SOFT }, THROW_NAME[k]);
        y -= 13 * text;
    }
    if r.choosing() {
        cards(gpu, r, u, text);
    } else if game.onslaught.time < HINTS {
        keys_at(gpu, h - (5.0 * u) as i32, u, 1.0, &["WASD", "move", "Shift", "sprint", "Space", "jump", "Left click", "fire where you look", "R", "reload"]);
    }
}

// The words cut into lines no wider than `width`.
fn lines(gpu: &Gpu, text: i32, words: &str, width: i32) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in words.split(' ') {
        let longer = if line.is_empty() { word.to_string() } else { format!("{} {}", line, word) };
        if !line.is_empty() && gpu.hud_words_width(text, &longer) > width {
            out.push(line);
            line = word.to_string();
        } else {
            line = longer;
        }
    }
    out.push(line);
    out
}

fn cards(gpu: &mut Gpu, r: &Rush, u: f32, text: i32) {
    let (w, h) = (gpu.width(), gpu.height());
    gpu.hud_panel(0, 0, w, h, BLACK, 0.45);
    let n = r.kit.offer.len() as i32;
    let gap = (18.0 * u) as i32;
    let wide = ((250.0 * u) as i32).min((w - gap * (n + 1)) / n.max(1));
    let high = (170.0 * u) as i32;
    let top = (h - high) / 2;
    let left = (w - wide * n - gap * (n - 1)) / 2;
    banner(gpu, (top - 14 * text) as f32, 21.0 * u, WHITE, &format!("Level {}", r.kit.level - r.kit.owed + 1));
    let pad = (16.0 * u) as i32;
    for k in 0..n {
        let x = left + k * (wide + gap);
        let (name, step, most, says) = r.kit.told(r.kit.offer[k as usize]);
        gpu.hud_panel(x, top, wide, high, PLATE, 0.92);
        gpu.hud_panel(x, top, wide, ((2.0 * u) as i32).max(2), WHITE, 1.0);
        // the key, dark on white
        let key = 13 * text;
        gpu.hud_panel(x + pad, top + pad, key, key, WHITE, 1.0);
        middle(gpu, x + pad + key / 2, top + pad + 3 * text, text, PLATE, &(k + 1).to_string());
        let room = wide - 2 * pad;
        let mut y = top + pad + key + 9 * text;
        let of = ink::fitting(gpu, ink::big(text), &name, room);
        gpu.hud_words(x + pad, y, of, WHITE, 1.0, &name);
        y += 7 * of + 8 * text;
        for line in lines(gpu, text, &says, room) {
            gpu.hud_words(x + pad, y, text, GREY, 1.0, &line);
            y += 11 * text;
        }
        // which step of how many
        if most == 0 {
            if step == 0 && r.kit.offer[k as usize] != rush::Card::Patch {
                ends(gpu, x + wide - pad, top + pad + 3 * text, text, SOFT, "New gun");
            }
            continue;
        }
        let dot = (5.0 * u) as i32;
        for d in 0..most as i32 {
            let dx = x + wide - pad - (most as i32 - d) * (dot + dot / 2) + dot / 2;
            gpu.hud_panel(dx, top + pad + key / 2 - dot / 2, dot, dot, if d < step as i32 { WHITE } else { DIM }, if d < step as i32 { 1.0 } else { 0.4 });
        }
    }
    let foot = top + high + (34.0 * u) as i32;
    if r.kit.rerolls > 0 {
        prompt(gpu, foot, u, "R", &format!("other cards, {} left", r.kit.rerolls));
    }
}

fn over(gpu: &mut Gpu, game: &Game, r: &Rush, u: f32, text: i32) {
    let (w, h) = (gpu.width(), gpu.height());
    gpu.hud_panel(0, 0, w, h, BLACK, 0.55);
    let at = 0.5 * h as f32;
    let time = game.onslaught.time as f64;
    banner(gpu, at - 40.0 * u, 21.0 * u, WHITE, if time >= rush::SURVIVE { "You held out, and fell" } else { "Overrun" });
    let mut thrown = String::new();
    for k in [GRENADES, BOTTLES, rush::STRIKE].iter() {
        if r.kit.thrown[*k] > 0 {
            thrown.push_str(if thrown.is_empty() { "" } else { ", " });
            thrown.push_str(&THROW_NAME[*k].to_lowercase());
        }
    }
    let rows = [("Time", clock(time)), ("Kills", r.kills.to_string()), ("Level", r.kit.level.to_string()), ("Gun", r.kit.held().name.to_string()), ("Thrown", if thrown.is_empty() { "nothing".to_string() } else { thrown }), ("Longest", clock(r.best.0))];
    let mut y = at as i32 - (14.0 * u) as i32;
    for (what, n) in rows.iter() {
        ends(gpu, w / 2 - 5 * text, y, text, GREY, what);
        gpu.hud_words(w / 2 + 5 * text, y, text, WHITE, 1.0, n);
        y += 13 * text;
    }
    prompt(gpu, y + 20 * text, u, "Enter", "again, in another town");
}
