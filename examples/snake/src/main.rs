// Snake: eat, grow, and keep off the walls and your own tail.
use rattlib::{App, Color, Key};

const W: i32 = 320;
const H: i32 = 240;
const COLS: i32 = 20;
const ROWS: i32 = 15;
const CELL: i32 = 16;

fn main() {
    let mut app = App::new("snake", W, H);

    // body[0] is the head; cells are (column, row)
    let mut body_x = [0i32; 300];
    let mut body_y = [0i32; 300];
    let mut len: usize = 3;
    body_x[0] = 10;
    body_y[0] = 7;
    body_x[1] = 9;
    body_y[1] = 7;
    body_x[2] = 8;
    body_y[2] = 7;

    let mut dir_x: i32 = 1; // direction last moved
    let mut dir_y: i32 = 0;
    let mut want_x: i32 = 1; // pending steer
    let mut want_y: i32 = 0;

    let mut food_x: i32 = -1;
    let mut food_y: i32 = -1;
    let mut score: i32 = 0;
    let mut dead = false;

    while app.next() {
        // 1. input: latch a steer unless it reverses the last move
        if app.down(Key::Up) && !(dir_y == 1) {
            want_x = 0;
            want_y = -1;
        }
        if app.down(Key::Down) && !(dir_y == -1) {
            want_x = 0;
            want_y = 1;
        }
        if app.down(Key::Left) && !(dir_x == 1) {
            want_x = -1;
            want_y = 0;
        }
        if app.down(Key::Right) && !(dir_x == -1) {
            want_x = 1;
            want_y = 0;
        }

        // food: place one on a free cell when there is none
        if food_x < 0 {
            let mut placed = false;
            while !placed {
                let fx = app.random_i(0, COLS - 1);
                let fy = app.random_i(0, ROWS - 1);
                let mut on_snake = false;
                let mut i: usize = 0;
                while i < len {
                    if body_x[i] == fx && body_y[i] == fy {
                        on_snake = true;
                    }
                    i += 1;
                }
                if !on_snake {
                    food_x = fx;
                    food_y = fy;
                    placed = true;
                }
            }
        }

        // 2. rules: move on every 8th frame
        if !dead && app.frame() % 8 == 0 {
            dir_x = want_x;
            dir_y = want_y;
            let nx = body_x[0] + dir_x;
            let ny = body_y[0] + dir_y;
            let mut hit = nx < 0 || nx >= COLS || ny < 0 || ny >= ROWS;
            let mut i: usize = 0;
            while i < len {
                if body_x[i] == nx && body_y[i] == ny {
                    hit = true;
                }
                i += 1;
            }
            if hit {
                dead = true;
            } else {
                let eats = nx == food_x && ny == food_y;
                if !eats {
                    // the tail cell is dropped
                    len -= 1;
                }
                // shift the body back by one and put the new head in front
                let mut j: usize = len;
                while j > 0 {
                    body_x[j] = body_x[j - 1];
                    body_y[j] = body_y[j - 1];
                    j -= 1;
                }
                body_x[0] = nx;
                body_y[0] = ny;
                len += 1;
                if eats {
                    score += 1;
                    food_x = -1;
                    food_y = -1;
                }
            }
        }

        // 3. picture: clear first, then draw back to front
        app.clear(Color::DARK_BLUE);
        if food_x >= 0 {
            app.name("food").rect(food_x * CELL, food_y * CELL, CELL, CELL, Color::RED);
        }
        let mut i: usize = 1;
        while i < len {
            app.rect(body_x[i] * CELL + 1, body_y[i] * CELL + 1, CELL - 2, CELL - 2, Color::GREEN);
            i += 1;
        }
        app.name("head").rect(body_x[0] * CELL + 1, body_y[0] * CELL + 1, CELL - 2, CELL - 2, Color::YELLOW);
        app.name("score").text(8, 8, 2, Color::WHITE, &format!("SCORE {}", score));
        if dead {
            let msg = "GAME OVER";
            let x = (W - app.text_width(msg, 3)) / 2;
            app.name("over").text(x, (H - 21) / 2, 3, Color::WHITE, msg);
        }

        // 4. what the script can print and test
        app.state_i("score", score);
        app.state_i("length", len as i32);
        app.state_b("dead", dead);
        app.state_i("head_x", body_x[0]);
        app.state_i("head_y", body_y[0]);
    }
}
