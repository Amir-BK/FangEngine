// Invaders: shoot the rows of aliens before they reach you.
use rattlib::{rects_touch, App, Color, Key, Rect, Sound, Wave};

const W: i32 = 320;
const H: i32 = 180;
const COLS: usize = 6;
const ROWS: usize = 3;
const AW: f32 = 18.0; // an alien on the screen: 9 x 7 picture at scale 2
const AH: f32 = 14.0;
const SHIP_W: f32 = 22.0; // 11 x 7 picture at scale 2
const SHIP_H: f32 = 14.0;
const SHIP_Y: f32 = 160.0; // the ship's top edge
const STEP_FRAMES: i32 = 12; // the aliens step every this many frames
const STEP_PX: f32 = 4.0;
const DROP_PX: f32 = 8.0;
const BOMB_FRAMES: i32 = 120;

// the top left corner of alien (row r, column c), the whole group moved by gx, gy
fn ax(c: usize, gx: f32) -> f32 {
    20.0 + c as f32 * 44.0 + gx
}

fn ay(r: usize, gy: f32) -> f32 {
    24.0 + r as f32 * 20.0 + gy
}

fn main() {
    let mut app = App::new("invaders", W, H);

    let ship = app.image_text(
        &[
            ".....g.....",
            "....ggg....",
            "....ggg....",
            ".ggggggggg.",
            "ggggggggggg",
            "ggggggggggg",
            "g.........g",
        ],
        &[('g', Color::CYAN)],
    );
    // row 0 is the green crab, rows 1 and 2 the pink squids; two frames each
    let crab1 = app.image_text(
        &[
            "..x...x..",
            "...x.x...",
            "..xxxxx..",
            ".xx.x.xx.",
            "xxxxxxxxx",
            "x.xxxxx.x",
            "x.x...x.x",
        ],
        &[('x', Color::GREEN)],
    );
    let crab2 = app.image_text(
        &[
            "..x...x..",
            "x..x.x..x",
            "x.xxxxx.x",
            "xxx.x.xxx",
            "xxxxxxxxx",
            "..x...x..",
            ".x.....x.",
        ],
        &[('x', Color::GREEN)],
    );
    let squid1 = app.image_text(
        &[
            "...xxx...",
            ".xxxxxxx.",
            "xx.xxx.xx",
            "xxxxxxxxx",
            "..x...x..",
            ".x.x.x.x.",
            "x.x...x.x",
        ],
        &[('x', Color::PINK)],
    );
    let squid2 = app.image_text(
        &[
            "...xxx...",
            ".xxxxxxx.",
            "xx.xxx.xx",
            "xxxxxxxxx",
            ".xx...xx.",
            "xx.....xx",
            ".xx...xx.",
        ],
        &[('x', Color::PINK)],
    );
    let boom = app.image_text(
        &[
            "o...y...o",
            ".o..y..o.",
            "..oyyyo..",
            "yyyyyyyyy",
            "..oyyyo..",
            ".o..y..o.",
            "o...y...o",
        ],
        &[('o', Color::ORANGE), ('y', Color::YELLOW)],
    );

    // the quiet tune: four bars of four notes, looped until the game ends
    let tune = app.music(
        "tune",
        Wave::Triangle,
        0.25,
        "C4 E4 G4 E4 | A3 C4 E4 C4 | F3 A3 C4 A3 | G3 B3 D4 G3",
    );
    app.volume(0.6).play_loop(tune);

    let mut alive = [[true; COLS]; ROWS];
    let mut gx = 0.0f32;
    let mut gy = 0.0f32;
    let mut dir = 1.0f32;
    let mut ship_x = 149.0f32;
    let mut shots: Vec<(f32, f32)> = Vec::new();
    let mut cool = 0i32;
    let mut bomb: Option<(f32, f32)> = None;
    let mut boom_t = 0i32;
    let mut boom_x = 0.0f32;
    let mut boom_y = 0.0f32;
    let mut score = 0i32;
    let mut lives = 3i32;
    let mut aliens = (ROWS * COLS) as i32;
    let mut won = false;
    let mut over = false;
    let mut ended = false;

    while app.next() {
        // 1. input and rules
        if !over {
            if app.down(Key::Left) {
                ship_x -= 90.0 * app.dt();
            }
            if app.down(Key::Right) {
                ship_x += 90.0 * app.dt();
            }
            ship_x = ship_x.max(0.0).min((W as f32) - SHIP_W);

            if cool > 0 {
                cool -= 1;
            }
            if app.down(Key::Space) && cool == 0 {
                shots.push((ship_x + 10.0, SHIP_Y - 6.0));
                cool = 12;
                app.play(Sound::SHOOT);
            }

            // our shots fly up; one that touches an alien removes both
            for s in shots.iter_mut() {
                s.1 -= 4.0;
            }
            let mut k = 0;
            while k < shots.len() {
                let sr = Rect::new(shots[k].0, shots[k].1, 2.0, 6.0);
                let mut hit = false;
                for r in 0..ROWS {
                    for c in 0..COLS {
                        if !hit && alive[r][c] && rects_touch(sr, Rect::new(ax(c, gx), ay(r, gy), AW, AH)) {
                            alive[r][c] = false;
                            hit = true;
                            score += 10;
                            boom_t = 12;
                            boom_x = ax(c, gx);
                            boom_y = ay(r, gy);
                        }
                    }
                }
                if hit {
                    shots.remove(k);
                    app.play(Sound::HIT);
                } else if shots[k].1 < -8.0 {
                    shots.remove(k);
                } else {
                    k += 1;
                }
            }

            // the aliens step sideways; at an edge they drop and turn
            if app.frame() % STEP_FRAMES == 0 {
                let mut lo = 1000.0f32;
                let mut hi = -1000.0f32;
                for r in 0..ROWS {
                    for c in 0..COLS {
                        if alive[r][c] {
                            lo = lo.min(20.0 + c as f32 * 44.0);
                            hi = hi.max(20.0 + c as f32 * 44.0 + AW);
                        }
                    }
                }
                let nx = gx + dir * STEP_PX;
                if lo + nx < 2.0 || hi + nx > (W as f32) - 2.0 {
                    dir = -dir;
                    gy += DROP_PX;
                } else {
                    gx = nx;
                }
            }

            // one alien bomb at a time, from the lowest alien of a random column
            if bomb.is_none() && app.frame() % BOMB_FRAMES == 0 {
                let c = app.random_i(0, COLS as i32 - 1) as usize;
                let mut found: Option<usize> = None;
                for r in 0..ROWS {
                    if alive[r][c] {
                        found = Some(r);
                    }
                }
                if let Some(r) = found {
                    bomb = Some((ax(c, gx) + 8.0, ay(r, gy) + AH));
                }
            }
            if let Some((bx, by)) = bomb {
                let ny = by + 2.0;
                if rects_touch(Rect::new(bx, ny, 2.0, 5.0), Rect::new(ship_x, SHIP_Y, SHIP_W, SHIP_H)) {
                    lives -= 1;
                    bomb = None;
                    boom_t = 20;
                    boom_x = ship_x;
                    boom_y = SHIP_Y;
                    app.play(Sound::EXPLOSION);
                } else if ny > H as f32 {
                    bomb = None;
                } else {
                    bomb = Some((bx, ny));
                }
            }

            // the count, the end of the game
            let mut left = 0;
            let mut reached = false;
            for r in 0..ROWS {
                for c in 0..COLS {
                    if alive[r][c] {
                        left += 1;
                        if ay(r, gy) + AH >= SHIP_Y {
                            reached = true;
                        }
                    }
                }
            }
            aliens = left;
            if aliens == 0 {
                won = true;
            }
            if won || reached || lives <= 0 {
                over = true;
            }
        }
        if over && !ended {
            ended = true;
            app.stop(tune);
            if won {
                app.play(Sound::WIN);
            } else {
                app.play(Sound::LOSE);
            }
        }
        if boom_t > 0 {
            boom_t -= 1;
        }

        // 2. picture: clear first, then draw back to front
        app.clear(Color::BLACK);
        let frame_a = (app.frame() / 30) % 2 == 0;
        for r in 0..ROWS {
            for c in 0..COLS {
                if alive[r][c] {
                    let img = match r {
                        0 => {
                            if frame_a {
                                crab1
                            } else {
                                crab2
                            }
                        }
                        _ => {
                            if frame_a {
                                squid1
                            } else {
                                squid2
                            }
                        }
                    };
                    let k = (r * COLS + c) as i32;
                    app.name_i("alien", k)
                        .sprite(img, ax(c, gx) as i32, ay(r, gy) as i32, 2);
                }
            }
        }
        app.name("ship").sprite(ship, ship_x as i32, SHIP_Y as i32, 2);
        for (i, s) in shots.iter().enumerate() {
            app.name_i("shot", i as i32).rect(s.0 as i32, s.1 as i32, 2, 6, Color::YELLOW);
        }
        if let Some((bx, by)) = bomb {
            app.name("bomb").rect(bx as i32, by as i32, 2, 5, Color::RED);
        }
        if boom_t > 0 {
            app.name("boom").sprite(boom, boom_x as i32, boom_y as i32, 2);
        }
        let score_text = format!("SCORE {}", score);
        app.name("score").text(4, 4, 2, Color::WHITE, &score_text);
        let lives_text = format!("LIVES {}", lives);
        let lx = app.width() - app.text_width(&lives_text, 2) - 4;
        app.name("lives").text(lx, 4, 2, Color::WHITE, &lives_text);
        if over {
            let msg = if won { "YOU WIN" } else { "GAME OVER" };
            let mx = (app.width() - app.text_width(msg, 3)) / 2;
            app.name("message").text(mx, 80, 3, Color::YELLOW, msg);
        }

        // 3. what the script can print and test
        app.state_i("score", score);
        app.state_i("aliens", aliens);
        app.state_i("lives", lives);
        app.state_b("won", won);
        app.state_b("over", over);
        app.state_f("ship_x", ship_x);
        app.check(lives >= 0, "lives are never negative");
        app.check(
            ship_x >= 0.0 && ship_x <= (W as f32) - SHIP_W,
            "the ship stays on the screen",
        );
        app.check(!won || aliens == 0, "a win needs no aliens left");
    }
}
