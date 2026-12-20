// Contracts cannot be written in a .rs file.
pub fn below_five(x: u32) -> u32
    requires { x < 5 }
    ensures { result ≡ x }
{
    x
}
