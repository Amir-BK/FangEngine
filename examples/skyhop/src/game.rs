// The rules of skyhop: no drawing here. Positions are whole numbers of 1/16 pixel and one step is 1/60 s, so that the same keys
// always give the same game.

pub const W: i32 = 640;
pub const H: i32 = 360;
pub const TILE: i32 = 32;
pub const COLS: i32 = 20;
pub const ROWS: i32 = 12;
const U: i32 = 16; // sub-pixels in a pixel

// '#' earth, '=' a plank one can jump up through, '^' spikes, 'o' a coin, 'F' the flag, 'H' the hero's start, 'S' the slime's.
pub const MAP: [&str; 12] = [
    "....................",
    "....................",
    "....................",
    "...o................",
    "..===...........F...",
    "........o......====.",
    ".......===..o.......",
    "...o.......===......",
    "..===.o.............",
    ".H............S..o..",
    "######^^############",
    "####################",
];

const WALK: i32 = 40; // 150 pixels a second
const JUMP: i32 = 112;
const BOUNCE: i32 = 80;
const GRAVITY: i32 = 5;
const FALL: i32 = 128;
const SLIME_FROM: i32 = 10 * TILE * U;
const SLIME_TO: i32 = 19 * TILE * U;

#[derive(Clone, Copy)]
pub struct Controls {
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub restart: bool,
}

pub struct Game {
    x: i32, // the top left of the hero's 32 x 32 pixel picture, in sub-pixels
    y: i32,
    vy: i32,
    pub grounded: bool,
    pub walking: bool,
    pub facing_left: bool,
    pub coins: Vec<(i32, i32)>, // tiles of the coins still there
    pub got: i32,
    pub total: i32,
    pub lives: i32,
    slime_x: i32,
    slime_y: i32,
    pub slime_left: bool,
    pub slime_alive: bool,
    pub squashed: i32, // steps the flat slime stays to be seen
    pub flag: (i32, i32),
    pub won: bool,
    pub steps: i32,
}

// Where the map has `what`, the first one.
fn find(what: u8) -> (i32, i32) {
    for row in 0..ROWS {
        for col in 0..COLS {
            if tile(col, row) == what {
                return (col, row);
            }
        }
    }
    (0, 0)
}

pub fn tile(col: i32, row: i32) -> u8 {
    if col < 0 || col >= COLS || row < 0 || row >= ROWS {
        return b'.';
    }
    MAP[row as usize].as_bytes()[col as usize]
}

