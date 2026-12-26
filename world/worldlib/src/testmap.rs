// testmap - the Test Map (docs/design/modes.md): a small island with one of everything, to try things without looking for them. The world is the
// game's own, on the smallest island it makes: a town, an airfield with both aircraft, a port. Nobody lives there and nobody is sent. On the
// airfield's apron stand every car and every bicycle, and before them lies every item, a whole stack of each; at the nearest shore lie the boats. All of
// it is laid out again for the life after a death.
//
// What there is comes from the tables of the game (item::COUNT, bikemodel::KINDS, carbody's looks), so a new item lies here by itself.
// Where: in the frame (a, b) of the airfield's compound (worldgen's airbase.rs), on the half of the apron where the helicopter does not stand.

use fang::math::atan2;
use survival::bag::Stack;
use survival::item::{self, ItemId, Kind};
use survival::mode::Mode;
use worldgen::airbase;
use worldgen::airfield::Airfield;

use crate::bikemodel;
use crate::carbody::{BODY_AMBULANCE, BODY_ESTATE, BODY_HATCH, BODY_PICKUP, BODY_POLICE, BODY_SEDAN, BODY_SPORTS, BODY_SUV, BODY_TRUCK, BODY_VAN};
use crate::cardrive::{self, CarState};
use crate::carmodel::{AMBULANCE, PAINTS, PICKUP, POLICE, SEDAN, SPORTS, SUV, TRUCK};
use crate::flight::{spot, Flight};
use crate::game::Game;
use crate::obstacle::Obstacle;

pub const KM: f64 = 1.5; // the island's radius

// Every car: how it drives and what it looks like.
pub const CARS: [(u8, u8); 10] = [
    (SEDAN, BODY_SEDAN),
    (SEDAN, BODY_HATCH),
    (SEDAN, BODY_ESTATE),
    (PICKUP, BODY_PICKUP),
    (PICKUP, BODY_VAN),
    (POLICE, BODY_POLICE),
    (SPORTS, BODY_SPORTS),
    (SUV, BODY_SUV),
    (TRUCK, BODY_TRUCK),
    (AMBULANCE, BODY_AMBULANCE),
];

// In (a, b), a counted away from the helicopter.
const FIRST: f64 = 480.0; // clear of the An-2's wing
const START: (f64, f64) = (1355.0, 60.0); // where the player begins, all of it ahead
const CARS_B: f64 = 900.0;
const CAR_GAP: f64 = 200.0;
const BIKES_B: f64 = 1090.0;
const BIKE_GAP: f64 = 110.0;
const NEAREST_ROW: f64 = 230.0;
const ROW_GAP: f64 = 95.0; // a lane to walk in between two rows
const ITEM_GAP: f64 = 80.0;

// The rows of items, the nearest first.
pub const ROWS: usize = 5;

pub fn row_of(id: ItemId) -> usize {
    match item::def(id).kind {
        Kind::Weapon => 0,
        Kind::Ammo | Kind::Part => 1,
        Kind::Gear => 2,
        Kind::Heal | Kind::Material => 3,
        Kind::Food | Kind::Drink => 4,
    }
}

// The yard of the test map.
#[derive(Clone, Copy)]
pub struct Yard {
    pub field: Airfield,
    pub x: f64, // where a life begins
    pub y: f64,
    pub yaw: f32,
    way: f64, // +1 or -1: which way of the apron's middle the free half is
}

impl Yard {
    fn new(field: Airfield) -> Yard {
        let heli = spot(&field, true);
        let way = if airbase::ab(&field, heli.0, heli.1).0 > 0.0 { -1.0 } else { 1.0 };
        let (x, y) = airbase::at(&field, way * START.0, START.1);
        let d = airbase::dir_b(&field);
        Yard { field: field, x: x, y: y, yaw: atan2(-(d.0 as f32), -(d.1 as f32)), way: way }
    }

    fn at(&self, a: f64, b: f64) -> (f64, f64) {
        airbase::at(&self.field, self.way * a, b)
    }
}

// The rules on it: those of `mode`, but that nobody and nothing is sent.
pub fn quiet(mode: Mode) -> Mode {
    let mut m = mode;
    m.hunts = false;
    m.crates = false;
    m.beacon = false;
    m
}

