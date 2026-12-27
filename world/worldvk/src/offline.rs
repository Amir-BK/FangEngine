// offline - a frame that nobody waits for (FANG_OFFLINE=1, `FINAL=1 bash tools/film.sh`; docs/design/scenes.md, "Offline"). A window builds what comes
// into view a little a frame and draws less of what is far, so things pop up before a camera that flies fast or comes near. Here every
// frame is finished before it is drawn: all chunks of the view with everything in them, all plants, stand-ins and maps, so a picture depends
// on where the camera is and not on how it came there; and every distance at which detail ends is farther, the more so the longer the lens.

use worldlib::game::Game;

pub const VIEW: i32 = 60; // chunks each way (1.8 km), all with full detail
pub const ROOMS: i32 = 14; // chunks: houses with their rooms (420 m; 90 m in the game)
pub const TREES: usize = 2000000; // records of trees a frame
const FARTHER: f32 = 5.0;
const MOST: f32 = 10.0;
const PLAIN_LENS: f64 = 24.0; // millimetres; a longer one brings the distance nearer

pub fn on() -> bool {
    std::env::var("FANG_OFFLINE").map_or(false, |v| v == "1")
}

// The same for vehicles, which are few: a scene films them with a long lens, so in a quick look at it too.
pub fn vehicles(game: &Game) -> f32 {
    match game.stage.as_ref().and_then(|s| s.lens) {
        Some(l) => farther(game).max(3.0 * ((l.mm / PLAIN_LENS) as f32).max(1.0)),
        None => farther(game),
    }
}

// A factor on the distances at which detail ends: 1 in the game.
pub fn farther(game: &Game) -> f32 {
    if !on() {
        return 1.0;
    }
    let mm = game.stage.as_ref().and_then(|s| s.lens).map_or(PLAIN_LENS, |l| l.mm);
    (FARTHER * ((mm / PLAIN_LENS) as f32).max(1.0)).min(MOST)
}
