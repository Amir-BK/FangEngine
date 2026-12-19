use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;

static HITS: AtomicUsize = AtomicUsize::new(0);

fn main() {
    let h = thread::spawn(|| 40 + 2);
    println!("join value {}", h.join().unwrap());

    let counter = Arc::new(Mutex::new(0));
    let mut handles = Vec::new();
    for i in 0..4 {
        let c = Arc::clone(&counter);
        handles.push(thread::spawn(move || {
            for _ in 0..100 {
                *c.lock().unwrap() += 1;
            }
            HITS.fetch_add(1, Ordering::SeqCst);
            i * 10
        }));
    }
    let mut rets = Vec::new();
    for h in handles {
        rets.push(h.join().unwrap());
    }
    println!("mutex total {}", *counter.lock().unwrap());
    println!("atomic hits {}", HITS.load(Ordering::SeqCst));
    println!("returns {:?}", rets);

    let (tx, rx) = mpsc::channel();
    for id in 0..3 {
        let tx = tx.clone();
        thread::spawn(move || {
            tx.send(id * id).unwrap();
        });
    }
    drop(tx);
    let mut got: Vec<i32> = rx.iter().collect();
    got.sort();
    println!("channel {:?}", got);
}
