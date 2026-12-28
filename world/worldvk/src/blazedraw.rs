// blazedraw - fire that goes from thing to thing, on the screen: what worldlib's blazeshow.rs lays out as soft balls of smoke and tongues of flame
// (dustdraw.rs draws them with the dust, sorted as one), the light it gives, its sparks, and the murk before the eye of who stands in a house's smoke.
// In the plain look there are only little squares of flame, as for burning petrol. Ours, not ZombieGame's.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::{sin, Vec3};
use fangvk::gpu::{Gpu, DAY_HEAD, DAY_LAMPS};
use fangvk::mesh::Puff;
use worldlib::blazeshow::Show;
use worldlib::game::Game;

use crate::daylight::{point, streak};

const LAMPS: usize = 14;         // of the fire's lights, the nearest
const LAMPS_FAR: f32 = 260.0;    // renderer units: and none beyond this (780 m)
const PLAIN_FLAMES: usize = 140; // of the flames, as squares without the richer look

fn place(game: &Game, p: [f64; 3]) -> Vec3 {
    Vec3::new(((p[0] - game.ox) * 0.01) as f32, (p[2] * 0.01) as f32, ((p[1] - game.oy) * 0.01) as f32)
}

pub struct Blaze {
    show: Show,
}

impl Blaze {
    pub fn new() -> Blaze {
        Blaze { show: Show::new() }
    }

    // What is to be seen of this picture's fire, from where the camera is.
    pub fn frame(&mut self, game: &Game, eye: Vec3) {
        self.show.frame(game, [game.ox + eye.x as f64 * 100.0, game.oy + eye.z as f64 * 100.0, eye.y as f64 * 100.0]);
    }

    // `night`: 0 to 1; the lower smoke over a fire carries warm firelight under-glow both day and night, stronger at night.
    pub fn puffs(&self, game: &Game, night: f32, out: &mut Vec<Puff>) {
        for s in self.show.smoke.iter() {
            let ember = s.warm * (0.38 + 0.52 * night);
            let col = Color::rgb(s.col[0], s.col[1], s.col[2]);
            out.push(Puff::hot_smoke(place(game, s.at), (s.wide * 0.01) as f32, col, s.thick, s.seed, s.turn, (s.floor * 0.01) as f32, ember));
        }
        let (wx, wz) = (self.show.wind[0] * 0.75, self.show.wind[1] * 0.75);
        for f in self.show.flames.iter() {
            let (lx, lz) = if f.from == worldlib::blazeshow::WITHIN { (0.0, 0.0) } else { (wx, wz) };
            out.push(Puff::flame_wind(place(game, f.at), (f.half * 0.01) as f32, (f.high * 0.01) as f32, f.much, f.seed, lx, lz));
        }
    }

    // The fire's lights into the light's block from lamp `n` on (night_scene.glsl: 6 and its strength), the nearest first; returns the next free one.
    // Each fades towards the distance of the first that is left out, so that none comes or goes with a jump. `night`: 0 to 1; by day one sees little
    // of a fire's light on what the sun is on. `calm`: it hardly flickers.
    pub fn lamps(&self, game: &Game, eye: Vec3, block: &mut [f32], n: usize, night: f32, calm: bool) -> usize {
        if self.show.lamps.is_empty() {
            return n;
        }
        let mut near: Vec<(u32, usize)> = Vec::new();
        for (k, l) in self.show.lamps.iter().enumerate() {
            let far = (place(game, l.at) - eye).length_sq().sqrt();
            if far < LAMPS_FAR {
                near.push(((far * 64.0) as u32, k));
            }
        }
        near.sort_by_key(|l| l.0);
        let cut = if near.len() > LAMPS { (near[LAMPS].0 as f32 / 64.0).min(LAMPS_FAR) } else { LAMPS_FAR };
        let t = game.survival.as_ref().map_or(0.0, |s| s.seconds) % 3600.0;
        let flicker = if calm { 0.3 } else { 1.0 };
        let mut n = n;
        for &(d, k) in near.iter().take(LAMPS) {
            let l = self.show.lamps[k];
            let fade = ((cut - d as f32 / 64.0) / (0.3 * cut).max(0.1)).max(0.0).min(1.0);
            let w = l.much * (0.015 + 0.535 * night) * fade * (0.9 + flicker * (0.11 * sin(t as f32 * 6.3 + l.phase) + 0.07 * sin(t as f32 * 15.1 + l.phase * 2.0)));
            if w <= 0.0 || n >= DAY_LAMPS {
                continue;
            }
            let at = place(game, l.at);
            let o = (DAY_HEAD + n) * 4;
            block[o] = at.x;
            block[o + 1] = at.y;
            block[o + 2] = at.z;
            block[o + 3] = 6.0 + w;
            n += 1;
        }
        n
    }

