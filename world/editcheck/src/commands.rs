// The console's words (worldlib::commands): what is listed, explained and offered, and that what is offered is also taken.

use survival::item;
use worldlib::commands::{self, Offer};
use worldlib::editor;
use worldlib::game::Game;

use crate::Tally;

fn has(o: &Offer, word: &str) -> bool {
    o.choices.iter().any(|c| c.word == word)
}

// The first words offered.
fn firsts(o: &Offer, n: usize) -> String {
    let mut out: Vec<&str> = Vec::new();
    for c in o.choices.iter().take(n) {
        out.push(&c.word);
    }
    out.join(" ")
}

fn offers(t: &mut Tally, open: &Game, g: &mut Game) {
    // every item, by the word offered, and nothing that the console's keys cannot type (typing.rs)
    let all = commands::offer(g, true, "give ");
    let mut taken = all.choices.len() == item::COUNT;
    for i in 0..all.choices.len() {
        taken = taken && item::find(&all.choices[i].word) == Some(i as item::ItemId);
    }
    t.check(taken, "commands: give offers every item, each by a word it takes");
    let mut typed = true;
    for line in ["", "tp ", "tp town ", "car ", "give ", "fit ", "craft ", "fort ", "weather ", "time ", "outfit ", "outfit pack ", "place ", "remove "] {
        let o = commands::offer(g, true, line);
        typed = typed && !o.choices.is_empty();
        for c in o.choices.iter() {
            typed = typed && !c.word.is_empty() && c.word.chars().all(|c| (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '_' || c == '-' || c == ':');
        }
    }
    t.check(typed, "commands: every word that takes values offers some, all of signs the keys have");

    let o = commands::offer(g, true, "give red");
    t.check(firsts(&o, 1) == "red_dot" && o.start == 5 && commands::common(&o, "give red") == "red_dot", "commands: give red: the red dot, whole");
    let o = commands::offer(g, true, "give dot");
    t.check(o.begin == 0 && firsts(&o, 1) == "red_dot" && commands::common(&o, "give dot") == "", "commands: a word is found by its middle too");
    let o = commands::offer(g, true, "give canned");
    t.check(firsts(&o, 9) == "beans soup", "commands: an item is found by the name on it");
    let o = commands::offer(g, true, "give am");
    t.check(o.begin == 5 && commands::common(&o, "give am") == "ammo", "commands: Tab adds what all of them have in common");
    let o = commands::offer(g, true, "give beans 5");
    t.check(o.choices.is_empty() && o.hint.starts_with("give ITEM COUNT"), "commands: nothing is offered for a number, but what the command takes is said");
    let o = commands::offer(g, true, "plac");
    t.check(o.choices.len() == 1 && o.hint == "" && o.start == 0, "commands: a command begun");
    let o = commands::offer(g, true, "nothing x");
    t.check(o.choices.is_empty() && o.hint == "no command nothing", "commands: one that is not there is said before Enter");

    // what the game has not is not offered
    let (inside, outside) = (commands::offer(g, true, ""), commands::offer(open, false, ""));
    t.check(has(&inside, "give") && !has(&inside, "onslaught") && !has(&outside, "give") && has(&outside, "onslaught") && !has(&outside, "weather"), "commands: only those of the game that runs");
    let mut rows = commands::overview(g, true);
    rows.extend(commands::overview(open, false));
    t.check(rows.len() == 14 && rows.iter().all(|r| r.len() <= 100), "commands: the list is seven rows of at most 100 letters");
    let mut told = true;
    for c in commands::COMMANDS.iter() {
        told = told && commands::explain(g, true, c.word)[0].starts_with(c.word) && commands::GROUPS.iter().any(|x| *x == c.group);
        told = told && c.word.len() + c.usage.len() + c.help.len() + 4 <= 100;
    }
    t.check(told, "commands: help says something of every one, in one row");

    // a marker's name may have spaces
    let world = worldlib::markers::world_of(&g.world);
    g.markers.list.push(worldlib::markers::Marker { world: world, x: 0.0, y: 0.0, name: "home farm".to_string() });
    let o = commands::offer(g, true, "tp marker home f");
    t.check(firsts(&o, 2) == "home farm" && o.start == 10, "commands: a marker by its whole name");
}

// The editor takes each thing that is offered for `place` and `remove`: a refusal is of another reason than the word.
fn edits(t: &mut Tally, g: &mut Game) {
    let mut refused = String::new();
    for command in ["place", "remove"] {
        for c in commands::offer(g, true, &format!("{} ", command)).choices {
            let line = format!("{} {} 100 100 nonsense", command, c.word);
            let said = editor::command(g, &line, [0.0, 0.0, 3000.0], [0.0, 0.0, -1.0]).unwrap_or(Vec::new()).join(" ");
            if said.contains("expected a thing") || said.contains("expected a kind") || said.contains("expected one piece") {
                refused.push_str(&format!(" {} {}", command, c.word));
            }
        }
    }
    t.check(refused.is_empty(), &format!("commands: place and remove take every thing offered{}", refused));
}

fn giving(t: &mut Tally, g: &mut Game) {
    if let Some(s) = g.survival.as_mut() {
        let one = s.command("give", "red_dot").unwrap_or(String::new());
        let two = s.command("give", "red dot sight 1").unwrap_or(String::new());
        let bad = s.command("give", "red elephant").unwrap_or(String::new());
        t.check(one == "given 1 Red dot sight" && two == one && bad.starts_with("give ITEM COUNT"), "commands: give takes a name with spaces, and says when there is none");
        let mut full = String::new();
        for _i in 0..200 {
            full = s.command("give", "rifle").unwrap_or(String::new());
        }
        t.check(full == "no room in the bag for Hunting rifle", "commands: give says when the bag is full");
    }
}

pub fn run(t: &mut Tally) {
    let open = crate::things::grid_game();
    let mut g = crate::things::grid_game();
    g.enable_cars();
    g.enable_survival();
    offers(t, &open, &mut g);
    edits(t, &mut g);
    giving(t, &mut g);
}
