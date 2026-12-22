// The pages of examples/pictures on Vulkan. After each frame it says on stderr how many of its pixels Vulkan drew otherwise than
// the software renderer; tools/check-rattlib.sh --vk holds that to account.
//   build/picturesvk-rustc --run examples/pictures/play.txt

fn main() {
    let mut app = rattlib_vk::app("pictures", 320, 180);
    let mut scene = pictureslib::make(&mut app);
    let mut page = 0;
    let mut frame = 0;
    while app.next() {
        // the frame before this one is finished now
        if frame > 0 {
            eprintln!("differs frame={} page={} pixels={}", frame, page, app.renderer_difference());
        }
        pictureslib::frame(&mut app, &mut scene);
        frame = app.frame();
        page = if scene.page() == 1 { 1 } else { 2 };
    }
    eprintln!("differs frame={} page={} pixels={}", frame, page, app.renderer_difference());
}
