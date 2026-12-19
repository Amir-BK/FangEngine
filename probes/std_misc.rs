use std::cell::RefCell;
use std::mem;
use std::rc::Rc;
use std::time::Instant;

#[derive(Debug)]
enum Tree {
    Leaf(i32),
    Node(Box<Tree>, Box<Tree>),
}

fn total(t: &Tree) -> i32 {
    match t {
        Tree::Leaf(v) => *v,
        Tree::Node(l, r) => total(l) + total(r),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    println!("argc {}", args.len());
    for a in args.iter().skip(1) {
        println!("arg {}", a);
    }
    let t0 = Instant::now();
    let mut s = 0u64;
    for i in 0..1000u64 {
        s += i;
    }
    let el = t0.elapsed();
    println!("sum {} elapsed_nonneg {}", s, el.as_nanos() >= 0);
    let mut a = 1;
    let mut b = 2;
    mem::swap(&mut a, &mut b);
    println!("swap {} {}", a, b);
    let old = mem::replace(&mut a, 10);
    println!("replace old {} new {}", old, a);
    let mut name = String::from("taken");
    let got = mem::take(&mut name);
    println!("take got {} left '{}'", got, name);
    let shared = Rc::new(RefCell::new(vec![1]));
    let other = Rc::clone(&shared);
    other.borrow_mut().push(2);
    shared.borrow_mut().push(3);
    println!("rc {:?} count {}", shared.borrow(), Rc::strong_count(&shared));
    let tree = Tree::Node(
        Box::new(Tree::Leaf(4)),
        Box::new(Tree::Node(Box::new(Tree::Leaf(5)), Box::new(Tree::Leaf(6)))),
    );
    println!("tree total {}", total(&tree));
    println!("tree {:?}", tree);
    println!(
        "wrapping {} checked {:?} {:?} saturating {}",
        250u8.wrapping_add(10),
        250u8.checked_add(10),
        250u8.checked_add(5),
        250u8.saturating_add(10)
    );
    println!("i32 wrapping_mul {}", i32::MAX.wrapping_mul(2));
}
