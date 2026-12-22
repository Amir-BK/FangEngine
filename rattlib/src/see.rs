// What is on the screen, as text, and the warnings that follow from it: what a person would see at a glance and a program cannot.

use crate::geom;
use crate::list::{Cmd, DrawList, Kind};
use crate::raster::{Screen, Shape};
use crate::report::*;
use crate::types::Vec3;

// One call of the last frame as `look` tells it.
pub struct Seen {
    pub name: String, // empty for a call without a name
    pub kind: Kind,
    pub x: i32, // the box of the pixels it covers, top left corner
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub pixels: u32, // covered when nothing else is there
    pub shown: u32,  // owned in the finished picture
    pub visible: u32, // shown of pixels, in percent
    pub depth: f32,  // 3D: distance to the centre along the camera's forward axis
    pub why: &'static str, // when visible is 0: behind_camera, off_screen, too_small, camera_inside or covered
    pub by: String,        // when covered: the name of what covers it, or "several" or "unnamed"
    pub cut: bool,         // part of it is off the screen or behind the camera
    pub text: String,
}

// Never 100 when a pixel is covered and never 0 when one shows.
fn percent(shown: u32, pixels: u32) -> u32 {
    if shown == 0 || pixels == 0 {
        return 0;
    }
    if shown >= pixels {
        return 100;
    }
    let p = (((shown as u64) * 100 + (pixels as u64) / 2) / (pixels as u64)) as u32;
    p.max(1).min(99)
}

fn why_unseen(s: &Shape) -> &'static str {
    if s.behind {
        "behind_camera"
    } else if s.inside {
        "camera_inside"
    } else if s.off {
        "off_screen"
    } else if s.clear {
        "only_clear"
    } else if s.wx1 - s.wx0 > 2 && s.wy1 - s.wy0 > 2 {
        // a box of some size and yet no pixel: it passes beside the screen
        "off_screen"
    } else {
        "too_small"
    }
}

fn point(v: Vec3) -> String {
    format!("({}, {}, {})", fixed(v.x, 1), fixed(v.y, 1), fixed(v.z, 1))
}

fn camera_words(list: &DrawList) -> String {
    let f = (list.target - list.eye).normalized();
    format!("the camera is at {} looking towards ({}, {}, {})", point(list.eye), fixed(f.x, 2), fixed(f.y, 2), fixed(f.z, 2))
}

fn place_words(cmd: &Cmd, s: &Shape, list: &DrawList) -> String {
    if cmd.kind.is_3d() {
        format!("it is at {}, {}", point(cmd.pos), camera_words(list))
    } else {
        format!("it covers x {}..{} y {}..{} on a {}x{} screen", s.wx0, s.wx1, s.wy0, s.wy1, list.width, list.height)
    }
}

