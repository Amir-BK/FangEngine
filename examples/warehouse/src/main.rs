// Warehouse: one hall of textured models, as light makes it (fangray). README.md says where the models come from and how to get them.
//   warehouse                          a window: W A S D and the mouse walk and look (click first), Q and E down and up, Shift faster, 1-6 places
//                                      to look from, T the time of day, V the pixels drawn (as many as go smoothly, all, few), F the frames a second on or off, F11 the whole screen, Escape lets the mouse go, then ends
//   warehouse --picture OUT.png [--view NAME] [--size W H] [--frames N] [--hour 0-2] [--paths N] [--show N] [--walk] [--fps]      no window
//   --small       textures of half the size, for a card with little memory free (with either)
//   --hidden N    the window's program for N frames without showing it: walks, changes size and hour, and says how fast it was
//   FANG_ASSETS   the folder that holds baked/ (default: assets)
mod hall;

use fang::math::Vec3;
use fangray::tracer::{Quality, Tracer};
use std::time::Instant;

fn arg(args: &[String], name: &str) -> Option<String> {
    let i = args.iter().position(|a| a == name)?;
    args.get(i + 1).cloned()
}

fn number(args: &[String], name: &str, or: u32) -> u32 {
    arg(args, name).and_then(|s| s.parse().ok()).unwrap_or(or)
}

