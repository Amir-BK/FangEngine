// rattlib's own checks: one PASS or FAIL a line, "ALL PASS" last, status 1 if anything failed. The text is the same in every
// run and every build. Every warning has a case that triggers it and one close by that does not.

use fang::frame::Framebuffer;
use fang::host::Input;
use rattlib::backend::{Backend, Waiting};
use rattlib::image::ImageId;
use rattlib::inflate::unzlib;
use rattlib::list::{Assets, DrawList};
use rattlib::png::decode;
use rattlib::raster::Screen;
use rattlib::*;

const W: i32 = 320;
const H: i32 = 180;

struct Tally {
    failed: u32,
}

impl Tally {
    fn check(&mut self, name: &str, ok: bool) {
        if ok {
            println!("PASS {}", name);
        } else {
            println!("FAIL {}", name);
            self.failed += 1;
        }
    }

    // As check, showing the text that was looked at when it fails.
    fn text(&mut self, name: &str, ok: bool, text: &str) {
        self.check(name, ok);
        if !ok {
            for line in text.lines() {
                println!("    | {}", line);
            }
        }
    }
}

// Plays `script`, drawing each frame with `draw`.
fn play<F: Fn(&mut App)>(script: &str, draw: F) -> App {
    let mut app = App::captured("check", W, H, script);
    while app.next() {
        draw(&mut app);
    }
    app
}

// One frame, then `look`; a black screen and the camera at (0, 0, 10) looking at the origin.
fn shot<F: Fn(&mut App)>(draw: F) -> App {
    play("wait 1\nlook", |app: &mut App| {
        app.clear(Color::BLACK);
        app.camera_look(vec3(0.0, 0.0, 10.0), Vec3::ZERO);
        draw(app);
    })
}

fn has_line(app: &App, start: &str) -> bool {
    app.output().lines().any(|l| l.starts_with(start))
}

fn warned(app: &App) -> bool {
    has_line(app, "warn ")
}

// The warning line that starts so is there; the run nearby has no warning at all.
fn pair(t: &mut Tally, name: &str, start: &str, bad: &App, good: &App) {
    t.text(&format!("warning: {}", name), has_line(bad, start), &bad.output());
    t.text(&format!("no warning: {}", name), !warned(good), &good.output());
}

fn warnings(t: &mut Tally) {
    let w = Color::WHITE;
    pair(
        t,
        "behind the camera",
        "warn frame=1 name=ball behind the camera: it is at (0.0, 0.0, 12.0), the camera is at (0.0, 0.0, 10.0) looking towards (0.00, 0.00, -1.00)",
        &shot(|a| a.name("ball").sphere(vec3(0.0, 0.0, 12.0), 1.0, w)),
        &shot(|a| a.name("ball").sphere(vec3(0.0, 0.0, 8.0), 1.0, w)),
    );
    pair(
        t,
        "outside the screen (2D)",
        "warn frame=1 name=box outside the screen: it covers x 320..330 y 10..20 on a 320x180 screen",
        &shot(|a| a.name("box").rect(320, 10, 10, 10, w)),
        &shot(|a| a.name("box").rect(319, 10, 10, 10, w)),
    );
    pair(
        t,
        "outside the screen (3D)",
        "warn frame=1 name=ball outside the screen: it is at (30.0, 0.0, 0.0)",
        &shot(|a| a.name("ball").sphere(vec3(30.0, 0.0, 0.0), 1.0, w)),
        &shot(|a| a.name("ball").sphere(vec3(10.5, 0.0, 0.0), 1.0, w)),
    );
    pair(
        t,
        "smaller than a pixel (3D)",
        "warn frame=1 name=dot smaller than a pixel: it covers no whole pixel",
        &shot(|a| a.name("dot").sphere(Vec3::ZERO, 0.001, w)),
        &shot(|a| a.name("dot").sphere(Vec3::ZERO, 0.2, w)),
    );
    pair(
        t,
        "smaller than a pixel (2D)",
        "warn frame=1 name=bar smaller than a pixel",
        &shot(|a| {
            a.rect(0, 0, 5, 5, w);
            a.name("bar").rect(10, 10, 0, 5, w)
        }),
        &shot(|a| a.name("bar").rect(10, 10, 1, 5, w)),
    );
    pair(
        t,
        "hidden by one named thing",
        "warn frame=1 name=coin hidden: every one of its 400 pixels is covered by \"panel\"",
        &shot(|a| {
            a.name("coin").rect(10, 10, 20, 20, w);
            a.name("panel").rect(0, 0, 100, 100, Color::RED)
        }),
        &shot(|a| {
            a.name("coin").rect(10, 10, 20, 20, w);
            a.name("panel").rect(0, 0, 29, 100, Color::RED)
        }),
    );
    pair(
        t,
        "hidden in 3D",
        "warn frame=1 name=small hidden:",
        &shot(|a| {
            a.name("small").cube(vec3(0.0, 0.0, -3.0), vec3(1.0, 1.0, 1.0), w);
            a.name("big").cube(Vec3::ZERO, vec3(4.0, 4.0, 1.0), Color::RED)
        }),
        &shot(|a| {
            a.name("small").cube(vec3(3.0, 0.0, -3.0), vec3(1.0, 1.0, 1.0), w);
            a.name("big").cube(Vec3::ZERO, vec3(4.0, 4.0, 1.0), Color::RED)
        }),
    );
    let inside = shot(|a| a.name("room").cube(vec3(0.0, 0.0, 10.0), vec3(4.0, 4.0, 4.0), w));
    pair(t, "camera inside a solid", "warn frame=1 name=room hidden: the camera is inside it", &inside, &shot(|a| a.name("room").cube(Vec3::ZERO, vec3(4.0, 4.0, 4.0), w)));
    let zero = 0.0f32;
    let nan = zero / zero;
    pair(
        t,
        "not a number",
        "warn frame=1 name=ball not a number: sphere got position (NaN, 0, 0)",
        &shot(|a| {
            a.rect(0, 0, 5, 5, w);
            a.name("ball").sphere(vec3(nan, 0.0, 0.0), 1.0, w)
        }),
        &shot(|a| a.name("ball").sphere(Vec3::ZERO, 1.0, w)),
    );
    let bad = shot(|a| {
        a.rect(0, 0, 5, 5, w);
        a.state_f("speed", 1.0 / zero);
    });
    pair(t, "not a number in the state", "warn frame=1 name=speed not a number: state value speed is inf", &bad, &shot(|a| {
        a.rect(0, 0, 5, 5, w);
        a.state_f("speed", 1.0);
    }));
    pair(
        t,
        "text past the edge",
        "warn frame=1 name=title text past the edge: \"HELLO\" covers x 300..358 y 10..24 on a 320x180 screen",
        &shot(|a| a.name("title").text(300, 10, 2, w, "HELLO")),
        &shot(|a| {
            let x = 320 - a.text_width("HELLO", 2);
            a.name("title").text(x, 10, 2, w, "HELLO")
        }),
    );
    let ordered = shot(|a| a.name("box").rect(10, 10, 10, 10, w));
    let early = play("wait 1", |a: &mut App| {
        a.name("box").rect(10, 10, 10, 10, w);
        a.clear(Color::BLACK);
        a.rect(0, 0, 5, 5, w);
    });
    pair(t, "drawn before clear", "warn frame=1 name=box drawn before clear: rect was drawn before clear()", &early, &ordered);
    let never = play("wait 1", |a: &mut App| a.name("box").rect(10, 10, 10, 10, w));
    pair(t, "no clear at all", "warn frame=1 name=box drawn before clear: this frame never called clear()", &never, &ordered);
    pair(
        t,
        "name used twice",
        "warn frame=1 name=coin name used twice",
        &shot(|a| {
            a.name("coin").rect(10, 10, 10, 10, w);
            a.name("coin").rect(30, 10, 10, 10, w)
        }),
        &shot(|a| {
            a.name_i("coin", 1).rect(10, 10, 10, 10, w);
            a.name_i("coin", 2).rect(30, 10, 10, 10, w)
        }),
    );
    let changes = play("wait 2", |a: &mut App| {
        a.clear(Color::BLACK);
        a.rect(0, 0, 5, 5, w);
        if a.frame() == 1 {
            a.state_i("x", 1);
        } else {
            a.state_f("x", 1.0);
        }
    });
    let stays = play("wait 2", |a: &mut App| {
        a.clear(Color::BLACK);
        a.rect(0, 0, 5, 5, w);
        a.state_i("x", a.frame());
    });
    pair(t, "state changed type", "warn frame=2 name=x state changed type: it was int and is now float", &changes, &stays);
    pair(t, "nothing drawn", "warn frame=1 nothing drawn:", &shot(|_a| {}), &shot(|a| a.rect(0, 0, 1, 1, w)));
    pair(
        t,
        "missing character",
        "warn frame=1 name=s missing character: the font has no '@' (in \"a@b\")",
        &shot(|a| a.name("s").text(5, 5, 1, w, "a@b")),
        &shot(|a| a.name("s").text(5, 5, 1, w, "A=b (c_d) 100% #1 [ok]; 'q' \"r\" *<>+-!?/.,:")),
    );
    pair(
        t,
        "bad argument: negative size",
        "warn frame=1 name=box bad argument: rect(x=10, y=10, w=-5, h=10)",
        &shot(|a| {
            a.rect(0, 0, 5, 5, w);
            a.name("box").rect(10, 10, -5, 10, w)
        }),
        &shot(|a| {
            a.rect(0, 0, 5, 5, w);
            a.rect(10, 10, 0, 10, w)
        }),
    );
    pair(
        t,
        "bad argument: name with no draw",
        "warn frame=1 name=ghost bad argument: name(\"ghost\") was not followed by a draw call",
        &shot(|a| {
            a.rect(0, 0, 5, 5, w);
            a.name("ghost");
        }),
        &shot(|a| {
            a.name("ghost");
            a.rect(0, 0, 5, 5, w)
        }),
    );
    pair(
        t,
        "bad argument: turn on 2D",
        "warn frame=1 name=- bad argument: turn() before rect",
        &shot(|a| a.turn(1.0, 0.0, 0.0).rect(0, 0, 5, 5, w)),
        &shot(|a| a.turn(1.0, 0.0, 0.0).cube(Vec3::ZERO, vec3(1.0, 1.0, 1.0), w)),
    );
    let mut early_draw = App::captured("check", W, H, "wait 1");
    early_draw.name("title").text(8, 8, 1, w, "HI");
    while early_draw.next() {
        early_draw.clear(Color::BLACK);
        early_draw.rect(0, 0, 5, 5, w);
    }
    pair(t, "bad argument: drawn before the first next", "warn frame=0 name=title bad argument: text was called before the first app.next()", &early_draw, &ordered);
    pair(
        t,
        "bad argument: an empty text with a name",
        "warn frame=1 name=message bad argument: text(\"\") draws nothing",
        &shot(|a| {
            a.rect(0, 0, 5, 5, w);
            a.name("message").text(5, 5, 1, w, "")
        }),
        &shot(|a| {
            a.rect(0, 0, 5, 5, w);
            a.text(5, 5, 1, w, "")
        }),
    );
    let twice = play("wait 3", |a: &mut App| {
        a.clear(Color::BLACK);
        a.rect(0, 0, 5, 5, w);
        a.name("long").text(300, 0, 2, w, "LONG");
    });
    let lines = twice.output().lines().filter(|l| l.starts_with("warn ")).count();
    t.text("a repeated warning is said once, then counted", lines == 2 && has_line(&twice, "warn name=long text past the edge: in 3 frames, first 1, last 3"), &twice.output());
    t.text("warnings alone do not fail a run", twice.status() == 0 && has_line(&twice, "done frames=3 checks=0 expects=0 failed=0 warnings=1 "), &twice.output());
}

// Leaving the view is ordinary play. Only what was never visible in the whole run is a mistake, and that is said at its end.
fn never_visible(t: &mut Tally) {
    let w = Color::WHITE;
    let moving = |from: i32, step: i32| {
        play("wait 3\nlook\nwait 1", |a: &mut App| {
            a.clear(Color::BLACK);
            a.rect(0, 0, 5, 5, w);
            a.name("thing").rect(from + step * a.frame(), 0, 5, 5, w);
        })
    };
    let leaves = moving(270, 20);
    t.text("a thing that leaves the view is no warning", !warned(&leaves) && has_line(&leaves, "see frame=3 name=thing kind=rect visible=0% why=off_screen"), &leaves.output());
    let comes = moving(380, -20);
    t.text("a thing that comes into view is no warning", !warned(&comes) && has_line(&comes, "see frame=3 name=thing kind=rect visible=0% why=off_screen"), &comes.output());
    let never = moving(400, 1);
    let line = "warn frame=1 name=thing outside the screen: it covers x 401..406 y 0..5 on a 320x180 screen; move it or turn the camera (never visible, drawn in 4 frames)";
    t.text("a thing that is never visible is one warning, at the end", has_line(&never, line) && never.output().lines().filter(|l| l.starts_with("warn ")).count() == 1, &never.output());
    let under = shot(|a| {
        a.name("coin").rect(10, 10, 20, 20, w);
        a.rect(0, 0, 100, 100, Color::RED)
    });
    t.text("a thing under one without a name is a warning", has_line(&under, "warn frame=1 name=coin hidden: every one of its 400 pixels is covered by a call without a name"), &under.output());
}

