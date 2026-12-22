// Every picture call of rattlib, in software: the pages are in examples/pictureslib. Space turns the page; enter loads a picture
// file that is not there, which ends the program with status 2 (tools/check-rattlib.sh sees that it does).
//   build/pictures-rustc --run examples/pictures/play.txt

fn main() {
    let mut app = rattlib::App::new("pictures", 320, 180);
    let mut scene = pictureslib::make(&mut app);
    while app.next() {
        pictureslib::frame(&mut app, &mut scene);
        if app.pressed(rattlib::Key::Enter) {
            app.load_image("build/no-such-picture.png");
        }
    }
}
