fn compose<A, B, C>(f: impl Fn(A) -> B, g: impl Fn(B) -> C) -> impl Fn(A) -> C {
    move |x| g(f(x))
}

fn run_once<F: FnOnce() -> String>(f: F) -> String {
    f()
}

fn make_ops() -> Vec<Box<dyn Fn(i32) -> i32>> {
    let mut v: Vec<Box<dyn Fn(i32) -> i32>> = Vec::new();
    v.push(Box::new(|x| x + 1));
    let k = 3;
    v.push(Box::new(move |x| x * k));
    v
}

fn main() {
    let inc_then_double = compose(|x: i32| x + 1, |x: i32| x * 2);
    println!("compose {}", inc_then_double(4));
    let s = String::from("owned");
    println!("once {}", run_once(move || s + "!"));
    let ops = make_ops();
    let results: Vec<i32> = ops.iter().map(|f| f(10)).collect();
    println!("boxed ops {:?}", results);
    let mut counter = 0;
    let mut bump = || {
        counter += 2;
        counter
    };
    bump();
    println!("fnmut {}", bump());
    let fs: [fn(i32) -> i32; 2] = [|x| x - 1, |x| x * x];
    println!("fn pointers {} {}", fs[0](5), fs[1](5));
}
