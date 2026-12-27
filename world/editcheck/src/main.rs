// editcheck - the tool and the self-check of the world's edit files (worldgen::edits, docs/design/edits.md). Headless.
//   editcheck check FILE                          what each edit of a file does: warnings for what takes nothing or lands badly
//   editcheck things SEED grid|organic X Y R      what can be removed there, nearest first
//   editcheck things SEED grid|organic X Y R rooms    the rooms of the houses there: corners, doors, windows and furniture
//   editcheck                                     the self-check: PASS and FAIL lines, "ALL PASS" last
//   editcheck times                               what a console command costs with the listings kept and without, and a context with
//                                                 placed houses near
// `relief` as a last word turns the mountain layer on (it takes trees off the heights). tools/edits.sh builds and runs this.

mod byhand;
mod cars;
mod commands;
mod console;
mod dressing;
mod furniture;
mod handroom;
mod houses;
mod indoor;
mod inroom;
mod kept;
mod live;
mod parser;
mod partial;
mod placed;
mod pointer;
mod report;
mod same;
mod things;
mod trees;

fn usage() {
    eprintln!("usage: editcheck [check FILE | things SEED grid|organic X Y R [rooms] | times | part [K]] [relief]");
    std::process::exit(2);
}

// The self-check's tally.
pub struct Tally {
    pub passed: u32,
    pub failed: u32,
}

impl Tally {
    pub fn check(&mut self, ok: bool, what: &str) {
        if ok {
            self.passed += 1;
            println!("PASS {}", what);
        } else {
            self.failed += 1;
            println!("FAIL {}", what);
        }
    }
}

// What it checks, in parts that do not depend on each other: `editcheck part K` is one of them alone, `editcheck part` says how many there are.
const PARTS: usize = 7;

fn run_part(k: usize, t: &mut Tally) {
    match k {
        0 => {
            parser::run(t);
            trees::run(t);
            dressing::run(t);
            cars::run(t);
        }
        1 => partial::run(t),
        2 => {
            console::run(t);
            commands::run(t);
            kept::run(t);
            pointer::run(t);
        }
        3 => houses::run(t),
        4 => {
            byhand::run(t);
            furniture::run(t);
        }
        5 => inroom::run(t),
        _ => handroom::run(t),
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    args.remove(0);
    let relief = args.len() > 0 && args[args.len() - 1] == "relief";
    if relief {
        args.pop();
    }
    if args.len() == 2 && args[0] == "check" {
        std::process::exit(report::check(&args[1], relief));
    }
    if args.len() == 6 && args[0] == "things" {
        std::process::exit(report::things(&args[1..], relief, false));
    }
    if args.len() == 7 && args[0] == "things" && args[6] == "rooms" {
        std::process::exit(report::things(&args[1..6], relief, true));
    }
    if args.len() == 1 && args[0] == "times" {
        kept::times();
        placed::times();
        inroom::times();
        handroom::times();
        return;
    }
    let mut only = PARTS;
    if args.len() > 0 && args[0] == "part" {
        only = if args.len() > 1 { args[1].parse().unwrap_or(PARTS) } else { PARTS };
        if only >= PARTS {
            println!("{}", PARTS);
            return;
        }
    } else if args.len() != 0 {
        usage();
    }
    let mut t = Tally { passed: 0, failed: 0 };
    for k in 0..PARTS {
        if only == PARTS || only == k {
            run_part(k, &mut t);
        }
    }
    if t.failed == 0 {
        println!("ALL PASS ({} checks)", t.passed);
    } else {
        println!("{} of {} checks FAILED", t.failed, t.passed + t.failed);
        std::process::exit(1);
    }
}
