// obstacle - what a chunk keeps for collision: the building footprints (oriented rectangles with a wall height and a roof profile),
// tree trunks and crowns, rocks, the airfield's hangar, control tower and windsock pole. They are made by the same functions that make the meshes
// (town.rs, scatter.rs, airfield.rs), from the same numbers, so the two cannot disagree. The functions here are plain geometry: a
// circle pushed out of an obstacle (walking), and a sphere tested against it (a sweep, for the aeroplane).
//
// Coordinates are world game units (not chunk-local). Boxes: centre (x, y), unit axis u = (ux, uy) and v = (-uy, ux), half extents hu
// and hv; circles: centre and radius hu.

pub const KIND_BOX: u8 = 0; // a building
pub const KIND_TRUNK: u8 = 1; // a tree: the trunk (and the crown above it)
pub const KIND_ROCK: u8 = 2;
pub const KIND_POLE: u8 = 3; // the windsock pole
pub const KIND_CAR: u8 = 4; // a car that stands (cars.rs puts them into the chunk they are in): a box like a building, flat on top
pub const KIND_FENCE: u8 = 5; // a fence, hedge, shed or bench of the towns (townprops.rs): a low box, no roof (not a building)
pub const KIND_BOAT: u8 = 6; // a boat that lies about (boats.rs): a low box, flat on top
pub const KIND_STAND: u8 = 7; // a post, pump or price board of a petrol station (premises.rs): a box that stops shots too, not a building
pub const KIND_BLOCK: u8 = 8; // what the player has built (blocks.rs), for cars, boats, aircraft and the fallen; walkers and sight ask the blocks themselves

pub const KIND_BIKE: u8 = 9; // a bicycle that stands or lies (bikes.rs puts them in as cars.rs does): a low, narrow box

pub const KIND_PLANE: u8 = 10; // the fuselage of an aircraft that stands in a world for several (fleetair.rs): three circles
pub const KIND_CAMP: u8 = 11; // a crate, a barrel or a workbench that was crafted (survive_camp.rs): a low box

pub const KIND_LOG: u8 = 12; // a length of a felled tree that lies (logwalk.rs), for vehicles and the falling; walkers and sight ask the logs themselves

pub const WIRE: f64 = 2.0;
pub const SIGN: f64 = 3.0;
pub const TABLE: f64 = 4.0;

pub const RIDGE_NONE: u8 = 0; // a flat roof: a slab `rise` above the walls
pub const RIDGE_U: u8 = 1; // the ridge runs along u: the roof falls away with |v|
pub const RIDGE_V: u8 = 2; // the ridge runs along v: the roof falls away with |u|

#[derive(Clone, Copy)]
pub struct Obstacle {
    pub kind: u8,
    pub ridge: u8,
    pub x: f64,
    pub y: f64,
    pub ux: f64,
    pub uy: f64,
    pub hu: f64,
    pub hv: f64,
    pub z0: f64,  // bottom (the floor of a house, the ground at a tree)
    pub top: f64, // top of the walls (a box), of the trunk or of the rock
    pub rise: f64, // a box's roof above `top`: the height of the ridge (or of the slab)
    pub crown_r: f64, // a tree's crown: a cylinder of this radius from crown_z0 up to the tree's top (`crown_top`)
    pub crown_z0: f64,
    pub crown_top: f64,
    // A house's box says which house it is: the lot's origin and the chunk that draws it, so that a walker can tell whether that house is
    // open (world.rs, `opened`). Not a house: `house` is false.
    pub rooftop: bool,
    pub house: bool,
    pub civic: u8,
    pub lot_x: f64,
    pub lot_y: f64,
    pub door_side: i8, // HouseSpec's: who makes a spec from the box has the door where the house has it
    pub own_cx: i32,
    pub own_cy: i32,
    // A tree an edit file placed: 1 + its variant (worldgen::edits::TREE_*) and its size, for who makes its shape again
    // (groundcover.rs). `grown` is 0 for everything else.
    pub grown: u8,
    pub size: f64, // (WIRE: a length of an airfield's fence; SIGN: a sign, or one of its posts; TABLE: a garden table with its chairs)
    pub prop: bool, // one of the towns' things (townprops.rs): an edit takes it away, so a car may knock it down
}

impl Obstacle {
    pub fn new(kind: u8) -> Obstacle {
        Obstacle { kind: kind, ridge: RIDGE_NONE, x: 0.0, y: 0.0, ux: 1.0, uy: 0.0, hu: 0.0, hv: 0.0, z0: 0.0, top: 0.0, rise: 0.0, crown_r: 0.0, crown_z0: 0.0, crown_top: 0.0, rooftop: false, house: false, civic: 0, lot_x: 0.0, lot_y: 0.0, door_side: 0, own_cx: 0, own_cy: 0, grown: 0, size: 1.0, prop: false }
    }

    pub fn circle(kind: u8, x: f64, y: f64, r: f64, z0: f64, top: f64) -> Obstacle {
        let mut o = Obstacle::new(kind);
        o.x = x;
        o.y = y;
        o.hu = r;
        o.hv = r;
        o.z0 = z0;
        o.top = top;
        o
    }

    // Is the footprint a rectangle (else a circle)?
    pub fn is_box(&self) -> bool {
        self.kind == KIND_BOX || self.kind == KIND_CAR || self.kind == KIND_FENCE || self.kind == KIND_BOAT || self.kind == KIND_STAND || self.kind == KIND_BLOCK || self.kind == KIND_BIKE || self.kind == KIND_LOG || self.kind == KIND_CAMP
    }

    // The farthest the obstacle reaches from its centre in plan (a crown counts).
    pub fn reach(&self) -> f64 {
        if self.is_box() {
            (self.hu * self.hu + self.hv * self.hv).sqrt()
        } else {
            self.hu.max(self.crown_r)
        }
    }

