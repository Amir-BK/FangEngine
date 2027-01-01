// survivalcheck - plays scripted input through Game with survival on, headless, and prints Survival::report lines. It checks that
// the parts are wired to each other, not that the game is balanced. One file per part; a slice adds its checks to its own.
// The exit code is not 0 if anything fails. No clock: the same text on every run.

mod arms;
mod balance;
mod ballistics;
mod director;
mod boats;
mod plough;
mod blast;
mod blaze;
mod blastsounds;
mod breaking;
mod building;
mod craft;
mod crash;
mod deaddraw;
mod city;
mod clothes_report;
mod collapse;
mod keep;
mod wreck;
mod doors;
mod edits;
mod ferry;
mod flow;
mod fight;
mod fit;
mod foes;
mod cabin;
mod camp;
mod fortify;
mod hardcore;
mod harness;
mod inventory;
mod island;
mod bunker;
mod ladders;
mod lens;
mod life;
mod knocks;
mod logs;
mod loot;
mod lying;
mod motion;
mod needs;
mod night;
mod pads;
mod place_park;
mod place_port;
mod ownsiege;
mod gables;
mod gear;
mod mend;
mod leaves;
mod poke;
mod atwindow;
mod hunt;
mod room;
mod swing;
mod sills;
mod warn;
mod place_tower;
mod place_wreck;
mod places;
mod played;
mod rivers;
mod reach;
mod roads;
mod roofs;
mod siege;
mod rooflook;
mod ragged;
mod rounds;
mod ruinlook;
mod peek;
mod royale;
mod airlift;
mod squad;
mod rush;
mod sea;
mod sight;
mod sights;
mod signal;
mod thrill;
mod storeys;
mod swarm;
mod timber;
mod treesounds;
mod housesounds;
mod firelook;
mod firesounds;
mod sites;
mod steady;
mod swim;
mod testmap;
mod view;
mod wildlife;

// `survivalcheck foes loot`: only those parts (they do not depend on each other).
fn part(name: &str) -> bool {
    std::env::args().count() < 2 || std::env::args().any(|a| a == name)
}

