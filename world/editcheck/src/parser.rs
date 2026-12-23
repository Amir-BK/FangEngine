// The parser: what a right file gives, and that every bad line is reported with its number and what was expected.

use worldgen::edits;
use worldlib::editfile;

use crate::Tally;

// Does `text` fail with exactly one error, for line `line`, that says `says`?
fn refused(t: &mut Tally, text: &str, line: u32, says: &str) {
    let want = format!("line {}: ", line);
    let (ok, got) = match editfile::parse(text) {
        Ok(_) => (false, String::from("accepted")),
        Err(list) => (list.len() == 1 && list[0].starts_with(&want) && list[0].contains(says), list.join(" / ")),
    };
    t.check(ok, &format!("refused: {}", got));
}

pub fn run(t: &mut Tally) {
    let good = "# a comment\n\n  world dead-signal grid   # and one after it\nremove tree 1214 3391\nremove all 2000 -2000 within 300\nplace tree pine 1200 3400 size 1.2\nplace rock 1300 3420\nplace car pickup 1250 3380 paint 2 turn 90\nplace lamp 1310 3390 turn 180\n";
    match editfile::parse(good) {
        Ok(e) => {
            t.check(e.world == "dead-signal" && !e.organic && e.removals.len() == 2 && e.places.len() == 4, "a right file: the world, two removals, four placings");
            t.check(e.removals[0].kind == edits::TREE && e.removals[0].r == 12.0 && e.removals[0].line == 4 && e.removals[1].kind == edits::ALL && e.removals[1].r == 300.0 && e.removals[1].y == -2000.0, "kinds, the default radius 12, 'within', line numbers");
            let p = e.places[0];
            let c = e.places[2];
            t.check(p.kind == edits::TREE && p.variant == edits::TREE_PINE && p.size == 1.2 && e.places[1].size == 1.0 && c.kind == edits::CAR && c.variant == 1 && c.turn == 90.0 && c.paint == 2, "variants, options in any order and their defaults");
        }
        Err(list) => t.check(false, &format!("a right file: {}", list.join(" / "))),
    }
    let w = "world dead-signal grid\n";
    refused(t, "remove tree 1 2\nworld dead-signal grid\n", 1, "first");
    refused(t, "# nothing\n", 1, "found none");
    refused(t, "world dead-signal\n", 1, "expected 'world SEED grid|organic'");
    refused(t, &format!("{}{}", w, w), 2, "second");
    refused(t, "world nowhere grid\n", 1, "dead-signal, ashfall");
    refused(t, &format!("{}move tree 1 2\n", w), 2, "expected 'remove' or 'place', found 'move'");
    refused(t, &format!("{}remove house 1 2\n", w), 2, "expected a kind after 'remove'");
    refused(t, &format!("{}remove bush 1 2\n", w), 2, "found 'bush'");
    refused(t, &format!("{}remove tree one 2\n", w), 2, "expected a number for X");
    refused(t, &format!("{}remove tree 1\n", w), 2, "found the end of the line");
    refused(t, &format!("{}remove tree nan 2\n", w), 2, "found 'nan'");
    refused(t, &format!("{}remove tree 1 2e8\n", w), 2, "expected a number for Y");
    refused(t, &format!("{}remove tree 1 2 within 3000\n", w), 2, "expected R from 0 to 2000");
    refused(t, &format!("{}remove tree 1 2 near 3\n", w), 2, "expected 'within R'");
    refused(t, &format!("{}place house 1 2\n", w), 2, "expected a thing after 'place'");
    refused(t, &format!("{}place tree oak 1 2\n", w), 2, "expected pine, leafy, autumn, cypress or cactus");
    refused(t, &format!("{}place car 1 2\n", w), 2, "expected sedan or pickup");
    refused(t, &format!("{}place rock 1 2 size 3\n", w), 2, "expected a size from 0.5 to 2");
    refused(t, &format!("{}place rock 1 2 turn 30\n", w), 2, "expected size or the end of the line");
    refused(t, &format!("{}place lamp 1 2 turn 30 turn 40\n", w), 2, "once");
    refused(t, &format!("{}place car sedan 1 2 paint 8\n", w), 2, "expected a paint from 0 to 7");
    let mut many = String::from(w);
    for _i in 0..(edits::MAX_EDITS + 1) {
        many.push_str("remove tree 1 2\n");
    }
    refused(t, &many, edits::MAX_EDITS as u32 + 2, "at most 4000");
    // every bad line, in the order of the lines
    let both = editfile::parse("world dead-signal grid\nplace car sedan 1 2 paint 9\nremove tree x 2\n");
    let ordered = match both {
        Ok(_) => false,
        Err(list) => list.len() == 2 && list[0].starts_with("line 2:") && list[1].starts_with("line 3:"),
    };
    t.check(ordered, "every bad line is reported, in order");
}