    // The part of a box's roof above the walls at a point of its footprint (local coordinates inside the rectangle).
    fn rise_at(&self, lu: f64, lv: f64) -> f64 {
        if self.ridge == RIDGE_U {
            self.rise * (1.0 - lv.abs() / self.hv.max(1.0))
        } else if self.ridge == RIDGE_V {
            self.rise * (1.0 - lu.abs() / self.hu.max(1.0))
        } else {
            self.rise
        }
    }

    // The height of a box's roof at (x, y), or beside the box at the point of its edge that is nearest.
    pub fn roof_at(&self, x: f64, y: f64) -> f64 {
        let dx = x - self.x;
        let dy = y - self.y;
        let lu = (dx * self.ux + dy * self.uy).max(-self.hu).min(self.hu);
        let lv = (-dx * self.uy + dy * self.ux).max(-self.hv).min(self.hv);
        self.top + self.rise_at(lu, lv)
    }

    // Pushes a circle (x, y, r) out of the obstacle's footprint (walls, trunk, rock: the crown is above a walker) if it overlaps it.
    // True if it moved. A centre inside the rectangle is pushed out through the nearest side.
    pub fn push_out(&self, x: &mut f64, y: &mut f64, r: f64) -> bool {
        if self.is_box() {
            let dx = *x - self.x;
            let dy = *y - self.y;
            let lu = dx * self.ux + dy * self.uy;
            let lv = -dx * self.uy + dy * self.ux;
            let cu = lu.max(-self.hu).min(self.hu);
            let cv = lv.max(-self.hv).min(self.hv);
            let eu = lu - cu;
            let ev = lv - cv;
            let d2 = eu * eu + ev * ev;
            let mut pu = 0.0;
            let mut pv = 0.0;
            if d2 > 1.0e-12 {
                if d2 >= r * r {
                    return false;
                }
                let d = d2.sqrt();
                pu = eu / d * (r - d);
                pv = ev / d * (r - d);
            } else {
                // inside: out through the nearest side, and r beyond it
                let du = self.hu - lu.abs();
                let dv = self.hv - lv.abs();
                if du < dv {
                    pu = (if lu >= 0.0 { du } else { -du }) + (if lu >= 0.0 { r } else { -r });
                } else {
                    pv = (if lv >= 0.0 { dv } else { -dv }) + (if lv >= 0.0 { r } else { -r });
                }
            }
            *x += pu * self.ux - pv * self.uy;
            *y += pu * self.uy + pv * self.ux;
            return true;
        }
        let dx = *x - self.x;
        let dy = *y - self.y;
        let need = self.hu + r;
        let d2 = dx * dx + dy * dy;
        if d2 >= need * need {
            return false;
        }
        let d = d2.sqrt();
        if d > 1.0e-6 {
            *x = self.x + dx / d * need;
            *y = self.y + dy / d * need;
        } else {
            *x = self.x + need;
        }
        true
    }

    // Is a walker at height z (the feet) blocked by the obstacle: always, unless it is above everything (a roof top).
    pub fn blocks_at(&self, z: f64) -> bool {
        (!self.rooftop || z >= self.z0) && z < self.top + self.rise + 1.0
    }

    // Does a sphere (x, y, z, r) touch the obstacle's volume? Returns the outward direction (not normalised: the vector from the
    // nearest point of the volume to the centre, or straight up when the centre is inside) if it does.
    pub fn sphere_hit(&self, x: f64, y: f64, z: f64, r: f64) -> Option<[f64; 3]> {
        if self.is_box() {
            let dx = x - self.x;
            let dy = y - self.y;
            let lu = dx * self.ux + dy * self.uy;
            let lv = -dx * self.uy + dy * self.ux;
            let cu = lu.max(-self.hu).min(self.hu);
            let cv = lv.max(-self.hv).min(self.hv);
            let eu = lu - cu;
            let ev = lv - cv;
            let roof = self.top + self.rise_at(cu, cv);
            let ez = if z > roof {
                z - roof
            } else if z < self.z0 {
                z - self.z0
            } else {
                0.0
            };
            if eu * eu + ev * ev + ez * ez >= r * r {
                return None;
            }
            let wx = eu * self.ux - ev * self.uy;
            let wy = eu * self.uy + ev * self.ux;
            if wx == 0.0 && wy == 0.0 && ez == 0.0 {
                return Some([0.0, 0.0, 1.0]);
            }
            return Some([wx, wy, ez]);
        }
        // trunk (or rock, pole): a cylinder
        let hit = cylinder_hit(x, y, z, r, self.x, self.y, self.hu, self.z0, self.top);
        if hit.is_some() {
            return hit;
        }
        if self.crown_r > 0.0 {
            return cylinder_hit(x, y, z, r, self.x, self.y, self.crown_r, self.crown_z0, self.crown_top);
        }
        None
    }
}

fn cylinder_hit(x: f64, y: f64, z: f64, r: f64, cx: f64, cy: f64, cr: f64, z0: f64, z1: f64) -> Option<[f64; 3]> {
    let dx = x - cx;
    let dy = y - cy;
    let d = (dx * dx + dy * dy).sqrt();
    let er = (d - cr).max(0.0);
    let ez = if z > z1 {
        z - z1
    } else if z < z0 {
        z - z0
    } else {
        0.0
    };
    if er * er + ez * ez >= r * r {
        return None;
    }
    if er == 0.0 && ez == 0.0 {
        return Some([0.0, 0.0, 1.0]);
    }
    let k = if d > 1.0e-9 { er / d } else { 0.0 };
    Some([dx * k, dy * k, ez])
}
