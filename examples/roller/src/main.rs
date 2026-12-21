// Roller: roll to the flag with all six coins. Arrows roll, space jumps (over the gaps), enter starts again. The game itself is
// examples/rollerlib, which examples/rollervk plays on Vulkan.
//   build/roller-rustc --run examples/roller/play.txt

use rattlib::App;

fn main() {
    let mut app = App::new("roller", 640, 360);
    let mut game = rollerlib::Game::new();
    let flag = rollerlib::make_flag(&mut app);
    while app.next() {
        rollerlib::frame(&mut app, &mut game, flag);
    }
}
