// Same program, but `kill` is called on a fresh run where nobody is alive, which its `requires { 0 < run.alive }` forbids.
use rules::{kill, xp_needed, Run};

fn main() {
    let run = Run::new(10);
    let run = kill(run, 3);
    let need = xp_needed(7);
    println!("alive {} need {}", run.alive(), need);
}
