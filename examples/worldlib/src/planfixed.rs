// planfixed - hand-made house plans, in the planner's format (worldgen::houseplan), with its signature: what the world builds from until
// worldgen::houseplanner is joined in (then housewalk.rs imports that instead and this file goes). One storey: living room at the front,
// kitchen, bedroom, bathroom. Two storeys: a hall with a stair and rooms off the landing above. The seed picks variants, mirrored and
// with the stair climbing each of the four ways, so that a mistake of direction in the builder shows.

use worldgen::houseplan::{Floor, HousePlan, Opening, Room, Stair, Wall, OPEN_BACK, OPEN_FRONT, OPEN_INNER, OPEN_WINDOW, ROOM_BATHROOM, ROOM_BEDROOM, ROOM_HALL, ROOM_KITCHEN, ROOM_LIVING};

// The tables below are written for `base` cells across; `cw` is what the house has.
struct Grid {
    cw: i32,
    base: i32,
}

impl Grid {
    fn x(&self, i: i32) -> f64 {
        ((i * self.cw) / self.base) as f64
    }

    fn room(&self, kind: u8, i0: i32, j0: i32, i1: i32, j1: i32) -> Room {
        let mut rects: Vec<[f64; 4]> = Vec::new();
        rects.push([self.x(i0), j0 as f64, self.x(i1), j1 as f64]);
        Room { kind: kind, rects: rects }
    }

    fn also(&self, r: &mut Room, i0: i32, j0: i32, i1: i32, j1: i32) {
        r.rects.push([self.x(i0), j0 as f64, self.x(i1), j1 as f64]);
    }

    // a wall along a row line, and one along a column line
    fn row(&self, at: i32, from: i32, to: i32, outer: bool) -> Wall {
        Wall { along_i: true, outer: outer, at: at as f64, from: self.x(from), to: self.x(to) }
    }

    fn col(&self, at: i32, from: i32, to: i32, outer: bool) -> Wall {
        Wall { along_i: false, outer: outer, at: self.x(at), from: from as f64, to: to as f64 }
    }

    fn on_row(&self, kind: u8, at: i32, from: i32, to: i32, a: i32, b: i32) -> Opening {
        Opening { kind: kind, along_i: true, at: at as f64, from: self.x(from), to: self.x(to), a: a, b: b }
    }

    fn on_col(&self, kind: u8, at: i32, from: i32, to: i32, a: i32, b: i32) -> Opening {
        Opening { kind: kind, along_i: false, at: self.x(at), from: from as f64, to: to as f64, a: a, b: b }
    }

    fn outer_walls(&self, walls: &mut Vec<Wall>) {
        walls.push(self.row(0, 0, self.base, true));
        walls.push(self.row(24, 0, self.base, true));
        walls.push(self.col(0, 0, 24, true));
        walls.push(self.col(self.base, 0, 24, true));
    }
}

