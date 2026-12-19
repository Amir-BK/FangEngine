fn main() {
    let v = vec![1, 2, 3, 4, 5, 6];
    let mut s = 0;
    for x in v.iter() {
        s += x;
    }
    println!("sum loop = {}", s);

    let mut w = vec![10, 20, 30];
    for x in w.iter_mut() {
        *x += 1;
    }
    println!("iter_mut = {:?}", w);

    for (i, x) in v.iter().enumerate() {
        if i == 2 {
            println!("enumerate idx {} val {}", i, x);
        }
    }

    let evens_sq: i32 = v.iter().map(|x| x * x).filter(|x| x % 2 == 0).sum();
    println!("map/filter/sum = {}", evens_sq);

    let z = v.iter().cloned().zip("abc".chars()).collect::<Vec<_>>();
    println!("zip = {:?}", z);
    let doubled = v.iter().map(|x| x * 2).collect::<Vec<_>>();
    println!("collect = {:?}", doubled);
    let rev: Vec<i32> = (0..5).rev().collect();
    println!("rev = {:?}", rev);
    let stepped: Vec<i32> = (0..20).step_by(5).collect();
    println!("step_by = {:?}", stepped);
    let inclusive_sum: i32 = (1..=10).sum();
    println!("inclusive sum = {}", inclusive_sum);
    let rs: Vec<i32> = (0..10).rev().step_by(3).collect();
    println!("rev step = {:?}", rs);
}