fn collisions(t: &mut Tally) {
    let r = Rect::new(10.0, 10.0, 20.0, 10.0);
    t.check("point_in_rect", point_in_rect(vec2(10.0, 20.0), r) && !point_in_rect(vec2(30.5, 15.0), r));
    t.check("point_in_circle", point_in_circle(vec2(3.0, 4.0), vec2(0.0, 0.0), 5.0) && !point_in_circle(vec2(3.1, 4.0), vec2(0.0, 0.0), 5.0));
    t.check("rects_touch", rects_touch(r, Rect::new(30.0, 0.0, 5.0, 10.0)) && !rects_touch(r, Rect::new(31.0, 10.0, 5.0, 5.0)));
    t.check("circles_touch", circles_touch(vec2(0.0, 0.0), 2.0, vec2(5.0, 0.0), 3.0) && !circles_touch(vec2(0.0, 0.0), 2.0, vec2(5.1, 0.0), 3.0));
    t.check("circle_rect_touch", circle_rect_touch(vec2(33.0, 24.0), 5.0, r) && !circle_rect_touch(vec2(34.0, 24.0), 5.0, r));
    let two = vec3(2.0, 2.0, 2.0);
    t.check("point_in_box", point_in_box(vec3(1.0, -1.0, 0.0), Vec3::ZERO, two) && !point_in_box(vec3(1.1, 0.0, 0.0), Vec3::ZERO, two));
    t.check("point_in_sphere", point_in_sphere(vec3(0.0, 2.0, 0.0), Vec3::ZERO, 2.0) && !point_in_sphere(vec3(0.0, 2.1, 0.0), Vec3::ZERO, 2.0));
    t.check("spheres_touch", spheres_touch(Vec3::ZERO, 1.0, vec3(0.0, 0.0, 2.0), 1.0) && !spheres_touch(Vec3::ZERO, 1.0, vec3(0.0, 0.0, 2.1), 1.0));
    t.check("boxes_touch", boxes_touch(Vec3::ZERO, two, vec3(2.0, 0.0, 0.0), two) && !boxes_touch(Vec3::ZERO, two, vec3(2.1, 0.0, 0.0), two));
    t.check("sphere_box_touch", sphere_box_touch(vec3(0.0, 1.5, 0.0), 0.5, Vec3::ZERO, two) && !sphere_box_touch(vec3(1.4, 1.4, 0.0), 0.5, Vec3::ZERO, two));
    let z = vec3(0.0, 0.0, -2.0);
    let near = |a: Option<f32>, d: f32| match a {
        Some(v) => (v - d).abs() < 0.001,
        None => false,
    };
    t.check("ray_sphere", near(ray_sphere(vec3(0.0, 0.0, 10.0), z, Vec3::ZERO, 2.0), 8.0) && ray_sphere(vec3(3.0, 0.0, 10.0), z, Vec3::ZERO, 2.0).is_none() && ray_sphere(vec3(0.0, 0.0, -10.0), z, Vec3::ZERO, 2.0).is_none());
    t.check("ray_box", near(ray_box(vec3(0.0, 0.0, 10.0), z, Vec3::ZERO, two), 9.0) && near(ray_box(Vec3::ZERO, z, Vec3::ZERO, two), 0.0) && ray_box(vec3(1.5, 0.0, 10.0), z, Vec3::ZERO, two).is_none() && ray_box(vec3(0.0, 0.0, 10.0), Vec3::ZERO, Vec3::ZERO, two).is_none());
}

// A script that does not parse runs nothing and says the line and what was expected.
fn bad_script(t: &mut Tally, name: &str, script: &str, start: &str) {
    let app = play(script, |a: &mut App| a.clear(Color::BLACK));
    t.text(&format!("script: {}", name), app.status() == 2 && has_line(&app, start) && !has_line(&app, "done"), &app.output());
}

fn keys_word(app: &App, key: Key) -> &'static str {
    if app.pressed(key) {
        "P"
    } else if app.released(key) {
        "R"
    } else if app.down(key) {
        "d"
    } else {
        "."
    }
}

fn scripts(t: &mut Tally) {
    bad_script(t, "unknown step", "wait 1\njump 3", "script line 2: \"jump\" is not a step or a key: expected KEYS FRAMES, wait FRAMES, mouse DX DY FRAMES [KEYS]");
    bad_script(t, "not a number of frames", "# c\n\nwait ten", "script line 3: \"ten\" is not a number of frames");
    bad_script(t, "no frames", "right", "script line 1: expected: right FRAMES");
    bad_script(t, "short mouse step", "mouse 1 2", "script line 1: expected: mouse DX DY FRAMES [KEYS]");
    bad_script(t, "wrong shot name", "wait 1\nshot a.jpg", "script line 2: expected: shot FILE.png");
    bad_script(t, "expect before any frame", "expect x 1", "script line 1: no frame has run yet");
    bad_script(t, "expect with no value", "wait 1\nexpect x", "script line 2: expected: expect NAME VALUE");

    // the keys of each frame, read back through down, pressed and released
    let app = play("wait 1\nright+space 2 # held\nright 1\nwait 1\nprint", |a: &mut App| {
        a.clear(Color::BLACK);
        a.rect(0, 0, 5, 5, Color::WHITE);
        let s = format!("{}{}", keys_word(a, Key::Right), keys_word(a, Key::Space));
        a.state_s(&format!("f{}", a.frame()), &s);
    });
    t.text("script: held, pressed and released keys", has_line(&app, "state frame=5 f1=\"..\" f2=\"PP\" f3=\"dd\" f4=\"dR\" f5=\"R.\""), &app.output());

    let app = play("mouse 5 -2 2 mouse_left\nwheel -1 1\nmouse 0 0 1 up\nprint", |a: &mut App| {
        a.clear(Color::BLACK);
        a.rect(0, 0, 5, 5, Color::WHITE);
        let s = format!("{} {} {} {} {} {}", a.mouse_dx(), a.mouse_dy(), a.mouse_wheel(), a.mouse_down(Mouse::Left), a.mouse_pressed(Mouse::Left), a.down(Key::Up));
        a.state_s(&format!("f{}", a.frame()), &s);
    });
    t.text(
        "script: mouse motion, wheel and buttons",
        has_line(&app, "state frame=4 f1=\"5 -2 0 true true false\" f2=\"5 -2 0 true false false\" f3=\"0 0 -1 false false false\" f4=\"0 0 0 false false true\""),
        &app.output(),
    );

    let app = play("wait 1\nprint", |a: &mut App| {
        a.clear(Color::BLACK);
        a.rect(0, 0, 5, 5, Color::WHITE);
        let k = (a.down(Key::Num1), a.down(Key::PageUp), a.down(Key::Comma));
        a.state_b("any", k.0 || k.1 || k.2);
    });
    t.check("script: nothing held in wait", has_line(&app, "state frame=1 any=false"));
    let app = play("1+pageup+comma 1\nprint", |a: &mut App| {
        a.clear(Color::BLACK);
        a.rect(0, 0, 5, 5, Color::WHITE);
        a.state_b("all", a.down(Key::Num1) && a.down(Key::PageUp) && a.down(Key::Comma));
    });
    t.text("script: digit and page keys", has_line(&app, "state frame=1 all=true"), &app.output());

    let world = |a: &mut App| {
        a.clear(Color::BLACK);
        a.rect(0, 0, 5, 5, Color::WHITE);
        a.state_i("n", a.frame());
        a.state_f("x", (a.frame() as f32) * 0.1);
        a.state_b("on", true);
        a.state_s("who", "a b");
    };
    let good = play("wait 3\nexpect n 3\nexpect n >= 3\nexpect n != 4\nexpect x 0.3\nexpect x > 0.29\nexpect x <= 0.3001\nexpect on true\nexpect who \"a b\"\nprint", world);
    t.text("script: expects that hold", good.status() == 0 && has_line(&good, "done frames=3 checks=0 expects=8 failed=0 warnings=0 "), &good.output());
    t.text("state line", has_line(&good, "state frame=3 n=3 x=0.300 on=true who=\"a b\""), &good.output());
    let bad = play("wait 2\nexpect n 3\nexpect x > 2.5\nexpect speed 1\nexpect on 1\nwait 1", world);
    t.text("script: a failed expect", has_line(&bad, "fail frame=2 line=2 expect=\"n 3\" got n=2"), &bad.output());
    t.text("script: a failed comparison", has_line(&bad, "fail frame=2 line=3 expect=\"x > 2.5\" got x=0.200"), &bad.output());
    t.text("script: an unknown state name lists the known ones", has_line(&bad, "fail frame=2 line=4 expect=\"speed 1\" got nothing: there is no state value speed; the program's state values are: n x on who"), &bad.output());
    t.text("script: a wrong kind of value", has_line(&bad, "fail frame=2 line=5 expect=\"on 1\" got on=true: a bool is compared"), &bad.output());
    t.text("script: the run goes on after a failure and fails", bad.status() == 1 && has_line(&bad, "done frames=3 checks=0 expects=4 failed=4 "), &bad.output());

    let checked = play("wait 5", |a: &mut App| {
        a.clear(Color::BLACK);
        a.rect(0, 0, 5, 5, Color::WHITE);
        a.check(a.frame() < 3, "early");
        a.check(true, "always");
    });
    t.text("check: said once with the frame, then counted", has_line(&checked, "fail frame=3 check=\"early\"") && has_line(&checked, "fail check=\"early\": in 3 frames, first 3, last 5"), &checked.output());
    t.text("check: the run fails", checked.status() == 1 && has_line(&checked, "done frames=5 checks=2 expects=0 failed=1 "), &checked.output());

    let mut early = App::captured("check", W, H, "wait 10\nprint");
    while early.next() {
        early.clear(Color::BLACK);
        early.rect(0, 0, 5, 5, Color::WHITE);
        if early.frame() == 4 {
            break;
        }
    }
    early.abandon();
    t.text("script: leaving the loop early fails", early.status() == 1 && has_line(&early, "fail frame=4 the program left its loop with 6 script frames still to play"), &early.output());
    let mut last = App::captured("check", W, H, "wait 4\nprint");
    while last.next() {
        last.clear(Color::BLACK);
        last.rect(0, 0, 5, 5, Color::WHITE);
        if last.frame() == 4 {
            break;
        }
    }
    last.abandon();
    t.text("script: leaving at the last frame still answers", last.status() == 0 && has_line(&last, "state frame=4"), &last.output());
}

// `look` against the picture: the box and the pixel count of one white shape on black are those of the pixels that are not black.
fn matches<F: Fn(&mut App)>(t: &mut Tally, name: &str, draw: F) {
    let app = shot(|a| draw(a));
    let (mut x0, mut y0, mut x1, mut y1, mut n) = (W, H, 0, 0, 0u32);
    for y in 0..H {
        for x in 0..W {
            let c = app.pixel(x, y);
            if c.r != 0 || c.g != 0 || c.b != 0 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
                n += 1;
            }
        }
    }
    let ok = match app.seen("s") {
        Some(s) => n > 0 && s.x == x0 && s.y == y0 && s.w == x1 - x0 && s.h == y1 - y0 && s.pixels == n && s.shown == n && s.visible == 100,
        None => false,
    };
    t.text(&format!("see: the box of {} is the box of its pixels", name), ok, &app.output());
}

