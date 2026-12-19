use std::collections::BinaryHeap;
use std::cmp::Reverse;
use std::collections::HashMap;

struct Node {
    val: i32,
    next: Option<Box<Node>>,
}

struct List {
    head: Option<Box<Node>>,
}

impl List {
    fn push(&mut self, v: i32) {
        let old = self.head.take();
        self.head = Some(Box::new(Node { val: v, next: old }));
    }
    fn pop(&mut self) -> Option<i32> {
        self.head.take().map(|n| {
            self.head = n.next;
            n.val
        })
    }
}

fn first_char_upper(s: &str) -> Option<char> {
    let c = s.chars().next()?;
    Some(c.to_ascii_uppercase())
}

fn main() {
    let mut heap = BinaryHeap::new();
    for x in [5, 1, 8, 3] {
        heap.push(Reverse(x));
    }
    let mut order = Vec::new();
    while let Some(Reverse(x)) = heap.pop() {
        order.push(x);
    }
    println!("min-heap {:?}", order);
    let mut list = List { head: None };
    list.push(1);
    list.push(2);
    println!("list pop {:?} {:?}", list.pop(), list.pop());
    let grid = [[1, 2, 3], [4, 5, 6], [7, 8, 9]];
    let diag: i32 = (0..3).map(|i| grid[i][i]).sum();
    println!("diag {}", diag);
    let mut m: HashMap<&str, i32> = HashMap::new();
    m.insert("k", 1);
    if let Some(x) = m.get_mut("k") {
        *x += 41;
    }
    println!("get_mut {}", m["k"]);
    let r = loop {
        break 7 * 6;
    };
    println!("loop value {}", r);
    println!("opt ? {:?} {:?}", first_char_upper("abc"), first_char_upper(""));
    const PRIMES: [u32; 4] = [2, 3, 5, 7];
    println!("const arr {}", PRIMES.iter().sum::<u32>());
    let mut ord: Vec<(i32, &str)> = vec![(2, "b"), (1, "z"), (2, "a")];
    ord.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(b.1)));
    println!("tuple sort {:?}", ord);
    let o = 3.cmp(&5);
    match o {
        std::cmp::Ordering::Less => println!("ordering less"),
        _ => println!("other"),
    }
}