// Builds `seen` from the frame just drawn and gives the warnings. That a thing is not visible is held against named calls only, and only
// when it stays so for the whole run (Report::settle); text past the edge and an empty screen are said at once, for all calls.
pub fn analyse(frame: u32, list: &DrawList, shapes: &[Shape], screen: &mut Screen, assets: &crate::list::Assets, seen: &mut Vec<Seen>, report: &mut Report) {
    seen.clear();
    let mut total = 0u64;
    for i in 0..list.cmds.len() {
        let cmd = &list.cmds[i];
        let s = shapes[i];
        total += s.shown as u64;
        let named = !cmd.name.is_empty();
        let mut one = Seen {
            name: cmd.name.clone(),
            kind: cmd.kind,
            x: s.x0,
            y: s.y0,
            w: s.x1 - s.x0,
            h: s.y1 - s.y0,
            pixels: s.pixels,
            shown: s.shown,
            visible: percent(s.shown, s.pixels),
            depth: s.depth,
            why: "",
            by: String::new(),
            cut: s.cut,
            text: cmd.text.clone(),
        };
        if cmd.kind == Kind::Text && s.cut {
            let width = geom::text_width(&cmd.text, cmd.p[2]);
            let detail = format!(
                "{} covers x {}..{} y {}..{} on a {}x{} screen; app.text_width gives the width to place it",
                quoted(&cmd.text),
                cmd.p[0],
                cmd.p[0] + width,
                cmd.p[1],
                cmd.p[1] + 7 * cmd.p[2],
                list.width,
                list.height
            );
            report.warn(frame, WARN_TEXT, &cmd.name, &detail);
        }
        if s.pixels == 0 {
            one.why = why_unseen(&s);
            if named && !report.has_been_visible(&cmd.name) {
                if one.why == "behind_camera" {
                    let detail = format!("{}; move one of them", place_words(cmd, &s, list));
                    report.not_visible(frame, WARN_BEHIND, &cmd.name, &detail);
                } else if one.why == "off_screen" {
                    // text off the screen has had its warning above
                    if cmd.kind != Kind::Text {
                        let detail = format!("{}; move it or turn the camera", place_words(cmd, &s, list));
                        report.not_visible(frame, WARN_OUTSIDE, &cmd.name, &detail);
                    }
                } else if one.why == "camera_inside" {
                    let detail = format!("the camera is inside it; {}", place_words(cmd, &s, list));
                    report.not_visible(frame, WARN_HIDDEN, &cmd.name, &detail);
                } else if one.why == "only_clear" {
                    let detail = format!("every pixel of it on the screen is clear ('.', None or alpha below 128); check the picture and part(); {}", place_words(cmd, &s, list));
                    report.not_visible(frame, WARN_CLEAR_PICTURE, &cmd.name, &detail);
                } else {
                    let detail = format!("it covers no whole pixel; make it bigger or bring it nearer ({})", place_words(cmd, &s, list));
                    report.not_visible(frame, WARN_TINY, &cmd.name, &detail);
                }
            }
        } else if s.shown == 0 {
            one.why = "covered";
            let owners = screen.covering(list, assets, i);
            one.by = "several".to_string();
            if owners.len() == 1 && owners[0] != 0 {
                let other = &list.cmds[owners[0] as usize - 1];
                one.by = if other.name.is_empty() { "unnamed".to_string() } else { other.name.clone() };
            }
            if named && !report.has_been_visible(&cmd.name) {
                let what = if one.by == "several" {
                    "several other calls".to_string()
                } else if one.by == "unnamed" {
                    "a call without a name".to_string()
                } else {
                    quoted(&one.by)
                };
                let detail = format!("every one of its {} pixels is covered by {}; draw it after that (2D) or move it in front (3D)", s.pixels, what);
                report.not_visible(frame, WARN_HIDDEN, &cmd.name, &detail);
            }
        } else if named {
            report.was_visible(frame, &cmd.name);
        }
        seen.push(one);
    }
    if total == 0 {
        let detail = format!("no draw call put a pixel on the screen ({} calls after clear); check the camera and the coordinates", list.cmds.len());
        report.warn(frame, WARN_NOTHING, "", &detail);
    }
}

// The lines of `look`: one for the screen, then one for every named call in the order they were made.
pub fn look(frame: u32, list: &DrawList, seen: &[Seen], report: &mut Report) {
    let mut named = 0;
    let mut three_d = false;
    for i in 0..seen.len() {
        if !seen[i].name.is_empty() {
            named += 1;
        }
        three_d = three_d || seen[i].kind.is_3d();
    }
    let mut head = format!("screen frame={} width={} height={} named={} unnamed={}", frame, list.width, list.height, named, seen.len() - named);
    if three_d {
        let f = (list.target - list.eye).normalized();
        head.push_str(&format!(
            " camera={},{},{} towards={},{},{}",
            fixed(list.eye.x, 2),
            fixed(list.eye.y, 2),
            fixed(list.eye.z, 2),
            fixed(f.x, 2),
            fixed(f.y, 2),
            fixed(f.z, 2)
        ));
    }
    report.line(&head);
    for i in 0..seen.len() {
        let s = &seen[i];
        if s.name.is_empty() {
            continue;
        }
        let mut line = format!("see frame={} name={} kind={}", frame, s.name, s.kind.word());
        if s.pixels > 0 {
            line.push_str(&format!(" screen={},{} size={}x{}", s.x, s.y, s.w, s.h));
        }
        if s.kind.is_3d() {
            line.push_str(&format!(" depth={}", fixed(s.depth, 1)));
        }
        line.push_str(&format!(" visible={}%", s.visible));
        if !s.why.is_empty() {
            line.push_str(&format!(" why={}", s.why));
        }
        if !s.by.is_empty() {
            line.push_str(&format!(" by={}", s.by));
        }
        if s.cut && s.pixels > 0 {
            line.push_str(" edge=cut");
        }
        if s.kind == Kind::Text {
            line.push_str(&format!(" text={}", quoted(&s.text)));
        }
        report.line(&line);
    }
}