impl Game {
    // The test map, once its island, roads and sea are there: the figure goes to the airfield. Call it right before enable_survival, and lay_test_map
    // when the cars and bicycles are enabled too. False: the world has no airfield.
    pub fn begin_test_map(&mut self) -> bool {
        let field = match self.world.airfield_near(0.0, 0.0) {
            Some(f) => f,
            None => return false,
        };
        let yard = Yard::new(field);
        self.yard = Some(yard);
        self.mode = quiet(self.mode);
        self.teleport(yard.x, yard.y, yard.yaw)
    }

    // Everything new in its place. The answer: what there was no room for (0: all is there).
    pub fn lay_test_map(&mut self) -> usize {
        let yard = match self.yard {
            Some(y) => y,
            None => return 0,
        };
        self.world.stream((yard.x / 1000.0).floor() as i32, (yard.y / 1000.0).floor() as i32, 3, 0);
        if let Some(f) = self.flight.as_mut() {
            f.park_fresh(&self.world, &yard.field);
        }
        self.lay_cars(&yard) + self.lay_bikes(&yard) + self.lay_items(&yard) + self.lay_boats(&yard)
    }

    fn lay_cars(&mut self, yard: &Yard) -> usize {
        let d = airbase::dir_b(&yard.field);
        let angle = atan2(-(d.1 as f32), -(d.0 as f32)) as f64; // their noses to the runway
        let mut missing = 0;
        let mut near: Vec<Obstacle> = Vec::new();
        for i in 0..CARS.len() {
            let (x, y) = yard.at(FIRST + CAR_GAP * (i as f64), CARS_B);
            let flight: Option<&Flight> = self.flight.as_ref();
            match self.cars.as_mut() {
                Some(c) if !cardrive::blocked(&CarState::at(x, y, angle), &self.world, flight, &mut near) => {
                    c.put_driven_look(&self.world, x, y, angle, CARS[i].0, CARS[i].1, (i % PAINTS) as u8);
                    c.abandon(&mut self.world);
                }
                _ => missing += 1,
            }
        }
        missing
    }

    fn lay_bikes(&mut self, yard: &Yard) -> usize {
        let d = airbase::dir_b(&yard.field);
        let angle = atan2(-(d.1 as f32), -(d.0 as f32)) as f64;
        let mut missing = 0;
        for k in 0..bikemodel::KINDS {
            let (x, y) = yard.at(FIRST + BIKE_GAP * (k as f64), BIKES_B);
            let free = self.can_stand(x, y);
            match self.bikes.as_mut() {
                Some(b) if free => b.leave_at(&mut self.world, x, y, angle, false, k as u8, (k % bikemodel::PAINTS) as u8),
                _ => missing += 1,
            }
        }
        missing
    }

    fn lay_items(&mut self, yard: &Yard) -> usize {
        let mut long = [0usize; ROWS];
        for id in 0..item::COUNT {
            long[row_of(id as ItemId)] += 1;
        }
        let mut next = [0usize; ROWS];
        let mut missing = 0;
        for id in 0..item::COUNT {
            let row = row_of(id as ItemId);
            // each row about the line on which the player begins
            let a = START.0 + ITEM_GAP * ((next[row] as f64) - ((long[row] - 1) as f64) * 0.5);
            next[row] += 1;
            let (x, y) = yard.at(a, NEAREST_ROW + ROW_GAP * (row as f64));
            if !self.can_stand(x, y) {
                missing += 1;
                continue;
            }
            let z = self.world.footing(x, y);
            if let Some(s) = self.survival.as_mut() {
                // (beside something built the last life's still lies there)
                let there = s.loot.ground.iter().any(|g| g.stack.item == id as ItemId && (g.x - x).abs() < 1.0 && (g.y - y).abs() < 1.0);
                if !there {
                    let _ = s.loot.lay(x, y, z, Stack { item: id as ItemId, count: item::def(id as ItemId).stack }, Vec::new());
                }
            }
        }
        missing
    }

    fn lay_boats(&mut self, yard: &Yard) -> usize {
        self.tell_boats();
        match self.boats.as_mut() {
            Some(b) => b.lay_fleet(&mut self.world, yard.x, yard.y),
            None => crate::boatmodel::KINDS,
        }
    }
}
