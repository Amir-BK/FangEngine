// rattlib's own checks: one PASS or FAIL a line, "ALL PASS" last, status 1 if anything failed. The text is the same in every
// run and every build. Every warning has a case that triggers it and one close by that does not.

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