fn pictures(t: &mut Tally) {
    let w = Color::WHITE;
    matches(t, "a rect", |a| a.name("s").rect(10, 20, 30, 40, w));
    matches(t, "a rect off two edges", |a| a.name("s").rect(-10, 170, 30, 40, w));
    matches(t, "a rect outline", |a| a.name("s").rect_outline(10, 20, 30, 40, w));
    matches(t, "a line", |a| a.name("s").line(10, 100, 200, 30, w));
    matches(t, "a line from far away", |a| a.name("s").line(-100000, -50000, 160, 90, w));
    matches(t, "a circle", |a| a.name("s").circle(100, 90, 17, w));
    matches(t, "a triangle", |a| a.name("s").triangle(10, 10, 90, 30, 40, 80, w));
    matches(t, "a text", |a| a.name("s").text(20, 30, 3, w, "HI 42"));
    matches(t, "a number", |a| a.name("s").number(20, 30, 2, w, -705));
    matches(t, "a cube", |a| a.name("s").cube(vec3(1.0, 0.5, 0.0), vec3(2.0, 1.0, 1.0), w));
    matches(t, "a turned cube", |a| a.turn(0.7, 0.3, 0.2).name("s").cube(Vec3::ZERO, vec3(3.0, 1.0, 1.0), w));
    matches(t, "a sphere", |a| a.name("s").sphere(vec3(-1.0, 0.0, 0.0), 1.5, w));
    matches(t, "a cylinder", |a| a.name("s").cylinder(Vec3::ZERO, 1.0, 3.0, w));
    matches(t, "a cone", |a| a.name("s").cone(Vec3::ZERO, 1.0, 2.0, w));
    matches(t, "a plane", |a| a.name("s").plane(vec3(0.0, -2.0, 0.0), 4.0, 4.0, w));
    matches(t, "a plane seen from below", |a| a.name("s").plane(vec3(0.0, 2.0, 0.0), 4.0, 4.0, w));
    matches(t, "a grid", |a| a.name("s").grid(vec3(0.0, -2.0, 0.0), 4, 1.0, w));
    matches(t, "a 3D line", |a| a.name("s").line3d(vec3(-3.0, -1.0, 0.0), vec3(3.0, 2.0, -4.0), w));
    matches(t, "a floor under the camera", |a| a.name("s").plane(vec3(0.0, -2.0, 0.0), 500.0, 500.0, w));
    matches(t, "a mesh in either winding", |a| {
        let m = a.mesh(&[vec3(0.0, 0.0, 0.0), vec3(0.0, 2.0, 0.0), vec3(2.0, 0.0, 0.0), vec3(0.0, 0.0, 0.0), vec3(-2.0, 0.0, 0.0), vec3(0.0, -2.0, 0.0)]);
        a.name("s").draw_mesh(m, Vec3::ZERO, 1.0, w)
    });

    // half covered: exactly half of the pixels are left
    let half = shot(|a| {
        a.name("s").rect(10, 10, 40, 40, w);
        a.rect(0, 0, 30, 100, Color::RED);
    });
    t.text("see: a half covered rect is 50% visible", has_line(&half, "see frame=1 name=s kind=rect screen=10,10 size=40x40 visible=50%"), &half.output());
    let alone = shot(|a| a.name("s").sphere(Vec3::ZERO, 2.0, w));
    let covered = shot(|a| {
        a.name("s").sphere(Vec3::ZERO, 2.0, w);
        a.rect(0, 0, 160, 180, Color::RED);
    });
    let mut left = 0u32;
    for y in 0..H {
        for x in 0..W {
            let c = covered.pixel(x, y);
            if c.g != 0 && c.r == c.g && c.b == c.g {
                left += 1;
            }
        }
    }
    let ok = match (alone.seen("s"), covered.seen("s")) {
        (Some(a), Some(c)) => c.pixels == a.pixels && c.shown == left && left > 0 && left < a.pixels && c.visible >= 45 && c.visible <= 55,
        _ => false,
    };
    t.text("see: the visible share of a half covered sphere is counted from the pixels", ok, &covered.output());
    let one = shot(|a| {
        a.name("s").rect(10, 10, 100, 100, w);
        a.rect(10, 10, 100, 100, Color::RED);
        a.rect(10, 10, 1, 1, Color::BLUE);
    });
    t.text("see: nothing left is 0% and says what covers it", has_line(&one, "see frame=1 name=s kind=rect screen=10,10 size=100x100 visible=0% why=covered by=several"), &one.output());
    let nearly = shot(|a| {
        a.name("s").rect(10, 10, 100, 100, w);
        a.name("top").rect(10, 10, 100, 99, Color::RED);
    });
    t.text("see: one row left is not 0%", has_line(&nearly, "see frame=1 name=s kind=rect screen=10,10 size=100x100 visible=1%"), &nearly.output());
    let pixel = shot(|a| {
        a.name("s").rect(10, 10, 100, 100, w);
        a.name("top").rect(10, 10, 1, 1, Color::RED);
    });
    t.text("see: one pixel gone is not 100%", has_line(&pixel, "see frame=1 name=s kind=rect screen=10,10 size=100x100 visible=99%"), &pixel.output());

    let order = shot(|a| {
        a.name("near").cube(vec3(0.0, 0.0, 2.0), vec3(1.0, 1.0, 1.0), Color::RED);
        a.name("far").cube(vec3(0.5, 0.0, -2.0), vec3(3.0, 3.0, 1.0), w);
        a.name("label").text(150, 85, 2, Color::GREEN, "X");
    });
    let ok = match (order.seen("near"), order.seen("far"), order.seen("label")) {
        (Some(n), Some(f), Some(l)) => n.visible < 100 && n.visible > 0 && f.visible < 100 && f.visible > 0 && l.visible == 100 && (n.depth - 8.0).abs() < 0.001 && (f.depth - 12.0).abs() < 0.001,
        _ => false,
    };
    t.text("see: nearer covers farther, text covers both, depth is along the view", ok, &order.output());

    let scene = shot(|a| {
        a.name("floor").cube(vec3(0.0, -2.0, 0.0), vec3(4.0, 1.0, 4.0), Color::GREEN);
        a.name("title").text(8, 8, 2, w, "Roll");
        a.name("gone").sphere(vec3(0.0, 0.0, 20.0), 1.0, w);
        a.rect(0, 170, 10, 10, w);
    });
    t.text("look: the screen line", has_line(&scene, "screen frame=1 width=320 height=180 named=3 unnamed=1 camera=0.00,0.00,10.00 towards=0.00,0.00,-1.00"), &scene.output());
    t.text("look: a text line", has_line(&scene, "see frame=1 name=title kind=text screen=8,8 size=46x14 visible=100% text=\"Roll\""), &scene.output());
    t.text("look: a thing behind the camera", has_line(&scene, "see frame=1 name=gone kind=sphere depth=-10.0 visible=0% why=behind_camera"), &scene.output());
    let cut = shot(|a| a.name("s").rect(310, 10, 20, 20, w));
    t.text("look: a thing cut by the edge", has_line(&cut, "see frame=1 name=s kind=rect screen=310,10 size=10x20 visible=100% edge=cut"), &cut.output());

    // two triangles of one square: every pixel once, none left out
    let square = shot(|a| {
        a.name("a").triangle(10, 10, 110, 10, 10, 110, w);
        a.name("b").triangle(110, 10, 110, 110, 10, 110, w);
    });
    let ok = match (square.seen("a"), square.seen("b")) {
        (Some(a), Some(b)) => a.visible == 100 && b.visible == 100 && a.pixels + b.pixels == 10000,
        _ => false,
    };
    t.text("triangles that share an edge share no pixel", ok, &square.output());
}

fn cameras(t: &mut Tally) {
    // the same ball from four camera calls, always in the middle of the screen
    let middle = |a: &App| match a.seen("b") {
        Some(s) => (s.x + s.w / 2 - W / 2).abs() <= 1 && (s.y + s.h / 2 - H / 2).abs() <= 1,
        None => false,
    };
    let at = vec3(3.0, 1.0, -2.0);
    let ball = |a: &mut App| a.name("b").sphere(vec3(3.0, 1.0, -2.0), 1.0, Color::WHITE);
    let orbit = shot(|a| {
        a.camera_orbit(at, 0.8, 0.5, 9.0);
        ball(a)
    });
    t.text("camera_orbit looks at its target", middle(&orbit), &orbit.output());
    let above = shot(|a| {
        a.camera_look(vec3(3.0, 12.0, -2.0), at);
        a.name("x").sphere(vec3(5.0, 1.0, -2.0), 0.3, Color::WHITE);
        a.name("z").sphere(vec3(3.0, 1.0, -4.0), 0.3, Color::WHITE);
        ball(a)
    });
    let ok = match (above.seen("x"), above.seen("z")) {
        (Some(x), Some(z)) => middle(&above) && x.x > W / 2 && z.y < H / 2,
        _ => false,
    };
    t.text("camera straight down: +x is right, -z is up", ok, &above.output());
    let follow = play("wait 120\nlook", |a: &mut App| {
        a.clear(Color::BLACK);
        let x = if a.frame() < 10 { 0.0 } else { 3.0 };
        a.camera_follow(vec3(x, 1.0, -2.0), vec3(0.0, 2.0, 8.0), 5.0);
        a.name("b").sphere(vec3(x, 1.0, -2.0), 1.0, Color::WHITE);
    });
    t.text("camera_follow catches up", middle(&follow) && follow.output().contains("camera=3.00,3.00,6.00"), &follow.output());
    let turns = shot(|a| {
        a.name("flat").cube(vec3(-4.0, 0.0, 0.0), vec3(3.0, 1.0, 1.0), Color::WHITE);
        a.turn(0.0, 0.0, PI / 2.0).name("tall").cube(vec3(4.0, 0.0, 0.0), vec3(3.0, 1.0, 1.0), Color::WHITE);
    });
    let ok = match (turns.seen("flat"), turns.seen("tall")) {
        (Some(f), Some(u)) => f.w > 2 * f.h && u.h > 2 * u.w,
        _ => false,
    };
    t.text("turn: a roll of a quarter turn stands a bar on end", ok, &turns.output());
}

fn rest(t: &mut Tally) {
    let a = App::captured("check", W, H, "wait 1");
    let b = App::captured("check", W, H, "wait 1");
    let mut same = true;
    let mut inside = true;
    for _ in 0..1000 {
        let x = a.random(-2.0, 3.0);
        same = same && x == b.random(-2.0, 3.0);
        inside = inside && x >= -2.0 && x < 3.0;
        let n = a.random_i(6, 1);
        same = same && n == b.random_i(1, 6);
        inside = inside && n >= 1 && n <= 6;
    }
    t.check("random: the same in every run", same);
    t.check("random: inside its bounds, in either order", inside);
    let mut met = [false; 3];
    for _ in 0..100 {
        met[a.random_i(-1, 1).wrapping_add(1) as usize] = true;
    }
    t.check("random_i: both ends are met", met[0] && met[1] && met[2]);
    a.random_i(-2147483647, 2147483647);
    a.seed(7);
    let p = a.random_i(0, 1000000);
    a.seed(8);
    let q = a.random_i(0, 1000000);
    a.seed(7);
    t.check("seed: starts the numbers again", p != q && p == a.random_i(0, 1000000));

    let run = || {
        play("right 30\nlook\nwait 1\nprint", |app: &mut App| {
            app.clear(Color::SKY);
            let x = app.time() * 2.0;
            app.camera_look(vec3(x, 4.0, 8.0), vec3(x, 0.0, 0.0));
            app.name("floor").cube(vec3(0.0, -0.5, 0.0), vec3(20.0, 1.0, 20.0), Color::GREEN);
            app.name("ball").sphere(vec3(x, 1.0, 0.0), app.random(0.9, 1.1), Color::RED);
            app.state_f("x", x);
            app.state_f("dt", app.dt());
        })
    };
    let one = run();
    let two = run();
    t.text("two runs give the same text and pixels", one.output() == two.output() && one.output().contains("pixels="), &one.output());
    t.text("dt is 1/60 and time counts from 0", has_line(&one, "state frame=31 x=1.000 dt=0.017"), &one.output());

    let mut help = App::captured_help("demo", W, H);
    while help.next() {
        help.clear(Color::BLACK);
        help.name("ball").circle(10, 10, 5, Color::WHITE);
        if help.down(Key::Left) || help.pressed(Key::Space) {
            help.clear(Color::BLACK);
        }
        help.state_i("score", 0);
    }
    t.text(
        "help: keys, state values and names",
        has_line(&help, "usage: demo [--run SCRIPT") && has_line(&help, "keys asked about in the first frame: left space") && has_line(&help, "state values: score") && has_line(&help, "names drawn in the first frame: ball"),
        &help.output(),
    );

    let fb = fang::frame::Framebuffer::new(3, 2);
    let png = rattlib::png::encode(&fb);
    let end = &png[png.len() - 4..];
    t.check("png: signature, size and the end chunk's CRC", png.len() == 8 + 25 + (12 + 2 + 5 + 2 * 10 + 4) + 12 && png[1] == b'P' && end == [0xae, 0x42, 0x60, 0x82].as_slice());

    t.check("text_width: 6 pixels a character, none after the last", text_width("AB", 2) == 22 && text_width("", 3) == 0);
}

// ---------------------------------------------------------------- pictures

const CLEAR_ROWS: [&str; 2] = ["..", ".."];

// r g . over b . y: lopsided, so that a flip or a turn shows.
fn six(a: &mut App) -> ImageId {
    a.image_text(&["rg.", "b.y"], &[('r', Color::RED), ('g', Color::GREEN), ('b', Color::BLUE), ('y', Color::YELLOW)])
}

fn letter(c: Color) -> char {
    let all = [(Color::BLACK, '.'), (Color::RED, 'r'), (Color::GREEN, 'g'), (Color::BLUE, 'b'), (Color::YELLOW, 'y'), (Color::WHITE, 'w')];
    for (color, ch) in all {
        if color.r == c.r && color.g == c.g && color.b == c.b {
            return ch;
        }
    }
    '?'
}

// The w x h pixels from (x, y), a letter for each colour, rows divided by '/'.
fn area(app: &App, x: i32, y: i32, w: i32, h: i32) -> String {
    let mut s = String::new();
    for row in y..y + h {
        if row > y {
            s.push('/');
        }
        for col in x..x + w {
            s.push(letter(app.pixel(col, row)));
        }
    }
    s
}

fn shows(t: &mut Tally, name: &str, app: &App, x: i32, y: i32, w: i32, h: i32, want: &str) {
    let got = area(app, x, y, w, h);
    let ok = got == want;
    t.check(name, ok);
    if !ok {
        println!("    | wanted {} got {}", want, got);
    }
}

