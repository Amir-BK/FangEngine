// survivalcheck - plays scripted input through Game with survival on, headless, and prints Survival::report lines. It checks that
// the parts are wired to each other, not that the game is balanced. One file per part; a slice adds its checks to its own.
// The exit code is not 0 if anything fails. No clock: the same text on every run.

mod balance;
mod fight;
mod foes;
mod harness;
mod life;
mod loot;
mod needs;
mod night;
mod sight;

fn main() {
    foes::modes();
    if balance::asked() { return; } // `balance PLACE`: how hard the nights are
    // `survivalcheck golden-needs`: only the needs and bag printer, for tools/golden/survival-needs.mjs
    if std::env::args().any(|a| a == "golden-needs") {
        needs::golden();
        return;
    }
    if loot::golden_asked() { return; } // `golden-loot`: the loot tables for tools/golden
    let mut c = harness::Check::new();
    sight::run(&mut c);
    foes::run(&mut c);
    fight::run(&mut c);
    needs::run(&mut c);
    loot::run(&mut c);
    night::run(&mut c);
    life::run(&mut c);
    if c.failures == 0 {
        println!("ALL PASS");
    } else {
        println!("{} FAILED", c.failures);
        std::process::exit(1);
    }
}