    // The sparks as points that shine (or tapered directional streaks when moving); without the richer look (`soft` false) the flames too.
    pub fn points(&self, game: &Game, eye: Vec3, soft: bool, out: &mut Batch) {
        let dot = |out: &mut Batch, at: Vec3, half: f32, col: Color| {
            let to = at - eye;
            let far = to.length_sq().sqrt();
            if far > 0.2 && far < 150.0 {
                // (never much thinner than a pixel, or it comes and goes)
                point(out, at, to * (1.0 / far), half.max(far * 0.0007), col);
            }
        };
        for s in self.show.sparks.iter() {
            let h = s.heat;
            let col = Color::rgb((190.0 + 65.0 * h) as u8, (52.0 + 170.0 * h * h) as u8, (10.0 + 120.0 * h * h * h) as u8);
            let at = place(game, s.at);
            let speed2 = s.vel[0] * s.vel[0] + s.vel[1] * s.vel[1] + s.vel[2] * s.vel[2];
            if speed2 > 1.0 {
                let to = at - eye;
                let far = to.length_sq().sqrt();
                if far > 0.2 && far < 150.0 {
                    let v = Vec3::new(s.vel[0] * 0.01, s.vel[2] * 0.01, s.vel[1] * 0.01);
                    let mut dt_vec = v * 0.032;
                    let len = dt_vec.length_sq().sqrt();
                    if len > 0.28 {
                        dt_vec = dt_vec * (0.28 / len);
                    } else if len < 0.03 && len > 1.0e-5 {
                        dt_vec = dt_vec * (0.03 / len);
                    }
                    streak(out, at, at - dt_vec, eye, ((s.half * 0.01) as f32).max(far * 0.0007), col);
                }
            } else {
                dot(out, at, (s.half * 0.01) as f32, col);
            }
        }
        if soft {
            return;
        }
        let t = game.survival.as_ref().map_or(0.0, |s| s.seconds) as f32;
        let every = self.show.flames.len() / PLAIN_FLAMES + 1;
        for (k, f) in self.show.flames.iter().enumerate().filter(|f| f.0 % every == 0) {
            let at = place(game, f.at);
            let (high, half) = ((f.high * 0.01) as f32, (f.half * 0.01) as f32);
            // (small ones, as burning petrol's: a few in the width of a tongue)
            for i in 0..6 {
                let part = (t * (1.5 + 0.13 * ((k % 5) as f32)) + k as f32 * 0.37 + i as f32 / 6.0) % 1.0;
                let side = 0.7 * half * sin(i as f32 * 2.39996 + k as f32);
                dot(out, at + Vec3::new(side + 0.2 * half * sin(t * 7.0 + k as f32), part * high, 0.7 * half * sin(i as f32 * 4.1 + k as f32 * 2.3)), (half * 0.45).min(0.16) * (1.0 - part * 0.8), Color::rgb(255, (112.0 - 70.0 * part) as u8, (34.0 - 14.0 * part) as u8));
            }
        }
    }

    // In a house's smoke, with the eye: a murk over the whole picture.
    pub fn veil(&self, gpu: &mut Gpu) {
        let thick = self.show.veil;
        if thick <= 0.02 || !gpu.look_on() {
            return;
        }
        let (w, h) = (gpu.width() as f32, gpu.height() as f32);
        // thicker above than below: one still sees the floor
        let top = [52, 47, 42, (232.0 * thick) as u8];
        let bottom = [44, 39, 35, (150.0 * thick) as u8];
        gpu.hud_triangle([[0.0, 0.0], [w, 0.0], [w, h]], [top, top, bottom]);
        gpu.hud_triangle([[0.0, 0.0], [w, h], [0.0, h]], [top, bottom, bottom]);
    }
}