fn sprites(t: &mut Tally) {
    let w = Color::WHITE;
    let plain = shot(|a| {
        let p = six(a);
        a.name("s").sprite(p, 10, 10, 1);
    });
    shows(t, "sprite: one screen pixel a picture pixel, '.' is clear", &plain, 9, 9, 5, 4, "...../.rg../.b.y./.....");
    t.text("sprite: its line in look", has_line(&plain, "see frame=1 name=s kind=sprite screen=10,10 size=3x2 visible=100%"), &plain.output());
    let ok = match plain.seen("s") {
        Some(s) => s.pixels == 4 && s.shown == 4,
        None => false,
    };
    t.text("sprite: clear pixels are not counted", ok, &plain.output());
    let big = shot(|a| {
        let p = six(a);
        a.sprite(p, 10, 10, 2);
    });
    shows(t, "sprite: scaled, sharp", &big, 10, 10, 6, 4, "rrgg../rrgg../bb..yy/bb..yy");
    let flips = shot(|a| {
        let p = six(a);
        a.flip(true, false).sprite(p, 10, 10, 1);
        a.flip(false, true).sprite(p, 20, 10, 1);
        a.flip(true, true).sprite(p, 30, 10, 1);
        a.flip(false, false).sprite(p, 40, 10, 1);
    });
    shows(t, "sprite: flipped left to right", &flips, 10, 10, 3, 2, ".gr/y.b");
    shows(t, "sprite: flipped upside down", &flips, 20, 10, 3, 2, "b.y/rg.");
    shows(t, "sprite: flipped both ways", &flips, 30, 10, 3, 2, "y.b/.gr");
    shows(t, "sprite: flip(false, false) changes nothing", &flips, 40, 10, 3, 2, "rg./b.y");
    // a turn is about the middle: (11.5, 11) here, and the 2 x 3 box starts on a whole pixel
    let turns = shot(|a| {
        let p = six(a);
        a.rotate(PI / 2.0).name("q").sprite(p, 10, 10, 1);
        a.rotate(PI).sprite(p, 20, 10, 1);
        a.rotate(-PI / 2.0).sprite(p, 30, 10, 1);
        a.rotate(2.0 * PI).sprite(p, 40, 10, 1);
    });
    t.text("sprite: a quarter turn swaps its sides", has_line(&turns, "see frame=1 name=q kind=sprite screen=10,9 size=2x3 visible=100%"), &turns.output());
    shows(t, "sprite: a quarter turn is counterclockwise", &turns, 10, 9, 2, 3, ".y/g./rb");
    shows(t, "sprite: half a turn", &turns, 20, 10, 3, 2, "y.b/.gr");
    shows(t, "sprite: a quarter turn the other way", &turns, 30, 9, 2, 3, "br/.g/y.");
    shows(t, "sprite: a whole turn", &turns, 40, 10, 3, 2, "rg./b.y");
    let parts = shot(|a| {
        let p = six(a);
        a.part(0, 0, 2, 1).sprite(p, 10, 10, 1);
        a.part(2, 1, 1, 1).sprite(p, 20, 10, 3);
        a.part(0, 0, 2, 2).flip(true, false).sprite(p, 30, 10, 1);
    });
    shows(t, "sprite: part of a picture", &parts, 10, 10, 3, 2, "rg./...");
    shows(t, "sprite: part, scaled", &parts, 20, 10, 4, 3, "yyy./yyy./yyy.");
    shows(t, "sprite: part, flipped within itself", &parts, 30, 10, 2, 2, "gr/.b");
    let tints = shot(|a| {
        let p = a.image_text(&["w"], &[('w', Color::WHITE)]);
        a.tint(Color::RED).sprite(p, 10, 10, 2);
        a.tint(Color::WHITE).sprite(p, 20, 10, 2);
    });
    shows(t, "sprite: tint multiplies the colours", &tints, 10, 10, 2, 2, "rr/rr");
    shows(t, "sprite: a white tint keeps them", &tints, 20, 10, 2, 2, "ww/ww");
    let made = shot(|a| {
        let p = a.image(2, 2, &[Some(Color::RED), None, None, Some(Color::BLUE)]);
        a.sprite(p, 10, 10, 1);
        let (wide, high) = a.image_size(p);
        a.state_i("size", wide * 10 + high);
    });
    shows(t, "image: from colours, None is clear", &made, 10, 10, 2, 2, "r./.b");
    t.check("image_size", area(&made, 0, 0, 1, 1) == "." && made.output().contains("done frames=1"));
    let order = shot(|a| {
        let p = six(a);
        a.sprite(p, 10, 10, 2);
        a.rect(10, 10, 2, 2, Color::WHITE);
        a.rect(20, 10, 6, 4, Color::WHITE);
        a.sprite(p, 20, 10, 2);
    });
    shows(t, "sprite: a later rect covers it", &order, 10, 10, 4, 2, "wwgg/wwgg");
    shows(t, "sprite: it covers an earlier rect, but for its clear pixels", &order, 20, 10, 6, 4, "rrggww/rrggww/bbwwyy/bbwwyy");
    let holes = shot(|a| {
        let p = six(a);
        a.name("under").rect(10, 10, 6, 4, w);
        a.sprite(p, 10, 10, 2);
    });
    t.text("see: what is behind clear pixels stays visible", has_line(&holes, "see frame=1 name=under kind=rect screen=10,10 size=6x4 visible=33%"), &holes.output());
    let under = shot(|a| {
        let p = six(a);
        a.name("s").sprite(p, 10, 10, 10);
        a.name("lid").rect(0, 0, 100, 100, Color::RED);
    });
    t.text("sprite: hidden under one named thing", has_line(&under, "warn frame=1 name=s hidden: every one of its 400 pixels is covered by \"lid\""), &under.output());
    matches(t, "a sprite", |a| {
        let p = six(a);
        a.name("s").sprite(p, 20, 30, 5)
    });
    matches(t, "a sprite off two edges", |a| {
        let p = six(a);
        a.name("s").sprite(p, -7, 171, 6)
    });
    matches(t, "a sprite turned freely", |a| {
        let p = six(a);
        a.rotate(0.7).flip(true, false).name("s").sprite(p, 100, 60, 9)
    });
    let far = shot(|a| {
        let p = six(a);
        a.sprite(p, -2000000000, 2000000000, 64);
        a.rotate(1.0).sprite(p, 2147483647, -2147483647, 64);
        a.name("s").sprite(p, -1000, 0, 64);
    });
    t.text("sprite: positions far outside", has_line(&far, "warn frame=1 name=s outside the screen:"), &far.output());
}

fn sprite_warnings(t: &mut Tally) {
    let dot = |a: &mut App| a.rect(0, 0, 5, 5, Color::WHITE);
    let fine = shot(|a| {
        let p = six(a);
        a.name("s").sprite(p, 10, 10, 1);
    });
    pair(
        t,
        "a part outside the picture",
        "warn frame=1 name=s bad argument: part(2, 0, 2, 1) is not inside the picture, which is 3x2",
        &shot(|a| {
            dot(a);
            let p = six(a);
            a.part(2, 0, 2, 1).name("s").sprite(p, 10, 10, 1);
        }),
        &fine,
    );
    pair(
        t,
        "a sprite of no picture",
        "warn frame=1 name=s bad argument: sprite(7, ...): there is no such picture",
        &shot(|a| {
            dot(a);
            a.name("s").sprite(ImageId(7), 10, 10, 1);
        }),
        &fine,
    );
    pair(
        t,
        "scale 0",
        "warn frame=1 name=s bad argument: sprite(scale=0): the scale is from 1 to 64",
        &shot(|a| {
            let p = six(a);
            a.name("s").sprite(p, 10, 10, 0);
        }),
        &fine,
    );
    pair(
        t,
        "a sprite modifier before a rect",
        "warn frame=1 name=box bad argument: flip() before rect: it goes before app.sprite",
        &shot(|a| a.flip(true, false).name("box").rect(10, 10, 5, 5, Color::WHITE)),
        &fine,
    );
    pair(
        t,
        "a modifier before no call",
        "warn frame=1 name=- bad argument: tint() was not followed by a draw call in this frame",
        &shot(|a| {
            dot(a);
            a.tint(Color::RED);
        }),
        &fine,
    );
    pair(
        t,
        "turn before a sprite",
        "warn frame=1 name=s bad argument: turn() before sprite: only 3D shapes turn (app.rotate(angle) turns a sprite)",
        &shot(|a| {
            let p = six(a);
            a.turn(1.0, 0.0, 0.0).name("s").sprite(p, 10, 10, 1);
        }),
        &fine,
    );
    pair(
        t,
        "texture before a sprite",
        "warn frame=1 name=s bad argument: texture() before sprite: sprite takes its picture as its first argument",
        &shot(|a| {
            let p = six(a);
            a.texture(p).name("s").sprite(p, 10, 10, 1);
        }),
        &fine,
    );
    pair(
        t,
        "texture before a sphere",
        "warn frame=1 name=ball bad argument: texture() before sphere: only cube, plane and draw_mesh wear a picture",
        &shot(|a| {
            let p = six(a);
            a.texture(p).name("ball").sphere(Vec3::ZERO, 1.0, Color::WHITE);
        }),
        &shot(|a| {
            let p = six(a);
            a.texture(p).name("box").cube(Vec3::ZERO, vec3(1.0, 1.0, 1.0), Color::WHITE);
        }),
    );
    let tri = [vec3(0.0, 0.0, 0.0), vec3(2.0, 0.0, 0.0), vec3(0.0, 2.0, 0.0)];
    let places = [vec2(0.0, 1.0), vec2(1.0, 1.0), vec2(0.0, 0.0)];
    pair(
        t,
        "texture on a mesh without picture positions",
        "warn frame=1 name=m bad argument: texture() before draw_mesh of a mesh without picture positions: make it with app.mesh_uv",
        &shot(|a| {
            let p = six(a);
            let m = a.mesh(&tri);
            a.texture(p).name("m").draw_mesh(m, Vec3::ZERO, 1.0, Color::WHITE);
        }),
        &shot(|a| {
            let p = six(a);
            let m = a.mesh_uv(&tri, &places);
            a.texture(p).name("m").draw_mesh(m, Vec3::ZERO, 1.0, Color::WHITE);
        }),
    );
    pair(
        t,
        "too few picture positions",
        "warn frame=1 name=- bad argument: mesh_uv() got 3 corners and 2 picture positions",
        &shot(|a| {
            dot(a);
            a.mesh_uv(&tri, &[vec2(0.0, 0.0), vec2(1.0, 0.0)]);
        }),
        &fine,
    );
    let zero = 0.0f32;
    pair(
        t,
        "a turn that is not a number",
        "warn frame=1 name=s not a number: rotate() got an angle that is not a number",
        &shot(|a| {
            dot(a);
            let p = six(a);
            a.rotate(zero / zero).name("s").sprite(p, 10, 10, 1);
        }),
        &fine,
    );
    pair(
        t,
        "only clear pixels",
        "warn frame=1 name=s only clear pixels: every pixel of it on the screen is clear",
        &shot(|a| {
            dot(a);
            let p = a.image_text(&CLEAR_ROWS, &[]);
            a.name("s").sprite(p, 10, 10, 4);
        }),
        &shot(|a| {
            let p = a.image_text(&CLEAR_ROWS, &[]);
            let q = six(a);
            a.name("s").sprite(q, 10, 10, 4);
            a.sprite(p, 40, 10, 4);
        }),
    );
    pair(
        t,
        "image: the wrong number of pixels",
        "warn frame=1 name=image0 bad argument: image(2, 2, ...) got 3 pixels; it needs width * height = 4",
        &shot(|a| {
            dot(a);
            a.image(2, 2, &[None, None, None]);
        }),
        &shot(|a| {
            dot(a);
            a.image(2, 2, &[None, None, None, None]);
        }),
    );
    pair(
        t,
        "image_text: a letter with no colour",
        "warn frame=1 name=image0 bad argument: image_text: row 1 has 'q', which is not in the list of colours; add ('q', color)",
        &shot(|a| {
            dot(a);
            a.image_text(&["r.", ".q"], &[('r', Color::RED)]);
        }),
        &fine,
    );
    pair(
        t,
        "image_text: rows of different lengths",
        "warn frame=1 name=image0 bad argument: image_text: row 1 has 1 characters and the longest has 2",
        &shot(|a| {
            dot(a);
            a.image_text(&["r.", "r"], &[('r', Color::RED)]);
        }),
        &fine,
    );
    pair(
        t,
        "image_text: a colour for '.'",
        "warn frame=1 name=image0 bad argument: image_text: '.' is always clear",
        &shot(|a| {
            dot(a);
            a.image_text(&["r."], &[('r', Color::RED), ('.', Color::BLUE)]);
        }),
        &fine,
    );
    pair(
        t,
        "image_text: no rows",
        "warn frame=1 name=image0 bad argument: image_text got 0 rows",
        &shot(|a| {
            dot(a);
            a.image_text(&[], &[]);
        }),
        &fine,
    );
}

// Are two pictures the same, pixel for pixel?
fn same_pixels(a: &App, b: &App) -> bool {
    for y in 0..H {
        for x in 0..W {
            let (p, q) = (a.pixel(x, y), b.pixel(x, y));
            if p.r != q.r || p.g != q.g || p.b != q.b {
                return false;
            }
        }
    }
    true
}

// 'r', 'g', 'b' or 'y' for a lit pixel of that colour, whatever its brightness; '.' for black.
fn hue(c: Color) -> char {
    let (r, g, b) = (c.r as i32, c.g as i32, c.b as i32);
    if r + g + b == 0 {
        '.'
    } else if r > 2 * g && r > 2 * b {
        'r'
    } else if g > 2 * r && g > b {
        'g'
    } else if b > 2 * r && b > g {
        'b'
    } else if r > 2 * b && g > 2 * b {
        'y'
    } else {
        '?'
    }
}

