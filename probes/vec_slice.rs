fn main() {
    let mut v = vec![5, 3, 8, 1, 9, 2];
    v.sort();
    println!("sort {:?}", v);
    v.sort_by(|a, b| b.cmp(a));
    println!("sort_by desc {:?}", v);
    let mut words = vec!["pear", "fig", "banana"];
    words.sort_unstable_by_key(|w| w.len());
    println!("by key {:?}", words);
    v.retain(|&x| x % 2 == 1);
    println!("retain {:?}", v);
    let removed = v.remove(1);
    println!("remove {} -> {:?}", removed, v);
    let sr = v.swap_remove(0);
    println!("swap_remove {} -> {:?}", sr, v);
    v.insert(1, 42);
    println!("insert {:?}", v);
    v.extend(vec![7, 7, 7]);
    v.truncate(5);
    println!("truncate {:?}", v);
    let drained: Vec<i32> = v.drain(1..3).collect();
    println!("drain {:?} left {:?}", drained, v);
    println!("contains 7: {} contains 2: {}", v.contains(&7), v.contains(&2));
    println!("position of 7: {:?}", v.iter().position(|&x| x == 7));
    let mut buf = [0u8; 6];
    buf.fill(4);
    println!("fill {:?}", buf);
    buf[..3].copy_from_slice(&[1, 2, 3]);
    buf.swap(0, 5);
    println!("copy+swap {:?}", buf);
    for c in buf.chunks(4) {
        println!("chunk {:?}", c);
    }
    let sums: Vec<i32> = [1, 2, 3, 4].windows(2).map(|w| w[0] + w[1]).collect();
    println!("windows {:?}", sums);
    let (l, r) = buf.split_at_mut(3);
    l[0] = 100;
    r[0] = 200;
    println!("split_at_mut {:?}", buf);
    let sorted = [1, 3, 5, 7, 9];
    println!("bsearch {:?} {:?}", sorted.binary_search(&7), sorted.binary_search(&4));
    v.clear();
    println!("cleared len {}", v.len());
}