fn bungalow(g: &Grid, seed: u32) -> Floor {
    let bent = seed % 2 == 1; // the living room in two rectangles, round the kitchen
    let back_door = (seed / 2) % 2 == 1;
    let mut rooms: Vec<Room> = Vec::new();
    let mut walls: Vec<Wall> = Vec::new();
    let mut openings: Vec<Opening> = Vec::new();
    g.outer_walls(&mut walls);
    let mut living = g.room(ROOM_LIVING, 0, 12, 14, 24);
    if bent {
        g.also(&mut living, 14, 12, 24, 14);
    }
    rooms.push(living);
    rooms.push(g.room(ROOM_KITCHEN, 14, if bent { 14 } else { 12 }, 24, 24));
    rooms.push(g.room(ROOM_BEDROOM, 0, 0, 14, 12));
    rooms.push(g.room(ROOM_BATHROOM, 14, 0, 24, 12));
    walls.push(g.row(12, 0, 24, false));
    walls.push(g.col(14, 0, 12, false));
    openings.push(g.on_row(OPEN_FRONT, 24, 5, 8, -1, 0));
    openings.push(g.on_row(OPEN_INNER, 12, 6, 8, 0, 2));
    if bent {
        walls.push(g.col(14, 14, 24, false));
        walls.push(g.row(14, 14, 24, false));
        openings.push(g.on_row(OPEN_INNER, 14, 16, 19, 0, 1));
        openings.push(g.on_row(OPEN_INNER, 12, 17, 19, 0, 3));
    } else {
        walls.push(g.col(14, 12, 24, false));
        openings.push(g.on_col(OPEN_INNER, 14, 17, 19, 0, 1));
        openings.push(g.on_col(OPEN_INNER, 14, 5, 7, 2, 3));
    }
    if back_door {
        openings.push(g.on_col(OPEN_BACK, 24, 17, 20, 1, -1));
    }
    openings.push(g.on_row(OPEN_WINDOW, 24, 9, 13, -1, 0));
    openings.push(g.on_row(OPEN_WINDOW, 24, 17, 21, -1, 1));
    openings.push(g.on_row(OPEN_WINDOW, 0, 4, 8, -1, 2));
    openings.push(g.on_row(OPEN_WINDOW, 0, 17, 20, -1, 3));
    openings.push(g.on_col(OPEN_WINDOW, 0, 4, 8, 2, -1));
    openings.push(g.on_col(OPEN_WINDOW, 0, 16, 20, 0, -1));
    openings.push(g.on_col(OPEN_WINDOW, 24, 4, 7, 3, -1));
    Floor { rooms: rooms, walls: walls, openings: openings, stairs: Vec::new() }
}