fn textures(t: &mut Tally) {
    let w = Color::WHITE;
    let size = vec3(4.0, 4.0, 4.0);
    let quarters = |a: &mut App| a.image_text(&["rg", "by"], &[('r', Color::RED), ('g', Color::GREEN), ('b', Color::BLUE), ('y', Color::YELLOW)]);
    // each side face, and the top, seen square on: the picture upright, r top left
    let eyes = [("front", vec3(0.0, 0.0, 10.0)), ("back", vec3(0.0, 0.0, -10.0)), ("right", vec3(10.0, 0.0, 0.0)), ("left", vec3(-10.0, 0.0, 0.0)), ("top", vec3(0.0, 10.0, 0.0))];
    for (side, eye) in eyes {
        let app = shot(|a| {
            a.camera_look(eye, Vec3::ZERO);
            let p = quarters(a);
            a.texture(p).name("box").cube(Vec3::ZERO, size, w);
        });
        let mut got = String::new();
        for (x, y) in [(140, 70), (180, 70), (140, 110), (180, 110)] {
            got.push(hue(app.pixel(x, y)));
        }
        t.check(&format!("texture: on the {} of a cube the picture is upright", side), got == "rgby");
        if got != "rgby" {
            println!("    | got {}", got);
        }
    }
    // a floor: the picture's top is towards -z
    let floor = shot(|a| {
        a.camera_look(vec3(0.0, 10.0, 0.0), Vec3::ZERO);
        let p = quarters(a);
        a.texture(p).plane(Vec3::ZERO, 4.0, 4.0, w);
    });
    let mut got = String::new();
    for (x, y) in [(140, 70), (180, 70), (140, 110), (180, 110)] {
        got.push(hue(floor.pixel(x, y)));
    }
    t.check("texture: on a plane the picture's top is towards -z", got == "rgby");
    // a picture of one white pixel changes nothing: the same light as without one
    let bare = shot(|a| a.turn(0.7, 0.4, 0.2).name("s").cube(Vec3::ZERO, size, Color::ORANGE));
    let white = shot(|a| {
        let p = a.image_text(&["w"], &[('w', Color::WHITE)]);
        a.texture(p).turn(0.7, 0.4, 0.2).name("s").cube(Vec3::ZERO, size, Color::ORANGE);
    });
    t.text("texture: lit as a shape without one, the colour is its tint", same_pixels(&bare, &white), &white.output());
    matches(t, "a textured cube", |a| {
        let p = a.image_text(&["w"], &[('w', Color::WHITE)]);
        a.texture(p).turn(0.5, 0.3, 0.1).name("s").cube(Vec3::ZERO, vec3(3.0, 1.0, 1.0), Color::WHITE)
    });
    matches(t, "a textured floor under the camera", |a| {
        let p = quarters(a);
        a.texture(p).name("s").plane(vec3(0.0, -2.0, 0.0), 500.0, 500.0, Color::WHITE)
    });
    matches(t, "a plane with a picture full of holes", |a| {
        let p = six(a);
        a.texture(p).turn(0.0, PI / 2.0, 0.0).name("s").plane(Vec3::ZERO, 6.0, 4.0, Color::WHITE)
    });
    let veil = shot(|a| {
        let p = a.image_text(&["w.", ".w"], &[('w', Color::WHITE)]);
        a.name("ball").sphere(Vec3::ZERO, 1.0, Color::RED);
        a.texture(p).turn(0.0, PI / 2.0, 0.0).name("veil").plane(vec3(0.0, 0.0, 3.0), 6.0, 6.0, Color::BLUE);
    });
    let ok = match veil.seen("ball") {
        Some(s) => s.visible >= 30 && s.visible <= 70,
        None => false,
    };
    t.text("texture: one sees through clear pixels, in 3D", ok, &veil.output());
    let inside = shot(|a| {
        a.rect(0, 0, 5, 5, Color::WHITE);
        let p = quarters(a);
        a.texture(p).name("room").cube(vec3(0.0, 0.0, 10.0), size, w);
    });
    t.text("warning: camera inside a textured cube", has_line(&inside, "warn frame=1 name=room hidden: the camera is inside it"), &inside.output());
    // picture positions beyond 1 repeat it: four times red and green across the screen
    let stripes = shot(|a| {
        let p = a.image_text(&["rg"], &[('r', Color::RED), ('g', Color::GREEN)]);
        let c = [vec3(-4.0, -2.0, 0.0), vec3(4.0, -2.0, 0.0), vec3(4.0, 2.0, 0.0), vec3(-4.0, -2.0, 0.0), vec3(4.0, 2.0, 0.0), vec3(-4.0, 2.0, 0.0)];
        let u = [vec2(0.0, 1.0), vec2(4.0, 1.0), vec2(4.0, 0.0), vec2(0.0, 1.0), vec2(4.0, 0.0), vec2(0.0, 0.0)];
        let m = a.mesh_uv(&c, &u);
        a.texture(p).name("s").draw_mesh(m, Vec3::ZERO, 1.0, Color::WHITE);
    });
    let mut got = String::new();
    let (mut x0, mut x1) = (0, 0);
    if let Some(s) = stripes.seen("s") {
        x0 = s.x;
        x1 = s.x + s.w;
    }
    for i in 0..8 {
        got.push(hue(stripes.pixel(x0 + (x1 - x0) * (2 * i + 1) / 16, H / 2)));
    }
    t.check("mesh_uv: beyond 1 the picture repeats", got == "rgrgrgrg");
    if got != "rgrgrgrg" {
        println!("    | got {} from {} to {}", got, x0, x1);
    }
}

// ---- PNG files and the unpacking, made here byte by byte

fn crc(data: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for i in 0..data.len() {
        c ^= data[i] as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    c ^ 0xffff_ffff
}

fn adler(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for i in 0..data.len() {
        a = (a + data[i] as u32) % 65521;
        b = (b + a) % 65521;
    }
    b * 65536 + a
}

fn be(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&[(v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8, v as u8]);
}

// Bits into bytes, the first one lowest.
struct Bits {
    out: Vec<u8>,
    used: u32, // of the last byte
}

impl Bits {
    fn put(&mut self, value: u32, n: u32) {
        for i in 0..n {
            if self.used == 0 {
                self.out.push(0);
            }
            let last = self.out.len() - 1;
            self.out[last] |= (((value >> i) & 1) << self.used) as u8;
            self.used = (self.used + 1) % 8;
        }
    }

    // A Huffman code: most significant bit first.
    fn code(&mut self, value: u32, n: u32) {
        for i in 0..n {
            self.put((value >> (n - 1 - i)) & 1, 1);
        }
    }
}

// How many bytes from `at` on repeat the one before it, up to 258.
fn run_at(data: &[u8], at: usize) -> usize {
    let mut n = 0;
    while at > 0 && at + n < data.len() && data[at + n] == data[at - 1] && n < 258 {
        n += 1;
    }
    n
}

// A zlib stream of `data`: kind 0 stored blocks of at most 7 bytes, 1 a block with the fixed codes, 2 a block with codes of its
// own. Runs of 258 equal bytes become copies.
fn zlib(data: &[u8], kind: u32) -> Vec<u8> {
    let mut b = Bits { out: vec![0x78, 0x01], used: 0 };
    if kind == 0 {
        let mut at = 0;
        loop {
            let len = (data.len() - at).min(7);
            b.put(if at + len == data.len() { 1 } else { 0 }, 1);
            b.put(0, 2);
            b.used = 0;
            b.out.extend_from_slice(&[len as u8, 0, !(len as u8), 0xff]);
            b.out.extend_from_slice(&data[at..at + len]);
            at += len;
            if at >= data.len() {
                break;
            }
        }
    } else {
        b.put(1, 1);
        b.put(kind, 2);
        if kind == 2 {
            // literals 0 to 255 are 9 bits, the end mark and the copy of 258 are 2; the one distance (1) is 1 bit
            b.put(286 - 257, 5);
            b.put(5 - 1, 5);
            b.put(18 - 4, 4);
            // the code of the code lengths: 9 is 00; 0, 1, 2, 16, 17, 18 are 010 to 111
            let order = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1];
            for s in order {
                b.put(if s == 9 { 2 } else if s == 0 || s == 1 || s == 2 || s >= 16 { 3 } else { 0 }, 3);
            }
            b.code(0, 2); // literal 0: 9
            for _ in 0..42 {
                b.code(5, 3); // 16: the same again
                b.put(3, 2); // six times
            }
            b.code(5, 3);
            b.put(0, 2); // three times: 256 literals
            b.code(4, 3); // 2: the end mark
            b.code(7, 3); // 18: zeros
            b.put(28 - 11, 7);
            b.code(4, 3); // 2: the copy of 258
            b.code(3, 3); // 1: distance 1
            b.code(6, 3); // 17: zeros
            b.put(4 - 3, 3);
        }
        let mut at = 0;
        while at < data.len() {
            let run = run_at(data, at);
            if run == 258 {
                if kind == 1 {
                    b.code(0xc5, 8); // length 258
                    b.code(0, 5); // distance 1
                } else {
                    b.code(1, 2);
                    b.code(0, 1);
                }
                at += run;
                continue;
            }
            let v = data[at] as u32;
            if kind == 2 {
                b.code(256 + v, 9);
            } else if v < 144 {
                b.code(0x30 + v, 8);
            } else {
                b.code(0x190 + v - 144, 9);
            }
            at += 1;
        }
        b.code(0, if kind == 1 { 7 } else { 2 }); // the end mark
    }
    let mut out = b.out;
    be(&mut out, adler(data));
    out
}

fn chunk(out: &mut Vec<u8>, kind: &str, data: &[u8]) {
    be(out, data.len() as u32);
    let mut body = kind.as_bytes().to_vec();
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    be(out, crc(&body));
}

// What a PNG file is to be made of.
struct Made {
    width: u32,
    height: u32,
    depth: u8,
    kind: u8,
    interlace: u8,
    plte: Vec<u8>,
    trns: Vec<u8>,
    rows: Vec<u8>, // height rows, each a filter byte and the filtered bytes
    packing: u32,  // see zlib
    pieces: usize, // of the IDAT
}

fn made(width: u32, height: u32, kind: u8, rows: &[u8]) -> Made {
    Made { width: width, height: height, depth: 8, kind: kind, interlace: 0, plte: Vec::new(), trns: Vec::new(), rows: rows.to_vec(), packing: 1, pieces: 1 }
}

fn png_of(m: &Made) -> Vec<u8> {
    let mut out: Vec<u8> = vec![137, 80, 78, 71, 13, 10, 26, 10];
    let mut head: Vec<u8> = Vec::new();
    be(&mut head, m.width);
    be(&mut head, m.height);
    head.extend_from_slice(&[m.depth, m.kind, 0, 0, m.interlace]);
    chunk(&mut out, "IHDR", &head);
    chunk(&mut out, "tEXt", b"a chunk to be skipped");
    if !m.plte.is_empty() {
        chunk(&mut out, "PLTE", &m.plte);
    }
    if !m.trns.is_empty() {
        chunk(&mut out, "tRNS", &m.trns);
    }
    let z = zlib(&m.rows, m.packing);
    let step = z.len() / m.pieces + 1;
    let mut at = 0;
    while at < z.len() {
        let len = step.min(z.len() - at);
        chunk(&mut out, "IDAT", &z[at..at + len]);
        at += len;
    }
    chunk(&mut out, "IEND", &[]);
    out
}

// Does the file read as `want`, RGBA bytes row by row?
fn reads(t: &mut Tally, name: &str, m: &Made, want: &[u8]) {
    let ok = match decode(&png_of(m)) {
        Ok(image) => image.width == m.width as i32 && image.height == m.height as i32 && image.rgba == want,
        Err(e) => {
            println!("    | {}", e);
            false
        }
    };
    t.check(&format!("png: {}", name), ok);
}

// Is the file refused with a message that says `says`?
fn refused(t: &mut Tally, name: &str, data: &[u8], says: &str) {
    let (ok, got) = match decode(data) {
        Ok(_) => (false, "it was read".to_string()),
        Err(e) => (e.contains(says), e),
    };
    t.check(&format!("png: {} is refused", name), ok);
    if !ok {
        println!("    | {}", got);
    }
}

// The filter of PNG, applied: the reader has to undo it. `bytes` are rows of `row` bytes.
fn filtered(bytes: &[u8], row: usize, step: usize, filter: u8) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    for y in 0..bytes.len() / row {
        out.push(filter);
        for i in 0..row {
            let at = y * row + i;
            let a = if i >= step { bytes[at - step] as i32 } else { 0 };
            let b = if y > 0 { bytes[at - row] as i32 } else { 0 };
            let c = if y > 0 && i >= step { bytes[at - row - step] as i32 } else { 0 };
            let guess = if filter == 1 {
                a
            } else if filter == 2 {
                b
            } else if filter == 3 {
                (a + b) / 2
            } else if filter == 4 {
                let p = a + b - c;
                let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                if pa <= pb && pa <= pc {
                    a
                } else if pb <= pc {
                    b
                } else {
                    c
                }
            } else {
                0
            };
            out.push(bytes[at].wrapping_sub(guess as u8));
        }
    }
    out
}

// The next of a fixed series of numbers, for test data.
fn noise(state: &mut u32) -> u8 {
    *state = state.wrapping_mul(1664525).wrapping_add(1013904223);
    (*state >> 24) as u8
}