// A PNG without compression: nothing here needs a library for it.
fn write_png(path: &str, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb88320 ^ (c >> 1) } else { c >> 1 };
        }
        *t = c;
    }
    let mut out: Vec<u8> = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10];
    let mut chunk = |kind: &[u8], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let mut c = u32::MAX;
        for &b in kind.iter().chain(data) {
            c = table[((c ^ b as u32) & 255) as usize] ^ (c >> 8);
        }
        out.extend(kind);
        out.extend(data);
        out.extend((!c).to_be_bytes());
    };
    let mut head = Vec::new();
    head.extend(w.to_be_bytes());
    head.extend(h.to_be_bytes());
    head.extend([8, 2, 0, 0, 0]);
    chunk(b"IHDR", &head);
    let mut raw = Vec::with_capacity((w as usize * 3 + 1) * h as usize);
    for row in rgba.chunks_exact(w as usize * 4) {
        raw.push(0);
        for p in row.chunks_exact(4) {
            raw.extend(&p[..3]);
        }
    }
    let mut z = vec![0x78, 1];
    let n = raw.chunks(65535).count();
    for (i, c) in raw.chunks(65535).enumerate() {
        z.push((i + 1 == n) as u8);
        z.extend((c.len() as u16).to_le_bytes());
        z.extend((!(c.len() as u16)).to_le_bytes());
        z.extend(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for c in raw.chunks(5000) {
        for &x in c {
            a += x as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    z.extend((b << 16 | a).to_be_bytes());
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    std::fs::write(path, &out).map_err(|e| format!("{}: {}", path, e))
}

// Frames a second since the last look, and where the time of a frame went.
struct Pace {
    since: Instant,
    last: Instant,
    count: u32,
    slowest: f32,
    ours: [f32; 2], // on the card: tracing, the rest
}

impl Pace {
    fn new() -> Pace {
        Pace { since: Instant::now(), last: Instant::now(), count: 0, slowest: 0.0, ours: [0.0; 2] }
    }

    // After every frame; every half second it gives new lines to show.
    fn frame(&mut self, t: &Tracer, frames_kept: u32) -> Option<Vec<String>> {
        self.slowest = self.slowest.max(self.last.elapsed().as_secs_f32() * 1e3);
        self.last = Instant::now();
        self.count += 1;
        self.ours[0] += t.micros[0] / 1e3;
        self.ours[1] += t.micros[1..].iter().sum::<f32>() / 1e3;
        let s = self.since.elapsed().as_secs_f32();
        if s < 0.5 {
            return None;
        }
        let n = self.count as f32;
        let (ms, trace, rest) = (s * 1e3 / n, self.ours[0] / n, self.ours[1] / n);
        let kept = if t.still > 1 { format!("still: {} of {} frames added up", t.still.min(frames_kept), frames_kept) } else { "moving".to_string() };
        let lines = vec![
            format!("{:.0} fps   {:.1} ms a frame, slowest {:.0}", n / s, ms, self.slowest),
            format!("{:.1} ms our drawing (rays {:.1}, rest {:.1})", trace + rest, trace, rest),
            format!("{:.1} ms waiting (other programs, the screen)", (ms - trace - rest).max(0.0)),
            format!("{} x {} pixels   {}", t.width, t.height, kept),
        ];
        *self = Pace::new();
        Some(lines)
    }
}

const DONE: u32 = 6000; // frames after which a still picture is finished
#[cfg(windows)]
const FINISHED: &str = "the picture is finished; the card rests";

fn picture(args: &[String], dir: &str, small: bool, out: &str) -> Result<(), String> {
    let at = args.iter().position(|a| a == "--size");
    let size = |k: usize, or: u32| at.and_then(|i| args.get(i + k)).and_then(|s| s.parse().ok()).unwrap_or(or);
    let (w, h) = (size(1, 1920), size(2, 1080));
    let views = hall::views();
    let name = arg(args, "--view").unwrap_or("hall".to_string());
    let (_, mut view) = *views.iter().find(|x| x.0 == name).ok_or(format!("no view {}", name))?;
    let (frames, walk) = (number(args, "--frames", 300), args.iter().any(|a| a == "--walk"));
    let q = Quality { paths: number(args, "--paths", 1), bounces: number(args, "--bounces", 5), stops: 0.0, show: number(args, "--show", 0) };
    let t0 = Instant::now();
    let scene = hall::build(dir, small)?;
    let t1 = Instant::now();
    let mut t = Tracer::new(None, &scene, w, h)?;
    drop(scene);
    let t2 = Instant::now();
    println!("{}: {:.1} million triangles, read in {:.1} s, on the card in {:.1} s", t.gpu.name, t.triangles as f64 / 1e6, (t1 - t0).as_secs_f32(), (t2 - t1).as_secs_f32());
    let sky = hall::sky(number(args, "--hour", 0) as usize);
    // --walk: comes to the view from half a metre behind it, so the picture is one of a moving eye
    let end = view.eye;
    let (fps, mut pace) = (args.iter().any(|a| a == "--fps"), Pace::new());
    for i in 0..frames {
        if walk {
            let left = (frames - 1 - i) as f32 * 0.02;
            view.eye = end + Vec3::new(fang::math::sin(view.yaw), 0.0, fang::math::cos(view.yaw)) * left;
        }
        t.frame(&view, &sky, &q, None)?;
        if fps {
            if let Some(l) = pace.frame(&t, DONE) {
                t.label(&l, 1);
            }
        }
    }
    let data = t.read()?;
    let m = t.micros;
    println!("{} frames in {:.1} s; the last: trace {:.2} ms, steady {:.2}, smooth {:.2}, join {:.2}, glow {:.2}, show {:.2}", frames, t2.elapsed().as_secs_f32(), m[0] / 1e3, m[1] / 1e3, m[2] / 1e3, m[3] / 1e3, m[4] / 1e3, m[5] / 1e3);
    write_png(out, w, h, &data)
}

#[cfg(windows)]
fn play(dir: &str, small: bool, hidden: u32) -> Result<(), String> {
    use fang::host::*;
    use fangvk::window::Window;
    println!("reading the hall ...");
    let scene = hall::build(dir, small)?;
    let mut win = if hidden > 0 { Window::open_unmapped("Warehouse", 1920, 1080)? } else { Window::open("Warehouse", 1920, 1080)? };
    // no more pixels are drawn than the card can do while one walks; the rest is stretched
    let most = [1.7e6f32, 1e9, 0.8e6];
    let size = |win: &Window, most: f32| {
        let (w, h) = (win.size().0.max(8) as f32, win.size().1.max(8) as f32);
        let part = (most / (w * h)).sqrt().min(1.0);
        ((w * part) as u32, (h * part) as u32)
    };
    let mut part = 0;
    let (w, h) = size(&win, most[part]);
    let mut t = Tracer::new(Some((win.connection(), win.id())), &scene, w, h)?;
    drop(scene);
    println!("{}: {:.1} million triangles", t.gpu.name, t.triangles as f64 / 1e6);
    println!("click, then W A S D and the mouse; Q E down and up; Shift faster; 1-6 places; T the time of day; V smooth, all pixels or few; F the frames a second; F11; Escape");
    let views = hall::views();
    let mut view = views[0].1;
    let (mut hour, mut held, mut last, mut speed) = (0usize, 0u64, Instant::now(), Vec3::new(0.0, 0.0, 0.0));
    let (mut count, mut since, mut total) = (0u32, Instant::now(), 0u32);
    let (mut pace, mut shown) = (Pace::new(), true);
    while !win.closed() {
        win.poll()?;
        let mut keys = win.keys();
        if hidden > 0 {
            keys = if total % 200 < 120 { KEY_UP } else { 0 } | if total % 300 == 299 { KEY_T } else { 0 };
            if total == hidden / 2 {
                win.resize(1280, 720)?;
            }
            if total == hidden {
                break;
            }
        }
        total += 1;
        let new = keys & !held;
        held = keys;
        let on = |k: u64| keys & k != 0;
        let hit = |k: u64| new & k != 0;
        if hit(KEY_ESCAPE) {
            if win.captured() {
                win.set_capture(false);
            } else {
                break;
            }
        }
        if win.buttons() & 1 != 0 && !win.captured() && win.can_capture() {
            win.set_capture(true);
        }
        if win.take_fullscreen_toggle() {
            win.set_fullscreen(!win.fullscreen())?;
        }
        let dt = last.elapsed().as_secs_f32().min(0.1);
        last = Instant::now();
        let (mx, my, _) = win.take_mouse();
        if win.captured() {
            view.yaw -= mx as f32 * 0.0016;
            view.pitch = (view.pitch - my as f32 * 0.0016).clamp(-1.5, 1.5);
        }
        for (k, v) in [KEY_1, KEY_2, KEY_3, KEY_4, KEY_5, KEY_6].iter().zip(views.iter()) {
            if hit(*k) {
                view = v.1;
            }
        }
        if hit(KEY_T) {
            hour = (hour + 1) % 3;
        }
        if hit(KEY_F) {
            shown = !shown;
            // (what is added up so far stays)
            t.label(&if shown { vec![if t.still > DONE { FINISHED } else { "..." }.to_string()] } else { Vec::new() }, 1);
        }
        if hit(KEY_V) {
            part = (part + 1) % most.len();
        }
        // walking gathers way and loses it, so nothing jerks
        let (s, c) = (fang::math::sin(view.yaw), fang::math::cos(view.yaw));
        let (fwd, right) = (Vec3::new(-s, 0.0, -c), Vec3::new(c, 0.0, -s));
        let one = |a: bool| if a { 1.0f32 } else { 0.0 };
        let mut want = fwd * (one(on(KEY_UP)) - one(on(KEY_DOWN))) + right * (one(on(KEY_RIGHT)) - one(on(KEY_LEFT))) + Vec3::new(0.0, one(on(KEY_E)) - one(on(KEY_Q)), 0.0);
        if want.length() > 0.0 {
            want = want.normalized() * if on(KEY_THRUST) { 4.5 } else { 1.6 };
        }
        speed = speed + (want - speed) * (1.0 - (-dt * 9.0).exp());
        if speed.length() < 0.004 {
            speed = Vec3::new(0.0, 0.0, 0.0);
        }
        let p = view.eye + speed * dt;
        view.eye = Vec3::new(p.x.clamp(-7.7, 7.7), p.y.clamp(0.15, 6.0), p.z.clamp(-11.7, 11.7));
        let (w, h) = win.size();
        let (rw, rh) = size(&win, most[part]);
        if w > 0 && h > 0 {
            t.resize(rw, rh)?;
        }
        if t.still > DONE && hidden == 0 {
            // the picture is done: the card may rest
            std::thread::sleep(std::time::Duration::from_millis(15));
            if (view.eye - p).length() == 0.0 && new == 0 && rw == t.width {
                let same = t.unchanged(&view, &hall::sky(hour));
                if same {
                    pace = Pace::new();
                    continue;
                }
            }
        }
        if shown && t.still == DONE {
            t.label(&[FINISHED.to_string()], 1);
        }
        let q = Quality { paths: 1, bounces: 4, stops: 0.0, show: 0 };
        if !t.frame(&view, &hall::sky(hour), &q, Some((w.max(0) as u32, h.max(0) as u32)))? {
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        if let Some(l) = pace.frame(&t, DONE) {
            if shown && t.still <= DONE {
                t.label(&l, if h > 1500 { 2 } else { 1 });
            }
        }
        count += 1;
        if since.elapsed().as_secs_f32() > 5.0 {
            println!("{:.0} frames a second at {} x {}; tracing {:.1} ms, the rest {:.1} ms", count as f32 / since.elapsed().as_secs_f32(), rw, rh, t.micros[0] / 1e3, t.micros[1..].iter().sum::<f32>() / 1e3);
            count = 0;
            since = Instant::now();
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn play(_dir: &str, _small: bool, _hidden: u32) -> Result<(), String> {
    Err("the window is there on Windows only; --picture works everywhere there is a card with ray cores".to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = format!("{}/baked", std::env::var("FANG_ASSETS").unwrap_or("assets".to_string()));
    let small = args.iter().any(|a| a == "--small");
    let r = match arg(&args, "--picture") {
        Some(out) => picture(&args, &dir, small, &out),
        None => play(&dir, small, number(&args, "--hidden", 0)),
    };
    if let Err(e) = r {
        eprintln!("error: {}", e);
        std::process::exit(1);
    }
}
