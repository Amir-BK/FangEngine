fn main() {
    let x = 5i32;
    let p = &x as *const i32;
    let y = unsafe { *p };
    println!("unsafe deref {}", y);
}