fn png_files(t: &mut Tally) {
    // every colour type, 3 x 2
    let rgba: [u8; 24] = [255, 0, 0, 255, 0, 255, 0, 127, 0, 0, 255, 128, 9, 8, 7, 0, 200, 100, 50, 255, 1, 2, 3, 255];
    let mut rows = vec![0u8];
    rows.extend_from_slice(&rgba[0..12]);
    rows.push(0);
    rows.extend_from_slice(&rgba[12..24]);
    reads(t, "RGBA", &made(3, 2, 6, &rows), &rgba);
    let rgb: [u8; 20] = [0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 9, 8, 7, 200, 100, 50, 1, 2, 3];
    let solid: [u8; 24] = [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 9, 8, 7, 255, 200, 100, 50, 255, 1, 2, 3, 255];
    reads(t, "RGB", &made(3, 2, 2, &rgb), &solid);
    let mut keyed = made(3, 2, 2, &rgb);
    keyed.trns = vec![0, 9, 0, 8, 0, 7];
    let mut want = solid;
    want[15] = 0;
    reads(t, "RGB with one colour clear", &keyed, &want);
    let grey: [u8; 8] = [0, 0, 128, 255, 0, 7, 8, 9];
    let greys: [u8; 24] = [0, 0, 0, 255, 128, 128, 128, 255, 255, 255, 255, 255, 7, 7, 7, 255, 8, 8, 8, 255, 9, 9, 9, 255];
    reads(t, "grey", &made(3, 2, 0, &grey), &greys);
    let mut keyed = made(3, 2, 0, &grey);
    keyed.trns = vec![0, 128];
    let mut want = greys;
    want[7] = 0;
    reads(t, "grey with one value clear", &keyed, &want);
    let alpha: [u8; 14] = [0, 0, 255, 128, 100, 255, 0, 0, 7, 1, 8, 2, 9, 3];
    let want: [u8; 24] = [0, 0, 0, 255, 128, 128, 128, 100, 255, 255, 255, 0, 7, 7, 7, 1, 8, 8, 8, 2, 9, 9, 9, 3];
    reads(t, "grey and alpha", &made(3, 2, 4, &alpha), &want);
    let mut pal = made(3, 2, 3, &[0, 0, 1, 2, 0, 2, 1, 0]);
    pal.plte = vec![255, 0, 0, 0, 255, 0, 0, 0, 255];
    pal.trns = vec![255, 0]; // the third colour has no entry: it is solid
    let want: [u8; 24] = [255, 0, 0, 255, 0, 255, 0, 0, 0, 0, 255, 255, 0, 0, 255, 255, 0, 255, 0, 0, 255, 0, 0, 255];
    reads(t, "palette with transparency", &pal, &want);

    // every filter and every way of packing, on a picture of noise and runs: 37 x 29 RGBA and 301 x 9 grey
    let mut state = 1u32;
    let mut bytes: Vec<u8> = Vec::new();
    for i in 0..37 * 4 * 29 {
        let v = noise(&mut state);
        bytes.push(if (i / 400) % 2 == 0 { v } else { 7 });
    }
    for filter in 0..5 {
        for packing in 0..3 {
            let mut m = made(37, 29, 6, &filtered(&bytes, 37 * 4, 4, filter));
            m.packing = packing;
            m.pieces = 1 + filter as usize;
            reads(t, &format!("filter {}, packing {}", filter, packing), &m, &bytes);
        }
    }
    let mut flat: Vec<u8> = Vec::new();
    for _ in 0..9 {
        flat.push(0);
        for _ in 0..301 {
            flat.push(0);
        }
    }
    let mut black: Vec<u8> = Vec::new();
    for _ in 0..301 * 9 {
        black.extend_from_slice(&[0, 0, 0, 255]);
    }
    for packing in 1..3 {
        let mut m = made(301, 9, 0, &flat);
        m.packing = packing;
        reads(t, &format!("long copies, packing {}", packing), &m, &black);
    }

    // what rattlib's own writer makes reads back the same
    let app = shot(|a| {
        a.name("s").sphere(Vec3::ZERO, 3.0, Color::RED);
        a.text(5, 5, 3, Color::WHITE, "SHOT");
    });
    let mut fb = fang::frame::Framebuffer::new(W, H);
    for y in 0..H {
        for x in 0..W {
            let c = app.pixel(x, y);
            let o = ((y * W + x) * 4) as usize;
            fb.color[o] = c.r;
            fb.color[o + 1] = c.g;
            fb.color[o + 2] = c.b;
            fb.color[o + 3] = 255;
        }
    }
    let file = rattlib::png::encode(&fb);
    let same = match decode(&file) {
        Ok(image) => image.width == W && image.height == H && image.rgba == fb.color,
        Err(e) => {
            println!("    | {}", e);
            false
        }
    };
    t.check("png: what shot writes reads back the same", same);

    // damage
    let good = png_of(&made(3, 2, 6, &rows));
    let mut all = true;
    for len in 0..good.len() {
        all = all && decode(&good[..len]).is_err();
    }
    t.check("png: every cut off length is refused", all);
    let mut all = true;
    for at in 0..good.len() {
        for bit in [1u8, 128] {
            let mut bad = good.clone();
            bad[at] ^= bit;
            all = all && decode(&bad).is_err();
        }
    }
    t.check("png: every damaged byte is refused", all);
    // the unpacking itself, which the CRC keeps damaged files from: it must end, with bytes or an error
    let data = &bytes[0..600];
    for packing in 0..3 {
        let z = zlib(data, packing);
        let round = match unzlib(&z, data.len()) {
            Ok(v) => v == data,
            Err(e) => {
                println!("    | {}", e);
                false
            }
        };
        t.check(&format!("unzlib: packing {} comes back", packing), round);
        let mut all = true;
        for len in 0..z.len() {
            all = all && unzlib(&z[..len], data.len()).is_err();
        }
        t.check(&format!("unzlib: packing {}, cut off anywhere, is an error", packing), all);
        let mut wrong = 0;
        for at in 0..z.len() {
            for bit in [1u8, 4, 32, 128] {
                let mut bad = z.clone();
                bad[at] ^= bit;
                if let Ok(v) = unzlib(&bad, data.len()) {
                    if v != data {
                        wrong += 1;
                    }
                }
            }
        }
        t.check(&format!("unzlib: packing {}, damaged, never gives other bytes", packing), wrong == 0);
    }
    let mut state = 5u32;
    let mut ends = true;
    for i in 0..3000 {
        let mut junk = vec![0x78u8, 0x01];
        for _ in 0..(i % 90) {
            junk.push(noise(&mut state));
        }
        if let Ok(v) = unzlib(&junk, 100) {
            ends = ends && v.len() == 100;
        }
    }
    t.check("unzlib: 3000 streams of noise", ends);
    refused(t, "a file that is no PNG", b"GIF89a and so on", "not a PNG file");
    let mut bad = good.clone();
    let n = bad.len();
    bad[n - 1] ^= 1;
    refused(t, "a wrong CRC", &bad, "wrong CRC");
    refused(t, "a size of 0", &png_of(&made(0, 2, 6, &rows)), "its size is 0x2");
    refused(t, "a height of 0", &png_of(&made(3, 0, 6, &rows)), "its size is 3x0");
    refused(t, "a picture too wide", &png_of(&made(2049, 1, 0, &[0, 0])), "the largest is 2048 a side");
    refused(t, "a size of billions", &png_of(&made(4294967295, 4294967295, 6, &[0, 0])), "the largest is 2048 a side");
    let mut m = made(3, 2, 6, &rows);
    m.depth = 16;
    refused(t, "16 bits", &png_of(&m), "16 bits a channel");
    let mut m = made(3, 2, 6, &rows);
    m.interlace = 1;
    refused(t, "an interlaced picture", &png_of(&m), "interlaced");
    refused(t, "a colour type of no meaning", &png_of(&made(3, 2, 5, &rows)), "colour type 5");
    refused(t, "an unknown filter", &png_of(&made(1, 1, 0, &[9, 0])), "unknown filter 9");
    let mut zeros: Vec<u8> = Vec::new();
    for _ in 0..200000 {
        zeros.push(0);
    }
    refused(t, "a little file that unpacks to much (1x1)", &png_of(&made(1, 1, 0, &zeros)), "more pixel data than the size says");
    refused(t, "less data than the size says", &png_of(&made(9, 9, 6, &rows)), "less pixel data");
    let mut m = made(3, 2, 3, &[0, 0, 1, 2, 0, 2, 1, 0]);
    refused(t, "a palette picture without a palette", &png_of(&m), "no palette");
    m.plte = vec![1, 2, 3];
    refused(t, "a colour outside the palette", &png_of(&m), "names colour 1 of a palette with 1");
}

// load_image: a file made here, and what a missing and a broken one say.
fn loading(t: &mut Tally) {
    let path = "build/rattlibcheck-image.png";
    let mut m = made(2, 1, 6, &[0, Color::RED.r, Color::RED.g, Color::RED.b, 255, 0, 0, 0, 0]);
    m.packing = 2;
    let written = std::fs::write(path, png_of(&m)).is_ok();
    t.check("load_image: the check can write its file (run it from the repository's top folder)", written);
    let app = shot(|a| {
        let p = a.load_image("build/rattlibcheck-image.png");
        a.name("s").sprite(p, 10, 10, 2);
    });
    shows(t, "load_image: draws the file", &app, 10, 10, 4, 2, "rr../rr..");
    let _ = std::fs::write(path, b"not a picture");
    let mut broken = App::captured("check", W, H, "wait 1");
    broken.load_image("build/rattlibcheck-image.png");
    let ran = broken.next();
    t.text("load_image: a broken file ends the run, status 2", !ran && broken.status() == 2 && has_line(&broken, "load_image(\"build/rattlibcheck-image.png\"): it is not a PNG file"), &broken.output());
    let _ = std::fs::remove_file(path);
    let mut missing = App::captured("check", W, H, "wait 1");
    missing.load_image("build/rattlibcheck-image.png");
    let ran = missing.next();
    t.text("load_image: a missing file ends the run, status 2", !ran && missing.status() == 2 && has_line(&missing, "load_image(\"build/rattlibcheck-image.png\"): cannot read the file"), &missing.output());
    let mut folder = App::captured("check", W, H, "wait 1");
    folder.load_image("build");
    t.text("load_image: a folder is not a file", folder.status() == 2 && has_line(&folder, "load_image(\"build\"): it is not a file"), &folder.output());
}

fn main() {
    let mut t = Tally { failed: 0 };
    warnings(&mut t);
    never_visible(&mut t);
    collisions(&mut t);
    scripts(&mut t);
    pictures(&mut t);
    cameras(&mut t);
    rest(&mut t);
    sounds(&mut t);
    sprites(&mut t);
    sprite_warnings(&mut t);
    textures(&mut t);
    png_files(&mut t);
    loading(&mut t);
    sessions(&mut t);
    if t.failed > 0 {
        println!("{} FAILED", t.failed);
        std::process::exit(1);
    }
    println!("ALL PASS");
}

// ---- sound ----

// Plays `script`, drawing a small square each frame and making the sound calls of `say`.
fn heard<F: Fn(&mut App)>(script: &str, say: F) -> App {
    play(script, |a: &mut App| {
        a.clear(Color::BLACK);
        a.rect(0, 0, 5, 5, Color::WHITE);
        say(a);
    })
}

fn count_lines(app: &App, start: &str) -> usize {
    app.output().lines().filter(|l| l.starts_with(start)).count()
}

fn sound_warnings(t: &mut Tally) {
    let quiet = heard("wait 2", |a: &mut App| {
        if a.frame() == 1 {
            a.play(Sound::COIN);
        }
    });
    let loud = heard("wait 2", |a: &mut App| {
        if a.frame() == 1 {
            a.volume(4.0).play(Sound::EXPLOSION);
        }
    });
    pair(t, "too loud", "warn frame=1 name=explosion too loud: the sounds add up to ", &loud, &quiet);
    let mute = heard("wait 2", |a: &mut App| {
        if a.frame() == 1 {
            a.volume(0.0).play(Sound::COIN);
        }
    });
    pair(t, "silent: volume 0", "warn frame=1 name=coin silent: \"coin\" makes no sound: its peak is 0% of full scale at volume 0.00", &mute, &quiet);
    let empty = heard("wait 2", |a: &mut App| {
        let s = a.sound("empty", Tone::new(Wave::Sine, 440.0, 0.0));
        if a.frame() == 1 {
            a.play(s);
        }
    });
    pair(t, "silent: no length", "warn frame=1 name=empty silent:", &empty, &quiet);
    let never = heard("wait 3", |a: &mut App| a.volume(0.0).play_loop(Sound::WIN));
    let later = heard("wait 3", |a: &mut App| a.volume(((a.frame() - 1) as f32) * 0.4).play_loop(Sound::WIN));
    pair(t, "silent: a loop that stays at volume 0", "warn frame=3 name=win silent: the loop \"win\" was never heard", &never, &later);
    let every = heard("wait 6", |a: &mut App| a.play(Sound::CLICK));
    let spaced = heard("wait 40", |a: &mut App| {
        // four frames running is not yet a buzz
        if a.frame() % 6 < 4 {
            a.play(Sound::CLICK);
        }
    });
    pair(t, "started every frame", "warn frame=5 name=click started every frame: \"click\" was started in 5 frames running", &every, &spaced);
    t.text("warning: started every frame is counted", has_line(&every, "warn name=click started every frame: in 2 frames, first 5, last 6"), &every.output());
    let restarted = heard("wait 6", |a: &mut App| {
        a.stop(Sound::WIN);
        a.play_loop(Sound::WIN);
    });
    t.text("warning: a loop stopped and started every frame", has_line(&restarted, "warn frame=5 name=win started every frame:"), &restarted.output());
    let dangling = heard("wait 1", |a: &mut App| {
        a.volume(0.5);
    });
    pair(t, "bad argument: volume with no play", "warn frame=1 name=- bad argument: volume() was not followed by play() or play_loop()", &dangling, &quiet);
    let range = heard("wait 1", |a: &mut App| a.volume(9.0).pitch(1.0).play(Sound::COIN));
    pair(t, "bad argument: volume out of range", "warn frame=1 name=- bad argument: volume(9): from 0 to 4", &range, &quiet);
    let high = heard("wait 1", |a: &mut App| a.pitch(0.0).play(Sound::COIN));
    pair(t, "bad argument: pitch out of range", "warn frame=1 name=- bad argument: pitch(0): from 0.25 to 4", &high, &quiet);
    let stops = heard("wait 1", |a: &mut App| {
        a.volume(0.5).stop(Sound::COIN);
    });
    pair(t, "bad argument: volume before stop", "warn frame=1 name=- bad argument: volume() and pitch() go before play()", &stops, &quiet);
    let foreign = heard("wait 1", |a: &mut App| a.play(Sound(999)));
    pair(t, "bad argument: a Sound of nowhere", "warn frame=1 name=- bad argument: that Sound is not of this app", &foreign, &quiet);
    let wild = heard("wait 1", |a: &mut App| {
        let mut tone = Tone::new(Wave::Square, 5.0, 0.1);
        tone.volume = 2.0;
        let s = a.sound("wild", tone);
        a.play(s);
    });
    pair(t, "bad argument: a tone out of range", "warn frame=1 name=wild bad argument: sound \"wild\": freq and slide_to are 20 to 20000 Hz", &wild, &quiet);
    let taken = heard("wait 1", |a: &mut App| {
        let s = a.sound("jump", Tone::new(Wave::Sine, 440.0, 0.1));
        a.play(s);
    });
    pair(t, "name used twice: the name of a ready sound", "warn frame=1 name=jump name used twice: \"jump\" is the name of a ready sound", &taken, &quiet);
}