// The hall runs from front to back in the middle, with the stair along it (climbing towards the back or the front).
fn upright_house(g: &Grid, up: u8, back_door: bool, floors: &mut Vec<Floor>) {
    let mut rooms: Vec<Room> = Vec::new();
    let mut walls: Vec<Wall> = Vec::new();
    let mut openings: Vec<Opening> = Vec::new();
    g.outer_walls(&mut walls);
    rooms.push(g.room(ROOM_HALL, 14, 0, 22, 24));
    rooms.push(g.room(ROOM_LIVING, 0, 0, 14, 24));
    rooms.push(g.room(ROOM_KITCHEN, 22, 12, 36, 24));
    rooms.push(g.room(ROOM_BATHROOM, 22, 0, 36, 12));
    walls.push(g.col(14, 0, 24, false));
    walls.push(g.col(22, 0, 24, false));
    walls.push(g.row(12, 22, 36, false));
    openings.push(g.on_row(OPEN_FRONT, 24, 18, 21, -1, 0));
    openings.push(g.on_col(OPEN_INNER, 14, 19, 22, 1, 0));
    openings.push(g.on_col(OPEN_INNER, 22, 19, 22, 0, 2));
    openings.push(g.on_col(OPEN_INNER, 22, 2, 5, 0, 3));
    if back_door {
        openings.push(g.on_row(OPEN_BACK, 0, 4, 7, 1, -1));
    }
    openings.push(g.on_row(OPEN_WINDOW, 24, 4, 10, -1, 1));
    openings.push(g.on_row(OPEN_WINDOW, 24, 26, 32, -1, 2));
    openings.push(g.on_row(OPEN_WINDOW, 0, 8, 12, -1, 1));
    openings.push(g.on_row(OPEN_WINDOW, 0, 26, 31, -1, 3));
    openings.push(g.on_col(OPEN_WINDOW, 0, 5, 10, 1, -1));
    openings.push(g.on_col(OPEN_WINDOW, 0, 14, 19, 1, -1));
    openings.push(g.on_col(OPEN_WINDOW, 36, 4, 8, 3, -1));
    openings.push(g.on_col(OPEN_WINDOW, 36, 15, 20, 2, -1));
    let mut stairs: Vec<Stair> = Vec::new();
    stairs.push(Stair { rect: [g.x(14), 6.0, g.x(19), 18.0], up: up });
    floors.push(Floor { rooms: rooms, walls: walls, openings: openings, stairs: stairs });

    let mut rooms: Vec<Room> = Vec::new();
    let mut walls: Vec<Wall> = Vec::new();
    let mut openings: Vec<Opening> = Vec::new();
    g.outer_walls(&mut walls);
    rooms.push(g.room(ROOM_HALL, 14, 0, 22, 24));
    rooms.push(g.room(ROOM_BEDROOM, 0, 0, 14, 12));
    rooms.push(g.room(ROOM_BEDROOM, 0, 12, 14, 24));
    rooms.push(g.room(ROOM_BEDROOM, 22, 0, 36, 12));
    rooms.push(g.room(ROOM_BATHROOM, 22, 12, 36, 24));
    walls.push(g.col(14, 0, 24, false));
    walls.push(g.col(22, 0, 24, false));
    walls.push(g.row(12, 0, 14, false));
    walls.push(g.row(12, 22, 36, false));
    openings.push(g.on_col(OPEN_INNER, 14, 2, 5, 1, 0));
    openings.push(g.on_col(OPEN_INNER, 14, 19, 22, 2, 0));
    openings.push(g.on_col(OPEN_INNER, 22, 2, 5, 0, 3));
    openings.push(g.on_col(OPEN_INNER, 22, 19, 22, 0, 4));
    openings.push(g.on_row(OPEN_WINDOW, 24, 4, 10, -1, 2));
    openings.push(g.on_row(OPEN_WINDOW, 24, 16, 20, -1, 0));
    openings.push(g.on_row(OPEN_WINDOW, 24, 26, 32, -1, 4));
    openings.push(g.on_row(OPEN_WINDOW, 0, 4, 10, -1, 1));
    openings.push(g.on_row(OPEN_WINDOW, 0, 26, 32, -1, 3));
    openings.push(g.on_col(OPEN_WINDOW, 0, 4, 9, 1, -1));
    openings.push(g.on_col(OPEN_WINDOW, 0, 15, 20, 2, -1));
    openings.push(g.on_col(OPEN_WINDOW, 36, 4, 9, 3, -1));
    openings.push(g.on_col(OPEN_WINDOW, 36, 15, 20, 4, -1));
    floors.push(Floor { rooms: rooms, walls: walls, openings: openings, stairs: Vec::new() });
}

