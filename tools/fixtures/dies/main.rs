// For tools/check-rattlib-report.sh: a program that dies in its 20th frame, and with FANG_DIES=abort without unwinding; with
// FANG_DIES=missing it asks for a picture that is not there.
use rattlib::{App, Color};

fn main() {
    let mut app = App::new("dies", 160, 120);
    if std::env::var("FANG_DIES").map_or(false, |v| v == "missing") {
        app.load_image("build/no-such-picture.png");
    }
    while app.next() {
        app.clear(Color::BLACK);
        app.name("box").rect(10, 10, 20, 20, Color::RED);
        app.state_i("frame", app.frame());
        if app.frame() == 20 {
            if std::env::var("FANG_DIES").is_ok() {
                std::process::abort();
            }
            let list: Vec<i32> = Vec::new();
            println!("{}", list[app.frame() as usize]);
        }
    }
}