fn sound_calls(t: &mut Tally) {
    // every ready sound, by the line it prints: the numbers are measured from the samples, and the same in every build
    let lines = [
        "sound frame=1 name=jump length=0.17 peak=22% loudness=22% hz=285..643",
        "sound frame=2 name=coin length=0.35 peak=20% loudness=20% hz=988..1316",
        "sound frame=3 name=hit ",
        "sound frame=4 name=shoot length=0.15 peak=25% loudness=14% hz=1275..325",
        "sound frame=5 name=explosion length=0.90 ",
        "sound frame=6 name=click length=0.03 ",
        "sound frame=7 name=win length=0.75 peak=20% loudness=20% hz=523..1087",
        "sound frame=8 name=lose length=0.86 ",
        "sound frame=9 name=bounce length=0.07 ",
        "sound frame=10 name=powerup length=0.44 peak=18% loudness=18% hz=368..1307",
    ];
    let ready = [Sound::JUMP, Sound::COIN, Sound::HIT, Sound::SHOOT, Sound::EXPLOSION, Sound::CLICK, Sound::WIN, Sound::LOSE, Sound::BOUNCE, Sound::POWERUP];
    for i in 0..ready.len() {
        let mut names = String::from("sound.");
        names.push_str(rattlib::synth::READY[i]);
        let script = format!("wait {}\nexpect {} 1\nwait 60", i + 1, names);
        let app = heard(&script, |a: &mut App| {
            if a.frame() == i as i32 + 1 {
                a.play(ready[i]);
            }
        });
        t.text(&format!("sound: {}", rattlib::synth::READY[i]), app.status() == 0 && !warned(&app) && has_line(&app, lines[i]), &app.output());
    }

    let changed = heard("wait 1", |a: &mut App| a.volume(0.5).pitch(2.0).play(Sound::CLICK));
    t.text("sound: volume and pitch change the length, the peak and the hz", has_line(&changed, "sound frame=1 name=click length=0.01 peak=15% loudness=6% hz=3200 volume=0.50 pitch=2.00"), &changed.output());
    let twice = heard("wait 1\nexpect sound.coin 1", |a: &mut App| {
        a.play(Sound::COIN);
        a.play(Sound::COIN);
    });
    t.text("sound: the same one starts once in a frame", twice.status() == 0 && count_lines(&twice, "sound ") == 1, &twice.output());

    let looped = heard("wait 3\nexpect playing.win true\nlook\nwait 60\nexpect playing.win true\nexpect sound.win 1\nenter 1\nexpect playing.win false\nlook", |a: &mut App| {
        if a.down(Key::Enter) {
            a.stop(Sound::WIN);
        } else {
            a.play_loop(Sound::WIN);
        }
    });
    t.text("loop: one line however often it is asked for", looped.status() == 0 && count_lines(&looped, "sound ") == 1 && has_line(&looped, "sound frame=1 name=win length=0.75 peak=20% loudness=20% hz=523..1087 loop=true"), &looped.output());
    t.text("loop: look tells what plays and where it is", has_line(&looped, "playing frame=3 name=win at=0.05 length=0.75 loop=true"), &looped.output());
    t.text("loop: stop ends it, with a line", has_line(&looped, "stop frame=64 name=win") && count_lines(&looped, "playing ") == 1, &looped.output());
    let turned = heard("wait 2\nlook", |a: &mut App| a.pitch(a.frame() as f32).volume(0.5).play_loop(Sound::WIN));
    t.text("loop: volume and pitch follow while it plays", has_line(&turned, "playing frame=2 name=win at=0.03 length=0.38 volume=0.50 pitch=2.00 loop=true") && count_lines(&turned, "sound ") == 1, &turned.output());
    let over = heard("wait 30\nexpect playing.click false\nlook", |a: &mut App| {
        if a.frame() == 1 {
            a.play(Sound::CLICK);
            a.stop(Sound::COIN);
        }
    });
    t.text("sound: one that is over is gone, and stopping what is silent says nothing", over.status() == 0 && !has_line(&over, "playing ") && !has_line(&over, "stop "), &over.output());
    let all = heard("wait 2", |a: &mut App| {
        if a.frame() == 1 {
            a.play(Sound::WIN);
            a.play_loop(Sound::LOSE);
        } else {
            a.stop_all();
        }
    });
    t.text("sound: stop_all", has_line(&all, "stop frame=2 name=win") && has_line(&all, "stop frame=2 name=lose"), &all.output());
    let mut before = App::captured("check", W, H, "wait 1\nexpect playing.win true");
    before.play_loop(Sound::WIN);
    while before.next() {
        before.clear(Color::BLACK);
        before.rect(0, 0, 5, 5, Color::WHITE);
    }
    t.text("sound: music may start before the loop", before.status() == 0 && has_line(&before, "sound frame=1 name=win "), &before.output());

    let wrong = heard("wait 1\nexpect sound.coin 2\nexpect sound.coin >= 1\nexpect sound.boom 0\nexpect playing.coin false", |a: &mut App| a.play(Sound::COIN));
    t.text("expect: a count that does not hold", has_line(&wrong, "fail frame=1 line=2 expect=\"sound.coin 2\" got sound.coin=1"), &wrong.output());
    t.text("expect: an unknown sound lists the known ones", has_line(&wrong, "fail frame=1 line=4 expect=\"sound.boom 0\" got nothing: there is no sound boom; the sounds are: jump coin hit shoot explosion click win lose bounce powerup"), &wrong.output());
    t.text("expect: playing is a bool", has_line(&wrong, "fail frame=1 line=5 expect=\"playing.coin false\" got playing.coin=true") && has_line(&wrong, "done frames=1 checks=0 expects=4 failed=3 "), &wrong.output());
    let own = heard("wait 1\nexpect sound.coin 7", |a: &mut App| a.state_i("sound.coin", 7));
    t.text("expect: a state value of that name comes first", own.status() == 0, &own.output());
}

fn sound_mix(t: &mut Tally) {
    let none = heard("wait 3\nlook", |_a: &mut App| {});
    t.text("mix: a run without sound says nothing of it", !has_line(&none, "sound") && !has_line(&none, "playing") && !none.output().contains("audio="), &none.output());
    t.check("mix: 735 samples a frame, all silent without sound", none.mixed().len() == 3 * 735 && none.mixed().iter().all(|&s| s == 0));
    let run = || {
        heard("wait 60", |a: &mut App| {
            if a.frame() % 20 == 1 {
                a.pitch(a.random(0.8, 1.2)).play(Sound::HIT);
                a.play(Sound::EXPLOSION);
            }
        })
    };
    let one = run();
    let two = run();
    t.check("mix: two runs give the same samples", one.mixed() == two.mixed() && one.output() == two.output());
    t.text("mix: the last line counts the starts and hashes the samples", one.output().contains(" warnings=0 sounds=6 audio="), &one.output());
    let single = heard("wait 3", |a: &mut App| {
        if a.frame() == 2 {
            a.play(Sound::COIN);
        }
    });
    let coin = rattlib::synth::ready(1);
    let mix = single.mixed();
    t.check("mix: a sound starts at its frame's first sample and is played as it is", mix.len() == 2205 && mix[..735].iter().all(|&s| s == 0) && mix[735..] == coin[..1470]);
    let both = heard("wait 1", |a: &mut App| {
        a.play(Sound::COIN);
        a.volume(0.5).play(Sound::BOUNCE);
    });
    let bounce = rattlib::synth::ready(8);
    let mix = both.mixed();
    let mut sum = mix.len() == 735;
    for i in 0..mix.len() {
        sum = sum && mix[i] as i32 == coin[i] as i32 + (bounce[i] as i64 * 128 / 256) as i32;
    }
    t.check("mix: two sounds are added", sum);
    let cut = heard("wait 1", |a: &mut App| a.volume(4.0).play(Sound::EXPLOSION));
    let mix = cut.mixed();
    t.check("mix: what is too loud is cut at full scale", mix.iter().any(|&s| s == 32767 || s == -32767));
    // the same seed gives the program the same numbers with and without sound
    let a = heard("wait 1", |a: &mut App| {
        a.play(Sound::EXPLOSION);
        a.state_i("n", a.random_i(0, 1000000));
    });
    let b = heard("wait 1", |a: &mut App| a.state_i("n", a.random_i(0, 1000000)));
    let mut same = App::captured("check", W, H, "wait 1");
    let _ = same.next();
    let want = same.random_i(0, 1000000);
    let text = format!("wait 1\nexpect n {}", want);
    let c = heard(&text, |a: &mut App| {
        a.play(Sound::EXPLOSION);
        a.state_i("n", a.random_i(0, 1000000));
    });
    t.text("mix: sound does not touch the program's random numbers", c.status() == 0 && a.status() == 0 && b.status() == 0, &c.output());
}

fn sound_made(t: &mut Tally) {
    let tones = heard("wait 1", |a: &mut App| {
        let mut tone = Tone::new(Wave::Sine, 440.0, 0.5);
        let plain = a.sound("plain", tone);
        a.play(plain);
        tone.slide_to = 880.0;
        let up = a.sound("up", tone);
        a.play(up);
        let hiss = a.sound("hiss", Tone::new(Wave::Noise, 2000.0, 0.5));
        a.play(hiss);
    });
    t.text("tone: the line of a steady one", has_line(&tones, "sound frame=1 name=plain length=0.50 peak=30% loudness=21% hz=440"), &tones.output());
    t.text("tone: a slide is heard rising", has_line(&tones, "sound frame=1 name=up length=0.50 peak=30% loudness=21% hz=450..881"), &tones.output());
    t.text("tone: noise has no pitch", has_line(&tones, "sound frame=1 name=hiss length=0.50 peak=30% ") && tones.output().contains("hz=noise"), &tones.output());
    let again = heard("wait 3\nexpect sound.blip 3", |a: &mut App| {
        let s = a.sound("blip", Tone::new(Wave::Square, 880.0, 0.01));
        a.play(s);
    });
    t.text("tone: made again in every frame it is still one sound", again.status() == 0 && !warned(&again), &again.output());
    let tune = heard("wait 1\nexpect playing.tune true", |a: &mut App| {
        let s = a.music("tune", Wave::Square, 0.25, "A4 . C#5:2 | Bb3 -");
        a.play_loop(s);
    });
    t.text("music: as long as its beats, from its first note to its last", tune.status() == 0 && has_line(&tune, "sound frame=1 name=tune length=1.50 peak=20% loudness=20% hz=440..233 loop=true"), &tune.output());
    let bad = heard("wait 1", |a: &mut App| {
        a.music("tune", Wave::Square, 0.25, "C4 H4");
    });
    t.text("music: a word that is not a note ends the run with status 2", bad.status() == 2 && has_line(&bad, "music \"tune\": \"H4\" is not a note: expected a letter A to G") && !has_line(&bad, "done"), &bad.output());
    let beat = heard("wait 1", |a: &mut App| {
        a.music("tune", Wave::Square, 0.0, "C4");
    });
    t.text("music: a beat of 0", beat.status() == 2 && has_line(&beat, "music \"tune\": the beat is 0 seconds"), &beat.output());
}

// A WAV file of the given bytes, loaded; the run's text.
fn loaded(name: &str, bytes: &[u8]) -> App {
    let path = format!("build/rattlib/check-{}.wav", name);
    let written = std::fs::write(path.as_str(), bytes).is_ok();
    heard("wait 1", |a: &mut App| {
        if written {
            let s = a.load_sound(&path);
            a.play(s);
        }
    })
}

// A WAV of `channels` x 16 bits at `rate`, holding `samples`.
fn wav_of(channels: u8, rate: u32, bits: u8, samples: &[i16]) -> Vec<u8> {
    let mut w = rattlib::wav::encode(samples);
    w[22] = channels;
    for i in 0..4 {
        w[24 + i] = (rate >> (8 * i)) as u8;
    }
    w[34] = bits;
    w
}

// Needs the folder build/rattlib of where it is run from (tools/check-rattlib.sh makes it); the ready sounds are left there.
fn sound_files(t: &mut Tally) {
    let mut saved = true;
    let mut same = true;
    for i in 0..rattlib::synth::READY.len() {
        let samples = rattlib::synth::ready(i);
        let path = format!("build/rattlib/sound-{}.wav", rattlib::synth::READY[i]);
        saved = saved && std::fs::write(path.as_str(), rattlib::wav::encode(&samples)).is_ok();
        same = same && rattlib::wav::decode(&rattlib::wav::encode(&samples)) == Ok(samples);
    }
    t.check("wav: each ready sound is written to build/rattlib/sound-NAME.wav", saved);
    t.check("wav: what is written is read back", same);
    let tone = rattlib::synth::render(&Tone::new(Wave::Sine, 500.0, 0.1));
    let beep = loaded("beep", &rattlib::wav::encode(&tone));
    t.text("wav: a loaded file plays under its own name", beep.status() == 0 && has_line(&beep, "sound frame=1 name=check-beep length=0.10 peak=30% loudness=20% hz=500") && beep.mixed()[..] == tone[..735], &beep.output());
    // two channels are mixed to one, 22050 a second are drawn out to 44100
    let stereo = [1000i16, 3000, -2000, -4000];
    t.check("wav: stereo at half the rate", rattlib::wav::decode(&wav_of(2, 22050, 16, &stereo)) == Ok(vec![2000i16, -500, -3000, -3000]));
    let fails = |app: &App, what: &str| app.status() == 2 && app.output().contains(what) && !has_line(app, "done");
    let not = loaded("not", b"hello, this is not a sound");
    t.text("wav: a file that is not one", fails(&not, "load_sound(\"build/rattlib/check-not.wav\"): it is not a WAV file"), &not.output());
    let eight = loaded("eight", &wav_of(1, 44100, 8, &stereo));
    t.text("wav: 8-bit samples", fails(&eight, "it holds 8-bit samples of kind 1; only 16-bit PCM is read"), &eight.output());
    let mut short = rattlib::wav::encode(&stereo);
    short.truncate(48);
    let cut = loaded("cut", &short);
    t.text("wav: a file cut short", fails(&cut, "it is cut short"), &cut.output());
    let mut huge = rattlib::wav::encode(&stereo);
    huge[16] = 255;
    huge[17] = 255;
    huge[18] = 255;
    huge[19] = 255;
    let lies = loaded("huge", &huge);
    t.text("wav: a size that is a lie", fails(&lies, "it is cut short"), &lies.output());
    let missing = heard("wait 1", |a: &mut App| {
        a.load_sound("build/rattlib/no-such-file.wav");
    });
    t.text("wav: a missing file", fails(&missing, "load_sound(\"build/rattlib/no-such-file.wav\"): "), &missing.output());

    let mut help = App::captured_help("demo", W, H);
    while help.next() {
        help.clear(Color::BLACK);
        help.rect(0, 0, 5, 5, Color::WHITE);
        help.play(Sound::JUMP);
    }
    t.text("help: the sounds and --wav", has_line(&help, "sounds played in the first frame: jump") && help.output().contains("--wav FILE") && !has_line(&help, "sound "), &help.output());
}

