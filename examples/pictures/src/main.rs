// Every picture call of rattlib, in software: the pages are in examples/pictureslib.
//   build/pictures-rustc --run examples/pictures/play.txt

fn main() {
    let mut app = rattlib::App::new("pictures", 320, 180);
    let mut scene = pictureslib::make(&mut app);
    while app.next() {
        pictureslib::frame(&mut app, &mut scene);
    }
}
