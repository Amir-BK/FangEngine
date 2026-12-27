// stagedraw - what a scene (worldlib's stage.rs, docs/design/scenes.md) has that the game does not draw anyway: the cars of its convoy, and who sits in its
// vehicles. Its aircraft are drawn with all others (Game::plane_views), its people as NPCs. Without a scene nothing happens here.

use fang::batch::Batch;
use fang::camera::Camera;
use fang::color::Color;
use fang::math::Vec3;
use fangvk::gpu::Gpu;
use fangvk::mesh::{push_batch, Vertex};
use worldlib::boatshown::{self, Aboard};
use worldlib::character::Character;
use worldlib::fleet::{BIKE, BOAT};
use worldlib::flightshown;
use worldlib::game::Game;
use worldlib::letters;
use worldlib::npcshow;
use worldlib::settle;
use worldlib::stage::M;
use worldlib::survive_npcs::Npc;

use crate::figures::Figures;
use crate::onlinefleet::{figure_in, FleetView};

pub struct StageDraw {
    fleet: FleetView,
    figures: Vec<(u32, Character)>, // by Npc::id
    texts: Vec<Vec<Batch>>, // the letters of the scene's texts, one by one
    verts: Vec<Vertex>,
}

impl StageDraw {
    pub fn new() -> StageDraw {
        StageDraw { fleet: FleetView::new(), figures: Vec::new(), texts: Vec::new(), verts: Vec::new() }
    }

    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, camera: &Camera, lamps_on: f32, dt: f32, figures: &mut Figures, posed: &mut Vec<Vec3>) {
        let stage = match &game.stage {
            Some(s) => s,
            None => return,
        };
        self.letters(gpu, game);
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

    fn letters(&mut self, gpu: &mut Gpu, game: &Game) {
        let stage = match &game.stage {
            Some(s) => s,
            None => return,
        };
        for (i, t) in stage.scene.texts.iter().enumerate() {
            let unit = (t.high * M * 0.01) as f32;
            if i >= self.texts.len() {
                let colour = |c: [u8; 3]| Color { r: c[0], g: c[1], b: c[2] };
                let mut made = letters::letters(&t.text, (t.deep / t.high) as f32, colour(t.paint), colour(t.side));
                self.texts.push(made.drain(..).map(|l| l.solid).collect());
            }
            if stage.time < t.from || stage.time >= t.to {
                continue;
            }
            let out = if t.rise > 0.0 && t.drop == 0.0 { ((stage.time - t.from) / t.rise).min(1.0) } else { 1.0 };
            let under = (1.0 - out) * (1.0 - out) * t.high * 1.1 * M;
            self.verts.clear();
            for (solid, track) in self.texts[i].iter_mut().zip(stage.texts[i].iter()) {
                let pose = match track.at(stage.time - t.from) {
                    Some(p) => p,
                    None => continue,
                };
                let a = settle::axes(pose.turn);
                let way = |k: usize| Vec3::new(a[k][0] as f32, a[k][1] as f32, a[k][2] as f32);
                let (r, u, f) = (way(0), way(1), way(2));
                let at = Vec3::new(((pose.at[0] - game.ox) * 0.01) as f32, ((pose.at[1] - under) * 0.01) as f32, ((pose.at[2] - game.oy) * 0.01) as f32);
                let kept = (solid.positions.clone(), solid.normals.clone());
                for p in solid.positions.iter_mut() {
                    *p = at + (r * p.x + u * p.y + f * p.z) * unit;
                }
                for n in solid.normals.iter_mut() {
                    *n = r * n.x + u * n.y + f * n.z;
                }
                push_batch(solid, &mut self.verts);
                solid.positions = kept.0;
                solid.normals = kept.1;
            }
            gpu.draw_dynamic(&self.verts);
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
