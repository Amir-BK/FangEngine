fn main() {
    let v = vec![3, 1, 4, 1, 5, 9, 2, 6];
    let total = v.iter().fold(0, |acc, x| acc + x);
    println!("fold {}", total);
    let fm: Vec<i32> = v.iter().take(3).flat_map(|&x| vec![x, x * 10]).collect();
    println!("flat_map {:?}", fm);
    let tw: Vec<&i32> = v.iter().take_while(|&&x| x < 5).collect();
    println!("take_while {:?}", tw);
    let sk: Vec<i32> = v.iter().skip(5).copied().collect();
    println!("skip {:?}", sk);
    let ch: Vec<i32> = (1..3).chain(7..9).collect();
    println!("chain {:?}", ch);
    println!("min_by_key {:?}", v.iter().min_by_key(|&&x| (x as i32 - 5).abs()));
    let fl = [2.5_f64, -1.0, 7.25];
    let mx = fl.iter().cloned().fold(f64::MIN, f64::max);
    println!("max f64 {}", mx);
    let best = fl.iter().max_by(|a, b| a.partial_cmp(b).unwrap());
    println!("max_by {:?}", best);
    let fsum: f64 = fl.iter().sum();
    println!("sum f64 {}", fsum);
    let mut pk = v.iter().peekable();
    let mut runs = 0;
    while let Some(x) = pk.next() {
        if let Some(&&nx) = pk.peek() {
            if nx > *x { runs += 1; }
        }
    }
    println!("peekable ups {}", runs);
    println!("last {:?} count {}", v.iter().last(), v.iter().filter(|x| **x > 2).count());
    let any = v.iter().any(|&x| x == 9);
    let all = v.iter().all(|&x| x > 0);
    println!("any {} all {}", any, all);
    let mut sorted = v.clone();
    sorted.sort_by_key(|&x| std::cmp::Reverse(x));
    sorted.dedup();
    println!("sorted+dedup {:?}", sorted);
    let words: Vec<String> = vec!["b".to_string(), "a".to_string()];
    let mut w2 = words.clone();
    w2.sort();
    println!("strings sorted {:?}", w2);
    let rs: String = "abc".chars().rev().collect();
    println!("rev string {}", rs);
    let nested = vec![vec![1, 2], vec![3]];
    let flat: Vec<i32> = nested.into_iter().flatten().collect();
    println!("flatten {:?}", flat);
}
