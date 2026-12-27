// stagedraw - what a scene (worldlib's stage.rs, docs/design/scenes.md) has that the game does not draw anyway: the cars of its convoy, and who sits in its
// vehicles. Its aircraft are drawn with all others (Game::plane_views), its people as NPCs. Without a scene nothing happens here.

use fang::camera::Camera;
use fang::math::Vec3;
use fangvk::gpu::Gpu;
use worldlib::character::Character;
use worldlib::game::Game;
use worldlib::npcshow;

use crate::figures::Figures;
use crate::onlinefleet::{figure_in, FleetView};

pub struct StageDraw {
    fleet: FleetView,
    figures: Vec<(u32, Character)>, // by Npc::id
}

impl StageDraw {
    pub fn new() -> StageDraw {
        StageDraw { fleet: FleetView::new(), figures: Vec::new() }
    }

    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, camera: &Camera, lamps_on: f32, dt: f32, figures: &mut Figures, posed: &mut Vec<Vec3>) {
        let stage = match &game.stage {
            Some(s) => s,
            None => return,
        };
        self.fleet.draw(gpu, game, camera, lamps_on, posed);
        let crew = stage.crew();
        self.figures.retain(|f| crew.iter().any(|c| c.0.id == f.0));
        for (n, id, seat) in crew.iter() {
            let (seated, _) = match figure_in(game, *id, *seat) {
                Some(s) => s,
                None => continue,
            };
            let at = match self.figures.iter().position(|f| f.0 == n.id) {
                Some(k) => k,
                None => {
                    let mut ch = Character::new();
                    ch.outfit = npcshow::dress(n);
                    ch.chosen = ch.outfit;
                    ch.set_rich(gpu.look_on());
                    self.figures.push((n.id, ch));
                    self.figures.len() - 1
                }
            };
            let ch = &mut self.figures[at].1;
            ch.sit(seated, dt);
            let model = ch.pose(game.ox, game.oy);
            figures.player(gpu, ch, &model, posed);
        }
    }
}
