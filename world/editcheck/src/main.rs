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
    eprintln!("usage: editcheck [check FILE | things SEED grid|organic X Y R [rooms] | times] [relief]");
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
    if args.len() != 0 {
        usage();
    }
    let mut t = Tally { passed: 0, failed: 0 };
    parser::run(&mut t);
    trees::run(&mut t);
    dressing::run(&mut t);
    cars::run(&mut t);
    partial::run(&mut t);
    console::run(&mut t);
    commands::run(&mut t);
    kept::run(&mut t);
    pointer::run(&mut t);
    houses::run(&mut t);
    byhand::run(&mut t);
    furniture::run(&mut t);
    inroom::run(&mut t);
    handroom::run(&mut t);
    if t.failed == 0 {
        println!("ALL PASS ({} checks)", t.passed);
    } else {
        println!("{} of {} checks FAILED", t.failed, t.passed + t.failed);
        std::process::exit(1);
    }
}
