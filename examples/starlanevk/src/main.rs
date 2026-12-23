// Starlane on Vulkan: shares examples/starlanelib with examples/starlane; only the App line differs.
//   build/starlanevk-rustc --window                                  (a window; arrows/WASD, Space, Shift, Enter, Escape)
//   build/starlanevk-rustc --run examples/starlane/play.txt          (offscreen)

fn main() {
    let mut app = rattlib_vk::app("starlane", starlanelib::W, starlanelib::H);
    let assets = starlanelib::make_assets(&mut app);
    let mut game = starlanelib::Game::new();
    while app.next() {
        starlanelib::frame(&mut app, &assets, &mut game);
    }
}
