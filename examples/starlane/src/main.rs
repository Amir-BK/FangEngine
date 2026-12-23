// Starlane: 3D neon space trench shooter & ring runner on rattlib (software renderer).
// Arrows/WASD steer and climb/dive, Space fires, Shift boosts, Enter restarts.
// The game lives in examples/starlanelib, which examples/starlanevk plays on Vulkan.
//   build/starlane-rustc --run examples/starlane/play.txt

use rattlib::App;

fn main() {
    let mut app = App::new("starlane", starlanelib::W, starlanelib::H);
    let assets = starlanelib::make_assets(&mut app);
    let mut game = starlanelib::Game::new();
    while app.next() {
        starlanelib::frame(&mut app, &assets, &mut game);
    }
}