fn sounds(t: &mut Tally) {
    sound_calls(t);
    sound_warnings(t);
    sound_mix(t);
    sound_made(t);
    sound_files(t);
}

// ---- sessions and reports ----

// A window that nobody sees: its input is made up from the number of the frame, uneven time steps and all.
struct Pretend {
    frames: u32,
    of: u32,
    f8_at: u32,         // the poll at which F8 is pressed; 0: never
    enter: bool,
    waits: Vec<Waiting>, // what the form gets then, the last first
}

impl Pretend {
    fn new(of: u32, f8_at: u32, typed: &str, escape: bool) -> Pretend {
        let mut waits = vec![Waiting { typed: String::new(), cursor: None, escape: escape, closed: false }, Waiting { typed: String::new(), cursor: None, escape: false, closed: !escape }];
        for c in typed.chars().rev() {
            waits.push(Waiting { typed: c.to_string(), cursor: Some((45, 25)), escape: false, closed: false });
        }
        if typed.is_empty() {
            waits.reverse(); // first nothing, then the Escape
        }
        Pretend { frames: 0, of: of, f8_at: f8_at, enter: !typed.is_empty(), waits: waits }
    }
}

impl Backend for Pretend {
    fn render(&mut self, list: &DrawList, assets: &Assets, fb: &mut Framebuffer) -> Result<(), String> {
        let mut screen = Screen::new(list.width, list.height);
        screen.draw(list, assets, &mut Vec::new());
        fb.color.copy_from_slice(&screen.fb.color);
        Ok(())
    }
    fn open_window(&mut self, _title: &str, _width: i32, _height: i32) -> Result<(), String> {
        Ok(())
    }
    fn poll(&mut self) -> Result<Option<Input>, String> {
        if self.frames == self.of {
            return Ok(None);
        }
        self.frames += 1;
        let n = self.frames;
        let mut i = Input::idle(if n == 1 { 1.0 / 60.0 } else { 0.001 + ((n * 7919) % 977) as f32 / 30011.0 });
        i.keys = if n % 50 < 30 { rattlib::input::key_bit(Key::Right) } else { 0 } | if n % 17 == 0 { rattlib::input::key_bit(Key::Space) } else { 0 };
        // the Enter that filed a report is still down for a while; a later one is meant
        let e = if self.enter { self.f8_at } else { 0 };
        i.keys |= if e > 0 && ((n > e && n < e + 5) || n == e + 9) { rattlib::input::key_bit(Key::Enter) } else { 0 };
        i.buttons = if n % 40 > 35 { 1 } else { 0 };
        i.dx = (n % 5) as i32 - 2;
        i.dy = -((n % 3) as i32);
        i.wheel = if n % 60 == 7 { -1 } else { 0 };
        Ok(Some(i))
    }
    fn present(&mut self, _list: &DrawList, _assets: &Assets) -> Result<(), String> {
        Ok(())
    }
    fn report_key(&mut self) -> bool {
        self.f8_at > 0 && self.frames == self.f8_at
    }
    fn wait(&mut self) -> Result<Option<Waiting>, String> {
        Ok(self.waits.pop())
    }
}

// A small game in which everything that enters matters. `bad`: the frame from which its check fails; `drift`: a mistake that only another run has.
fn wander(app: &mut App, bad: i32, drift: f32) -> String {
    let (mut x, mut look, mut hits) = (40.0f32, 0.0f32, 0);
    let mut last = String::new();
    while app.next() {
        if app.down(Key::Right) {
            x += 60.0 * app.dt() + drift;
        }
        look += app.mouse_dx() * 0.01 + app.mouse_dy() * 0.001 + app.mouse_wheel();
        if app.pressed(Key::Space) || app.mouse_pressed(Mouse::Left) {
            hits += app.random_i(1, 6);
        }
        if app.pressed(Key::Enter) {
            hits += 100;
        }
        if x > 200.0 {
            x = app.random(0.0, 40.0);
        }
        app.clear(Color::BLACK);
        app.name("box").rect(40, 20, 10, 10, Color::RED);
        app.name("runner").rect(x as i32, 100, 8, 8, Color::GREEN);
        app.state_f("x", x);
        app.state_f("look", look);
        app.state_f("t", app.time());
        app.state_i("hits", hits);
        app.check(bad == 0 || app.frame() < bad, "it stays \"well\"");
        last = format!("{} {} {} {}", x, look, hits, app.time());
    }
    last
}

fn ends(app: &mut App, at: i32, score: f32, color: Color) {
    let picture = app.image(1, 1, &[Some(color)]);
    let mut over = false;
    while !over && app.next() {
        app.clear(Color::BLACK);
        app.name("dot").sprite(picture, 10, 10, 1);
        over = app.frame() == at;
        app.state_f("score", if over { score } else { 0.0 });
        app.check(!over, "lives");
    }
}

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or(String::new())
}

fn there(path: &str) -> bool {
    std::fs::metadata(path).is_ok()
}

fn sessions(t: &mut Tally) {
    // a folder of its own for this run; nothing is taken away from an older one
    let mut n = 1;
    while there(&format!("build/rattlib/sessions-{}", n)) {
        n += 1;
    }
    let base = format!("build/rattlib/sessions-{}", n);
    let window = |folder: &str, of: u32, f8: u32, typed: &str, escape: bool| App::captured_session("wander", W, H, "", Some(Box::new(Pretend::new(of, f8, typed, escape))), folder);

    // a person reports something at frame 90 of 150; the form does not reach the game
    let folder = format!("{}/person", base);
    let mut app = window(&folder, 150, 91, "it hops\u{8}s\n", false);
    let end = wander(&mut app, 0, 0.0);
    let report = read(&format!("{}/R1/report.txt", folder));
    let tape = read(&format!("{}/sessions/S1/tape", folder));
    t.text("sessions: F8 files what was typed, with the frame and the program", report.contains("\ntext it hops\n"), &report);
    t.text("sessions: ... and names the thing under the pointer", report.contains("\npointer 45 25\nthing box (rect)\n") && report.contains("\nframe 90\n") && report.contains("\nprogram wander\n"), &report);
    t.check("sessions: ... with what is seen and a picture", read(&format!("{}/R1/look.txt", folder)).contains("name=runner") && std::fs::read(format!("{}/R1/picture.png", folder)).map_or(false, |b| decode(&b).is_ok()));
    t.check("sessions: the tape has every frame and its end", tape.lines().filter(|l| l.starts_with("tick ")).count() == 150 && tape.ends_with("# end\n") && tape.starts_with("# session 1 program=wander size=320x180 "));
    t.check("sessions: the Enter that filed it does not reach the game, the next one does", tape.matches("enter").count() == 1);
    let mut again = App::captured("wander", W, H, &tape);
    let end2 = wander(&mut again, 0, 0.0);
    t.text("sessions: the tape plays as a script, to the same values", again.status() == 0 && end == end2 && end.len() > 10, &again.output());
    let mut other = App::captured("wander", W, H, &tape);
    wander(&mut other, 0, 0.001);
    t.text("sessions: another run is found out, once", other.status() == 1 && other.output().matches("same: this is no longer").count() == 1 && other.output().contains("fail frame=60 line=61 same:") && other.output().contains("the state values"), &other.output());
    let mut cut = App::captured("wander", W, H, &tape[..tape.find("same ").unwrap_or(0)]);
    wander(&mut cut, 0, 0.0);
    t.check("sessions: a tape that was cut off plays as far as it goes", cut.status() == 0 && has_line(&cut, "done frames=60 "));

    // Escape, and a session without a report
    let folder = format!("{}/none", base);
    let mut app = window(&folder, 70, 30, "", true);
    let e1 = wander(&mut app, 0, 0.0);
    let mut plain = window(&folder, 70, 0, "", false);
    let e2 = wander(&mut plain, 0, 0.0);
    t.check("sessions: Escape files nothing and changes nothing", e1 == e2 && !there(&format!("{}/R1", folder)));
    t.check("sessions: without a report nothing stays", !there(&format!("{}/sessions/S1", folder)) && !there(&format!("{}/sessions/S2", folder)));

    // a check that fails in a window
    let folder = format!("{}/failed", base);
    let mut app = window(&folder, 100, 0, "", false);
    wander(&mut app, 33, 0.0);
    let report = read(&format!("{}/R1/report.txt", folder));
    t.text("sessions: a failed check files itself at its frame", report.contains("\nframe 33\n") && report.contains("\nfailed check=\"it stays \\\"well\\\"\"\nfail frame=33 check="), &report);
    let mut app = window(&folder, 50, 0, "", false);
    wander(&mut app, 40, 0.0);
    let log = read(&format!("{}/R1/log.txt", folder));
    t.text("sessions: the same check again is a line in its log, not a report", !there(&format!("{}/R2", folder)) && !there(&format!("{}/sessions/S2", folder)) && log.starts_with("note machine again frame=40 commit=") && log.lines().count() == 1, &log);
    let _ = std::fs::write(format!("{}/R1/log.txt", folder), "approved owner\nfixed agent commit=0123456\n");
    let mut app = window(&folder, 50, 0, "", false);
    wander(&mut app, 40, 0.0);
    t.check("sessions: after it was fixed it is a report again", there(&format!("{}/R2/report.txt", folder)));

    // a program that ends its own loop at the frame that matters, and one whose check has another text each time
    let folder = format!("{}/ends", base);
    let mut app = window(&folder, 100, 0, "", false);
    ends(&mut app, 40, 1.0, Color::RED);
    drop(app);
    let report = read(&format!("{}/R1/report.txt", folder));
    let tape = read(&format!("{}/sessions/S1/tape", folder));
    t.text("sessions: a check that fails in a program's last frame is filed", report.contains("\nframe 40\n") && report.contains("\nfailed check=\"lives\"\n"), &report);
    for (name, more, color, status) in [("the last frame plays the same", 1.0, Color::RED, 0), ("another score in it is found out", 1.5, Color::RED, 1), ("another picture that was loaded is found out", 1.0, Color::BLUE, 1)] {
        let mut a = App::captured("ends", W, H, &tape);
        ends(&mut a, 40, more, color);
        a.abandon();
        t.text(&format!("sessions: {}", name), a.output().contains(" same: ") == (status == 1) && a.output().contains("done frames=40 "), &a.output());
    }
    let folder = format!("{}/many", base);
    for (name, first, none) in [("sessions: three failed checks are filed, not one a frame", 3, 4), ("sessions: ... and those that are known do not keep new ones out", 6, 7)] {
        let mut app = window(&folder, 30, 0, "", false);
        while app.next() {
            app.clear(Color::BLACK);
            let text = format!("at {}", app.frame());
            app.check(false, &text);
        }
        t.check(name, there(&format!("{}/R{}/report.txt", folder, first)) && !there(&format!("{}/R{}", folder, none)));
    }
    t.check("sessions: ... which get a line in their logs", read(&format!("{}/R1/log.txt", folder)).lines().count() == 1);

    // a script that fails
    let folder = format!("{}/script", base);
    let script = "right 10\nexpect hits 3   # wrong\nshot build/rattlib/no-such-folder/a.png\nwait 5\nexpect x > 1000";
    let mut app = App::captured_session("wander", W, H, script, None, &folder);
    wander(&mut app, 0, 0.0);
    let plain = {
        let mut a = App::captured("wander", W, H, script);
        wander(&mut a, 0, 0.0);
        a.output()
    };
    let report = read(&format!("{}/R1/report.txt", folder));
    let tape = read(&format!("{}/sessions/S1/tape", folder));
    t.check("sessions: filing adds nothing to the text of a run", app.output() == plain);
    t.text("sessions: a failed run files one report, with all that failed", report.contains("\nframe 10\n") && report.contains("\nfailed expect=\"hits 3\"\n") && report.matches("\nfail frame=").count() == 2 && !there(&format!("{}/R2", folder)), &report);
    t.text("sessions: its script is kept, and writes no picture", tape.contains("\n# shot build") && tape.ends_with("expect x > 1000\n# end\n"), &tape);
    let mut again = App::captured("wander", W, H, &tape);
    wander(&mut again, 0, 0.0);
    t.text("sessions: the kept script fails at the same lines", again.output().contains("fail frame=10 line=2 expect") && again.output().contains("fail frame=15 line=5 expect"), &again.output());
    let mut good = App::captured_session("wander", W, H, "right 10\nexpect x > 41", None, &folder);
    wander(&mut good, 0, 0.0);
    t.check("sessions: a run that holds leaves nothing", good.status() == 0 && !there(&format!("{}/sessions/S2", folder)));

    for (name, script, word) in [("no seconds", "tick", "tick SECONDS"), ("too long a step", "tick 2", "tick SECONDS"), ("a bad mouse", "tick 0.01 mouse=1", "tick SECONDS"), ("a bad same", "wait 1\nsame state=1", "same state=HEX")] {
        let a = App::captured("wander", W, H, script);
        t.text(&format!("sessions: script: {}", name), a.status() == 2 && a.output().contains(word), &a.output());
    }
    let _ = std::fs::remove_dir_all(&base); // made above, by this run
}
