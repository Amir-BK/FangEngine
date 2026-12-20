use rules::{kill, spawn, Run};

fn main() {
    let run = Run::new(10);
    let (run, _) = spawn(run, 5);
    let run = kill(run, 3);
    println!("alive {}", run.alive());
}