// The hall runs from side to side in the middle, with the stair along it (climbing towards +i or -i).
fn crosswise_house(g: &Grid, up: u8, back_door: bool, floors: &mut Vec<Floor>) {
    for storey in 0..2 {
        let ground = storey == 0;
        let mut rooms: Vec<Room> = Vec::new();
        let mut walls: Vec<Wall> = Vec::new();
        let mut openings: Vec<Opening> = Vec::new();
        let mut stairs: Vec<Stair> = Vec::new();
        g.outer_walls(&mut walls);
        rooms.push(g.room(ROOM_HALL, 0, 8, 36, 16));
        rooms.push(g.room(if ground { ROOM_LIVING } else { ROOM_BEDROOM }, 0, 16, 18, 24));
        rooms.push(g.room(if ground { ROOM_KITCHEN } else { ROOM_BEDROOM }, 18, 16, 36, 24));
        rooms.push(g.room(ROOM_BEDROOM, 0, 0, 18, 8));
        rooms.push(g.room(ROOM_BATHROOM, 18, 0, 36, 8));
        walls.push(g.row(8, 0, 36, false));
        walls.push(g.row(16, 0, 36, false));
        walls.push(g.col(18, 0, 8, false));
        walls.push(g.col(18, 16, 24, false));
        openings.push(g.on_row(OPEN_INNER, 16, 4, 7, 1, 0));
        openings.push(g.on_row(OPEN_INNER, 16, 29, 32, 2, 0));
        openings.push(g.on_row(OPEN_INNER, 8, 4, 7, 0, 3));
        openings.push(g.on_row(OPEN_INNER, 8, 29, 32, 0, 4));
        if ground {
            openings.push(g.on_row(OPEN_FRONT, 24, 6, 9, -1, 1));
            openings.push(g.on_col(OPEN_INNER, 18, 19, 22, 1, 2));
            if back_door {
                openings.push(g.on_col(OPEN_BACK, 0, 10, 13, 0, -1));
            }
            stairs.push(Stair { rect: [g.x(12), 8.0, g.x(24), 13.0], up: up });
        } else {
            openings.push(g.on_col(OPEN_WINDOW, 0, 10, 14, 0, -1));
        }
        openings.push(g.on_row(OPEN_WINDOW, 24, 11, 15, -1, 1));
        openings.push(g.on_row(OPEN_WINDOW, 24, 25, 31, -1, 2));
        openings.push(g.on_row(OPEN_WINDOW, 0, 6, 12, -1, 3));
        openings.push(g.on_row(OPEN_WINDOW, 0, 25, 31, -1, 4));
        openings.push(g.on_col(OPEN_WINDOW, 0, 18, 22, 1, -1));
        openings.push(g.on_col(OPEN_WINDOW, 36, 18, 22, 2, -1));
        openings.push(g.on_col(OPEN_WINDOW, 36, 10, 14, 0, -1));
        openings.push(g.on_col(OPEN_WINDOW, 36, 2, 6, 4, -1));
        floors.push(Floor { rooms: rooms, walls: walls, openings: openings, stairs: stairs });
    }
}

// The plan seen in a mirror: i counts from the other end.
fn mirror(p: &mut HousePlan) {
    let cw = p.cw as f64;
    for k in 0..p.floors.len() {
        let f = &mut p.floors[k];
        for r in 0..f.rooms.len() {
            for q in 0..f.rooms[r].rects.len() {
                let x = f.rooms[r].rects[q];
                f.rooms[r].rects[q] = [cw - x[2], x[1], cw - x[0], x[3]];
            }
        }
        for n in 0..f.walls.len() {
            let w = f.walls[n];
            if w.along_i {
                f.walls[n].from = cw - w.to;
                f.walls[n].to = cw - w.from;
            } else {
                f.walls[n].at = cw - w.at;
            }
        }
        for n in 0..f.openings.len() {
            let o = f.openings[n];
            if o.along_i {
                f.openings[n].from = cw - o.to;
                f.openings[n].to = cw - o.from;
            } else {
                f.openings[n].at = cw - o.at;
            }
        }
        for n in 0..f.stairs.len() {
            let s = f.stairs[n];
            let up = if s.up == 1 { 3 } else if s.up == 3 { 1 } else { s.up };
            f.stairs[n] = Stair { rect: [cw - s.rect[2], s.rect[1], cw - s.rect[0], s.rect[3]], up: up };
        }
    }
}

pub fn house_plan(seed: u32, modules_w: i32, storeys: i32) -> HousePlan {
    let cw = 12 * modules_w.max(2).min(3);
    let mut floors: Vec<Floor> = Vec::new();
    let mirrored;
    if storeys < 2 {
        let g = Grid { cw: cw, base: 24 };
        floors.push(bungalow(&g, seed));
        mirrored = (seed / 4) % 2 == 1;
    } else {
        let g = Grid { cw: cw, base: 36 };
        let back_door = (seed / 8) % 2 == 1;
        let kind = seed % 4;
        if kind < 2 {
            upright_house(&g, if kind == 0 { 0 } else { 2 }, back_door, &mut floors);
        } else {
            crosswise_house(&g, if kind == 2 { 1 } else { 3 }, back_door, &mut floors);
        }
        mirrored = (seed / 4) % 2 == 1;
    }
    let mut p = HousePlan { cw: cw, ch: 24, floors: floors };
    if mirrored {
        mirror(&mut p);
    }
    p
}