fn main() {
    worldlib::reuse::on(); // it makes the same islands over and over
    foes::modes();
    if balance::asked() { return; } // `balance PLACE`: how hard the nights are
    // `survivalcheck golden-needs`: only the needs and bag printer, for tools/golden/survival-needs.mjs
    if std::env::args().any(|a| a == "golden-needs") {
        needs::golden();
        return;
    }
    if loot::golden_asked() { return; } // `golden-loot`: the loot tables for tools/golden
    if clothes_report::asked() { return; } // `clothes`: how often each garment is found
    let mut c = harness::Check::new();
    if roads::all_asked(&mut c) {
        std::process::exit(if c.failures == 0 { 0 } else { 1 });
    }
    if part("view") { view::run(&mut c); }
    if part("deaddraw") { deaddraw::run_all(&mut c); }
    if part("arms") { arms::run(&mut c); }
    if part("sight") { sight::run(&mut c); }
    if part("doors") { doors::run(&mut c); }
    if part("ruinlook") { ruinlook::run(&mut c); }
    if part("sites") { sites::run(&mut c); }
    if part("lodge") { sites::run_lodge(&mut c); }
    if part("ladders") { ladders::run(&mut c, worldgen::civic::SHOP); ladders::built(&mut c); }
    if part("bunker") { bunker::run(&mut c); }
    if part("loft") { ladders::run(&mut c, worldgen::civic::BARN); }
    if part("edits") { edits::run(&mut c); }
    if part("foes") { foes::run(&mut c); }
    if part("fight") { fight::run(&mut c); }
    if part("ballistics") { ballistics::run(&mut c); }
    if part("rounds") { rounds::run(&mut c); }
    if part("sights") { sights::run(&mut c); }
    if part("lying") { lying::run(&mut c); }
    if part("steady") { steady::run(&mut c); }
    if part("breaking") { breaking::run(&mut c); }
    if part("blast") { blast::run(&mut c); }
    if part("plough") { plough::run(&mut c); }
    if part("blaze") { blaze::run(&mut c); }
    if part("blastsounds") { blastsounds::run(&mut c); }
    if part("timber") { timber::run(&mut c); }
    if part("roofs") { roofs::run(&mut c); }
    if std::env::args().any(|a| a == "roofsurvey") { roofs::survey(&mut c); }
    if std::env::args().any(|a| a == "rooftable") { roofs::table(&mut c); }
    if part("rooflook") { rooflook::run(&mut c); }
    if part("ragged") { ragged::run(&mut c); }
    if part("logs") { logs::run(&mut c); }
    if part("knocks") { knocks::run(&mut c); }
    if part("collapse") { collapse::run(&mut c); }
    if part("building") { building::run(&mut c); }
    if part("city") { city::run(&mut c); }
    if part("wreck") { wreck::run(&mut c); }
    if part("keep") { keep::run(&mut c); }
    if part("craft") { craft::run(&mut c); }
    if part("crash") { crash::run(&mut c); }
    if part("cabin") { cabin::run(&mut c); }
    if part("storeys") { storeys::run(&mut c); }
    if part("gables") { gables::run(&mut c); }
    if part("mend") { mend::run(&mut c); }
    if part("sills") { sills::run(&mut c); }
    if part("leaves") { leaves::run(&mut c); }
    if part("poke") { poke::run(&mut c); }
    if part("room") { room::run(&mut c); }
    if part("atwindow") { atwindow::run(&mut c); }
    if part("hunt") { hunt::run(&mut c); }
    if part("swing") { swing::run(&mut c); }
    if part("warn") { warn::run(&mut c); }
    if part("fortify") { fortify::run(&mut c); }
    if part("siege") { siege::run(&mut c); }
    if part("ownsiege") { ownsiege::run(&mut c); }
    if part("camp") { camp::run(&mut c); }
    if part("reach") { reach::run(&mut c); }
    if part("motion") { motion::run(&mut c); }
    if part("needs") { needs::run(&mut c); }
    if part("inventory") { inventory::run(&mut c); }
    if part("fit") { fit::run(&mut c); }
    if part("gear") { gear::run(&mut c); }
    if part("loot") { loot::run(&mut c); }
    if part("wildlife") { wildlife::run(&mut c); }
    if part("night") { night::run(&mut c); }
    if part("director") { director::run(&mut c); }
    if part("thrill") { thrill::run(&mut c); }
    if part("treesounds") { treesounds::run(&mut c); }
    if part("housesounds") { housesounds::run(&mut c); }
    if part("firelook") { firelook::run(&mut c); }
    if part("firesounds") { firesounds::run(&mut c); }
    if part("hardcore") { hardcore::run(&mut c); }
    if part("island") { island::run(&mut c); }
    if part("testmap") { testmap::run(&mut c); }
    if part("airlift") { airlift::run(&mut c); }
    if part("squad") { squad::run(&mut c); }
    if part("rush") { rush::run(&mut c); }
    if part("swarm") { swarm::run(&mut c); }
    if part("peek") { peek::run(&mut c); }
    if part("royale") { royale::run(&mut c); }
    if part("royaleidle") { royale::run_out(&mut c); }
    if part("royaleloot") { royale::run_loot(&mut c); }
    if part("royalezombies") { royale::run_zombies(&mut c); }
    if part("royalesiege") { royale::run_siege(&mut c); }
    if part("royalefar") { royale::run_far(&mut c); }
    if part("life") { life::run(&mut c); }
    if part("lens") { lens::run(&mut c); }
    if part("pads") { pads::run(&mut c); }
    if part("rivers") { rivers::run(&mut c); }
    if part("flow") { flow::run(&mut c); }
    if part("sea") { sea::run(&mut c); }
    if part("boats") {
        boats::run(&mut c);
        played::run_all(&mut c);
    }
    if part("swim") { swim::run(&mut c); }
    if part("places") { places::run(&mut c); }
    if part("ferry") { ferry::run(&mut c); }
    if part("signal") { signal::run(&mut c); }
    if part("roads") { roads::run(&mut c); }
    if c.failures == 0 {
        println!("ALL PASS");
    } else {
        println!("{} FAILED", c.failures);
        std::process::exit(1);
    }
}
