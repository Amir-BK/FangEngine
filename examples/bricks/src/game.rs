// The game of bricks: no drawing and no input here, so that it reads as the rules alone.

use rattlib::{circle_rect_touch, vec2, Rect, Vec2};

pub const W: i32 = 640;
pub const H: i32 = 360;
pub const COLS: usize = 8;
pub const ROWS: usize = 3;
pub const BRICKS: usize = COLS * ROWS;
pub const BRICK_W: i32 = 72;
pub const BRICK_H: i32 = 18;
pub const PADDLE_W: f32 = 96.0;
pub const PADDLE_H: f32 = 10.0;
pub const PADDLE_Y: f32 = 336.0;
pub const RADIUS: f32 = 6.0;
const PADDLE_SPEED: f32 = 420.0;
const RISE: f32 = 260.0; // the ball's speed up and down, pixels a second
const SIDE: f32 = 240.0; // its speed sideways off the end of the paddle

// The top left corner of brick i.
pub fn brick_at(i: usize) -> (i32, i32) {
    let col = (i % COLS) as i32;
    let row = (i / COLS) as i32;
    (11 + col * (BRICK_W + 6), 44 + row * (BRICK_H + 8))
}

#[derive(Clone, Copy)]
pub struct Controls {
    pub left: bool,
    pub right: bool,
    pub launch: bool,
    pub restart: bool,
}

pub struct Game {
    pub paddle: f32, // its middle
    pub ball: Vec2,
    pub velocity: Vec2,
    pub stuck: bool, // the ball sits on the paddle
    pub alive: [bool; BRICKS],
    pub left: i32, // bricks
    pub score: i32,
    pub lives: i32,
}

impl Game {
    pub fn new() -> Game {
        let middle = (W as f32) / 2.0;
        Game {
            paddle: middle,
            ball: vec2(middle, PADDLE_Y - RADIUS),
            velocity: vec2(0.0, 0.0),
            stuck: true,
            alive: [true; BRICKS],
            left: BRICKS as i32,
            score: 0,
            lives: 3,
        }
    }

    pub fn won(&self) -> bool {
        self.left == 0
    }

    pub fn lost(&self) -> bool {
        self.lives == 0
    }

    pub fn update(&mut self, c: Controls, dt: f32) {
        if self.won() || self.lost() {
            if c.restart {
                *self = Game::new();
            }
            return;
        }
        if c.left {
            self.paddle -= PADDLE_SPEED * dt;
        }
        if c.right {
            self.paddle += PADDLE_SPEED * dt;
        }
        self.paddle = self.paddle.max(PADDLE_W / 2.0).min(W as f32 - PADDLE_W / 2.0);
        if self.stuck {
            self.ball = vec2(self.paddle, PADDLE_Y - RADIUS - 1.0);
            if c.launch {
                self.stuck = false;
                self.velocity = vec2(120.0, -RISE);
            }
            return;
        }
        self.ball += self.velocity * dt;
        // walls and ceiling
        if self.ball.x < RADIUS {
            self.ball.x = RADIUS;
            self.velocity.x = self.velocity.x.abs();
        }
        if self.ball.x > W as f32 - RADIUS {
            self.ball.x = W as f32 - RADIUS;
            self.velocity.x = -self.velocity.x.abs();
        }
        if self.ball.y < RADIUS {
            self.ball.y = RADIUS;
            self.velocity.y = self.velocity.y.abs();
        }
        // the paddle: where the ball lands on it decides where it goes
        let paddle = Rect::new(self.paddle - PADDLE_W / 2.0, PADDLE_Y, PADDLE_W, PADDLE_H);
        if self.velocity.y > 0.0 && circle_rect_touch(self.ball, RADIUS, paddle) {
            let off = ((self.ball.x - self.paddle) / (PADDLE_W / 2.0)).max(-1.0).min(1.0);
            self.velocity = vec2(off * SIDE, -RISE);
            self.ball.y = PADDLE_Y - RADIUS;
        }
        // at most one brick a frame
        for i in 0..BRICKS {
            if !self.alive[i] {
                continue;
            }
            let (x, y) = brick_at(i);
            let brick = Rect::new(x as f32, y as f32, BRICK_W as f32, BRICK_H as f32);
            if circle_rect_touch(self.ball, RADIUS, brick) {
                self.alive[i] = false;
                self.left -= 1;
                self.score += 10;
                // bounce off the face that was hit: the side whose overlap is the smaller
                let dx = self.ball.x - (brick.x + brick.w / 2.0);
                let dy = self.ball.y - (brick.y + brick.h / 2.0);
                if dx.abs() / (brick.w / 2.0 + RADIUS) > dy.abs() / (brick.h / 2.0 + RADIUS) {
                    self.velocity.x = if dx < 0.0 { -self.velocity.x.abs() } else { self.velocity.x.abs() };
                } else {
                    self.velocity.y = if dy < 0.0 { -self.velocity.y.abs() } else { self.velocity.y.abs() };
                }
                break;
            }
        }
        // missed
        if self.ball.y > H as f32 - RADIUS {
            self.lives -= 1;
            self.stuck = true;
            self.ball = vec2(self.paddle, PADDLE_Y - RADIUS - 1.0);
        }
    }
}
