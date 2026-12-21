// Bricks: a brick breaker on rattlib. Left and right move the paddle, space launches the ball, enter starts again.
//   build/bricks-rustc --run examples/bricks/play.txt

mod game;

use game::*;
use rattlib::{App, Color, Key};

fn draw(app: &mut App, g: &Game) {
    app.clear(Color::DARK_BLUE);
    let colors = [Color::RED, Color::ORANGE, Color::YELLOW];
    for i in 0..BRICKS {
        if g.alive[i] {
            let (x, y) = brick_at(i);
            app.name_i("brick", i as i32).rect(x, y, BRICK_W, BRICK_H, colors[i / COLS]);
        }
    }
    let px = (g.paddle - PADDLE_W / 2.0) as i32;
    app.name("paddle").rect(px, PADDLE_Y as i32, PADDLE_W as i32, PADDLE_H as i32, Color::CYAN);
    if !g.won() && !g.lost() {
        app.name("ball").circle(g.ball.x as i32, g.ball.y as i32, RADIUS as i32, Color::WHITE);
    }
    let score = format!("SCORE {}", g.score);
    app.name("score").text(11, 12, 2, Color::WHITE, &score);
    let lives = format!("LIVES {}", g.lives);
    let x = W - 11 - app.text_width(&lives, 2);
    app.name("lives").text(x, 12, 2, Color::WHITE, &lives);
    if g.won() || g.lost() {
        let words = if g.won() { "YOU WIN" } else { "GAME OVER" };
        let x = (W - app.text_width(words, 4)) / 2;
        app.name("message").text(x, 160, 4, Color::GREEN, words);
        app.name("again").text(250, 210, 1, Color::GRAY, "PRESS ENTER TO PLAY AGAIN");
    }
}

fn main() {
    let mut app = App::new("bricks", W, H);
    let mut g = Game::new();
    while app.next() {
        let controls = Controls {
            left: app.down(Key::Left),
            right: app.down(Key::Right),
            launch: app.pressed(Key::Space),
            restart: app.pressed(Key::Enter),
        };
        g.update(controls, app.dt());
        draw(&mut app, &g);

        app.state_i("score", g.score);
        app.state_i("lives", g.lives);
        app.state_i("bricks", g.left);
        app.state_f("ball_x", g.ball.x);
        app.state_f("ball_y", g.ball.y);
        app.state_f("paddle_x", g.paddle);
        app.state_b("won", g.won());

        app.check(g.ball.x >= 0.0 && g.ball.x <= W as f32, "the ball stays between the side walls");
        app.check(g.ball.y >= 0.0 && g.ball.y <= H as f32, "the ball stays on the screen");
    }
}
