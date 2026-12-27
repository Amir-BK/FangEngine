// stagedraw - what a scene (worldlib's stage.rs, docs/design/scenes.md) has that the game does not draw anyway: the cars of its convoy, and who sits in its
// vehicles. Its aircraft are drawn with all others (Game::plane_views), its people as NPCs. Without a scene nothing happens here.

use fang::camera::Camera;
use fang::math::Vec3;
use fangvk::gpu::Gpu;
use worldlib::boatshown::{self, Aboard};
use worldlib::character::Character;
use worldlib::fleet::{BIKE, BOAT};
use worldlib::flightshown;
use worldlib::game::Game;
use worldlib::npcshow;
use worldlib::survive_npcs::Npc;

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
        let jumpers = stage.jumpers();
        self.figures.retain(|f| crew.iter().any(|c| c.0.id == f.0) || jumpers.iter().any(|j| j.0.id == f.0));
        for (n, id, seat) in crew.iter() {
            let rolls = match stage.convoy.rolling.iter().find(|v| v.id == *id) {
                Some(v) => v,
                None => continue,
            };
            let ch = self.figure(gpu, n);
            if rolls.kind == BIKE {
                match game.bikes.as_ref().and_then(|b| b.other_pedals(rolls)) {
                    Some(p) => ch.ride(p, dt),
                    None => continue,
                }
            } else if rolls.kind == BOAT {
                match game.boats.as_ref().and_then(|b| b.find(&game.world, *id, game.seconds)).map(|a| boatshown::aboard(&a, *seat)) {
                    Some(Aboard::Sits(s)) => ch.sit(s, dt),
                    Some(Aboard::Stands(at, yaw)) => {
                        if ch.seated() {
                            ch.place(at[0], at[1], yaw);
                        }
                        (ch.x, ch.y, ch.z) = (at[0], at[1], at[2]);
                        ch.yaw = yaw;
                        ch.animate(dt);
                    }
                    None => continue,
                }
            } else {
                match figure_in(game, *id, *seat) {
                    Some(s) => ch.sit(s.0, dt),
                    None => continue,
                }
            }
            let model = ch.pose(game.ox, game.oy);
            figures.player(gpu, ch, &model, posed);
        }
        for (n, who) in jumpers.iter() {
            if let Some(d) = stage.convoy.falling.iter().find(|f| f.who == *who) {
                let ch = self.figure(gpu, n);
                flightshown::pose_diver(&game.world, ch, d, game.seconds as f32 + *who as f32 * 0.7, dt);
                let model = ch.pose(game.ox, game.oy);
                figures.player(gpu, ch, &model, posed);
            }
        }
    }

    fn figure(&mut self, gpu: &Gpu, n: &Npc) -> &mut Character {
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
        &mut self.figures[at].1
    }
}
