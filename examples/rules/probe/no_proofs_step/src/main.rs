use rules::{spawn, step, Event, Run};

fn main() {
    let run = Run::new(10);
    let (run, made) = spawn(run, 5);
    let run = step(run, Event::Hit(30));
    let run = step(run, Event::Kill(3));
    println!("made {} alive {} hp {}", made, run.alive(), run.hp());
}
