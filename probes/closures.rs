fn apply_impl(f: impl Fn(i32) -> i32, x: i32) -> i32 { f(x) }
fn apply_gen<F: Fn(i32) -> i32>(f: F, x: i32) -> i32 { f(x) }
fn make_adder(n: i32) -> impl Fn(i32) -> i32 { move |x| x + n }

fn main() {
    let f = |x: i32| x + 1;
    println!("f(1) = {}", f(1));

    let base = 10;
    let add_base = |x: i32| x + base;
    println!("add_base(5) = {}", add_base(5));

    let mut total = 0;
    let mut acc = |x: i32| total += x;
    acc(3);
    acc(4);
    println!("total = {}", total);

    let name = String::from("moved");
    let owned = move || name.len();
    println!("moved len = {}", owned());

    println!("apply_impl = {}", apply_impl(|x| x * 2, 21));
    println!("apply_gen = {}", apply_gen(|x| x - 1, 0));
    println!("apply_gen named = {}", apply_gen(f, 99));
    let add5 = make_adder(5);
    println!("make_adder = {}", add5(10));
    println!("captured via generic = {}", apply_gen(add_base, 1));
}
