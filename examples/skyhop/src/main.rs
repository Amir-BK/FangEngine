// Skyhop: a small platform game on rattlib, all of its pictures written in art.rs as rows of characters. Take every coin, then
// reach the flag. Left and right walk, space jumps, enter starts again. Jump on the slime; do not touch it otherwise.
//   build/skyhop-rustc --run examples/skyhop/play.txt

mod art;
mod game;

use art::Art;
use game::*;
use rattlib::{App, Color, Key, Sound};

fn scenery(app: &mut App, art: &Art, steps: i32) {
    app.clear(Color::rgb(105, 180, 240));
    app.rect(0, 176, W, 48, Color::rgb(125, 192, 242));
    app.rect(0, 224, W, 48, Color::rgb(148, 205, 245));
    app.rect(0, 272, W, H - 272, Color::rgb(172, 218, 248));
    app.sprite(art.hill, -60, 224, 2);
    app.sprite(art.hill, 250, 248, 2);
    app.sprite(art.hill, 470, 232, 2);
    // the clouds drift to the right and come back on the left
    let clouds = [(60, 44), (300, 22), (520, 70)];
    for (x, y) in clouds {
        app.sprite(art.cloud, (x + 48 + steps / 6) % 680 - 48, y, 2);
    }
}

fn level(app: &mut App, art: &Art) {
    for row in 0..ROWS {
        for col in 0..COLS {
            let (x, y) = (col * TILE, row * TILE);
            let kind = tile(col, row);
            if kind == b'#' {
                let under_sky = tile(col, row - 1) != b'#' && tile(col, row - 1) != b'^';
                let picture = if under_sky { art.grass } else { art.earth };
                app.name_i("earth", row * COLS + col).sprite(picture, x, y, 2);
            } else if kind == b'=' {
                app.name_i("plank", row * COLS + col).sprite(art.plank, x, y, 2);
            } else if kind == b'^' {
                app.name_i("spikes", col).sprite(art.spikes, x, y, 2);
            }
        }
    }
}

fn things(app: &mut App, art: &Art, g: &Game) {
    // the flag is grey until the last coin is taken, then red and waving
    let (col, row) = g.flag;
    let open = g.got == g.total;
    let wave = if open { (g.steps / 10 % 2) as usize } else { 0 };
    if !open {
        app.tint(Color::rgb(110, 120, 150));
    }
    app.name("flag").sprite(art.flag[wave], col * TILE, row * TILE, 2);

    // a coin turns: face, half, edge, half the other way round
    for i in 0..g.coins.len() {
        let (col, row) = g.coins[i];
        let turn = (g.steps / 8 + i as i32) % 4;
        let picture = if turn == 0 { art.coin[0] } else if turn == 2 { art.coin[2] } else { art.coin[1] };
        app.flip(turn == 3, false).name_i("coin", row * COLS + col).sprite(picture, col * TILE, row * TILE, 2);
    }

    let (x, y) = g.slime();
    if g.slime_alive {
        app.flip(!g.slime_left, false).name("slime").sprite(art.slime[(g.steps / 16 % 2) as usize], x, y, 2);
    } else if g.squashed > 0 {
        app.name("slime").sprite(art.flat, x, y, 2);
    }

    let (x, y) = g.hero();
    let picture = if !g.grounded {
        art.jump
    } else if g.walking && !g.won {
        art.walk[(g.steps / 7 % 2) as usize]
    } else {
        art.stand
    };
    app.flip(g.facing_left, false).name("hero").sprite(picture, x, y, 2);
}

fn words(app: &mut App, name: &str, text: &str, y: i32, scale: i32, color: Color) {
    let x = (W - app.text_width(text, scale)) / 2;
    app.text(x + scale, y + scale, scale, Color::rgb(35, 30, 50), text);
    app.name(name).text(x, y, scale, color, text);
}

fn panel(app: &mut App, art: &Art, g: &Game) {
    app.name("purse").sprite(art.coin[0], 4, 2, 2);
    let count = format!("{}/{}", g.got, g.total);
    app.name("count").text(36, 12, 2, Color::WHITE, &count);
    for i in 0..g.lives {
        app.name_i("heart", i).sprite(art.heart, W - 22 - 18 * i, 10, 2);
    }
    if g.won {
        words(app, "message", "YOU WIN", 110, 6, Color::YELLOW);
    } else if g.lost() {
        words(app, "message", "GAME OVER", 110, 6, Color::rgb(255, 110, 100));
    } else if g.got == g.total {
        words(app, "hint", "TO THE FLAG", 12, 2, Color::YELLOW);
    } else if g.steps < 240 {
        words(app, "hint", "TAKE EVERY COIN", 12, 2, Color::WHITE);
    }
    if g.won || g.lost() {
        words(app, "again", "PRESS ENTER TO PLAY AGAIN", 170, 2, Color::WHITE);
    }
}

// What the last steps changed, as sound.
fn noises(app: &App, g: &Game, grounded: bool, jumped: bool, got: i32, lives: i32, slime: bool, won: bool) {
    if jumped && grounded && !g.grounded {
        app.volume(0.7).play(Sound::JUMP);
    }
    if g.got > got {
        app.play(Sound::COIN);
    }
    if slime && !g.slime_alive {
        app.play(Sound::BOUNCE);
    }
    if g.lives < lives {
        app.play(if g.lost() { Sound::LOSE } else { Sound::HIT });
    }
    if g.won && !won {
        app.play(Sound::WIN);
    }
}

fn main() {
    let mut app = App::new("skyhop", W, H);
    let art = art::make(&mut app);
    let mut g = Game::new();
    let mut time = 0.0f32; // not yet stepped
    let mut jump = false; // asked for and not yet stepped
    while app.next() {
        // The game goes in steps of 1/60 s, whatever the screen's rate. In a script that is one step a frame.
        time = (time + app.dt()).min(0.1);
        jump = jump || app.pressed(Key::Space) || app.pressed(Key::Up);
        let mut controls = Controls { left: app.down(Key::Left), right: app.down(Key::Right), jump: jump, restart: app.pressed(Key::Enter) };
        let (grounded, got, lives, slime, won) = (g.grounded, g.got, g.lives, g.slime_alive, g.won);
        let jumped = jump;
        while time > 0.5 / 60.0 {
            g.step(controls);
            time -= 1.0 / 60.0;
            jump = false;
            controls.jump = false;
            controls.restart = false;
        }

        noises(&app, &g, grounded, jumped, got, lives, slime, won);

        scenery(&mut app, &art, g.steps);
        level(&mut app, &art);
        things(&mut app, &art, &g);
        panel(&mut app, &art, &g);

        let (x, y) = g.hero();
        app.state_i("x", x);
        app.state_i("y", y);
        app.state_i("coins", g.got);
        app.state_i("lives", g.lives);
        app.state_b("grounded", g.grounded);
        app.state_b("slime", g.slime_alive);
        app.state_b("won", g.won);

        app.check(x >= -6 && x <= W - 26 && y >= -32 && y <= H, "the hero stays on the screen");
        app.check(g.got + g.coins.len() as i32 == g.total, "no coin gets lost");
    }
}