// Do two boxes (left, top, right, bottom), right and bottom excluded, overlap?
fn meets(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

// The box of a tile's part, in sub-pixels: `x0, y0, x1, y1` are pixels within the tile.
fn part_of(col: i32, row: i32, x0: i32, y0: i32, x1: i32, y1: i32) -> (i32, i32, i32, i32) {
    ((col * TILE + x0) * U, (row * TILE + y0) * U, (col * TILE + x1) * U, (row * TILE + y1) * U)
}

impl Game {
    pub fn new() -> Game {
        let mut coins: Vec<(i32, i32)> = Vec::new();
        for row in 0..ROWS {
            for col in 0..COLS {
                if tile(col, row) == b'o' {
                    coins.push((col, row));
                }
            }
        }
        let total = coins.len() as i32;
        let start = find(b'H');
        let slime = find(b'S');
        Game {
            x: start.0 * TILE * U,
            y: start.1 * TILE * U,
            vy: 0,
            grounded: true,
            walking: false,
            facing_left: false,
            coins: coins,
            got: 0,
            total: total,
            lives: 3,
            slime_x: slime.0 * TILE * U,
            slime_y: slime.1 * TILE * U,
            slime_left: true,
            slime_alive: true,
            squashed: 0,
            flag: find(b'F'),
            won: false,
            steps: 0,
        }
    }

    pub fn lost(&self) -> bool {
        self.lives <= 0
    }

    // The top left of the hero's picture and of the slime's, in pixels.
    pub fn hero(&self) -> (i32, i32) {
        (self.x.div_euclid(U), self.y.div_euclid(U))
    }

    pub fn slime(&self) -> (i32, i32) {
        (self.slime_x.div_euclid(U), self.slime_y.div_euclid(U))
    }

    // The part of the picture that bumps into things.
    fn body(&self) -> (i32, i32, i32, i32) {
        (self.x + 6 * U, self.y + 4 * U, self.x + 26 * U, self.y + 32 * U)
    }

    // The first tile of kind `what` that the body is in, going down the rows (`from_top`) or up.
    fn touching(&self, what: u8, from_top: bool) -> Option<(i32, i32)> {
        let b = self.body();
        let side = TILE * U;
        let (first, last) = (b.1.div_euclid(side), (b.3 - 1).div_euclid(side));
        for i in 0..last - first + 1 {
            let row = if from_top { first + i } else { last - i };
            for col in b.0.div_euclid(side)..(b.2 - 1).div_euclid(side) + 1 {
                if tile(col, row) == what {
                    return Some((col, row));
                }
            }
        }
        None
    }

    pub fn step(&mut self, c: Controls) {
        if self.won || self.lost() {
            if c.restart {
                *self = Game::new();
            }
            return;
        }
        self.steps += 1;
        if self.squashed > 0 {
            self.squashed -= 1;
        }

        // sideways
        let dir = (if c.right { 1 } else { 0 }) - (if c.left { 1 } else { 0 });
        self.walking = dir != 0;
        if dir != 0 {
            self.facing_left = dir < 0;
        }
        self.x = (self.x + dir * WALK).max(-6 * U).min((W - 26) * U);
        if let Some((col, _)) = self.touching(b'#', true) {
            self.x = if dir > 0 { (col * TILE - 26) * U } else { ((col + 1) * TILE - 6) * U };
        }

        // up and down
        if c.jump && self.grounded {
            self.vy = -JUMP;
        }
        self.vy = (self.vy + GRAVITY).min(FALL);
        let feet = self.body().3; // before the step
        self.y += self.vy;
        self.grounded = false;
        if self.vy > 0 {
            // earth holds from anywhere, a plank only what comes from above it
            let mut floor = self.touching(b'#', true);
            if floor.is_none() {
                if let Some((col, row)) = self.touching(b'=', false) {
                    if feet <= row * TILE * U {
                        floor = Some((col, row));
                    }
                }
            }
            if let Some((_, row)) = floor {
                self.y = (row * TILE - 32) * U;
                self.vy = 0;
                self.grounded = true;
            }
        } else if let Some((_, row)) = self.touching(b'#', false) {
            self.y = ((row + 1) * TILE - 4) * U;
            self.vy = 0;
        }

        // coins
        let body = self.body();
        for i in 0..self.coins.len() {
            let (col, row) = self.coins[i];
            if meets(body, part_of(col, row, 6, 6, 26, 26)) {
                self.coins.remove(i);
                self.got += 1;
                break;
            }
        }

        // the slime: jumping on it flattens it, anything else costs a life
        let mut hurt = false;
        if self.slime_alive {
            self.slime_x += if self.slime_left { -U } else { U };
            if self.slime_x <= SLIME_FROM || self.slime_x >= SLIME_TO {
                self.slime_left = !self.slime_left;
            }
            let slime = (self.slime_x + 4 * U, self.slime_y + 14 * U, self.slime_x + 28 * U, self.slime_y + 32 * U);
            if meets(body, slime) {
                if self.vy > 0 && feet <= slime.1 + 10 * U {
                    self.slime_alive = false;
                    self.squashed = 45;
                    self.vy = -BOUNCE;
                } else {
                    hurt = true;
                }
            }
        }

        // spikes
        if let Some((col, row)) = self.touching(b'^', false) {
            hurt = hurt || meets(body, part_of(col, row, 0, 16, 32, 32));
        }
        if hurt {
            self.lives -= 1;
            let start = find(b'H');
            self.x = start.0 * TILE * U;
            self.y = start.1 * TILE * U;
            self.vy = 0;
            self.grounded = true;
        }

        // the flag opens when every coin is taken
        let (col, row) = self.flag;
        if self.got == self.total && meets(body, part_of(col, row, 8, 0, 24, 32)) {
            self.won = true;
        }
    }
}
