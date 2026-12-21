// housewfc - the module grid of a house: ports houseModules (floorplan.js) and the part of wfc.js solveWfc it uses.
// The generator wrapper HouseRng is shared by every house file: a real makeRng stream, or the constant 0.5 that planHouse gives its
// stair check (floorplan.js planHouseSteps, `() => 0.5`).
//
// Tiles are the room codes of houserooms.rs (LIVING 0, KITCHEN 1, BEDROOM 2, HALL 3; a bathroom is never a WFC tile).
// The original's wfc.js propagates constraints between neighbours. Here no pair of the four tiles is forbidden (residential
// RESIDENTIAL_RULES forbid only bathroom with kitchen and living), so the original's propagation never removes a candidate:
// a cell only ever shrinks when it is collapsed, the contradiction case never comes up and the restart loop never runs.
// So the port keeps just the collapse loop: the first cell with the fewest candidates (more than one), a weighted pick, repeat.
// Draws: one rng per weighted pick (weightedPick), in the same order as wfc.js.
// std only, no closures.

use crate::organic_rng::Mulberry;
use crate::houserooms::{LIVING, KITCHEN, BEDROOM, HALL};

// The generator of the house planner: a makeRng stream, or the constant 0.5 (planHouse's stair check).
pub struct HouseRng {
    pub gen: Mulberry,
    pub fixed: bool,
}

impl HouseRng {
    pub fn new(gen: Mulberry) -> HouseRng {
        HouseRng { gen, fixed: false }
    }
    pub fn fixed() -> HouseRng {
        HouseRng { gen: Mulberry { a: 0 }, fixed: true }
    }
    pub fn next(&mut self) -> f64 {
        if self.fixed {
            0.5
        } else {
            self.gen.next()
        }
    }
}

// DESIGNATIONS.residential.rooms[tile].weight
fn tile_weight(tile: u8) -> f64 {
    if tile == LIVING {
        3.0
    } else if tile == KITCHEN {
        2.0
    } else if tile == BEDROOM {
        3.0
    } else {
        0.8 // HALL
    }
}

// ADJACENCY_FACTOR[adjacent[a][b]] for the four tiles: 'prefer' is 3, 'allow' is 1. The residential rules that name these tiles:
// living-living, living-kitchen and hall-bedroom prefer; every other pair allows.
fn adjacency_factor(a: u8, b: u8) -> f64 {
    let prefer = (a == LIVING && b == LIVING)
        || (a == LIVING && b == KITCHEN)
        || (a == KITCHEN && b == LIVING)
        || (a == HALL && b == BEDROOM)
        || (a == BEDROOM && b == HALL);
    if prefer {
        3.0
    } else {
        1.0
    }
}

// weight(tile, x, y, neighbours) of houseModules: the tile's weight times the factor of each neighbour, in the order N, E, S, W.
fn weight_of(tile: u8, neighbours: &[i32; 4]) -> f64 {
    let mut w = tile_weight(tile);
    for k in 0..4 {
        if neighbours[k] >= 0 {
            w *= adjacency_factor(tile, neighbours[k] as u8);
        }
    }
    w
}

