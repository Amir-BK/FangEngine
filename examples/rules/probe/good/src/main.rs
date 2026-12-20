// A Rust-dialect program using the proved rules kernel. Every precondition is met, so this builds with a verdict.
use rules::{kill, spawn, xp_needed, Run};

fn main() {
    let run = Run::new(10);
    let (run, made) = spawn(run, 5); // 5 zombies fit under the cap of 10
    let run = kill(run, 3); // requires alive > 0: spawn's contract says alive is now 5
    let need = xp_needed(7); // requires 1 <= level <= 99
    println!("made {} alive {} need {}", made, run.alive(), need);
}
