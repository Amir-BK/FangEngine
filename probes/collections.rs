use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

fn main() {
    let text = "the cat the dog the end cat";
    let mut counts: HashMap<String, usize> = HashMap::new();
    for w in text.split(' ') {
        *counts.entry(w.to_string()).or_insert(0) += 1;
    }
    let mut keys: Vec<&String> = counts.keys().collect();
    keys.sort();
    for k in keys {
        println!("hash {} = {}", k, counts[k]);
    }
    println!("get: {:?} {:?}", counts.get("the"), counts.get("zebra"));

    let mut bt: BTreeMap<i32, &str> = BTreeMap::new();
    bt.insert(3, "c");
    bt.insert(1, "a");
    bt.insert(2, "b");
    println!("btree = {:?}", bt);
    for (k, v) in &bt {
        print!("{}{} ", k, v);
    }
    println!();
    if let Some(v) = bt.get(&2) {
        println!("found {}", v);
    }

    let mut hs: HashSet<i32> = HashSet::new();
    hs.insert(1);
    hs.insert(2);
    hs.insert(1);
    println!("hs len {} has2 {}", hs.len(), hs.contains(&2));

    let mut dq: VecDeque<i32> = VecDeque::new();
    dq.push_back(1);
    dq.push_back(2);
    dq.push_front(0);
    println!("dq = {:?}", dq);
    println!("pop front {:?} back {:?}", dq.pop_front(), dq.pop_back());

    let mut by_name: HashMap<String, Vec<i32>> = HashMap::new();
    by_name.entry("a".to_string()).or_default().push(5);
    println!("vec in map {:?}", by_name.get("a"));
}