// One collapse of the grid (wfc.js solveWfc, without the restart loop: see the header). `allowed` gives each cell's candidates.
fn collapse_grid(width: i32, height: i32, allowed: &Vec<Vec<u8>>, rng: &mut HouseRng) -> Vec<u8> {
    let size = (width * height) as usize;
    let mut cells: Vec<Vec<u8>> = Vec::with_capacity(size);
    for idx in 0..size {
        cells.push(allowed[idx].clone());
    }
    let dx: [i32; 4] = [0, 1, 0, -1];
    let dy: [i32; 4] = [-1, 0, 1, 0];
    loop {
        // pickCell: the first cell with the fewest candidates among those with more than one
        let mut min_count = usize::MAX;
        let mut index: i32 = -1;
        for i in 0..size {
            if cells[i].len() > 1 && cells[i].len() < min_count {
                min_count = cells[i].len();
                index = i as i32;
            }
        }
        if index < 0 {
            break;
        }
        let idx = index as usize;
        let cx = (idx as i32) % width;
        let cy = (idx as i32) / width;
        // neighbours: the tile of each collapsed neighbour, else null (-1)
        let mut neighbours: [i32; 4] = [-1, -1, -1, -1];
        for dir in 0..4 {
            let nx = cx + dx[dir];
            let ny = cy + dy[dir];
            if nx >= 0 && nx < width && ny >= 0 && ny < height {
                let nidx = (ny * width + nx) as usize;
                if cells[nidx].len() == 1 {
                    neighbours[dir] = cells[nidx][0] as i32;
                }
            }
        }
        let n = cells[idx].len();
        let mut weights: Vec<f64> = Vec::with_capacity(n);
        let mut total = 0.0f64;
        for i in 0..n {
            let tile = cells[idx][i];
            let w0 = weight_of(tile, &neighbours);
            let w = if w0 > 0.0 { w0 } else { 0.0 };
            weights.push(w);
            total += w;
        }
        // weightedPick
        let chosen: usize;
        if total <= 0.0 {
            chosen = ((rng.next() * (n as f64)).floor()) as usize;
        } else {
            let r = rng.next() * total;
            let mut sum = 0.0f64;
            let mut pick = n - 1;
            for i in 0..n {
                sum += weights[i];
                if r < sum || i == n - 1 {
                    pick = i;
                    break;
                }
            }
            chosen = pick;
        }
        let tile = cells[idx][chosen];
        cells[idx] = vec![tile];
    }
    cells.iter().map(|c| c[0]).collect()
}

// houseModules(archetype, mw, mh, rng, { floors }): a grid of mh rows of mw module codes (row 0 at the back), or None.
// The middle column (3 wide) or middle row (2 wide, 3 deep) is a hall spine; a 2 x 2 house has none and its living room is the hub.
pub fn house_modules(floors: i32, mw: i32, mh: i32, rng: &mut HouseRng) -> Option<Vec<Vec<u8>>> {
    let front_x = (mw - 1) / 2;
    let front_y = mh - 1;
    let spine_x = if mw >= 3 { mw / 2 } else { -1 };
    let spine_y = if mw < 3 && mh >= 3 { mh / 2 } else { -1 };
    let hub = spine_x < 0 && spine_y < 0;
    // allowed(x, y) in the order of the original's candidate lists
    let mut allowed: Vec<Vec<u8>> = Vec::new();
    for y in 0..mh {
        for x in 0..mw {
            let c: Vec<u8> = if x == spine_x || y == spine_y {
                vec![HALL]
            } else if x == front_x && y == front_y {
                vec![LIVING]
            } else if y == front_y {
                if hub {
                    vec![LIVING]
                } else {
                    vec![LIVING, KITCHEN]
                }
            } else if hub {
                vec![KITCHEN, BEDROOM]
            } else {
                vec![LIVING, KITCHEN, BEDROOM]
            };
            allowed.push(c);
        }
    }
    let max_bedrooms: i32 = if floors > 1 { 1 } else { 1000000 };
    // MAX_RESTARTS + 1 tries of the whole grid; a grid is kept when its counts are right
    for _ in 0..=8 {
        let grid = collapse_grid(mw, mh, &allowed, rng);
        let mut kitchen = 0;
        let mut living = 0;
        let mut bedroom = 0;
        for t in grid.iter() {
            if *t == KITCHEN {
                kitchen += 1;
            } else if *t == LIVING {
                living += 1;
            } else if *t == BEDROOM {
                bedroom += 1;
            }
        }
        if kitchen == 1 && living >= 1 && bedroom <= max_bedrooms && (floors > 1 || bedroom >= 1) {
            let mut rows: Vec<Vec<u8>> = Vec::new();
            for y in 0..mh {
                let mut row: Vec<u8> = Vec::new();
                for x in 0..mw {
                    row.push(grid[(y * mw + x) as usize]);
                }
                rows.push(row);
            }
            return Some(rows);
        }
    }
    None
}
