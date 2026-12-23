// waves - the swell of the sea (docs/design/water.md): four sines that move the drawn surface up and down, the same for the water's
// shader (fangvk/shaders/waves.glsl: change the two together) and for what floats on it. Only for drawing: every rule uses the still level.
//
// A wave has whole numbers of periods over the look's frame (4096 renderer units of 100 game units) both ways and over 65536 seconds, so
// that nothing jumps where the frame or the clock starts again. The speeds are those of waves of their length in deep water.

use fang::math::sin;

pub const FRAME: f64 = 409600.0; // game units
pub const CLOCK: f64 = 65536.0; // seconds
pub const COUNT: usize = 4;
pub const ALONG: [[f64; 2]; COUNT] = [[371.0, 173.0], [-402.0, 507.0], [942.0, -281.0], [160.0, 155.0]]; // 30, 19, 12.5 and 55 m long
pub const TURNS: [f64; COUNT] = [14928.0, 18780.0, 23170.0, 11044.0]; // periods of 4.4, 3.5, 2.8 and 5.9 s
pub const RISE: [f64; COUNT] = [6.0, 3.4, 2.0, 5.0]; // half the height from trough to crest, game units
pub const DEEP: f64 = 90.0; // the swell has died out at the shore and is whole from this depth on
pub const LAKE: f64 = 0.12; // how much of it a lake has (World::openness)

fn part(v: f64) -> f64 {
    v - v.floor()
}

// How far along its period each wave is at the origin at time `t`, 0 to 1: what the shader is given, as its own clock is too coarse.
pub fn phases(t: f64) -> [f32; COUNT] {
    let mut out = [0.0f32; COUNT];
    let c = part(t / CLOCK);
    for i in 0..COUNT {
        out[i] = part(c * TURNS[i]) as f32;
    }
    out
}

// How much of the swell there is over a depth of water.
pub fn share(depth: f64) -> f64 {
    let d = (depth / DEEP).max(0.0).min(1.0);
    d * d * (3.0 - 2.0 * d)
}

// How high the surface stands above the still level at (x, y), game units: `depth` is the still water's there, `open` World::openness.
pub fn height(x: f64, y: f64, t: f64, depth: f64, open: f64) -> f64 {
    let k = share(depth) * open;
    if k <= 0.0 {
        return 0.0;
    }
    let c = phases(t);
    let mut h = 0.0;
    for i in 0..COUNT {
        let turn = part((ALONG[i][0] * x + ALONG[i][1] * y) / FRAME - c[i] as f64);
        h += RISE[i] * (sin((turn as f32) * fang::math::TWO_PI) as f64);
    }
    h * k
}
