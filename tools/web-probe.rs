// web-probe - the browser host side without the graphics, for tools/check-web-host.mjs (tools/build-web.sh builds it to
// build/web/probe.wasm): it says what it sees of its environment, its files and the key table, then in every frame what the window's
// poll got, and hands the sound device what it asks for. A middle click asks for the capture; Escape ends the run.

use fang::host::*;
use fangvk::window::{self, Window};

fn main() {
    let keys: [(&str, u64); 44] = [
        ("LEFT", KEY_LEFT), ("RIGHT", KEY_RIGHT), ("UP", KEY_UP), ("DOWN", KEY_DOWN), ("THRUST", KEY_THRUST), ("FIRE", KEY_FIRE), ("RESTART", KEY_RESTART), ("BRAKE", KEY_BRAKE),
        ("C", KEY_C), ("Q", KEY_Q), ("E", KEY_E), ("LESS", KEY_LESS), ("MORE", KEY_MORE), ("O", KEY_O), ("T", KEY_T), ("ESCAPE", KEY_ESCAPE),
        ("F", KEY_F), ("G", KEY_G), ("R", KEY_R), ("V", KEY_V), ("B", KEY_B), ("1", KEY_1), ("2", KEY_2), ("3", KEY_3), ("4", KEY_4),
        ("TAB", KEY_TAB), ("PAGE_UP", KEY_PAGE_UP), ("PAGE_DOWN", KEY_PAGE_DOWN), ("COMMA", KEY_COMMA), ("PERIOD", KEY_PERIOD), ("CTRL", KEY_CTRL),
        ("A", KEY_A), ("D", KEY_D), ("I", KEY_I), ("5", KEY_5), ("6", KEY_6), ("7", KEY_7), ("8", KEY_8), ("9", KEY_9), ("M", KEY_M), ("F2", KEY_F2), ("Z", KEY_Z), ("Alt", KEY_ALT),
        ("BUTTON_LEFT", BUTTON_LEFT as u64),
    ];
    for (name, bit) in keys.iter() {
        println!("key {} {}", name, bit);
    }
    println!("env {}", std::env::var("FANG_PROBE").unwrap_or_default());
    match std::fs::read_to_string("sounds/wind.patch") {
        Ok(t) => println!("file {}", t.len()),
        Err(e) => println!("file error {}", e),
    }
    println!("missing {}", std::fs::read_to_string("sounds/none").is_err());
    let wrote = std::fs::write("kept.txt", "first").is_ok() && std::fs::write("kept.txt", "2nd").is_ok();
    println!("wrote {} {}", wrote, std::fs::read_to_string("kept.txt").unwrap_or_default());
    eprintln!("probe: a line on stderr");
    let started = std::time::Instant::now();
    let mut window = match Window::open("probe", 640, 400) {
        Ok(w) => w,
        Err(e) => {
            println!("no window: {}", e);
            return;
        }
    };
    println!("opened {}x{} resized {}", window.size().0, window.size().1, window.take_resized());
    let mut sound = fangsound::Device::open_stereo(false);
    let mut frame = 0;
    window::run(Box::new(move || {
        if window.poll().is_err() {
            return false;
        }
        frame += 1;
        let keys = window.keys();
        if window.buttons() & BUTTON_MIDDLE != 0 && !window.captured() {
            window.set_capture(true);
        }
        let (dx, dy, wheel) = window.take_mouse();
        let typed: Vec<u32> = window.take_typed().chars().map(|c| c as u32).collect();
        println!("frame {} keys {} buttons {} mouse {} {} {} size {}x{} resized {} captured {} cursor {} {} typed {:?} clock {}", frame, keys, window.buttons(), dx, dy, wheel, window.size().0, window.size().1, window.take_resized(), window.captured(), window.cursor().0, window.cursor().1, typed, started.elapsed().as_secs_f64() >= 0.0);
        if let Some(d) = sound.as_mut() {
            if let Some(n) = d.wanted() {
                d.push(&vec![1000i16; 2 * n]);
                println!("sound {}", n);
            }
        }
        keys & KEY_ESCAPE == 0
    }));
}
