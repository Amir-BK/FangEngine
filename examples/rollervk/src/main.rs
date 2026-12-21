// Roller on Vulkan: the game is examples/rollerlib, the same one examples/roller plays; only the line that makes the App differs.
//   build/rollervk-rustc --window                                    (a window; arrows, space, enter, Escape)
//   build/rollervk-rustc --run examples/roller/play.txt              (offscreen)

fn main() {
    let mut app = rattlib_vk::app("roller", 640, 360);
    let mut game = rollerlib::Game::new();
    let flag = rollerlib::make_flag(&mut app);
    while app.next() {
        rollerlib::frame(&mut app, &mut game, flag);
    }
}
