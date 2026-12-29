// seatdraw - one's own figure in the car one drives and the aircraft one flies, seen through the glass from the camera behind. It is a figure of
// the renderer's own, in the clothes of Game::ch: that one is on foot, and nothing of the game knows of this. (In a boat and on a bicycle
// Game::ch itself sits, main.rs.) Only in the richer look: without it the panes are opaque.

use fang::math::Vec3;
use fangvk::gpu::Gpu;
use worldlib::boats::{Grasp, Seated};
use worldlib::character::Character;
use worldlib::flightshown;
use worldlib::game::Game;

use crate::figures::Figures;
use crate::onlinefleet::{figure_in, seat_in_car};

const SLUMPED: f32 = 0.6; // radians: how far a dead driver leans forward

pub struct SeatDraw {
    ch: Option<Character>, // made the first time one gets in
}

impl SeatDraw {
    pub fn new() -> SeatDraw {
        SeatDraw { ch: None }
    }

    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, dt: f32, figures: &mut Figures, posed: &mut Vec<Vec3>) {
        let (mut seated, at) = match own_seat(game) {
            Some(s) if gpu.look_on() => s,
            _ => return,
        };
        if game.survival.as_ref().map_or(false, |s| s.dead) {
            seated.lean = SLUMPED;
            seated.hold = Grasp::Lap;
        }
        let ch = self.ch.get_or_insert_with(|| {
            let mut ch = Character::new();
            ch.outfit = game.ch.outfit;
            ch.set_rich(true);
            ch
        });
        if ch.outfit != game.ch.outfit {
            ch.set_outfit(game.ch.outfit);
        }
        ch.sit(seated, dt);
        (ch.x, ch.y, ch.z) = (at[0], at[1], at[2]);
        let model = ch.pose(game.ox, game.oy);
        figures.player(gpu, ch, &model, posed);
    }
}

// Where one sits, and where the vehicle is.
fn own_seat(game: &Game) -> Option<(Seated, [f64; 3])> {
    if game.stage.as_ref().map_or(false, |s| !s.played()) || (game.aboard() && game.flight.as_ref().map_or(false, |f| f.from_within())) {
        return None;
    }
    if !game.driving() && !game.aboard() {
        return None;
    }
    if let Some(led) = &game.led {
        return led.convoy.mine.and_then(|m| figure_in(game, m.id, m.place));
    }
    if game.aboard() {
        return flightshown::figure_at_stick(game);
    }
    let d = game.cars.as_ref().and_then(|c| c.driven.as_ref())?;
    let at = [d.state.x, d.state.y, d.z];
    seat_in_car(at, d.state.angle, d.pitch, d.roll, d.look, 0).map(|s| (s, at))
}
