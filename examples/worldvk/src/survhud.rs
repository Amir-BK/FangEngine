// survhud - survival's words and windows over the picture (the richer look): the state, what E would do, the damage flash, the
// death screen; the bag and container windows to come, which ask for things with Survival::act. Plain and white like screen.rs.
// Owner: the screen slice. Screen holds one, gives it every frame's input and draws it in its clean overlay.

use fang::color::Color;
use fang::host::Input;
use fangvk::gpu::Gpu;
use worldlib::game::Game;
use worldlib::survive::EventKind;

use crate::screen::{banner, prompt, size, RED, WHITE};

const FLASH: f32 = 0.4; // seconds of red after a blow

pub struct SurvHud {
    flash: f32,
}

impl SurvHud {
    pub fn new() -> SurvHud {
        SurvHud { flash: 0.0 }
    }

    // Once a frame, after Game::update and before the survival step: `events` are those of the last step, each seen once.
    pub fn update(&mut self, input: &Input, game: &mut Game) {
        self.flash = (self.flash - input.dt).max(0.0);
        if let Some(s) = &game.survival {
            for i in 0..s.events.len() {
                if s.events[i].kind == EventKind::Hurt {
                    self.flash = FLASH;
                }
            }
        }
    }

    pub fn draw(&self, gpu: &mut Gpu, game: &Game, u: f32) {
        let s = match &game.survival {
            Some(s) => s,
            None => return,
        };
        let w = gpu.width();
        let h = gpu.height();
        if self.flash > 0.0 {
            gpu.hud_panel(0, 0, w, h, RED, 0.3 * self.flash / FLASH);
        }
        // the state at the top left, on as many lines as the width asks for
        let x = (24.0 * u) as i32;
        let scale = size(14.0 * u);
        let lines = s.report_lines(((w - 2 * x) / (6 * scale)).max(1) as usize);
        for i in 0..lines.len() {
            gpu.hud_label(x, (20.0 * u) as i32 + 11 * scale * (i as i32), scale, WHITE, 1.0, &lines[i]);
        }
        if s.dead {
            banner(gpu, 0.5 * (h as f32) - 20.0 * u, 44.0 * u, RED, "YOU DIED");
            banner(gpu, 0.5 * (h as f32) + 40.0 * u, 18.0 * u, Color::rgb(255, 255, 255), "Enter to start again");
        } else if let Some(p) = s.use_prompt() {
            prompt(gpu, h - (100.0 * u) as i32, u, "E", &p);
        }
    }
}
