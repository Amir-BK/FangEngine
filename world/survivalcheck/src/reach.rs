// F through a wall: a bicycle or a car that stands before a house is taken from beside it, and not from inside the house, however near the wall
// one stands; the way in or out is the door.

use worldlib::bikes::HALF_WIDTH;
use worldlib::carbody::BODY_SEDAN;
use worldlib::carmodel::SEDAN;
use worldlib::character::Boom;
use worldlib::game::Game;

use crate::fortify::{openings, Place};
use crate::harness::{frame, input, survival_mut, Check};

const MOST: usize = 24;

fn calm(g: &mut Game, frames: u32) {
    for _n in 0..frames {
        survival_mut(g).foes.list.clear();
        frame(g, &input(0, 0));
    }
}

fn stand(g: &mut Game, x: f64, y: f64, yaw: f32, z: f64) {
    g.ch.place(x, y, yaw);
    g.ch.z = z;
    g.boom = Boom::new(yaw);
}

// The way from the place inside to the one outside, and how long it is.
fn way(p: &Place) -> (f64, f64, f64) {
    let (dx, dy) = (p.outside.0 - p.inside.0, p.outside.1 - p.inside.1);
    let l = (dx * dx + dy * dy).sqrt();
    (dx / l, dy / l, l)
}

pub fn run(c: &mut Check) {
    let mut g = Game::with_options(6, true, true, false);
    g.enable_cars();
    g.enable_survival();
    g.enable_bikes();
    survival_mut(&mut g).director.on = false;
    calm(&mut g, 60);
    let windows = openings(&g, false, MOST);

    let (mut near, mut through, mut beside) = (0, 0, 0);
    for p in windows.iter() {
        let (ux, uy, l) = way(p);
        let (bx, by) = (p.outside.0 - ux * 12.0, p.outside.1 - uy * 12.0);
        let (x, y) = (p.inside.0 + ux * 12.0, p.inside.1 + uy * 12.0);
        let angle = fang::math::atan2(ux as f32, -uy as f32) as f64; // along the wall
        if let Some(b) = g.bikes.as_mut() {
            b.leave_at(&mut g.world, bx, by, angle, false, 0, 0);
        }
        near += (l - 24.0 - HALF_WIDTH < 40.0) as usize;
        stand(&mut g, x, y, p.inside.2, p.z);
        through += g.bike_in_reach().is_some() as usize;
        let z = g.world.footing(p.outside.0 + ux * 14.0, p.outside.1 + uy * 14.0);
        stand(&mut g, p.outside.0 + ux * 14.0, p.outside.1 + uy * 14.0, p.outside.2, z);
        beside += g.bike_in_reach().is_some() as usize;
    }
    println!("reach: {} windows, a bicycle under each: {} near enough by the distance, {} taken from inside, {} from outside", windows.len(), near, through, beside);
    c.line(windows.len() >= 10 && near == windows.len() && through == 0, "nobody takes a bicycle through the wall of a house");
    c.line(beside == windows.len(), "from beside it F takes it as before");

    let (mut tried, mut through, mut beside) = (0, 0, 0);
    for p in windows.iter().step_by(6) {
        let (ux, uy, _l) = way(p);
        let (cx, cy) = (p.outside.0 + ux * 24.0, p.outside.1 + uy * 24.0);
        let angle = fang::math::atan2(ux as f32, -uy as f32) as f64;
        if let Some(cars) = g.cars.as_mut() {
            cars.put_driven_look(&g.world, cx, cy, angle, SEDAN, BODY_SEDAN, 0);
            cars.abandon(&mut g.world);
        }
        // (no bicycle in the way of the answer: only the car is asked for)
        let at = [p.inside.0 + ux * 12.0, p.inside.1 + uy * 12.0, p.z];
        let out = [p.outside.0 + ux * 90.0, p.outside.1 + uy * 90.0];
        let z = g.world.footing(out[0], out[1]);
        if let Some(cars) = g.cars.as_ref() {
            tried += 1;
            through += cars.in_reach(&g.world, at).is_some() as usize;
            beside += cars.in_reach(&g.world, [out[0], out[1], z]).is_some() as usize;
        }
    }
    println!("reach: a car before {} of them: {} taken from inside, {} from outside", tried, through, beside);
    c.line(tried >= 2 && through == 0, "nor a car");
    c.line(beside == tried, "and that is taken from beside it too");
}
