// Fang world on Vulkan: the same world, controls, HUD and seeds as world/world, drawn by the GPU backend (fangvk) at
// 1280 x 720 with multisampling, per-fragment lighting and fog, and a sky. worldlib has everything that is not drawing; this file
// uploads each streamed chunk's batch as a GPU mesh and skins the figure on the CPU into the dynamic vertex buffer. Two ways to run:
//   offscreen (the default): the finished frame is read back, the HUD drawn on it by the CPU, and it goes down the FANG protocol
//     (stdin/stdout) to the bridge; no clock and no window, so a run is a function of its input.
//   --window (or FANG_VK_WINDOW=1): a window (on the X server, or a Win32 window in the Windows build); frames are presented through a swapchain with no readback and no pipe,
//     the HUD is drawn by the GPU as rectangles, keys come from the window, and the time between frames is the real one.
// Environment, both: FANG_VK_SIZE=WxH (offscreen: the frame size, default 1280x720; in a window: an explicit size that is rendered
// at and scaled to the window by the blit, where without it the frame is the size of the window), FANG_VK_VIEW=n (starting view distance in chunks), and fangvk's
// own (FANG_VK_VALIDATE, FANG_VK_MSAA, FANG_VK_SCALE, FANG_VK_DEVICE, FANG_VK_HLSL=1: the sky from HLSL). Offscreen: FANG_VK_TIMING=1 (print where the time goes, every 120 frames, to
// stderr). Window: FANG_VK_VSYNC=0|1 (default 1), FANG_VK_FRAMES=n (leave after n frames), FANG_VK_SCRIPT=[[frames,mask],...] or [[frames,mask,dx,dy,buttons,wheel],...] (the
// snapshot tool's script format: keys and mouse for a number of frames, in turn; then none; the mask bit 0x8000 is Escape), FANG_VK_RESIZE=frame:WxH[,frame:WxH...] (ask the window
// manager for a new window size at a frame), FANG_VK_CAPTURE=path (write the last frame, HUD included, as a PPM; with
// FANG_VK_CAPTURE_LAST=N,STEP and a tape also every STEPth of the last N, to path.FRAME.ppm), FANG_VK_HEADLESS=1 (create
// the window but never map it: for test runs, nothing appears on the desktop; the swapchain, presents and key script work as usual).
// The full game is what there is without a switch: the richer look, clouds, mountains, the land beyond the chunks, cars, houses with rooms, and an
// island's sea, rivers and roads. FANG_VK_LOOK, FANG_VK_CLOUDS, FANG_RELIEF, FANG_VK_FAR, FANG_CARS, FANG_BIKES, FANG_HOUSES, FANG_SEA, FANG_RIVERS, FANG_FLOW and FANG_ROADS=0
// each turn one off, for the checks; FANG_PLAIN=1 all of them that are not set to 1 (settings.rs, FULL).
// The towns are organic: free-angle streets and lots (worldgen::organic).
// Onslaught mode (key O, see worldlib's onslaught.rs): the zombies are instanced posed meshes (fangvk's horde_draw: one draw per pose);
// FANG_HORDE=n starts every run with n zombies alive and holds the count.
// Far view: FANG_VK_MAXVIEW=n (the farthest - and + go, default 48, at most 64; it sizes the chunk store), FANG_VK_DETAIL=n (chunks farther than n from
// the camera are the far variant, default 16), FANG_VK_STREAM_MS=n (window: chunk-building budget per frame, default 2). Key G goes to the
// nearest airfield. The An-2 (worldlib's flight.rs) stands on the apron of the airfield the figure arrives at (F boards it near the plane): FANG_AUTOPILOT=takeoff|circuit flies it by script (take-off, or take-off, a left-hand circuit and a landing on the same strip), FANG_FLIGHT_CAM=chase|cockpit|flyby picks the camera it starts with (key V cycles), and the plane is skinned on the CPU into the dynamic vertex buffer like the figure. Window measurement: FANG_VK_SECONDS=n (leave after n seconds), FANG_VK_STILL_SECONDS=n
// (hold the script back and fill the view first), FANG_VK_SCRIPT_MS=1 (script times in milliseconds), FANG_VK_SLOW_MS=n (report frames slower than n ms,
// when the run is over), FANG_VK_HIST_AFTER=n (the end's counts of slow frames and the five worst begin n seconds into the script, default 5; frames.rs).
// Beyond the chunks: a ray-marched height map out to about 16 km with sun shadows and haze (fangvk/README.md), and on it stand-in trees, houses, and
// flat strips of road, runway and apron (trees.rs).
// FANG_WEATHER=auto|off|clear|mist|windy|rain|storm|snow|blizzard (auto by default; needs the look): weather.rs; FANG_REDUCE_FLASHES=1: gentle lightning.
// FANG_VK_SOUND=1 (off by default): the world is heard; see sound.rs for its other switches.
// FANG_CMD="tp town; time 21:00": console commands to start with (console.rs; ` or F1 opens the console in the window), before the
// first frame or, with FANG_CMD_AT=N, after the Nth frame's update; `at N` among them holds back what follows it in the same way.
// F2 (or `edit` in the console): edit mode, aim and click to place, move and remove things (worldlib's pointer.rs; drawn by pointerdraw.rs).
// FANG_TRAFFIC=n (off by default): n other aeroplanes in the sky (worldlib's traffic.rs), drawn out to 6.5 km.
// FANG_VK_JOIN=0: the richer look's chunks keep their ground to the edge of the view; else it gives way to the far ground before (FarView::join).
// FANG_VK_TREES_KM=k: the radius of the distant trees (default 24, at most 32; the houses and roads stay at 12 unless it is set, and go to at most 16);
// FANG_VK_TREES_RATE=n: tiles built a frame (default 2); see trees.rs. The starting view is 24 chunks unless FANG_VK_VIEW says otherwise.
// Measuring (offscreen, tools/check-pop.sh): FANG_VK_FILL=1 (the first frame builds the whole view and its stand-ins), FANG_VK_PREFILL=n (only the
// first n frames do; then the streaming budget again), FANG_VK_RANGE=n (in frame n the fog runs from the eye to RANGE_END and is black, the sky too;
// from frame n + 1 it is white: white minus black is each pixel's distance) or FANG_VK_RANGE=alpha (every frame is the usual picture with that
// distance, 0 to 255 for the eye to RANGE_END, in its alpha bytes: the frame is drawn once more, in black fog, and 1 minus that over the picture
// is the share of the way, which holds where the picture itself has no fog),
// FANG_VK_POSE=1 (a line a frame on stderr: the frame number, the eye in renderer units from the world's origin, and its forward, right and up).

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use fang::camera::Camera;
use fang::batch::Batch;
use fang::color::Color;
use fang::frame::Framebuffer;
use fang::host::{BUTTON_MIDDLE, Host, Input, BUTTON_LEFT, KEY_ESCAPE};
use fang::math::{Mat4, Vec3};
use fang::pad::Pad;
use fang::render::CullView;
use fangvk::typing;
use fangvk::gpu::{Environment, Gpu, GpuOptions, MeshId, WindowTarget};
use fang::math::{cos, sin, PI};
use worldgen::colour::mix3;
use worldlib::farmap::{self, FarBaker};
use fangvk::sys::{FORMAT_R16_UNORM, FORMAT_R32_SFLOAT, FORMAT_R8G8B8A8_UNORM};
use fangvk::mesh::{push_batch, push_skinned, HordeInstance, Vertex, VERTEX_BYTES};
use fangvk::window::Window;
use worldlib::game::{push_label, push_value, Game, HudText, FOG, MOUSE_SENS, SKY_TOP};
use worldlib::onslaught::{Figure, Tracer, LOD_DIST};
use worldlib::survive_held::MuzzleFlash;
use worldlib::ragdoll::Doll;
use worldlib::zombie_pose::Slot;
use worldlib::waves;
use worldlib::world;

mod boatdraw; // the boats (FANG_SEA=1)
mod bikedraw;  // the bicycles (FANG_BIKES)
mod skydraw;
mod offline;   // every frame finished before it is drawn (FANG_OFFLINE)
mod stagedraw; // the parachute
mod skyscene; // made-up aircraft and jumpers, for pictures (FANG_SKY)
mod seascene; // and made-up boats (FANG_SHORE)
mod blastdraw; // what one sees of what goes up: flash, fire, dust, smoke, what flies, the way a thing is thrown
mod swarmdraw; // Airlift's swarm, the dead as seen from the air
mod shotdraw; // and of a shot: its streak, the glow and the light of its flash
mod blazedraw; // fire that goes from thing to thing: flames, smoke, its light and sparks
mod cardraw;
mod helidraw;
mod seatdraw; // one's own figure in a car or an aircraft
mod console; // the line for commands (` or F1): teleporting, the time of day, editing the world
mod daylight; // the time of day (FANG_TIME, FANG_DAY, the period key)
mod dash; // the instruments of the car and the plane, in the richer look
mod breathdraw; // the breath of people in the cold
mod dustdraw; // dust where houses and trees come down, and the flames and smoke of fires
mod figures; // the dressed player and crowd of the richer look
mod groves;
mod craftdraw; // diegetic C1 crafting: translucent blueprint ghosts and drop-zone overlay
mod fortifydraw; // making a house fast: the plans, and their list beside the bag
mod map; // the map on M
mod markdraw; // and its markers in the world
mod royaledraw; // the wall of a battle royale's circle
mod plants;
mod scopeplants; // the same through a rifle scope
mod trample; // persistent toroidal grass trample map
mod snowmap; // persistent toroidal snow deformation map (512x512 RGBA8)
mod snowmesh; // camera-centered 3D displaced snow blanket
mod pointerdraw; // edit mode: the thing in the hand, the frame round the one aimed at, the words
mod rushdraw; // Onslaught's
mod airliftdraw; // and Airlift's
mod squaddraw; // and Squad's,
mod roofcut; // with the roofs off where somebody is
mod screen; // the clean overlay of the richer look
mod weather; // rain, snow, storms (FANG_WEATHER)
mod sockdraw; // the windsocks, which move
mod sound; // what is heard (FANG_VK_SOUND=1)
mod echoes; // and what the walls do to it (FANG_ECHO)
mod ridges; // the far ground's fine heights on the mountains
mod perf; // what the frames of a session cost, second by second (FANG_REPORT, FANG_PERF)
mod report; // F8: what is wrong, said from inside the session (FANG_REPORT)
mod tape; // a session written down and played again (FANG_TAPE, FANG_TAPE_PLAY)
mod held; // survival: what is drawn in the hand and on the ground
mod closeupdraw; // the goods on the shelves, lamps and television sets near the camera
mod clutterdraw; // what lies about in the open houses near the camera
mod timberdraw; // felled trees and the notches in those that stand
mod ruinmesh; // the houses that come down
mod invdraw; // survival: the inventory window on the screen (worldlib's invwin),
mod invpics; // and the pictures of things and figure in it
mod survhud; // survival: its words on the screen
mod survhud_draw;
mod ink; // the interface's colours and sizes
mod frames;
mod heavens; // the stars and the moon's phase
mod birds;
mod trees;
mod housemesh; // the real buildings beyond the chunks, out to FANG_VK_HOUSE_KM
mod afardraw; // the vehicles that stand too far off for cardraw and the others
mod landmarks; // the sites' towers, walls and the memorial, beyond the chunks
mod wires; // the power grid's wires, near and far
mod settings;
mod online; // a world shared with others
mod onlinefleet; // its vehicles
mod basefile; // what was built, in a file (FANG_BASE)
mod onlinebag; // and what one has there
mod npcdraw; // the people who are not players (worldlib's npcshow)
mod menu;

const DEFAULT_WIDTH: i32 = 1280;
const DEFAULT_HEIGHT: i32 = 720;
const FAR_VIEW: i32 = 24; // the starting view with FANG_VK_FAR=1 (and no FANG_VK_VIEW)
const LENS: f64 = 40.0; // game units: a zombie nearer to the camera is not drawn
const RANGE_END: f32 = 800.0; // FANG_VK_RANGE: the distance (renderer units) at which the fog is complete
const TRAFFIC_RANGE: f64 = 6500.0 / 0.03; // FANG_TRAFFIC with the far pass: other aeroplanes are drawn this far, game units
const PLANE_BEHIND: f32 = 12.0; // renderer units behind the eye's plane: an aircraft of a shared world whose middle is that far back is not drawn
const DEFAULT_VIEW: i32 = 8; // chunks each way; the software world starts at 6, and a frame this size is still fast enough
const DEFAULT_MAX_VIEW: i32 = 48; // the farthest -/+ goes (FANG_VK_MAXVIEW, at most 64)
const DEFAULT_DETAIL: i32 = 16; // chunks within this distance get everything, farther ones the far variant (FANG_VK_DETAIL)
const STREAM_MS: f64 = 2.0; // a window run builds chunks for about this long each frame (FANG_VK_STREAM_MS), the nearest first
const HORDE_CAP: usize = 3000; // the most zombies alive at once in the onslaught mode
const WARMUP_FRAMES: u64 = 30; // the first frames of a window run (chunk streaming, first-use costs) are left out of its statistics

fn fail(what: &str, e: String) -> ! {
    eprintln!("worldvk: {}: {}", what, e);
    std::process::exit(1);
}

// FANG_VK_SIZE=WxH, else the default; the third is true when it was asked for.
fn frame_size() -> (i32, i32, bool) {
    if let Ok(v) = std::env::var("FANG_VK_SIZE") {
        let parts: Vec<&str> = v.split('x').collect();
        if parts.len() == 2 {
            if let (Ok(w), Ok(h)) = (parts[0].parse::<i32>(), parts[1].parse::<i32>()) {
                if w >= 64 && h >= 64 && w <= 4096 && h <= 4096 {
                    return (w, h, true);
                }
            }
        }
        eprintln!("worldvk: ignoring FANG_VK_SIZE={} (want WxH, 64 to 4096)", v);
    }
    (DEFAULT_WIDTH, DEFAULT_HEIGHT, false)
}

// The chunk of a world slot that is on the GPU.
#[derive(Clone, Copy)]
struct Resident {
    mesh: Option<MeshId>,
    water: Option<MeshId>, // its see-through water (FANG_SEA=1 with the look)
    cx: i32,
    cy: i32,
    detail: bool,
    inner: bool, // built with rooms in its houses (FANG_HOUSES=1)
    ajar: u32,   // Chunk::ajar
    made: u32,   // Chunk::made: built again in its place for an edit
    epoch: u32, // World::epoch when it was made: another seed or town layout has other chunks in the same places
}

fn sub0(a: u64, b: u64) -> u64 {
    if a > b {
        a - b
    } else {
        0
    }
}

fn micros(t: Instant) -> u64 {
    t.elapsed().as_micros() as u64
}

// What the light does and where the fog runs (renderer units). `far` is the radius of the far pass, or 0 when it is off: then the fog
// ends a little short of the chunk view, as ever; with the pass on it runs out to the far terrain's distance instead. `light` is the
// direction towards the sun.
fn environment(reach: f32, far: f32, light: Vec3) -> Environment {
    let mut fog_start = (reach - 2.0) * 0.586;
    let mut fog_end = reach - 2.0;
    if far > 0.0 {
        fog_start = far * FAR_FOG_START;
        fog_end = far * FAR_FOG_END;
    }
    Environment {
        light_dir: light,
        ambient: 0.6,
        fog_color: FOG,
        fog_start: fog_start,
        fog_end: fog_end,
        sky_top: SKY_TOP,
        sun_glow: 0.35,
    }
}

// Where the sun is without the richer look. The usual light is about 56 degrees up, which no mountain of this world shadows anything with; with the distant terrain on (`far`) the sun is
// FAR_SUN_ELEVATION degrees up in the west-south-west, so that the ranges stand in light and shade.
fn sun_direction(far: bool) -> Vec3 {
    let mut usual = Vec3::new(0.45, 0.85, 0.35);
    if far {
        let a = FAR_SUN_AZIMUTH * PI / 180.0;
        let e = FAR_SUN_ELEVATION * PI / 180.0;
        usual = Vec3::new(cos(e) * sin(a), sin(e), -cos(e) * cos(a));
    }
    usual
}

// ---- FANG_VK_FAR=1: the distant terrain. worldlib's farmap bakes a height map and a colour map round the camera (on the CPU, a fixed
// amount of work a frame, so a run is the same on every build) into a spare set of textures, a band of rows a frame; fangvk's far
// pass ray-marches them behind the world (far.frag), out to
// FAR_RADIUS_FRACTION of the maps' width, with the scenery's lighting, the sun's shadows and the fog. The chunks are drawn over it.
const FAR_BUDGET: usize = 5000; // the work of a background bake in a frame (FarBaker::step_budget's units, about 1.2 ms), whatever the clock says
const FAR_UPLOAD_ROWS: usize = 128; // rows of the finished maps sent to the GPU in a frame
const FAR_HASTE: f64 = 0.8; // a bake is hurried to be done when the camera has this share of the way from where it began to FAR_SYNC (FarView::budget)
const FAR_SYNC: f64 = 0.15625; // the camera may be this far (of the width, each axis) from the centre of the maps before they are all made at once
const FAR_TRIGGER: f64 = 0.125; // beyond this a new map is baked in the background
const FAR_RADIUS_FRACTION: f64 = 0.34375; // 0.5 - FAR_TRIGGER - 1/32: what is always inside the maps round the camera
const FAR_FOG_START: f32 = 0.15; // of the radius
const FAR_FOG_END: f32 = 0.9;
const FAR_SUN_AZIMUTH: f32 = 245.0; // the default sun of the far pass, degrees (see sun_direction)
const FAR_SUN_ELEVATION: f32 = 27.0;
const FAR_SHADOW_FLOOR: f32 = 0.55; // what is left of the light in the shade of a mountain
const FAR_BIAS: f32 = 0.0; // renderer units the far ground is lowered inside the chunk view (to keep it from poking above the chunks)

// One map texture of the far pass.
fn far_texture(gpu: &mut Gpu, format: u32) -> usize {
    match gpu.texture_create(farmap::N as i32, farmap::N as i32, format) {
        Ok(t) => t,
        Err(e) => fail("texture_create", e),
    }
}

// The lake table's texture of the far pass (farmap::Layer::lakes).
fn lake_texture(gpu: &mut Gpu) -> usize {
    match gpu.texture_create(4 * farmap::LAKE_REGIONS as i32, farmap::LAKE_REGIONS as i32, FORMAT_R8G8B8A8_UNORM) {
        Ok(t) => t,
        Err(e) => fail("texture_create", e),
    }
}

struct FarView {
    baker: FarBaker,
    ridges: ridges::Ridges,
    color: usize,  // the textures the far pass reads
    height: usize,
    lakes: usize, // the lake table (farmap::Layer::lakes)
    spare_color: usize, // the textures the next maps are uploaded to; the two sets change places at the swap
    spare_height: usize,
    spare_lakes: usize,
    uploading: bool,  // the maps in baker.back are complete and going to the spare textures
    up_rows: usize,   // rows of them sent so far
    up_top: u16,      // the highest height among those
    last_x: f64,      // the camera in the frame before, and its smoothed speed (game units a frame, the larger axis)
    last_y: f64,
    speed: f64,
    bake_frame: u64,  // the frame the background bake in progress began
    bake_frames: u64, // how long the last one took, bake and upload
    bake_off: f64,    // how far the camera was from the centre of the maps in use when it began (game units, the larger axis)
    peak_budget: usize,
    kind: u32,
    bytes: Vec<u8>,
    depth: bool,  // the pass writes the depth of the ground it finds (far.frag)
    tree_radius: f32, // of the stand-in trees, renderer units (0: none): the forest tint of the ground starts there
    highest: f32, // renderer units
    radius: f32,  // renderer units
    forest: [f32; 3],
    water: [f32; 3],
    shallow: [f32; 3],
    // counters, reported when the run ends
    first_ms: f64,
    bakes: u32,
    sync_bakes: u32,
    steps: u64,
    step_us: u64,
    worst_step_us: u64,
    worst_swap_us: u64,
    frames: u64,           // frames seen by update
    started: Vec<u64>,     // the frames at which a background bake began and at which its map went in, in turn
    swapped: Vec<u64>,
    sync_us: u64,
    trigger: f64, // game units from the centre of the maps beyond which a new one is baked
}

fn push_f32(out: &mut Vec<u8>, v: f32) {
    let b = v.to_bits();
    out.push((b & 255) as u8);
    out.push(((b >> 8) & 255) as u8);
    out.push(((b >> 16) & 255) as u8);
    out.push((b >> 24) as u8);
}

fn push4(out: &mut Vec<u8>, a: f32, b: f32, c: f32, d: f32) {
    push_f32(out, a);
    push_f32(out, b);
    push_f32(out, c);
    push_f32(out, d);
}

impl FarView {
    fn new(gpu: &mut Gpu, game: &Game) -> FarView {
        let hf = gpu.height_format();
        let kind = if hf == FORMAT_R16_UNORM {
            farmap::KIND_R16
        } else if hf == FORMAT_R32_SFLOAT {
            farmap::KIND_R32
        } else {
            farmap::KIND_RGBA8
        };
        let color = far_texture(gpu, FORMAT_R8G8B8A8_UNORM);
        let height = far_texture(gpu, hf);
        let lakes = lake_texture(gpu);
        let spare_color = far_texture(gpu, FORMAT_R8G8B8A8_UNORM);
        let spare_height = far_texture(gpu, hf);
        let spare_lakes = lake_texture(gpu);
        let pal = &game.world.pal;
        let wc = pal.c(pal.water_deep);
        let sc = pal.c(mix3(pal.water_shallow, pal.water_deep, 0.25));
        let fc = pal.canopy[0];
        let mut fv = FarView {
            baker: FarBaker::new(),
            ridges: ridges::Ridges::new(gpu, hf, kind),
            color: color,
            height: height,
            lakes: lakes,
            spare_color: spare_color,
            spare_height: spare_height,
            spare_lakes: spare_lakes,
            uploading: false,
            up_rows: 0,
            up_top: 0,
            last_x: 0.0,
            last_y: 0.0,
            speed: 0.0,
            bake_frame: 0,
            bake_frames: 0,
            bake_off: 0.0,
            peak_budget: 0,
            kind: kind,
            bytes: Vec::new(),
            depth: true, // the trees and the clouds stop at the far ground
            tree_radius: (trees::radius_km() * 100000.0 / 3.0 * 0.01) as f32,
            highest: 0.0,
            radius: (farmap::extent() * FAR_RADIUS_FRACTION * 0.01) as f32,
            forest: [(fc.r as f32) / 255.0 * 0.85, (fc.g as f32) / 255.0 * 0.85, (fc.b as f32) / 255.0 * 0.85],
            water: [(wc.r as f32) / 255.0, (wc.g as f32) / 255.0, (wc.b as f32) / 255.0],
            shallow: [(sc.r as f32) / 255.0, (sc.g as f32) / 255.0, (sc.b as f32) / 255.0],
            first_ms: 0.0,
            bakes: 0,
            sync_bakes: 0,
            steps: 0,
            step_us: 0,
            worst_step_us: 0,
            worst_swap_us: 0,
            frames: 0,
            started: Vec::new(),
            swapped: Vec::new(),
            sync_us: 0,
            trigger: farmap::extent() * FAR_TRIGGER,
        };
        let (px, py) = FarView::camera_xy(game);
        fv.last_x = px;
        fv.last_y = py;
        let t = Instant::now();
        fv.bake_whole(gpu, game);
        fv.ridges.update(gpu, &game.world.seed, px, py);
        fv.first_ms = (micros(t) as f64) / 1000.0;
        fv.bind(gpu);
        // all rows but the last to every texture, which changes nothing (a copy waits for all of them): the staging buffers are made and
        // their memory is touched now, and not in the first upload (a band then took 2 to 3 ms)
        let (c, h, l, sc, sh, sl) = (fv.color, fv.height, fv.lakes, fv.spare_color, fv.spare_height, fv.spare_lakes);
        fv.send_rows(gpu, c, h, l, 0, farmap::N - 1);
        fv.send_rows(gpu, sc, sh, sl, 0, farmap::N - 1);
        eprintln!(
            "worldvk: far terrain: maps {} x {} texels of {} m, {} km wide, drawn out to {} km; first map {:.0} ms; a background bake does {} units of work a frame and uploads {} rows a frame; height texture format {}",
            farmap::N,
            farmap::N,
            farmap::TEXEL * 0.03,
            farmap::extent() * 0.00003,
            (fv.radius as f64) * 0.003,
            fv.first_ms,
            FAR_BUDGET,
            FAR_UPLOAD_ROWS,
            if kind == farmap::KIND_R16 { "R16_UNORM" } else if kind == farmap::KIND_R32 { "R32_SFLOAT" } else { "RGBA8 (two bytes)" }
        );
        fv
    }

    // The camera in the game's own coordinates (game units, f64): the renderer's origin plus the f32 position within the chunk.
    fn camera_xy(game: &Game) -> (f64, f64) {
        (game.ox + (game.cam_pos.x as f64) * 100.0, game.oy + (game.cam_pos.z as f64) * 100.0)
    }

    // The maps in use go to the GPU whole (all three, in the one gap between frames: the first map and whole bakes).
    fn upload(&mut self, gpu: &mut Gpu) {
        farmap::pack_height(&self.baker.front, self.kind, &mut self.bytes);
        if let Err(e) = gpu.texture_upload(self.height, &self.bytes) {
            fail("texture_upload", e);
        }
        if let Err(e) = gpu.texture_upload(self.color, &self.baker.front.color) {
            fail("texture_upload", e);
        }
        if let Err(e) = gpu.texture_upload(self.lakes, &self.baker.front.lakes) {
            fail("texture_upload", e);
        }
        self.highest = (self.baker.front.highest() * 0.01) as f32 + 0.05;
    }

    // The rows j0 to j1 (not included) of the maps in baker.back, and the same share of the rows of its lake table, go to the staging
    // buffers of a set of textures; with the last row the next begin_frame copies them to the textures.
    fn send_rows(&mut self, gpu: &mut Gpu, color: usize, height: usize, lakes: usize, j0: usize, j1: usize) {
        farmap::pack_height_rows(&self.baker.back, self.kind, j0, j1, &mut self.bytes);
        if let Err(e) = gpu.texture_upload_rows(height, j0 as i32, &self.bytes) {
            fail("texture_upload_rows", e);
        }
        let row = self.baker.back.color.len() / farmap::N;
        if let Err(e) = gpu.texture_upload_rows(color, j0 as i32, &self.baker.back.color[(j0 * row)..(j1 * row)]) {
            fail("texture_upload_rows", e);
        }
        let l0 = j0 * farmap::LAKE_REGIONS / farmap::N;
        let l1 = j1 * farmap::LAKE_REGIONS / farmap::N;
        let row = self.baker.back.lakes.len() / farmap::LAKE_REGIONS;
        if let Err(e) = gpu.texture_upload_rows(lakes, l0 as i32, &self.baker.back.lakes[(l0 * row)..(l1 * row)]) {
            fail("texture_upload_rows", e);
        }
    }

    // The next band of rows of the finished maps (baker.back) goes to the spare textures. With the last one the maps and the textures
    // change places, all in this frame, whose command buffer copies the textures before it draws: the picture never shows half a map.
    fn upload_band(&mut self, gpu: &mut Gpu) {
        let t = Instant::now();
        let j0 = self.up_rows;
        let j1 = (j0 + FAR_UPLOAD_ROWS).min(farmap::N);
        let (color, height, lakes) = (self.spare_color, self.spare_height, self.spare_lakes);
        self.send_rows(gpu, color, height, lakes, j0, j1);
        for k in (j0 * farmap::N)..(j1 * farmap::N) {
            if self.baker.back.height[k] > self.up_top {
                self.up_top = self.baker.back.height[k];
            }
        }
        self.up_rows = j1;
        if j1 >= farmap::N {
            self.baker.swap();
            std::mem::swap(&mut self.color, &mut self.spare_color);
            std::mem::swap(&mut self.height, &mut self.spare_height);
            std::mem::swap(&mut self.lakes, &mut self.spare_lakes);
            self.bind(gpu);
            self.highest = (((self.up_top as f64) * farmap::HSPAN / 65535.0 - farmap::HZERO) * 0.01) as f32 + 0.05;
            self.uploading = false;
            self.bakes += 1;
            self.swapped.push(self.frames);
            self.bake_frames = self.frames - self.bake_frame + 1;
        }
        self.worst_swap_us = self.worst_swap_us.max(micros(t));
    }

    fn bake_whole(&mut self, gpu: &mut Gpu, game: &Game) {
        let (px, py) = FarView::camera_xy(game);
        let seed = game.world.seed;
        self.baker.set_water(&seed, &game.world.cache);
        self.baker.bake_now(&game.world.pal, &seed, px, py);
        self.uploading = false;
        self.upload(gpu);
    }

    fn bind(&self, gpu: &mut Gpu) {
        if let Err(e) = gpu.far_set(self.color, self.height, self.lakes, self.ridges.texture) {
            fail("far_set", e);
        }
    }

    // How far a point is from the centre of the maps in use, game units, the larger axis.
    fn off_centre(&self, px: f64, py: f64) -> f64 {
        let half = farmap::extent() * 0.5;
        (px - (self.baker.front.ox + half)).abs().max((py - (self.baker.front.oy + half)).abs())
    }

    // The work of this frame's bake step: FAR_BUDGET, or more if at the camera's speed the next maps would not be in by the time the
    // camera has covered FAR_HASTE of the way from where the bake began to where the maps in use run out (FAR_SYNC). A function of the
    // camera's path only.
    fn budget(&self, px: f64, py: f64) -> usize {
        if self.speed <= 0.0 {
            return FAR_BUDGET;
        }
        let deadline = self.bake_off + FAR_HASTE * (farmap::extent() * FAR_SYNC - self.bake_off);
        let spare = (farmap::N / FAR_UPLOAD_ROWS) as f64;
        // (past the deadline, after a sudden speeding up, it aims at half of what is left, not at the next frame)
        let off = self.off_centre(px, py);
        let left = (deadline - off).max((farmap::extent() * FAR_SYNC - off) * 0.5);
        let frames = (left / self.speed - spare).max(1.0);
        FAR_BUDGET.max(((self.baker.cost_left() as f64) * 1.25 / frames) as usize)
    }

    // Between frames: keeps the maps right for the seed and the camera. A new seed or a jump (the camera outside what the maps are good for)
    // bakes everything at once; otherwise, past an eighth of the width from the centre, a new map is made a piece a frame, uploaded a band
    // of rows a frame and swapped in when it is all there.
    fn update(&mut self, gpu: &mut Gpu, game: &Game) {
        self.frames += 1;
        let (px, py) = FarView::camera_xy(game);
        let seed = game.world.seed;
        if self.ridges.update(gpu, &seed, px, py) {
            self.bind(gpu);
        }
        let ext = farmap::extent();
        let moved = (px - self.last_x).abs().max((py - self.last_y).abs());
        self.last_x = px;
        self.last_y = py;
        let whole = if offline::on() { self.trigger } else { ext * FAR_SYNC }; // (a film waits for its maps)
        if !self.baker.covers(&seed, px, py, whole) {
            let t = Instant::now();
            self.bake_whole(gpu, game);
            self.sync_bakes += 1;
            self.started.push(self.frames);
            self.swapped.push(self.frames);
            self.sync_us = micros(t);
            self.speed = 0.0; // a jump is not a speed
            return;
        }
        self.speed += (moved - self.speed) * 0.125;
        if self.uploading {
            self.upload_band(gpu);
            return;
        }
        if !self.baker.active {
            if self.baker.covers(&seed, px, py, self.trigger) {
                return;
            }
            self.baker.set_water(&seed, &game.world.cache);
            self.baker.start(&seed, px, py);
            self.started.push(self.frames);
            self.bake_frame = self.frames;
            self.bake_off = self.off_centre(px, py);
        }
        let budget = self.budget(px, py);
        self.peak_budget = self.peak_budget.max(budget);
        let t = Instant::now();
        let done = self.baker.step_budget(&game.world.pal, budget);
        let us = micros(t);
        self.steps += 1;
        self.step_us += us;
        if us > self.worst_step_us {
            self.worst_step_us = us;
        }
        if done {
            self.uploading = true;
            self.up_rows = 0;
            self.up_top = 0;
        }
    }

    // From where to where, units from the eye, the chunks' ground gives way to this pass's (Gpu::look_join): the far end of the band is always
    // inside the chunk view's square, whose edge would else be a line across the land. 0, 0: it does not.
    fn join(&self, game: &Game) -> [f32; 2] {
        let far = (game.world.radius as f32) * 10.0 - 4.0;
        if !self.depth || far < 100.0 || env_off("FANG_VK_JOIN") { [0.0, 0.0] } else { [far * 0.62, far] }
    }

    // Right after begin_frame: the far pass, with this frame's camera. Everything in renderer units, relative to the corner of the maps; the
    // camera's place is worked out in f64 from the game units.
    fn draw(&self, gpu: &mut Gpu, camera: &Camera, game: &Game, env: &Environment) {
        let l = &self.baker.front;
        let aspect = (gpu.width() as f32) / (gpu.height() as f32);
        let tan_y = 1.0 / camera.projection(aspect).m[5];
        let tan_x = tan_y * aspect;
        let fwd = camera.forward();
        let right = camera.right();
        let up = camera.up();
        let light = env.light_dir.normalized();
        let ux = (game.ox - l.ox) * 0.01; // the chunk camera's origin in the maps' frame
        let uz = (game.oy - l.oy) * 0.01;
        let cx = (ux + (camera.position.x as f64)) as f32;
        let cz = (uz + (camera.position.z as f64)) as f32;
        let rad = game.world.radius as f64;
        let mut b: Vec<u8> = Vec::with_capacity(512);
        push4(&mut b, fwd.x, fwd.y, fwd.z, tan_x);
        push4(&mut b, right.x, right.y, right.z, tan_y);
        push4(&mut b, up.x, up.y, up.z, if self.kind == farmap::KIND_RGBA8 { 1.0 } else { 0.0 });
        push4(&mut b, cx, camera.position.y, cz, self.radius);
        push4(&mut b, (farmap::extent() * 0.01) as f32, (farmap::TEXEL * 0.01) as f32, (farmap::HSPAN * 0.01) as f32, (farmap::HZERO * 0.01) as f32);
        push4(&mut b, light.x, light.y, light.z, env.ambient);
        push4(&mut b, (env.fog_color.r as f32) / 255.0, (env.fog_color.g as f32) / 255.0, (env.fog_color.b as f32) / 255.0, env.fog_start);
        push4(&mut b, (env.sky_top.r as f32) / 255.0, (env.sky_top.g as f32) / 255.0, (env.sky_top.b as f32) / 255.0, env.fog_end);
        push4(&mut b, env.sun_glow, FAR_SHADOW_FLOOR, self.highest + self.ridges.lift(), game.reach);
        push4(&mut b, game.reach * 1.6, self.forest[0], self.forest[1], self.forest[2]);
        push4(&mut b, self.water[0], self.water[1], self.water[2], FAR_BIAS);
        // the square the chunks fill (chunk (ccx + dx) spans x from ox + dx * 1000), in the maps' frame
        push4(&mut b, (ux - rad * 10.0) as f32, (uz - rad * 10.0) as f32, (ux + (rad + 1.0) * 10.0) as f32, (uz + (rad + 1.0) * 10.0) as f32);
        push4(&mut b, 20.0, if self.depth { 1.0 } else { 0.0 }, camera.near, camera.far);
        // the pale rim of the water, and the radius of the stand-in trees
        push4(&mut b, self.shallow[0], self.shallow[1], self.shallow[2], self.tree_radius);
        // where the maps' corner lies in the first region of the lake table (-1: the table is a field round the world's middle), and in the world
        let region = worldgen::zones::REGION;
        push4(&mut b, if l.rivers { -1.0 } else { ((l.ox - (l.ox / region).floor() * region) * 0.01) as f32 }, ((l.oy - (l.oy / region).floor() * region) * 0.01) as f32, (l.ox * 0.01) as f32, (l.oy * 0.01) as f32);
        // for the chunks' ground patches near the join: the mean the colour map holds, and the seed's offsets of the noise
        let m = self.baker.means.grass;
        push4(&mut b, m[0], m[1], m[2], ((l.sh % 997) + 1000 * (l.sh % 991)) as f32);
        // island mode coastline (v[16], v[17]): land radius in renderer units (0: off), wobble, beach width, phases
        let island_lr = if l.island > 0 { (worldgen::island::land_radius(l.island) * 0.01) as f32 } else { 0.0 };
        let ph = worldgen::island::phases(l.sh);
        push4(&mut b, island_lr, worldgen::island::WOBBLE as f32, (worldgen::island::BEACH * 0.01) as f32, if l.island > 0 { worldgen::island::main_scale(l.island) as f32 } else { 0.0 });
        push4(&mut b, ph[0] as f32, ph[1] as f32, ph[2] as f32, ph[3] as f32);
        // the small islands (v[18]..v[29]): the middle, the reach (0: none), then the phases of the shore
        for i in 0..worldgen::island::ISLETS {
            let e = worldgen::island::islet(l.sh, l.island, i);
            push4(&mut b, (e.x * 0.01) as f32, (e.y * 0.01) as f32, (e.r * 0.01) as f32, 0.0);
            push4(&mut b, e.wave[0] as f32, e.wave[1] as f32, e.wave[2] as f32, e.wave[3] as f32);
        }
        let block = self.ridges.block(l.ox, l.oy, (rad * 10.0) as f32);
        for k in 0..7 {
            push_f32(&mut b, block[k]);
        }
        push_f32(&mut b, if gpu.look_on() { self.join(game)[0] } else { 0.0 });
        gpu.draw_far(&b);
    }

    fn report(&self) {
        self.ridges.report();
        let n = self.steps.max(1);
        eprintln!(
            "worldvk: far terrain: {} background bakes ({} frames for the last, {} us a frame on average, the worst {} us; the swap, a band of rows a frame, the worst {} us; the most work asked of a frame {} units), {} whole bakes (the last {} us)",
            self.bakes,
            self.bake_frames,
            self.step_us / n,
            self.worst_step_us,
            self.worst_swap_us,
            self.peak_budget,
            self.sync_bakes,
            self.sync_us
        );
        let mut at = String::new();
        for k in 0..self.started.len() {
            if k > 0 {
                at.push_str(", ");
            }
            let s = self.started[k];
            let e = if k < self.swapped.len() { self.swapped[k] } else { 0 };
            at.push_str(&format!("{}-{}", s, e));
        }
        eprintln!("worldvk: far terrain: frames of each bake (started-swapped, counted in frames of this run): {}", at);
    }
}

// The game's world on the GPU: which chunk is in which mesh, and the scratch space of a frame.
struct Scene {
    resident: Vec<Resident>,
    resident_live: Vec<usize>, // indices into `resident` with a mesh uploaded
    chunk_order: Vec<(i32, i32)>, // (dx, dy) sorted front-to-back for Early-Z when look is on
    chunk_order_rad: i32,
    wake: Vec<[f32; 4]>, // of a boat or a swimmer (Game::wake_line)
    verts: Vec<Vertex>,
    skin_verts: Vec<Vertex>,
    skin_mats: Vec<Mat4>,
    skin_posed: Vec<Vec3>,
    camera: Camera,
    // the crowd (onslaught mode)
    stand_ins: Vec<worldlib::onslaught::Figure>, // the zombies of a picture's scene (skyscene.rs)
    horde_ready: bool,
    swarm: swarmdraw::SwarmDraw,
    horde_kept: Vec<u32>, // stamp of each plain-mode pose region (matches figures.rs)
    figs: Vec<Figure>, // survival: its zombies, listed for the crowd's drawing
    held: held::Held,
    clutter: clutterdraw::ClutterDraw,
    roofs: roofcut::RoofCut,
    closeups: closeupdraw::CloseupDraw,
    timber: timberdraw::Timber,
    bones: Vec<Mat4>,
    batch: Vec<HordeInstance>,
    ribbon: Vec<Vertex>,
    t_prepare: u64, // microseconds this frame spent building the draw list, posing the buckets and filling the instances
    t_pose: u64,
    t_fill: u64,
    announced: bool,
    in_view: u32, // chunks within the view radius that are loaded, and their triangles (before culling)
    tris_in_view: u64,
    far_on: bool, // the ground, trees, houses and roads beyond the chunks (FANG_VK_FAR=0: nothing is there)
    far: Option<FarView>, // made at the first frame
    trees: Option<trees::TreeField>, // made at the first frame
    houses: Option<trees::TreeField>, // the stand-in houses (the same switch), made at the first frame
    roads: Option<trees::TreeField>,  // the road strips (the same switch), made at the first frame
    tree_fill: bool,      // the host is filling the view (the window loop before a measured run): tiles are built many a frame
    tree_far: f32,        // the far plane the trees need (renderer units)
    air_placed: bool,     // the host placed an airfield ahead of need this frame: the stand-ins make nothing (trees.rs)
    light: Vec3,          // towards the sun
    cars: cardraw::CarDraw, // FANG_CARS=1: the cars on the GPU
    bikes: bikedraw::BikeDraw,
    boats: boatdraw::BoatDraw, // the boats (FANG_SEA=1)
    sky: skydraw::SkyDraw,     // the parachute
    figures: figures::Figures,
    range: u8,            // FANG_VK_RANGE: this frame shows distance, 1 in black, 2 in white (0: the usual picture)
    plants: Option<plants::PlantField>, // ground cover and leaf sprays (the richer look), made at the first frame
    scope_plants: Option<scopeplants::ScopePlants>, // the same for a rifle scope
    trample: trample::Trample,
    snowmap: snowmap::SnowMap,
    snowmesh: snowmesh::SnowMesh,
    groves: Option<groves::Groves>,     // the branching trees (with the richer look), made at the first frame
    landmarks: landmarks::Landmarks,
    wires: wires::Wires,
    socks: sockdraw::SockDraw, // the airfields' windsocks
    afar: afardraw::AfarDraw,
    house_meshes: housemesh::HouseMeshes,
    ruins: ruinmesh::RuinMeshes,
    tree_edge: trees::Edge,             // ... and how far they go before the stand-ins take over
    day: daylight::Daylight,            // the time of day (the richer look)
    weather: weather::Weather,          // what the weather looks like
    breath: breathdraw::BreathDraw,     // ... the breath of people in the cold
    dust: dustdraw::DustDraw,           // ... and the dust of what comes down
    blasts: blastdraw::BlastDraw,       // ... and what goes up
    cloud_time: f64,      // seconds of game time (the sum of the frames' dt): the wind of the clouds (FANG_VK_CLOUDS)
    again: bool,          // the frame is being drawn once more: nothing is streamed, built or baked
    split: frames::Split, // where this frame's `record` went (frames.rs)
    birds_n: usize,       // FANG_VK_BIRDS=n: flocks of birds, simulated on the GPU (birds.rs); 0: none
    birds: Option<birds::Birds>, // made at the first frame
    dt: f32,              // the frame's time step, seconds (the birds' step)
    online: Option<online::Online>, // the server and the other players, in a shared world
    npcs: npcdraw::NpcDraw,         // the figures of those who are not players
    cloud_haste: f64,               // a scene's `clouds`; else 1
    stage: stagedraw::StageDraw,    // the vehicles of a scene (FANG_SCENE)
    seat: seatdraw::SeatDraw,
    water_fauna: worldlib::waterfauna::WaterFauna,
    fauna_verts: Vec<Vertex>,
}

impl Scene {
    fn new(game: &Game, settings: Option<&settings::Settings>) -> Scene {
        let mut camera = Camera::new();
        camera.near = 0.05;
        let (far_on, look_on, sandbox) = match settings {
            Some(s) => (s.far_terrain, s.look, s.from_launcher && s.mode == settings::GameMode::Sandbox),
            None => (settings::full("FANG_VK_FAR", false), settings::full("FANG_VK_LOOK", false), false),
        };
        let birds_n = env_number("FANG_VK_BIRDS").unwrap_or(if sandbox { 2048 } else { 0 }).max(0) as usize;
        Scene {
            resident: vec![Resident { mesh: None, water: None, cx: 0, cy: 0, detail: true, inner: false, ajar: 0, made: 0, epoch: 0 }; game.world.slots.len()],
            resident_live: Vec::new(),
            chunk_order: Vec::new(),
            chunk_order_rad: -1,
            wake: Vec::new(),
            verts: Vec::new(),
            skin_verts: Vec::new(),
            skin_mats: Vec::new(),
            skin_posed: Vec::new(),
            camera: camera,
            stand_ins: Vec::new(),
            horde_ready: false,
            swarm: swarmdraw::SwarmDraw::new(),
            horde_kept: Vec::new(),
            figs: Vec::new(),
            held: held::Held::new(),
            clutter: clutterdraw::ClutterDraw::new(),
            roofs: roofcut::RoofCut::new(),
            closeups: closeupdraw::CloseupDraw::new(),
            timber: timberdraw::Timber::new(),
            bones: Vec::new(),
            batch: Vec::new(),
            ribbon: Vec::new(),
            t_prepare: 0,
            t_pose: 0,
            t_fill: 0,
            announced: false,
            in_view: 0,
            tris_in_view: 0,
            far_on: far_on,
            far: None,
            trees: None,
            houses: None,
            roads: None,
            tree_fill: false,
            air_placed: false,
            tree_far: if far_on { trees::far_plane() } else { 0.0 },
            light: sun_direction(far_on),
            cars: cardraw::CarDraw::new(),
            bikes: bikedraw::BikeDraw::new(),
            boats: boatdraw::BoatDraw::new(),
            sky: skydraw::SkyDraw::new(),
            figures: figures::Figures::new(),
            range: 0,
            plants: None,
            scope_plants: None,
            trample: trample::Trample::new(),
            snowmap: snowmap::SnowMap::new(),
            snowmesh: snowmesh::SnowMesh::new(),
            groves: None,
            landmarks: landmarks::Landmarks::new(),
            wires: wires::Wires::new(),
            socks: sockdraw::SockDraw::new(),
            afar: afardraw::AfarDraw::new(),
            house_meshes: housemesh::HouseMeshes::new(),
            ruins: ruinmesh::RuinMeshes::new(),
            tree_edge: trees::Edge::new(),
            day: daylight::Daylight::new(look_on),
            weather: weather::Weather::new(),
            breath: breathdraw::BreathDraw::new(),
            dust: dustdraw::DustDraw::new(),
            blasts: blastdraw::BlastDraw::new(),
            cloud_time: 0.0,
            again: false,
            split: frames::NO_SPLIT,
            birds_n: birds_n,
            birds: None,
            online: None,
            npcs: npcdraw::NpcDraw::new(),
            cloud_haste: 1.0,
            stage: stagedraw::StageDraw::new(),
            seat: seatdraw::SeatDraw::new(),
            water_fauna: worldlib::waterfauna::WaterFauna::new(),
            fauna_verts: Vec::new(),
            dt: 0.0,
        }
    }

    // After the game's update: the weather of now to the light and the clouds, and the clouds' clock.
    fn weather_step(&mut self, gpu: &mut Gpu, game: &Game, dt: f32) {
        self.day.air = self.weather.update(game, dt, self.day.when());
        // the weather needs an hour: it brings one if none is set, and takes it away again
        if self.day.air.is_some() {
            self.weather.brought = self.weather.brought || !self.day.on;
            self.day.on = true;
        } else if self.weather.brought {
            self.weather.brought = false;
            self.day.on = false;
        }
        gpu.close_sky(Some(self.weather.fair), self.weather.closed);
        self.cloud_time += dt as f64 * self.weather.cloud_pace * self.cloud_haste;
        self.socks.step(game);
    }

    // Stand-in tiles built and far maps swapped in so far (frames.rs says which frame did).
    fn tiles_built(&self) -> u64 {
        let mut n = 0;
        if let Some(t) = self.trees.as_ref() {
            n += t.built_tiles;
        }
        if let Some(h) = self.houses.as_ref() {
            n += h.built_tiles;
        }
        if let Some(r) = self.roads.as_ref() {
            n += r.built_tiles;
        }
        n
    }

    // The map's markers in the world; before the rest of the overlay, which lies over them.
    fn draw_markers(&self, gpu: &mut Gpu, game: &Game, screen: &mut screen::Screen) {
        if gpu.look_on() && !screen.map.open && screen.markers.unwrap_or(game.mode.markers) {
            markdraw::draw(gpu, game, &self.camera, self.far.as_ref().map(|f| &f.baker.front), &mut screen.marked);
        }
        if !screen.map.open {
            airliftdraw::marks(gpu, game, &self.camera);
            self.npcs.hud(gpu, game, &self.camera); // and what people say
        }
    }

    fn swaps(&self) -> u64 {
        match self.far.as_ref() {
            Some(fv) => fv.swapped.len() as u64,
            None => 0,
        }
    }

    // The GPU copy of every chunk that has been replaced or dropped goes now; the ones that came into view are uploaded.
    fn upload(&mut self, gpu: &mut Gpu, game: &mut Game) {
        if let Err(e) = self.cars.upload(gpu, game) {
            fail("cannot upload the cars", e);
        }
        if let Err(e) = self.boats.upload(gpu, game) {
            fail("cannot upload the boats", e);
        }
        if let Err(e) = self.bikes.upload(gpu, game) {
            fail("cannot upload the bicycles", e);
        }
        let mut li = 0;
        while li < self.resident_live.len() {
            let i = self.resident_live[li];
            let s = &game.world.slots[i];
            let r = self.resident[i];
            if let Some(m) = r.mesh {
                if !s.live || s.cx != r.cx || s.cy != r.cy || s.detail != r.detail || s.inner != r.inner || s.ajar != r.ajar || s.made != r.made || r.epoch != game.world.epoch {
                    gpu.release_mesh(m);
                    self.resident[i].mesh = None;
                    if let Some(w) = self.resident[i].water.take() {
                        gpu.release_mesh(w);
                    }
                    self.resident_live.swap_remove(li);
                    continue;
                }
            } else {
                self.resident_live.swap_remove(li);
                continue;
            }
            li += 1;
        }
        for (i, verts) in self.roofs.changed(game) {
            match (self.resident[i].mesh, gpu.upload_mesh(&verts)) {
                (Some(old), Ok(new)) => {
                    gpu.release_mesh(old);
                    self.resident[i].mesh = Some(new);
                }
                (None, Ok(new)) => gpu.release_mesh(new),
                (_, Err(e)) => fail("cannot upload a chunk", e),
            }
        }
        self.in_view = 0;
        self.tris_in_view = 0;
        let rad = game.world.radius;
        for dy in -rad..(rad + 1) {
            for dx in -rad..(rad + 1) {
                if let Some(i) = game.world.get(game.ccx + dx, game.ccy + dy) {
                    if self.resident[i].mesh.is_none() {
                        let s = &game.world.slots[i];
                        self.verts.clear();
                        push_batch(&s.land, &mut self.verts);
                        self.roofs.takes(game, i, &mut self.verts);
                        match gpu.upload_mesh(&self.verts) {
                            Ok(m) => {
                                self.resident[i] = Resident { mesh: Some(m), water: None, cx: s.cx, cy: s.cy, detail: s.detail, inner: s.inner, ajar: s.ajar, made: s.made, epoch: game.world.epoch };
                                self.resident_live.push(i);
                                self.socks.note(game, i);
                            }
                            Err(e) => fail("cannot upload a chunk", e),
                        }
                        if !s.water.positions.is_empty() {
                            self.verts.clear();
                            push_batch(&s.water, &mut self.verts);
                            match gpu.upload_mesh(&self.verts) {
                                Ok(m) => self.resident[i].water = Some(m),
                                Err(e) => fail("cannot upload a chunk's water", e),
                            }
                        }
                        game.world.slots[i].water = Batch::new();
                        // the GPU has it: the CPU copy of the geometry (the biggest part of a chunk) is not needed again
                        game.world.slots[i].land = Batch::new();
                    }
                    self.in_view += 1;
                    self.tris_in_view += game.world.slots[i].tris as u64;
                }
            }
        }
    }

    // Starts the frame and records the sky, the chunks in view and the figure.
    fn record(&mut self, gpu: &mut Gpu, game: &mut Game) {
        let rad = game.world.radius;
        self.camera.far = game.reach + 10.0;
        if self.far_on {
            // one far plane for the chunks, the trees and the far ground: the trees reach kilometres, and two planes would order them wrongly
            self.camera.far = self.camera.far.max(self.tree_far);
        }
        if self.far_on && game.traffic.is_some() {
            self.camera.far = self.camera.far.max((TRAFFIC_RANGE * 0.01) as f32 + 30.0);
        }
        if gpu.clouds_on() && self.far_on {
            // the clouds read the depth of the far ground to the end of the far pass
            self.camera.far = self.camera.far.max((farmap::extent() * FAR_RADIUS_FRACTION * 0.01 * 1.05) as f32);
        }
        gpu.cloud_anchor(game.ox * 0.01, game.oy * 0.01, self.cloud_time);
        self.camera.position = game.cam_pos;
        self.camera.orientation = game.cam_orient;
        self.cloud_haste = game.stage.as_ref().map_or(1.0, |s| s.haste());
        if let Some(s) = game.stage.as_mut() {
            s.aspect = (gpu.width() as f32) / (gpu.height() as f32);
        }
        let lens = game.stage.as_ref().and_then(|s| s.lens);
        gpu.set_lens(lens.map_or(0.0, |l| l.blur as f32), lens.map_or(0.0, |l| (l.focus * 0.01) as f32));
        self.camera.fov_y = game.fov();
        // the picture shakes for who stands near a blast (only the picture: what is aimed by stays as it is)
        if let Some(q) = blastdraw::shake(game).filter(|_q| !self.blasts.calm) {
            self.camera.orientation = self.camera.orientation.mul(q);
        }
        self.t_prepare = 0;
        self.t_pose = 0;
        self.t_fill = 0;
        self.split = frames::NO_SPLIT;
        if game.onslaught.on && !self.announced {
            self.announced = true;
            let (hi, lo) = game.onslaught.triangle_counts();
            eprintln!("worldvk: onslaught: zombie body {} triangles ({} in the low-detail variant), at most {} alive", hi, lo, game.onslaught.horde_cap);
        }
        if game.onslaught.on && game.rush.is_none() {
            // the draw list does not need the GPU, so it is built before begin_frame waits for the last frame
            let t = Instant::now();
            let cull = CullView::new(&self.camera, (gpu.width() as f32) / (gpu.height() as f32));
            game.onslaught.prepare(game.ox, game.oy, &cull, game.reach - 2.0);
            self.t_prepare = micros(t);
        }
        // survival's zombies, or in a shared world the server's (worldlib's mob.rs): their own bones, the dolls and the tracers
        let horde: Option<(&[Slot], &[Doll], &[Tracer])> = match (&game.survival, &game.mob) {
            (Some(s), _) => {
                s.figures(&mut self.figs);
                Some((s.own_poses(), s.dolls(), s.tracers()))
            }
            (None, Some(m)) => {
                m.figures(&mut self.figs);
                Some((m.own_poses(), &[], &[]))
            }
            (None, None) if !self.stand_ins.is_empty() => {
                self.figs.clear();
                Some((&[], &[], &[]))
            }
            (None, None) => None,
        };
        if let (true, Some((own, _dolls, tracers))) = (game.rush.is_some(), horde) {
            // Onslaught: its own crowd, and the rounds of the gun in the player's hands
            let cull = CullView::new(&self.camera, (gpu.width() as f32) / (gpu.height() as f32));
            game.onslaught.set_own(own);
            game.onslaught.tracers.clear();
            game.onslaught.tracers.extend_from_slice(tracers);
            game.onslaught.prepare(game.ox, game.oy, &cull, game.reach - 2.0);
        } else if let Some((own, dolls, tracers)) = horde {
            // they go down the onslaught's drawing path
            let cull = CullView::new(&self.camera, (gpu.width() as f32) / (gpu.height() as f32));
            // who stands right before the lens is left out whole, not cut to pieces by it; not when the camera is pressed against the player:
            // there it would be whoever bites him
            let (cx, cy, cz) = (game.cam.x, game.cam.y, game.cam.alt);
            let (wx, wy) = (game.ch.x - cx, game.ch.y - cy);
            let far = (wx * wx + wy * wy).sqrt().max(1.0);
            let lens = LENS.min(far * 0.42).max(24.0);
            // (down the sights the camera is at the eye, and there is no way from it to the player to keep clear)
            // (nor is there in a shot of a scene)
            let at_eye = game.boom.sights >= worldlib::survive_sights::SWAP || game.stage.as_ref().map_or(false, |s| s.filming());
            self.figs.retain(|f| {
                let (dx, dy, dz) = (f.x - cx, f.y - cy, f.z + 36.0 - cz);
                let along = (dx * wx + dy * wy) / far;
                let aside = (dx * wy - dy * wx).abs() / far;
                at_eye || f.doll > 0 || ((dx * dx + dy * dy).sqrt() > lens || dz.abs() > 50.0) && (along < 0.0 || along > far * 0.42 || aside > 34.0 || dz.abs() > 50.0)
            });
            self.figs.extend_from_slice(&self.stand_ins);
            game.onslaught.set_own(own); // the richer look: the near zombies' own bones
            game.onslaught.prepare_figures(&self.figs, dolls, tracers, game.ox, game.oy, &cull, game.reach - 2.0);
        }
        if self.far_on && !self.again {
            let t = Instant::now();
            if self.far.is_none() {
                self.far = Some(FarView::new(gpu, game));
            }
            if let Some(fv) = self.far.as_mut() {
                fv.update(gpu, game);
            }
            self.split.far = micros(t);
        }
        if self.far_on && !self.again {
            // the stand-in trees beyond the chunks: tiles are kept between frames (before begin_frame: they upload); one airfield step or town
            // plan a frame is made for them (trees.rs)
            let mut may_make = !self.air_placed;
            let t = Instant::now();
            if self.trees.is_none() {
                self.trees = Some(trees::TreeField::new(gpu, game, 0));
            }
            if let (Some(tf), Some(fv)) = (self.trees.as_mut(), self.far.as_ref()) {
                let edge = if game.world.pal.forest {
                    self.tree_edge.follow(game, self.dt as f32, self.tree_fill);
                    tf.follow_woods(game, self.dt as f32, self.tree_fill);
                    Some(self.tree_edge)
                } else {
                    None
                };
                tf.update(gpu, game, &fv.baker.front, edge, self.tree_fill, &mut may_make);
            }
            self.split.trees = micros(t);
            let t = Instant::now();
            if self.houses.is_none() {
                self.houses = Some(trees::TreeField::new(gpu, game, 1));
            }
            if let (Some(hf), Some(fv)) = (self.houses.as_mut(), self.far.as_ref()) {
                self.house_meshes.update(gpu, game, hf, &fv.baker.front, self.tree_fill, &mut may_make);
                hf.update(gpu, game, &fv.baker.front, None, self.tree_fill, &mut may_make);
                self.landmarks.update(gpu, game, hf, &fv.baker.front, self.tree_fill);
                self.afar.update(gpu, game, &fv.baker.front, self.tree_fill, &mut may_make);
            }
            self.split.houses = micros(t);
            let t = Instant::now();
            if self.roads.is_none() {
                self.roads = Some(trees::TreeField::new(gpu, game, 2));
            }
            if let (Some(rf), Some(fv)) = (self.roads.as_mut(), self.far.as_ref()) {
                rf.update(gpu, game, &fv.baker.front, None, self.tree_fill, &mut may_make);
            }
            self.split.roads = micros(t);
        }
        if !self.again {
            self.ruins.update(gpu, game); // the houses that have come down (before begin_frame: it uploads)
            self.wires.update(gpu, game);
        }
        if game.world.sea && !self.again {
            self.water_fauna.step(&game.world, (game.cam.x, game.cam.y), (game.ch.x, game.ch.y, game.ch.z), game.seconds, self.dt as f64);
        }
        // one step of the birds: queued here, recorded by begin_frame before the render pass
        if self.birds_n > 0 {
            if self.birds.is_none() {
                self.birds = Some(birds::Birds::new(gpu, self.birds_n));
            }
            if let Some(b) = self.birds.as_mut() {
                b.update(gpu, game, self.dt);
            }
        }
        let far_radius = match self.far.as_ref() {
            Some(fv) => fv.radius,
            None => 0.0,
        };
        if gpu.look_on() {
            if self.plants.is_none() {
                self.plants = Some(match plants::PlantField::new(gpu, game) {
                    Ok(p) => p,
                    Err(e) => fail("cannot make the plants", e),
                });
            }
            if game.world.pal.forest && self.groves.is_none() {
                let mut g = match groves::Groves::new(gpu) {
                    Ok(g) => g,
                    Err(e) => fail("cannot make the branching trees", e),
                };
                self.timber.shapes = std::mem::replace(&mut g.wood, Vec::new());
                self.groves = Some(g);
            }
            if let Some(pf) = self.plants.as_mut() {
                if let Err(e) = pf.update(gpu, game) {
                    fail("cannot upload the plants", e);
                }
                if self.scope_plants.is_none() {
                    self.scope_plants = Some(match scopeplants::ScopePlants::new(gpu, game, pf.shapes) {
                        Ok(p) => p,
                        Err(e) => fail("cannot make the plants for a scope", e),
                    });
                }
            }
            if let Some(sp) = self.scope_plants.as_mut().filter(|_p| !self.again) {
                if let Err(e) = sp.update(gpu, game, self.camera.forward(), self.dt as f32, self.tree_fill) {
                    fail("cannot upload the plants for a scope", e);
                }
            }
            if !self.again {
                self.trample.update(gpu, game, self.dt as f32);
                self.snowmap.update(gpu, game, self.dt as f32);
            }
        }
        gpu.look_origin(game.ox * 0.01, game.oy * 0.01);
        let join = match self.far.as_ref() {
            Some(fv) => fv.join(game),
            None => [0.0, 0.0],
        };
        gpu.look_join(join[0], join[1]);
        gpu.look_time(game.seconds); // the waves of the richer look's water
        gpu.look_wind(self.weather.wind(game)); // in the plants and the trees
        self.wake.clear();
        let beam = game.wake_line(&mut self.wake);
        gpu.look_wake(beam, &self.wake);
        gpu.look_sea(if game.world.sea { Some((waves::phases(game.seconds), self.weather.force)) } else { None });
        self.day.shots = self.shots(game);
        let mut env = environment(game.reach, far_radius, self.light);
        if self.range > 0 {
            let c = if self.range == 1 { Color::rgb(0, 0, 0) } else { Color::rgb(255, 255, 255) };
            env.fog_color = c;
            env.sky_top = c;
            env.sun_glow = 0.0;
            env.fog_start = 0.0;
            env.fog_end = RANGE_END;
        } else if let Err(e) = self.day.apply(gpu, game, self.camera.position, self.camera.forward(), &mut env) {
            fail("cannot make the light of the hour", e);
        }
        gpu.look_rest(self.range > 0); // distances are read from the plain picture
        gpu.skip_sky(self.far_on && self.far.is_some());
        let round = game.survival.as_ref().map_or(false, |s| s.scope_shown());
        gpu.seen_square(if round { worldlib::survive_sights::SCOPE_ROUND + 0.01 } else { 0.0 });
        let t = Instant::now();
        if let Err(e) = gpu.begin_frame(&self.camera, &env) {
            fail("begin_frame", e);
        }
        self.split.begin = sub0(micros(t), gpu.stats.wait_us);
        let t = Instant::now();
        if let Some(fv) = self.far.as_ref() {
            fv.draw(gpu, &self.camera, game, &env);
        }
        self.held.ring(gpu, game);
        if gpu.look_on() {
            if self.chunk_order_rad != rad {
                self.chunk_order.clear();
                for dy in -rad..(rad + 1) {
                    for dx in -rad..(rad + 1) {
                        self.chunk_order.push((dx, dy));
                    }
                }
                self.chunk_order.sort_by_key(|&(dx, dy)| dx * dx + dy * dy);
                self.chunk_order_rad = rad;
            }
            if let (true, Some(sp)) = (round, self.scope_plants.as_ref()) {
                sp.draw(gpu, game); // first: the ground is dearer to shade, and they hide much of it
            }
            for &(dx, dy) in self.chunk_order.iter() {
                if let Some(i) = game.world.get(game.ccx + dx, game.ccy + dy) {
                    if let Some(m) = self.resident[i].mesh {
                        gpu.draw_mesh(m, Vec3::new((dx * 10) as f32, 0.0, (dy * 10) as f32));
                    }
                }
            }
        } else {
            for dy in -rad..(rad + 1) {
                for dx in -rad..(rad + 1) {
                    if let Some(i) = game.world.get(game.ccx + dx, game.ccy + dy) {
                        if let Some(m) = self.resident[i].mesh {
                            gpu.draw_mesh(m, Vec3::new((dx * 10) as f32, 0.0, (dy * 10) as f32));
                        }
                    }
                }
            }
        }
        if let (false, Some(pf)) = (round, self.plants.as_ref()) {
            pf.draw(gpu, game);
        }
        self.timber.prepare(gpu, game);
        if let Some(g) = self.groves.as_mut() {
            let edge = if self.trees.is_some() { Some(self.tree_edge) } else { None };
            g.draw(gpu, game, &self.chunk_order, edge, self.trees.as_ref(), &self.timber);
        }
        self.timber.draw(gpu, game);
        self.split.chunks = micros(t);
        let t = Instant::now();
        if let Some(tf) = self.trees.as_mut() {
            tf.draw(gpu, game);
        }
        if let Some(hf) = self.houses.as_mut() {
            hf.draw(gpu, game);
            let ring = hf.ring_number(game);
            self.landmarks.draw(gpu, game, hf, ring);
            self.afar.draw(gpu, game, ring);
            self.house_meshes.draw(gpu, game, ring);
        }
        if let Some(rf) = self.roads.as_mut() {
            rf.draw(gpu, game);
        }
        self.snowmesh.draw(gpu, game, &self.snowmap);
        if self.range == 0 {
            self.wires.draw(gpu, game); // (queued: they go over everything opaque)
        }
        self.cars.draw(gpu, game, &mut self.skin_mats, &mut self.skin_posed);
        self.boats.draw(gpu, game, &mut self.skin_mats, &mut self.skin_posed);
        self.bikes.draw(gpu, game, &mut self.skin_mats, &mut self.skin_posed);
        self.sky.draw(gpu, game);
        self.socks.draw(gpu, game);
        self.day.draw(gpu); // far lamps as points of light, porch lanterns
        self.split.standins = micros(t);
        let t = Instant::now();
        if let Some(b) = self.birds.as_ref() {
            b.draw(gpu, game);
        }
        if let Some(o) = self.online.as_mut() {
            o.draw(gpu, game, &self.camera, self.day.lamps_on(), &mut self.figures, &mut self.skin_posed);
            self.afar.draw_rolling(gpu, game, self.far.as_ref().map(|fv| &fv.baker.front), &self.camera);
        }
        self.stage.draw(gpu, game, &self.camera, self.day.lamps_on(), self.dt, &mut self.figures, &mut self.skin_posed);
        // (soft balls are drawn in the richer look only; without them a flash is a star)
        let soft = gpu.look_on() && self.range == 0 && !self.blasts.calm;
        if let Some(s) = game.survival.as_mut() {
            s.fight.soft = soft;
        }
        self.npcs.draw(gpu, game, &self.camera, &mut self.figures, &mut self.skin_posed, soft); // those who are not players (FANG_NPCS)
        if game.character_visible() {
            let model = game.ch.pose(game.ox, game.oy);
            self.figures.player(gpu, &game.ch, &model, &mut self.skin_posed);
        }
        self.seat.draw(gpu, game, self.dt, &mut self.figures, &mut self.skin_posed);
        let planes = game.plane_views();
        for v in planes.iter() {
            if let Some(f) = &game.flight {
                // a shared world has any number: none that is behind the eye, and none that does not fit (nearest come first)
                let from = Vec3::new(v.model.m[12], v.model.m[13], v.model.m[14]) - self.camera.position;
                if game.led.is_some() && from.dot(self.camera.forward()) < -PLANE_BEHIND {
                    continue;
                }
                let parts = f.parts(v);
                for p in parts.iter() {
                    if game.led.is_some() && p.mesh.indices.len() * VERTEX_BYTES + onlinefleet::KEPT_FREE > gpu.dynamic_free() {
                        continue;
                    }
                    self.skin_verts.clear();
                    push_skinned(p.mesh, &p.bones, &v.model, &mut self.skin_mats, &mut self.skin_posed, &mut self.skin_verts);
                    if gpu.look_on() && v.rotor.is_some() && !v.burnt {
                        helidraw::surfaces(p.mesh, &mut self.skin_verts);
                    }
                    gpu.draw_dynamic(&self.skin_verts);
                }
            }
        }
        // the other aeroplanes (FANG_TRAFFIC)
        let others = game.traffic_views(if self.far_on { TRAFFIC_RANGE } else { (game.reach as f64) * 100.0 + 800.0 });
        if let Some(t) = &game.traffic {
            for o in others.iter() {
                let parts = t.parts(o);
                for p in parts.iter() {
                    self.skin_verts.clear();
                    push_skinned(p.mesh, &p.bones, &o.view.model, &mut self.skin_mats, &mut self.skin_posed, &mut self.skin_verts);
                    gpu.draw_dynamic(&self.skin_verts);
                }
            }
        }
        airliftdraw::world(gpu, game, &self.camera, &mut self.skin_verts);
        squaddraw::world(gpu, game, &mut self.skin_verts);
        if game.onslaught.on || game.survival.is_some() || game.mob.is_some() || !self.stand_ins.is_empty() {
            self.draw_horde(gpu, game);
        }
        self.swarm.try_it(game, env_number("FANG_SWARM")); // a swarm without the mode, for a look at it
        if game.swarm.is_some() {
            let cull = CullView::new(&self.camera, (gpu.width() as f32) / (gpu.height() as f32));
            self.swarm.draw(gpu, game, &cull);
        }
        self.held.draw(gpu, game);
        self.clutter.draw(gpu, game);
        self.closeups.draw(gpu, game);
        self.ruins.draw(gpu, game, &self.house_meshes, self.houses.as_ref());
        if game.world.sea && !self.water_fauna.critters.is_empty() {
            let mut fb = Batch::new();
            self.water_fauna.draw(game.ox, game.oy, &mut fb);
            if fb.triangle_count() > 0 {
                self.fauna_verts.clear();
                push_batch(&fb, &mut self.fauna_verts);
                gpu.draw_dynamic(&self.fauna_verts);
            }
        }
        // the sea's and the lakes' water near the eye (the backend draws it when everything opaque has been)
        for dy in -rad..(rad + 1) {
            for dx in -rad..(rad + 1) {
                if let Some(i) = game.world.get(game.ccx + dx, game.ccy + dy) {
                    if let Some(m) = self.resident[i].water {
                        gpu.draw_water(m, Vec3::new((dx * 10) as f32, 0.0, (dy * 10) as f32));
                    }
                }
            }
        }
        // the see-through propeller disc goes over everything opaque (zombies and tracers included)
        for v in planes.iter() {
            if let Some(f) = &game.flight {
                if let Some(p) = f.disc_part(v) {
                    self.skin_verts.clear();
                    push_skinned(p.mesh, &p.bones, &v.model, &mut self.skin_mats, &mut self.skin_posed, &mut self.skin_verts);
                    gpu.draw_dynamic_blend(&self.skin_verts, f.disc_alpha());
                }
            }
        }
        if let Some(t) = &game.traffic {
            for o in others.iter() {
                if let Some(p) = t.disc_part(o) {
                    self.skin_verts.clear();
                    push_skinned(p.mesh, &p.bones, &o.view.model, &mut self.skin_mats, &mut self.skin_posed, &mut self.skin_verts);
                    gpu.draw_dynamic_blend(&self.skin_verts, t.disc_alpha());
                }
            }
        }
        if self.range == 0 {
            self.blasts.draw(gpu, game, self.camera.position, &mut self.day.puffs); // (its balls are sorted with all others)
            if soft {
                shotdraw::glow(game, &self.shots(game), &mut self.day.puffs);
            }
            self.breath.draw(game, &mut self.figures.mouths, &mut self.day.puffs);
            self.dust.draw(gpu, game, &self.day.puffs, self.weather.car_shedding); // soft, sorted as one: after everything opaque
            self.weather.draw(gpu, game);
        }
        self.figures.mouths.clear(); // (where no breath was drawn)
        pointerdraw::ghost(gpu, game, &mut self.skin_verts); // see-through: after everything opaque
        craftdraw::ghost(gpu, game, &mut self.skin_verts);
        fortifydraw::ghost(gpu, game, &mut self.skin_verts);
        royaledraw::lights(gpu, game, &mut self.skin_verts);
        royaledraw::wall(gpu, game, &mut self.skin_verts);
        self.split.dynamic = micros(t);
    }

    // The flashes of the shots just fired: the player's, and those of the people who are not players as they were last drawn.
    fn shots(&self, game: &Game) -> Vec<MuzzleFlash> {
        let mut all = self.npcs.flashes();
        all.extend(game.survival.as_ref().and_then(|s| s.muzzle_flash()));
        all
    }

    // The onslaught zombies and the shots' tracers. Shared poses: each bucket in use is skinned once into its region of the
    // persistent buffer, then every instance of it goes down in one instanced draw.
    fn draw_horde(&mut self, gpu: &mut Gpu, game: &mut Game) {
        let ox = game.ox;
        let oy = game.oy;
        let on = &mut game.onslaught;
        if on.rich() {
            match self.figures.crowd(gpu, on) {
                Ok((pose, fill)) => {
                    self.t_pose = pose;
                    self.t_fill = fill;
                }
                Err(e) => fail("cannot reserve the instancing buffer", e),
            }
        } else {
            if !self.horde_ready {
                let most = on.mesh(0).triangle_count().max(on.mesh(1).triangle_count()) * 3;
                if let Err(e) = gpu.horde_reserve(on.buckets(), most, on.horde_cap + 256) {
                    fail("cannot reserve the instancing buffer", e);
                }
                self.horde_kept = vec![0; on.buckets()];
                self.horde_ready = true;
            }
            let t = Instant::now();
            for b in 0..on.buckets() {
                let (a, e) = on.bucket_range(b);
                let stamp = on.bucket_stamp(b);
                if a == e || self.horde_kept[b] == stamp {
                    continue;
                }
                on.bucket_bones(b, &mut self.bones);
                self.skin_verts.clear();
                push_skinned(on.mesh(on.bucket_lod(b)), &self.bones, &Mat4::IDENTITY, &mut self.skin_mats, &mut self.skin_posed, &mut self.skin_verts);
                self.horde_kept[b] = if gpu.horde_set_pose(b, &self.skin_verts) { stamp } else { 0 };
            }
            self.t_pose = micros(t);
            let t = Instant::now();
            for b in 0..on.buckets() {
                let (a, e) = on.bucket_range(b);
                if a == e {
                    continue;
                }
                self.batch.clear();
                for i in a..e {
                    self.batch.push(HordeInstance::new(&on.instances[i].model, on.instances[i].tint));
                }
                gpu.horde_draw(b, &self.batch);
            }
            self.t_fill = micros(t);
        }
        if !on.tracers.is_empty() {
            self.ribbon.clear();
            let light = self.light.normalized();
            for k in 0..on.tracers.len() {
                let tr = on.tracers[k];
                let a = Vec3::new(((tr.ax - ox) * 0.01) as f32, tr.az * 0.01, ((tr.ay - oy) * 0.01) as f32);
                let b = Vec3::new(((tr.bx - ox) * 0.01) as f32, tr.bz * 0.01, ((tr.by - oy) * 0.01) as f32);
                shotdraw::streak(a, b, if game.survival.is_some() { 0.0035 } else { 0.012 }, self.camera.position, light, Color::rgb(255, 236, 140), &mut self.ribbon);
            }
            gpu.draw_dynamic(&self.ribbon);
        }
    }
}

// In survival the light is the game's own hour (worldlib's clock.rs).
fn follow_clock(day: &mut daylight::Daylight, game: &Game, look: bool) {
    if !look {
        return;
    }
    if let Some(s) = &game.survival {
        day.follow(s.clock.hour as f32, s.clock.day);
    }
}

// How far the buildings of the richer look have gone down (worldlib's upkeep.rs): what FANG_DECAY=0 to 100 says, or else the scene,
// or else the mode.
fn age_buildings(game: &mut Game, scene: Option<u8>) {
    let decay = env_number("FANG_DECAY").map_or(scene.unwrap_or(game.mode.decay), |n| n.max(0).min(100) as u8);
    if game.world.is_rich() && decay != game.world.decay() {
        game.world.set_decay(decay);
    }
}

// A non-negative number from an environment variable, if it is set and is one.
fn env_number(name: &str) -> Option<i64> {
    match std::env::var(name) {
        Ok(v) => match v.trim().parse::<i64>() {
            Ok(n) => Some(n),
            Err(_) => {
                eprintln!("worldvk: ignoring {}={} (want a number)", name, v);
                None
            }
        },
        Err(_) => None,
    }
}

// True if an environment variable is set to 1.
// FANG_VK_HUD=0: no text over the picture (for recording clips); read every frame, which costs a microsecond
fn hud_hidden() -> bool {
    match std::env::var("FANG_VK_HUD") {
        Ok(v) => v.trim() == "0",
        Err(_) => false,
    }
}

fn env_float(name: &str) -> Option<f64> {
    match std::env::var(name) {
        Ok(v) => match v.trim().parse::<f64>() {
            Ok(n) => Some(n),
            Err(_) => {
                eprintln!("worldvk: ignoring {}={} (want a number)", name, v);
                None
            }
        },
        Err(_) => None,
    }
}

fn env_on(name: &str) -> bool {
    match std::env::var(name) {
        Ok(v) => v.trim() == "1",
        Err(_) => false,
    }
}

fn env_off(name: &str) -> bool {
    match std::env::var(name) {
        Ok(v) => v.trim() == "0",
        Err(_) => false,
    }
}

// The island as the multiplayer server has it (Game::enable_shared): nothing of it is a matter of taste.
fn shared_game(host_streams: bool, s: &settings::Settings) -> Game {
    let max_view = match env_number("FANG_VK_MAXVIEW") {
        Some(n) => (n as i32).max(world::R_MIN).min(world::R_LIMIT),
        None => DEFAULT_MAX_VIEW,
    };
    let mut game = Game::with_options(max_view, true, true, true);
    game.host_streams = host_streams;
    game.world.set_detail(DEFAULT_DETAIL);
    game.world.radius = s.view_distance.max(world::R_MIN).min(game.world.rmax);
    game.ch.set_outfit(s.outfit);
    game.ch.set_rich(true);
    if s.look {
        game.onslaught.set_rich(true); // its zombies dressed, as in survival
    }
    game.onslaught.horde_cap = HORDE_CAP;
    game.onslaught.lod_dist = LOD_DIST;
    game.enable_shared();
    weather::from_env(&mut game, s.look);
    game
}

// The seed of a battle royale's first round: FANG_ROYALE_SEED, else in a window the clock's (so that each session begins elsewhere; its tape
// has it), and offscreen always the same.
fn royale_seed(window: bool) -> u32 {
    if let Some(n) = std::env::var("FANG_ROYALE_SEED").ok().and_then(|v| v.trim().parse::<u32>().ok()) {
        return n;
    }
    if window { SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_secs() as u32) } else { 1 }
}

// `host_streams`: the window loop builds the chunks beyond the 3 x 3 itself, within a time budget (the offscreen path builds a few
// per frame: no clock, so a run is a function of its input).
fn new_game(host_streams: bool, settings: Option<&settings::Settings>) -> Game {
    if let Some(s) = settings {
        if s.shared() {
            return shared_game(host_streams, s);
        }
    }
    let from_launcher = match settings {
        Some(s) => s.from_launcher,
        None => false,
    };
    let mode = match settings {
        Some(s) => s.mode,
        None => settings::GameMode::Sandbox,
    };
    let mut max_view = DEFAULT_MAX_VIEW;
    if let Some(n) = env_number("FANG_VK_MAXVIEW") {
        max_view = (n as i32).max(world::R_MIN).min(world::R_LIMIT);
    }
    if offline::on() {
        max_view = max_view.max(offline::VIEW);
    }
    // FANG_SCENE=FILE: units, orders and a cinematic camera (worldlib's stage.rs, docs/design/scenes.md)
    let scene = worldlib::stage::from_env("worldvk");
    let relief = settings::full("FANG_RELIEF", from_launcher) && scene.as_ref().map_or(true, |s| s.relief);
    // FANG_RELIEF=0: no mountains
    let survival = scene.is_some() || if from_launcher { mode.survival() } else { env_on("FANG_SURVIVAL") };
    // FANG_ROYALE=1 beside FANG_SURVIVAL=1, or the launcher's Battle Royale: rounds of last one standing against bots (worldlib's royale.rs)
    // FANG_ROYALE_ZOMBIES=1 beside that, or the launcher's Zombie Royale: with zombies
    let royale = survival && if from_launcher { mode.royale() } else { env_on("FANG_ROYALE") };
    let undead = royale && if from_launcher { mode == settings::GameMode::ZombieRoyale } else { env_on("FANG_ROYALE_ZOMBIES") };
    if royale {
        max_view = worldlib::royale::VIEW; // (all of the round's island is loaded at once)
    }
    let mut game = Game::with_options(max_view, true, true, relief);
    let old_towns = tape::old_towns(settings); // (a session of the time when towns were a choice)
    if old_towns.is_some() {
        game.start_grid_towns();
    }
    // Island mode: on by default in survival; FANG_ISLAND=0 turns it off, FANG_ISLAND=1 or FANG_ISLAND_KM=k turns it on anywhere.
    // FANG_TEST_MAP=1 beside FANG_SURVIVAL=1, or the launcher's Test Map: a small island with one of everything (worldlib's testmap.rs)
    let test_map = survival && if from_launcher { mode == settings::GameMode::TestMap } else { env_on("FANG_TEST_MAP") };
    if env_off("FANG_ISLAND") {
        game.set_island(0);
    } else if let Some(km) = env_float("FANG_ISLAND_KM") {
        game.set_island(worldgen::island::radius_from_km(km));
    } else if test_map {
        game.set_island(worldgen::island::radius_from_km(worldlib::testmap::KM));
    } else if env_on("FANG_ISLAND") || survival {
        game.set_island(worldgen::island::DEFAULT_RADIUS);
    }
    if let Some(s) = &scene {
        game.stage_island(s);
    }
    game.host_streams = host_streams;
    // FANG_VK_DETAIL=n: chunks farther than n from the camera are built as the far variant (simple trees and rocks, asphalt only)
    let mut detail = DEFAULT_DETAIL;
    if let Some(n) = env_number("FANG_VK_DETAIL") {
        detail = n as i32;
    }
    game.world.set_detail(detail);
    let look_on = match settings {
        Some(s) => s.look,
        None => settings::full("FANG_VK_LOOK", false),
    };
    if let Some(s) = settings {
        game.ch.set_outfit(s.outfit);
    }
    if look_on {
        game.world.set_rich(true); // the richer look: smooth ground and houses with eaves, framed windows and chimneys
        game.world.set_forest(true); // tall branching trees (groves.rs, docs/design/forest.md)
        game.ch.set_rich(true); // ... and dressed figures
        game.onslaught.set_rich(true);
    }
    game.onslaught.horde_cap = HORDE_CAP;
    game.onslaught.lod_dist = LOD_DIST;
    if let Ok(v) = std::env::var("FANG_HORDE") {
        if let Ok(n) = v.trim().parse::<usize>() {
            game.onslaught.stress = n.min(5000);
        }
    }
    // with the far pass the chunks are not all there is to see: the view starts at 24 chunks (720 m), where the stand-in houses begin
    let default_view = match settings {
        Some(s) => s.view_distance,
        None => if settings::full("FANG_VK_FAR", false) { FAR_VIEW } else { DEFAULT_VIEW },
    };
    game.world.radius = default_view.max(world::R_MIN).min(game.world.rmax);
    if settings.is_none() {
        if let Ok(v) = std::env::var("FANG_VK_VIEW") {
            if let Ok(n) = v.parse::<i32>() {
                game.world.radius = n.max(world::R_MIN).min(game.world.rmax);
            }
        }
    }
    if offline::on() {
        game.world.radius = offline::VIEW.min(game.world.rmax);
        game.world.set_detail(world::DETAIL_ALL);
        game.world.rooms_from = offline::ROOMS;
        game.world.rooms_keep = offline::ROOMS;
    }
    // FANG_VK_START=x,y,alt,heading[,pitch]: the free-fly camera starts at game point (x, y), alt game units up, facing a compass heading in degrees
    // (0 north, 90 east) and pitch degrees (default -5); the free-fly height limit rises to alt if need be. For looking at a place without flying there.
    if let Ok(v) = std::env::var("FANG_VK_START") {
        let parts: Vec<&str> = v.split(',').collect();
        let mut nums: Vec<f64> = Vec::new();
        for p in parts.iter() {
            if let Ok(n) = p.trim().parse::<f64>() {
                nums.push(n);
            }
        }
        if nums.len() == 4 || nums.len() == 5 {
            game.put_camera(nums[0], nums[1], nums[2], nums[3], if nums.len() == 5 { nums[4] } else { -5.0 });
        } else {
            eprintln!("worldvk: ignoring FANG_VK_START={} (want x,y,alt,heading[,pitch])", v);
        }
    } else if from_launcher && mode == settings::GameMode::Flight {
        game.put_camera(1595953.0, -212432.0, 280.0, 272.0, 3.0);
    }
    // FANG_CIVIC=1: police, fire and power stations, schools and the compounds in the country, without the game
    if env_on("FANG_CIVIC") {
        game.world.seed.civic = true;
    }
    // the houses near the camera have rooms one can walk into (worldlib's housewalk.rs)
    let before = from_launcher && mode != settings::GameMode::Flight;
    if settings::full("FANG_HOUSES", before) || game.world.seed.civic {
        game.enable_houses();
    }
    if settings::full("FANG_CARS", before) {
        game.enable_cars();
    }
    // FANG_AUTOPILOT=takeoff|circuit: board the An-2 on the first frame and fly it by script; FANG_FLIGHT_CAM=chase|cockpit|flyby: the camera aboard
    if let Ok(v) = std::env::var("FANG_AUTOPILOT") {
        game.set_autopilot(v.trim());
    }
    if let Ok(v) = std::env::var("FANG_FLIGHT_CAM") {
        game.set_flight_camera(v.trim());
    }
    // FANG_DIVE=n: out in the air n metres over where one starts, to skydive (the console's `jump n`)
    game.dive_at_start = std::env::var("FANG_DIVE").ok().and_then(|v| v.trim().parse::<f64>().ok());
    // FANG_TRAFFIC=n: n other aeroplanes in the sky
    if let Some(n) = env_number("FANG_TRAFFIC") {
        game.set_traffic(n.max(0) as usize);
    } else if from_launcher && mode == settings::GameMode::Flight {
        game.set_traffic(4);
    }
    // FANG_VK_AT_PLANE=1: start as the figure beside the plane of the nearest airfield (what key G does)
    if env_on("FANG_VK_AT_PLANE") || (from_launcher && mode == settings::GameMode::Flight) {
        game.start_at_plane();
    }
    if old_towns == Some(true) {
        game.start_small_towns();
    }
    // FANG_EDITS=FILE: hand-made changes on top of the seed (docs/design/edits.md), after the town layout is chosen
    worldlib::editfile::from_env(&mut game, "worldvk");
    if let Some(path) = scene.as_ref().and_then(|s| s.edits.as_ref()) {
        match worldlib::editfile::load(path) {
            Ok(e) => game.set_edits(e),
            Err(errors) => fail("the edits of the scene", format!("{}: {}", path, errors.join("; "))),
        }
    }
    // a deep sea to swim and sail in (docs/design/water.md), round an island: the endless world has only ponds of 1 m
    if settings::full("FANG_SEA", false) && game.world.island != 0 {
        game.set_sea(true);
    }
    // the island's roads, and with them its rivers, organic towns and sites; FANG_ROADS=0: its rivers alone; FANG_RIVERS=0: neither. Made now,
    // while the world loads (FANG_SURVIVAL changes nothing about them)
    let rivers = settings::full("FANG_RIVERS", false);
    if !settings::full("FANG_FLOW", false) {
        game.world.set_flow(false); // the rivers without rapids and falls, as in a tape from before them
    }
    // one or two of the island's towns are large (docs/design/cities.md); FANG_LARGE_TOWNS=0: none, as in a tape from before them. The island is another one without
    game.world.large = settings::full("FANG_LARGE_TOWNS", false);
    if settings::full("FANG_ROADS", false) && !env_off("FANG_RIVERS") {
        game.set_roads(true);
    } else if rivers {
        game.set_rivers(true);
    }
    // FANG_SURVIVAL=1: the survival game (worldlib's survive.rs). Last: the player goes on foot where the camera is by now.
    // FANG_TIME=HH:MM and FANG_DAY=minutes set its clock.
    let want_survival = if scene.is_some() {
        true
    } else if from_launcher {
        mode.survival()
    } else {
        env_on("FANG_SURVIVAL")
    };
    if want_survival {
        // FANG_HARDCORE=1: the slow mode (the crate survival's mode.rs); from the launcher the mode that was picked
        let hardcore = if from_launcher { mode == settings::GameMode::Hardcore } else { env_on("FANG_HARDCORE") };
        game.mode = if undead { survival::mode::ZOMBIE_ROYALE } else if royale { survival::mode::ROYALE } else if hardcore { survival::mode::HARDCORE } else { survival::mode::ARCADE };
        age_buildings(&mut game, scene.as_ref().and_then(|s| s.decay));
        // FANG_BALLISTICS=0|1: whether bullets fly, whatever the mode and the setting say
        game.ballistics = match settings {
            Some(st) => st.ballistics_now(),
            None => settings::ballistics_told(),
        };
        // FANG_VOXEL_BUILD=0 or 1: Voxel Build Mode, whatever the mode has
        game.mode = game.mode.with_voxel_build(std::env::var("FANG_VOXEL_BUILD").ok().and_then(|v| settings::parse_bool(&v)));
        // FANG_BLUEPRINT_BUILD=0 or 1: the same of making houses fast, whatever the setting says
        game.mode = game.mode.with_blueprint_build(match settings {
            Some(st) => Some(st.blueprints_now()),
            None => settings::blueprints_told(),
        });
        game.newcomers = scene.is_none();
        game.sights_on = settings::full("FANG_SIGHTS", false);
        game.arms_on = settings::full("FANG_ARMS", false);
        game.npcs_on = settings::full("FANG_NPCS", false);
        if test_map && !game.begin_test_map() {
            eprintln!("worldvk: the test map has no airfield to lay things out on");
        }
        if royale {
            game.begin_royale(royale_seed(host_streams));
        }
        game.enable_survival();
        if let Some(s) = game.survival.as_mut() {
            for w in s.npcs.skills.tune(&std::env::var("FANG_NPC_TUNE").unwrap_or(String::new())).iter() {
                eprintln!("FANG_NPC_TUNE: \"{}\" is no LEVEL NAME VALUE (docs/design/npcs.md)", w);
            }
            let env_time = std::env::var("FANG_TIME").ok();
            let preset_time = match settings {
                Some(st) if !st.time_preset_value().is_empty() => Some(st.time_preset_value().to_string()),
                _ => None,
            };
            let t = if env_time.is_some() { env_time } else { preset_time };
            s.set_clock(t, std::env::var("FANG_DAY").ok());
        }
    } else {
        age_buildings(&mut game, scene.as_ref().and_then(|s| s.decay));
    }
    // Onslaught (worldlib's rush.rs): on survival's body and world, in a town
    if from_launcher && mode == settings::GameMode::Onslaught {
        game.enable_rush();
    }
    // Airlift (worldlib's airlift.rs): survival's world from a helicopter
    if from_launcher && mode == settings::GameMode::Airlift && !game.enable_airlift() {
        eprintln!("worldvk: airlift: this island has too few places for colonies");
    }
    // Squad (worldlib's squad.rs): four against a walled base, in turns
    if from_launcher && mode == settings::GameMode::Squad && !game.enable_squad() {
        eprintln!("worldvk: squad: this island has no base");
    }
    // bicycles stand where cars are (bikes.rs); a tape from before them has none
    if game.cars.is_some() && game.rush.is_none() && game.airlift.is_none() && game.squad.is_none() && settings::full("FANG_BIKES", false) {
        game.enable_bikes();
    }
    let missing = game.lay_test_map();
    if missing > 0 {
        eprintln!("worldvk: the test map has no place for {} things", missing);
    }
    if game.royale.is_some() && !game.lay_royale() {
        eprintln!("worldvk: battle royale: the round could not be laid out");
    }
    // (a scene says itself what weather it has)
    if scene.is_none() || std::env::var("FANG_WEATHER").is_ok() {
        weather::from_env(&mut game, look_on);
    }
    if let Some(s) = scene {
        if let Err(e) = game.begin_stage(s) {
            fail("the scene", e);
        }
    }
    game
}

fn main() {
    let (width, height, explicit_size) = frame_size();
    let mut windowed = false;
    if let Ok(v) = std::env::var("FANG_VK_WINDOW") {
        windowed = v == "1";
    }
    let mut launcher = false;
    if let Ok(v) = std::env::var("FANG_VK_LAUNCHER") {
        launcher = v == "1";
    }
    let args: Vec<String> = std::env::args().collect();
    for i in 1..args.len() {
        if args[i] == "--window" {
            windowed = true;
        } else if args[i] == "--launcher" {
            launcher = true;
            windowed = true;
        } else if args[i] == "--check-sounds" {
            std::process::exit(if sound::check() { 0 } else { 1 });
        } else {
            eprintln!("worldvk: unknown argument {} (expected --window, --launcher or --check-sounds)", args[i]);
            std::process::exit(2);
        }
    }
    if launcher {
        run_launcher(width, height, explicit_size);
    } else if windowed && env_on("FANG_ONLINE") {
        run_online(width, height, explicit_size);
    } else if windowed {
        run_window(width, height, explicit_size);
    } else {
        run_offscreen(width, height);
    }
}

// Runs a program with a window, a step a frame until a step says that it is over. In a browser the page calls the steps, and this returns
// at once (fangvk's window_web.rs).
#[cfg(target_arch = "wasm32")]
fn run_shell(mut shell: Shell) {
    fangvk::window::run(Box::new(move || shell.step()));
}

#[cfg(not(target_arch = "wasm32"))]
fn run_shell(mut shell: Shell) {
    while shell.step() {}
}

// A page has no desktop to quit to: there quitting leads to the launcher.
const QUIT_ENDS: bool = !IN_PAGE;

#[cfg(target_arch = "wasm32")]
const IN_PAGE: bool = true;
#[cfg(not(target_arch = "wasm32"))]
const IN_PAGE: bool = false;

// The launcher's screen rests between its frames; a browser paces them itself, and its thread cannot sleep.
#[cfg(target_arch = "wasm32")]
fn launcher_nap() {}

#[cfg(not(target_arch = "wasm32"))]
fn launcher_nap() {
    std::thread::sleep(std::time::Duration::from_millis(8));
}

// ---- offscreen: through the FANG protocol ------------------------------------------------------------------------------

// Time spent in each part of the frame loop, microseconds, summed over a report period.
struct Timing {
    on: bool,
    frames: u32,
    update: u64,
    upload: u64,
    record: u64,
    submit: u64,
    wait: u64,
    readback: u64,
    hud: u64,
    present: u64,
    triangles: u64,
    sim: u64, // the onslaught mode: the zombies' simulation, and (inside record) the draw list, posing and instance filling
    prepare: u64,
    pose: u64,
    fill: u64,
}

impl Timing {
    // Every 120 frames one line, into `out`: it is written when the run is over, so that writing is not measured.
    fn report(&mut self, out: &mut Vec<String>) {
        if !self.on || self.frames < 120 {
            return;
        }
        let n = self.frames as u64;
        out.push(format!(
            "worldvk: per frame (us, mean of {}): game {} upload {} record {} submit {} gpu-wait {} readback {} hud {} pipe {}; {} triangles; horde sim {} prepare {} pose {} fill {} (the last three are part of record)",
            n,
            self.update / n,
            self.upload / n,
            self.record / n,
            self.submit / n,
            self.wait / n,
            self.readback / n,
            self.hud / n,
            self.present / n,
            self.triangles / n,
            self.sim / n,
            self.prepare / n,
            self.pose / n,
            self.fill / n
        ));
        *self = Timing { on: true, frames: 0, update: 0, upload: 0, record: 0, submit: 0, wait: 0, readback: 0, hud: 0, present: 0, triangles: 0, sim: 0, prepare: 0, pose: 0, fill: 0 };
    }
}

// FANG_VK_TOUR=n:x,y,alt,heading,pitch/...: from the place of FANG_VK_START on to the next of these every n frames, so that one run takes pictures
// of many places (tools/room-sheet.sh): starting takes far longer than a picture.
fn tour() -> (i64, Vec<[f64; 5]>) {
    let mut stops = Vec::new();
    let v = match std::env::var("FANG_VK_TOUR") {
        Ok(v) => v,
        Err(_) => return (0, stops),
    };
    let (hold, list) = match v.split_once(':') {
        Some((n, list)) => (n.trim().parse::<i64>().unwrap_or(0), list),
        None => (0, ""),
    };
    for part in list.split('/') {
        let n: Vec<f64> = part.split(',').filter_map(|p| p.trim().parse::<f64>().ok()).collect();
        if n.len() == 5 {
            stops.push([n[0], n[1], n[2], n[3], n[4]]);
        }
    }
    (hold, stops)
}

fn run_offscreen(width: i32, height: i32) {
    let mut opts = GpuOptions::from_env();
    opts.look = Some(settings::full("FANG_VK_LOOK", false));
    opts.clouds = Some(settings::full("FANG_VK_CLOUDS", false));
    let mut gpu = match Gpu::new_with(width, height, opts) {
        Ok(g) => g,
        Err(e) => fail("cannot start Vulkan", e),
    };
    let mut host = Host::new(width, height);
    let mut fb = Framebuffer::new(width, height);

    let mut game = new_game(false, None);
    // the bridge page gives mouse motion in pixels of this frame: keep the angle per physical movement as for a 640-pixel frame
    game.mouse_sens = MOUSE_SENS * 640.0 / (width as f32);
    // (no settings here: only what FANG_BASE names)
    let mut base = basefile::Base::new(None, game.led.is_none() && game.survival.is_some() && game.mode.builds());
    base.begin(&mut game);
    let mut scene = Scene::new(&game, None);
    let mut screen = screen::Screen::new();
    let mut console = console::Console::new();
    console.start(&mut game, &mut scene.day, gpu.look_on());
    let scale = (width / 640).max(1);
    let mut timing = Timing { on: false, frames: 0, update: 0, upload: 0, record: 0, submit: 0, wait: 0, readback: 0, hud: 0, present: 0, triangles: 0, sim: 0, prepare: 0, pose: 0, fill: 0 };
    if let Ok(v) = std::env::var("FANG_VK_TIMING") {
        timing.on = v == "1";
    }
    let offline = offline::on();
    let fill = env_on("FANG_VK_FILL") || offline;
    let range_alpha = match std::env::var("FANG_VK_RANGE") {
        Ok(v) => v.trim() == "alpha",
        Err(_) => false,
    };
    let mut dark = Framebuffer::new(width, height);
    let range_at = if range_alpha {
        0
    } else {
        match env_number("FANG_VK_RANGE") {
            Some(n) => n,
            None => 0,
        }
    };
    let prefill = match env_number("FANG_VK_PREFILL") {
        Some(n) => n,
        None => 0,
    };
    let pose = env_on("FANG_VK_POSE");
    // (FANG_FAST="N" or "N FROM TO", for pictures of what takes minutes, as a fire: N steps of the game for each of them, or for those from FROM to before TO)
    let fast: Vec<i64> = std::env::var("FANG_FAST").map_or(Vec::new(), |v| v.split_whitespace().filter_map(|w| w.parse().ok()).collect());
    // (FANG_VK_EYE="x,y,alt,heading,pitch[,FROM[,TO]]; ...": pictures from there, from frame FROM to before TO, while the figure goes on where it is: a siege from
    // outside, with somebody in the house. The later of two that overlap counts)
    let eyes: Vec<Vec<f64>> = std::env::var("FANG_VK_EYE").map_or(Vec::new(), |v| v.split(';').map(|e| e.split(',').filter_map(|w| w.trim().parse().ok()).collect()).collect());
    let (hold, stops) = tour();
    let mut frame: i64 = 0;
    let mut timing_lines: Vec<String> = Vec::new();
    let mut sound = sound::Sound::new(None);
    let mut sky = skyscene::Scene::from_env();
    let mut sea = seascene::Scene::from_env();
    scene.online = sky.as_ref().map(|s| s.online()).or_else(|| sea.as_ref().map(|s| s.online()));

    loop {
        let input = match host.poll() {
            Some(i) => i,
            None => break,
        };
        let t = Instant::now();
        game.pointer.console = console.open || screen.map.open;
        let input = worldlib::pointer::keys(&mut game, &input); // edit mode takes its clicks and keys
        let seen = screen.map.for_game(&input);
        if let Some(s) = sky.as_mut() {
            s.before(&mut game);
        }
        if let Some(s) = sea.as_mut() {
            s.before(&mut game);
        }
        if hold > 0 && frame % hold == 0 && frame / hold >= 1 && frame / hold <= stops.len() as i64 {
            let v = stops[(frame / hold - 1) as usize];
            game.put_camera(v[0], v[1], v[2], v[3], v[4]);
        }
        game.squad_frame(gpu.width(), gpu.height());
        game.update(&seen);
        if let (Some(s), Some(o)) = (sea.as_mut(), scene.online.as_mut()) {
            s.after(&mut game, o, &input);
            o.show_others(&mut game, input.dt, Vec::new());
        }
        if let (Some(s), Some(o)) = (sky.as_mut(), scene.online.as_mut()) {
            s.after(&mut game, o, &input);
            o.show_others(&mut game, input.dt, Vec::new());
            scene.stand_ins.clear();
            s.dead(&game, &mut scene.stand_ins);
            s.animals(&game, &mut scene.held.animals);
        }
        screen.set_size(gpu.width(), gpu.height());
        screen.map.can_draw = gpu.look_on();
        screen.update(&input, &mut game);
        scene.day.update(&input, gpu.look_on());
        screen.dash.lamps = scene.day.lamps_on();
        scene.weather_step(&mut gpu, &game, input.dt);
        timing.update += micros(t);
        let t = Instant::now();
        game.update_horde(&seen);
        base.step(&mut game, input.dt);
        frame += 1;
        if fast.len() > 0 && frame >= fast.get(1).copied().unwrap_or(0) && frame < fast.get(2).copied().unwrap_or(i64::MAX) {
            for _ in 1..fast[0] {
                let idle = Input::idle(input.dt);
                game.update(&idle);
                game.update_horde(&idle);
            }
        }
        follow_clock(&mut scene.day, &game, gpu.look_on());
        timing.sim += micros(t);
        console.frame(frame as u64, &mut game, &mut scene.day, gpu.look_on());
        if console.map_toggle {
            console.map_toggle = false;
            screen.map.toggle();
        }
        pointerdraw::aim(&mut game, &console);
        sound.frame(&game, input.dt);
        let filling = fill || frame <= prefill || hold > 0 && (frame - 1) % hold < 3;
        if offline {
            game.world.complete(game.ccx, game.ccy);
        } else if filling {
            game.world.stream(game.ccx, game.ccy, game.world.radius, 0);
        }
        for e in eyes.iter().filter(|e| e.len() >= 5 && frame as f64 >= e.get(5).copied().unwrap_or(0.0) && (frame as f64) < e.get(6).copied().unwrap_or(1.0e9)) {
            game.see_from([e[0], e[1], e[2]], e[3], e[4]);
        }
        scene.tree_fill = filling;
        if range_at > 0 && frame >= range_at {
            scene.range = if frame == range_at { 1 } else { 2 };
        }

        let t = Instant::now();
        scene.upload(&mut gpu, &mut game);
        timing.upload += micros(t);

        let t = Instant::now();
        scene.dt = input.dt;
        scene.record(&mut gpu, &mut game);
        timing.record += micros(t);
        timing.prepare += scene.t_prepare;
        timing.pose += scene.t_pose;
        timing.fill += scene.t_fill;
        if pose {
            let p = scene.camera.position;
            let f = scene.camera.forward();
            let r = scene.camera.right();
            let u = scene.camera.up();
            eprintln!("worldvk: pose {} {} {} {} {} {} {} {} {} {} {} {} {}", frame, game.ox * 0.01 + (p.x as f64), p.y, game.oy * 0.01 + (p.z as f64), f.x, f.y, f.z, r.x, r.y, r.z, u.x, u.y, u.z);
        }

        // the richer look draws the words on the GPU, over its finished picture (screen.rs)
        scene.day.blaze.veil(&mut gpu); // (a house's smoke about the eye: under all the words)
        if gpu.look_on() && !hud_hidden() {
            scene.draw_markers(&mut gpu, &game, &mut screen);
            screen.draw(&mut gpu, &game, scale);
            if game.survival.is_none() {
                scene.day.draw_label(&mut gpu); // survival has its own clock
            }
            if let Some(o) = &scene.online {
                o.hud(&mut gpu, &game, &scene.camera, screen.map.open);
            }
        }
        if !hud_hidden() {
            let rich = gpu.look_on();
            pointerdraw::hud(&mut gpu, &game, &scene.camera, rich, scale);
        }

        if let Err(e) = gpu.end_frame(&mut fb) {
            fail("end_frame", e);
        }
        timing.submit += gpu.stats.submit_us;
        timing.wait += gpu.stats.wait_us;
        timing.readback += gpu.stats.readback_us;
        timing.triangles += gpu.stats.triangles as u64;

        let t = Instant::now();
        if !gpu.look_on() && !hud_hidden() {
            game.draw_hud(&mut fb, scale, gpu.stats.triangles as i32);
        }
        timing.hud += micros(t);
        if range_alpha {
            scene.again = true;
            scene.range = 1;
            scene.record(&mut gpu, &mut game);
            if let Err(e) = gpu.end_frame(&mut dark) {
                fail("end_frame", e);
            }
            scene.range = 0;
            scene.again = false;
            for i in 0..((width * height) as usize) {
                let j = i * 4;
                let lit = (fb.color[j] as i32) + (fb.color[j + 1] as i32) + (fb.color[j + 2] as i32);
                let left = (dark.color[j] as i32) + (dark.color[j + 1] as i32) + (dark.color[j + 2] as i32);
                fb.color[j + 3] = (255 - (left * 255) / lit.max(1)).max(0).min(255) as u8;
            }
        }

        let t = Instant::now();
        host.present(&fb);
        timing.present += micros(t);
        timing.frames += 1;
        timing.report(&mut timing_lines);
    }
    base.write(&game);
    sound.close();
    for line in timing_lines.iter() {
        eprintln!("{}", line);
    }
    if let Some(fv) = scene.far.as_ref() {
        fv.report();
    }
    if let Some(tf) = scene.trees.as_ref() {
        tf.report();
    }
    if let Some(hf) = scene.houses.as_ref() {
        hf.report();
        scene.house_meshes.report();
    }
    if let Some(rf) = scene.roads.as_ref() {
        rf.report();
    }
    if let Some(b) = scene.birds.as_ref() {
        b.report();
    }
    // the GPU resources go when `gpu` is dropped, with a count of the validation messages if validation was on
}

// ---- window --------------------------------------------------------------------------------------------------------------

// Every non-negative number in a string, in order (so "100:800x600" works).
fn numbers(s: &str) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::new();
    let mut cur: u64 = 0;
    let mut inside = false;
    for b in s.bytes() {
        if b >= 48 && b <= 57 {
            cur = (cur * 10 + ((b - 48) as u64)).min(1_000_000_000);
            inside = true;
        } else if inside {
            out.push(cur);
            cur = 0;
            inside = false;
        }
    }
    if inside {
        out.push(cur);
    }
    out
}

const MASK_LIMIT: u64 = 9_007_199_254_740_992; // 2^53, the most a JSON number holds exactly

// One piece of a script: for `frames` frames the keys and mouse buttons are held, and the mouse moves by (dx, dy) and the wheel by
// `wheel` notches on every one of them.
#[derive(Clone, Copy)]
struct Segment {
    frames: u64,
    keys: u64,
    dx: i32,
    dy: i32,
    buttons: u8,
    wheel: i32,
}

const NO_SEGMENT: Segment = Segment { frames: 0, keys: 0, dx: 0, dy: 0, buttons: 0, wheel: 0 };

fn nth(g: &[i64], i: usize) -> i64 {
    if i < g.len() {
        g[i]
    } else {
        0
    }
}

// A script as the snapshot tool reads it: [[frames,mask],...] or [[frames,mask,dx,dy,buttons,wheel],...] (JSON; the numbers of each
// inner array in order, signed, missing trailing ones zero; anything that is not a number or a bracket is skipped). Malformed
// input gives what could be read.
fn parse_script(v: &str) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::new();
    let mut depth: i32 = 0;
    let mut group: Vec<i64> = Vec::new();
    let mut cur: i64 = 0;
    let mut neg = false;
    let mut inside = false;
    for b in v.bytes() {
        if b >= 48 && b <= 57 {
            cur = (cur * 10 + ((b - 48) as i64)).min(MASK_LIMIT as i64);
            inside = true;
            continue;
        }
        if inside {
            group.push(if neg { -cur } else { cur });
            cur = 0;
            inside = false;
        }
        if b == 45 {
            neg = true;
        } else if b == 91 {
            depth += 1;
            if depth == 2 {
                group.clear();
            }
            neg = false;
        } else if b == 93 {
            if depth == 2 && group.len() >= 2 {
                out.push(Segment {
                    frames: nth(&group, 0).max(0) as u64,
                    keys: nth(&group, 1).max(0) as u64,
                    dx: nth(&group, 2).max(-1_000_000).min(1_000_000) as i32,
                    dy: nth(&group, 3).max(-1_000_000).min(1_000_000) as i32,
                    buttons: nth(&group, 4).max(0).min(7) as u8,
                    wheel: nth(&group, 5).max(-1_000_000).min(1_000_000) as i32,
                });
            }
            depth -= 1;
            neg = false;
        } else {
            neg = false;
        }
    }
    out
}

fn env_frames() -> Option<u64> {
    match std::env::var("FANG_VK_FRAMES") {
        Ok(v) => match v.trim().parse::<u64>() {
            Ok(n) => Some(n),
            Err(_) => {
                eprintln!("worldvk: ignoring FANG_VK_FRAMES={} (want a number)", v);
                None
            }
        },
        Err(_) => None,
    }
}

// The scripted segment frame `frame` falls in (nothing pressed after the last one).
fn script_at(script: &[Segment], frame: u64) -> Segment {
    let mut end: u64 = 0;
    for i in 0..script.len() {
        end += script[i].frames;
        if frame < end {
            return script[i];
        }
    }
    NO_SEGMENT
}

// The same with the index of the segment (usize::MAX after the last one).
fn script_index(script: &[Segment], frame: u64) -> usize {
    let mut end: u64 = 0;
    for i in 0..script.len() {
        end += script[i].frames;
        if frame < end {
            return i;
        }
    }
    usize::MAX
}

// The HUD scale for a frame of this size when it follows the window: about one pixel of the 5x7 font per 180 pixels of height (2 at
// 720, 6 at 2055), no more than the width allows at 640 pixels a unit.
fn window_hud_scale(width: i32, height: i32) -> i32 {
    ((height + 180) / 360).min(width / 640).max(1)
}

// Milliseconds with one decimal, as text ("7.3").
fn tenths(ms: f64) -> String {
    let t = (ms * 10.0 + 0.5) as i64;
    format!("{}.{}", t / 10, t % 10)
}

// Writes the picture as a binary PPM (P6).
fn write_ppm(path: &str, fb: &Framebuffer) -> Result<(), String> {
    let n = (fb.width as usize) * (fb.height as usize);
    let mut out: Vec<u8> = format!("P6\n{} {}\n255\n", fb.width, fb.height).into_bytes();
    out.reserve(n * 3);
    for i in 0..n {
        out.push(fb.color[i * 4]);
        out.push(fb.color[i * 4 + 1]);
        out.push(fb.color[i * 4 + 2]);
    }
    match std::fs::write(path, out) {
        Ok(()) => Ok(()),
        Err(e) => Err(format!("cannot write {}: {}", path, e)),
    }
}

// Sums of what the frames after the warm-up cost, in microseconds (and the frame times in milliseconds).
struct WindowStats {
    frames: u64,
    stream_us: u64, // building chunks (the timed loop)
    built: u64,     // chunks built in the measured frames
    lag_sum: f64,   // per frame: how many chunks short of the view radius the nearest unbuilt chunk is
    lag_max: f64,
    lag_frames: u64, // frames with anything unbuilt inside the view
    view_tris: u64,  // triangles of the loaded chunks inside the view (before culling), summed over frames
    view_chunks: u64,
    build_max_us: u64,    // the longest single chunk build, and the longest airfield step
    air_max_us: u64,
    filled_frames: u64,   // frames after the view was first full (the lag statistics count these only)
    plain_sum: u64, // chunks in the far variant inside the detail radius (waiting for their upgrade), summed over frames, and the most at once
    plain_max: u32,
    sum_ms: f64,
    worst_ms: f64,
    poll: u64,
    game: u64,
    upload: u64,
    record: u64,
    hud: u64,
    wait: u64,
    submit: u64,
    acquire: u64,
    present: u64,
    triangles: u64,
    sim: u64, // the onslaught mode: the simulation, then (all inside record) the draw list, posing the buckets, filling the instances
    prepare: u64,
    pose: u64,
    fill: u64,
}

// a `poll` longer than this was a stall of the window system, not of a frame
// The frame-rate line of the HUD, refreshed every quarter of a second, and what else draw_hud keeps between frames.
struct Rates {
    fps: u64,
    avg_ms: f64,
    worst_ms: f64,
    fixed: bool, // the frame has a fixed size
    items: Vec<HudText>,
}

// Everything over the picture of a frame.
fn draw_hud(gpu: &mut Gpu, game: &Game, scene: &Scene, screen: &mut screen::Screen, console: &console::Console, rates: &mut Rates, menu: Option<(&menu::Menu, &settings::Settings)>) {
    rates.items.clear();
    // the HUD follows the frame's size: the same on-screen size of text in a bigger window (a fixed frame keeps the old rule)
    let fw = gpu.width();
    let fh = gpu.height();
    let scale = if rates.fixed { (fw / 640).max(1) } else { window_hud_scale(fw, fh) };
    let hidden = hud_hidden();
    let look = gpu.look_on();
    scene.day.blaze.veil(gpu); // (a house's smoke about the eye: under all the rest)
    if !hidden {
        scene.draw_markers(gpu, game, screen);
    }
    if !hidden && (!look || screen.numbers()) {
        game.hud_items(fw, fh, scale, gpu.stats.triangles as i32, &mut rates.items);
        let mode = gpu.present_mode_name();
        let short = match mode.split(' ').next() {
            Some(m) => m.to_string(),
            None => String::new(),
        };
        let mut x = push_label(&mut rates.items, 8 * scale, 76 * scale, scale, "FPS");
        x = push_value(&mut rates.items, x, 76 * scale, scale, rates.fps as i32);
        x = push_label(&mut rates.items, x + 6 * scale, 76 * scale, scale, "FRAME");
        x = push_label(&mut rates.items, x, 76 * scale, scale, &format!("{} MS", tenths(rates.avg_ms)));
        x = push_label(&mut rates.items, x + 6 * scale, 76 * scale, scale, "WORST");
        x = push_label(&mut rates.items, x, 76 * scale, scale, &format!("{} MS", tenths(rates.worst_ms)));
        push_label(&mut rates.items, x + 6 * scale, 76 * scale, scale, &short);
        if look {
            screen::top_left(game, fw, scale, &mut rates.items);
        }
    }
    if look {
        screen::print(gpu, &rates.items);
    } else {
        for it in rates.items.iter() {
            gpu.hud_text(it.x, it.y, it.scale, it.color, &it.text);
        }
    }
    if !hidden && look && menu.is_none() {
        screen.clean(gpu, game); // over the numbers: a window hides them, not they a window
    }
    if gpu.look_on() && !hidden && game.survival.is_none() {
        scene.day.draw_label(gpu);
    }
    if !hidden {
        pointerdraw::hud(gpu, game, &scene.camera, look, scale);
        if let Some(o) = &scene.online {
            o.hud(gpu, game, &scene.camera, screen.map.open);
        }
    }
    gpu.hud_top(); // whatever is on the screen, there is room for these
    console.draw(gpu);
    if let Some((m, s)) = menu {
        m.draw(gpu, s);
    }
}

const STALL_US: u64 = 50_000;
const STEP_MEAN: usize = 12; // frames in the time step's mean

#[derive(Clone, Copy, PartialEq)]
enum SessionOutcome {
    Quit,
    Different, // a tape was played (FANG_TAPE_PLAY) and the run was not the tape's
    ReturnToLauncher,
}

fn is_interactive(headless: bool) -> bool {
    !headless
        && std::env::var("FANG_VK_SCRIPT").is_err()
        && std::env::var("FANG_VK_FRAMES").is_err()
        && std::env::var("FANG_VK_SECONDS").is_err()
        && !env_on("FANG_VK_WINTEST")
}

fn apply_live_settings(
    s: &settings::Settings,
    window: &mut Window,
    gpu: &mut Gpu,
    game: &mut Game,
    screen: &mut screen::Screen,
    sound: &mut sound::Sound,
) {
    if window.fullscreen() != s.fullscreen {
        if let Err(e) = window.set_fullscreen(s.fullscreen) {
            eprintln!("worldvk: fullscreen: {}", e);
        }
    }
    apply_frame_size(s, gpu);
    if !s.fullscreen && s.width >= 64 && s.height >= 64 {
        let (cw, ch) = window.size();
        if cw != s.width || ch != s.height {
            if let Err(e) = window.resize(s.width, s.height) {
                eprintln!("worldvk: resize: {}", e);
            }
        }
    }
    gpu.set_vsync(s.vsync);
    sound.set_volume(s.sound, s.volume_f32());
    apply_game_settings(s, gpu, game, screen);
}

// Full screen may draw at a fixed size; a window is followed.
fn apply_frame_size(s: &settings::Settings, gpu: &mut Gpu) {
    if s.fullscreen && s.width != 0 && s.height != 0 {
        gpu.set_follow_window(false);
        if let Err(e) = gpu.set_frame_size(s.width, s.height) {
            eprintln!("worldvk: set_frame_size: {}", e);
        }
    } else {
        gpu.set_follow_window(true);
    }
}

// Those of them that change the game or the picture: a tape that is played has them too.
fn apply_game_settings(s: &settings::Settings, gpu: &mut Gpu, game: &mut Game, screen: &mut screen::Screen) {
    gpu.set_post_options(s.ao, s.bloom, s.grade);
    if let Err(e) = gpu.set_render_scale(s.scale) {
        eprintln!("worldvk: render scale: {}", e);
    }
    game.mouse_sens = s.mouse_sens();
    game.world.radius = s.view_distance.max(world::R_MIN).min(game.world.rmax);
    game.ch.choose_for_next(s.outfit); // (who is out there already stays as he is)
    game.set_ballistics(s.ballistics_now());
    game.set_blueprint_build(s.blueprints_now());
    screen.dash.enabled = s.dash;
    screen.debug = s.debug_hud;
    screen.markers = s.markers;
}

fn open_window(width: i32, height: i32, headless: bool) -> Window {
    let opened = if headless {
        Window::open_unmapped("FangEngine worldvk", width, height)
    } else {
        Window::open("FangEngine worldvk", width, height)
    };
    let window = match opened {
        Ok(w) => w,
        Err(e) => fail("cannot open a window", e),
    };
    if headless {
        eprintln!("worldvk: headless: the window is created but never mapped, so nothing appears on the desktop");
    }
    window
}

// The program's window, filling the screen if it did when the program was last left. (A page may only ask for that on a click: its
// launcher does, with the click that launches.)
fn open_first_window(width: i32, height: i32, headless: bool, settings: &settings::Settings) -> Window {
    let mut window = open_window(width, height, headless);
    if settings.fullscreen && !headless && !IN_PAGE {
        if let Err(e) = window.set_fullscreen(true) {
            eprintln!("worldvk: fullscreen: {}", e);
        }
        let _ = window.poll();
    }
    window
}

// One frame of a screen, and what it came to: None while it goes on. The step owns all that its screen has, the Gpu included.
type LauncherStep = Box<dyn FnMut(&mut Window, &mut settings::Settings) -> Option<bool>>;
type SessionStep = Box<dyn FnMut(&mut Window, &mut settings::Settings) -> Option<SessionOutcome>>;

// Opens the lightweight Vulkan launcher screen on `window`. Its step comes to true to launch a game session, to false to quit.
fn open_launcher_screen(window: &mut Window, settings: &settings::Settings, headless: bool, save_path: Option<String>) -> LauncherStep {
    let (ww, wh) = window.size();
    let target = WindowTarget { connection: window.connection(), window: window.id() as usize };
    let opts = GpuOptions { look: Some(false), clouds: Some(false), msaa: Some(1), ao: Some(false), bloom: Some(false), grade: Some(false), scale: None, reserve_blocks: Some(0) };
    let mut gpu = match Gpu::new_windowed_with(ww.max(64), wh.max(64), &target, true, true, opts) {
        Ok(g) => g,
        Err(e) => fail("cannot start Vulkan launcher", e),
    };
    gpu.plain_triangles = true; // the character page has a portrait
    let max_frames = env_frames();
    let mut script: Vec<Segment> = Vec::new();
    if let Ok(v) = std::env::var("FANG_VK_SCRIPT") {
        script = parse_script(&v);
    }
    let capture_path = std::env::var("FANG_VK_CAPTURE").ok();
    let mut to_type: Vec<char> = std::env::var("FANG_MENU_TYPE").unwrap_or_default().chars().rev().collect(); // as FANG_VK_TYPE, in the launcher
    let mut capture_fb = Framebuffer::new(1, 1);
    let mut max_view = DEFAULT_MAX_VIEW;
    if let Some(n) = env_number("FANG_VK_MAXVIEW") {
        max_view = (n as i32).max(world::R_MIN).min(world::R_LIMIT);
    }
    let mut m = menu::Menu::new(menu::MenuKind::Launcher, max_view);
    // a click on "return to launcher" may still be down: it is not one on what is there now
    m.sync_keys(window.keys(), window.buttons());
    if env_on("FANG_MENU_LOG") {
        eprintln!("worldvk: menu: launcher open {}", settings.summary());
    }
    let cam = Camera::new();
    let env = Environment {
        light_dir: Vec3::new(0.45, 0.85, 0.35),
        ambient: 0.6,
        fog_color: FOG,
        fog_start: 100.0,
        fog_end: 200.0,
        sky_top: SKY_TOP,
        sun_glow: 0.0,
    };
    let mut frame: u64 = 0;
    let mut last = Instant::now();
    let mut hands = worldlib::padkeys::Hands::new();
    Box::new(move |window: &mut Window, settings: &mut settings::Settings| -> Option<bool> {
        if let Err(e) = window.poll() {
            fail("window", e);
        }
        if window.take_resized() {
            let (w, h) = window.size();
            gpu.note_window_size(w, h);
        }
        if let Err(e) = gpu.sync_window() {
            fail("sync_window", e);
        }
        if window.closed() {
            return Some(false);
        }
        let dt = (last.elapsed().as_secs_f64().max(0.001).min(0.1)) as f32;
        last = Instant::now();
        let seg = script_at(&script, frame);
        let pad = match window.pad() {
            Some(p) if script.is_empty() => p,
            _ => Pad::idle(),
        };
        let keys = window.keys() | seg.keys | hands.menu(&pad, true, dt).keys;
        let buttons = window.buttons() | seg.buttons;
        let (wx, wy) = window.cursor();
        let (fx, fy) = gpu.window_to_frame(wx, wy);
        let mut typed = window.take_typed();
        if let Some(c) = to_type.pop() {
            typed.push(report::scripted(c));
        }
        let act = m.update(&typed, keys, buttons, fx, fy, dt, gpu.width(), gpu.height(), settings, save_path.as_deref());
        let toggled = window.take_fullscreen_toggle();
        if toggled {
            settings.fullscreen = !window.fullscreen();
        }
        if (toggled || act == menu::MenuAction::SettingsChanged) && !headless {
            if window.fullscreen() != settings.fullscreen {
                let _ = window.set_fullscreen(settings.fullscreen);
            }
            if !settings.fullscreen && settings.width >= 64 && settings.height >= 64 {
                let (cw, ch) = window.size();
                if cw != settings.width || ch != settings.height {
                    let _ = window.resize(settings.width, settings.height);
                }
            }
        }
        let limit_hit = match max_frames {
            Some(n) => frame + 1 >= n,
            None => false,
        };
        let leaving = act == menu::MenuAction::Launch || act == menu::MenuAction::Quit || limit_hit;
        let capturing = leaving && capture_path.is_some();
        gpu.skip_sky(false);
        if let Err(e) = gpu.begin_frame(&cam, &env) {
            fail("begin_frame", e);
        }
        if act == menu::MenuAction::Launch {
            menu::Menu::draw_loading(&mut gpu, settings.mode.name());
        } else {
            m.draw(&mut gpu, settings);
        }
        if capturing && (capture_fb.width != gpu.width() || capture_fb.height != gpu.height()) {
            capture_fb = Framebuffer::new(gpu.width(), gpu.height());
        }
        let res = if capturing { gpu.end_frame_present(Some(&mut capture_fb)) } else { gpu.end_frame_present(None) };
        if let Err(e) = res {
            fail("end_frame_present", e);
        }
        if capturing {
            if let Some(path) = capture_path.as_ref() {
                if let Err(e) = write_ppm(path, &capture_fb) {
                    fail("capture", e);
                }
            }
        }
        frame += 1;
        if act == menu::MenuAction::Launch {
            return Some(true);
        }
        if act == menu::MenuAction::Quit || limit_hit {
            return Some(false);
        }
        if !headless {
            launcher_nap();
        }
        None
    })
}

enum Stage {
    Nothing, // between two: the old one's Gpu is gone before the new one's is made
    Launcher(LauncherStep),
    Session(SessionStep),
}

// The window and what is on it, the launcher or a game session, one after the other.
struct Shell {
    stage: Stage, // first, so that it is dropped first: a swapchain needs the window until it is gone
    window: Window,
    settings: settings::Settings,
    explicit_size: bool,
    headless: bool,
    interactive: bool,
    save_path: Option<String>,
    was_full: bool, // the window filled the screen at the last step
}

impl Shell {
    fn open_launcher(&mut self) {
        self.stage = Stage::Nothing;
        self.stage = Stage::Launcher(open_launcher_screen(&mut self.window, &self.settings, self.headless, self.save_path.clone()));
    }

    fn open_session(&mut self) {
        self.stage = Stage::Nothing;
        self.stage = Stage::Session(open_session(&mut self.window, &mut self.settings, self.explicit_size, self.headless, self.interactive, self.save_path.clone()));
    }

    // One frame; false: the run is over.
    fn step(&mut self) -> bool {
        let full = self.window.fullscreen();
        if self.was_full != full {
            if !full {
                // a browser leaves full screen by itself on Escape: the setting follows, or the next change of another one would go back in
                self.settings.fullscreen = false;
            }
            // whoever switched it, a key or the menu: the next start is as this one was left
            if let Some(p) = self.save_path.as_ref() {
                if let Err(e) = self.settings.save_fullscreen(p, full) {
                    eprintln!("worldvk: fullscreen: {}", e);
                }
            }
        }
        self.was_full = full;
        let ends = QUIT_ENDS || !self.interactive;
        let mut launch = false;
        match &mut self.stage {
            Stage::Nothing => return false,
            Stage::Launcher(step) => match step(&mut self.window, &mut self.settings) {
                None => return true,
                Some(false) => return !ends,
                Some(true) => launch = true,
            },
            Stage::Session(step) => match step(&mut self.window, &mut self.settings) {
                None => return true,
                Some(outcome) => {
                    if outcome == SessionOutcome::Different {
                        self.stage = Stage::Nothing;
                        std::process::exit(1);
                    }
                    if outcome == SessionOutcome::Quit && ends {
                        return false;
                    }
                }
            },
        }
        if launch {
            if !self.headless {
                if self.window.fullscreen() != self.settings.fullscreen {
                    if let Err(e) = self.window.set_fullscreen(self.settings.fullscreen) {
                        eprintln!("worldvk: fullscreen: {}", e);
                    }
                }
                if !self.settings.fullscreen && self.settings.width >= 64 && self.settings.height >= 64 {
                    let (cw, ch) = self.window.size();
                    if cw != self.settings.width || ch != self.settings.height {
                        let _ = self.window.resize(self.settings.width, self.settings.height);
                    }
                }
                let _ = self.window.poll();
            }
            self.open_session();
        } else {
            // back to the launcher: the window stays open and shows the menu again
            self.window.set_capture(false);
            // A --window session's sandbox defaults are not the launcher's: take the file's, which the menu has just saved.
            // With saving off there is no file, and the values in memory stay.
            if !self.settings.from_launcher && self.save_path.is_some() {
                self.settings = settings::Settings::for_launcher(self.interactive);
            }
            self.settings.from_launcher = true;
            self.open_launcher();
        }
        true
    }
}

fn run_launcher(width: i32, height: i32, explicit_size: bool) {
    let headless = env_on("FANG_VK_HEADLESS");
    let interactive = is_interactive(headless);
    let save_path = settings::settings_path(interactive);
    let mut settings = settings::Settings::for_launcher(interactive);
    if explicit_size {
        settings.width = width;
        settings.height = height;
    }
    let (init_w, init_h) = if explicit_size { (width, height) } else { settings.window_size() };
    let window = open_first_window(init_w, init_h, headless, &settings);
    let was_full = window.fullscreen();
    let mut shell = Shell { stage: Stage::Nothing, window: window, settings: settings, explicit_size: explicit_size, headless: headless, interactive: interactive, save_path: save_path, was_full: was_full };
    shell.open_launcher();
    run_shell(shell);
}

// FANG_ONLINE=1: straight into a shared world, without the launcher.
fn run_online(width: i32, height: i32, explicit_size: bool) {
    let headless = env_on("FANG_VK_HEADLESS");
    let interactive = is_interactive(headless);
    let mut settings = settings::Settings::for_online(interactive);
    if explicit_size {
        settings.width = width;
        settings.height = height;
    }
    let (w, h) = settings.window_size();
    let window = open_first_window(w, h, headless, &settings);
    let save_path = settings::settings_path(interactive);
    let was_full = window.fullscreen();
    let mut shell = Shell { stage: Stage::Nothing, window: window, settings: settings, explicit_size: explicit_size, headless: headless, interactive: interactive, save_path: save_path, was_full: was_full };
    shell.open_session();
    run_shell(shell);
}

fn run_window(width: i32, height: i32, explicit_size: bool) {
    let headless = env_on("FANG_VK_HEADLESS");
    let interactive = is_interactive(headless);
    let save_path = settings::settings_path(interactive);
    let settings = settings::Settings::for_window(width, height, explicit_size, interactive);
    let (init_w, init_h) = if explicit_size { (width, height) } else { settings.window_size() };
    let window = open_first_window(init_w, init_h, headless, &settings);
    let was_full = window.fullscreen();
    let mut shell = Shell { stage: Stage::Nothing, window: window, settings: settings, explicit_size: explicit_size, headless: headless, interactive: interactive, save_path: save_path, was_full: was_full };
    shell.open_session();
    run_shell(shell);
}

// Sets a game session up on `window`; the step that it gives is one frame of it, and at the end its report.
fn open_session(
    window: &mut Window,
    settings: &mut settings::Settings,
    explicit_size: bool,
    headless: bool,
    interactive: bool,
    save_path: Option<String>,
) -> SessionStep {
    let mut play = tape::Player::from_env();
    if let Some(line) = play.as_ref().and_then(|p| p.settings.clone()) {
        let size = (settings.width, settings.height);
        settings.read(&line);
        settings.width = size.0;
        settings.height = size.1;
        settings.fullscreen = false;
        settings.vsync = false;
    }
    let vsync = settings.vsync;
    let max_frames = env_frames();
    let max_seconds: Option<f64> = match env_number("FANG_VK_SECONDS") {
        Some(n) => Some(n.max(0) as f64),
        None => None,
    };
    // FANG_VK_STILL_SECONDS=n: for the first n seconds the script is held back and the chunks are built as fast as they can be (20 ms a frame), so
    // that a measured flight starts with the view filled; the statistics start with the script
    let still_seconds: f64 = match env_number("FANG_VK_STILL_SECONDS") {
        Some(n) => n.max(0) as f64,
        None => 0.0,
    };
    // FANG_VK_SCRIPT_MS=1: the first number of each segment of FANG_VK_SCRIPT is milliseconds since the script started instead of frames (so a script
    // means the same at any frame rate), and its wheel notches are applied once, on the first frame of the segment
    let script_ms = match std::env::var("FANG_VK_SCRIPT_MS") {
        Ok(v) => v.trim() == "1",
        Err(_) => false,
    };
    let mut last_seg: usize = usize::MAX - 1;
    let mut script_frame0: u64 = 0;
    let mut view_filled = false;
    // FANG_VK_SLOW_MS=n: print where the time went for every frame slower than n milliseconds (after the first 30)
    let slow_ms: f64 = match env_number("FANG_VK_SLOW_MS") {
        Some(n) => n.max(1) as f64,
        None => 0.0,
    };
    let mut script_started = still_seconds <= 0.0;
    let mut stream_ms = STREAM_MS;
    if let Some(n) = env_number("FANG_VK_STREAM_MS") {
        stream_ms = n.max(0) as f64;
    }
    // FANG_VK_FPS=n: no more than n frames a second (a test switch: it spins until the frame's time is up, to see a slow display's streaming)
    let cap_ms: f64 = match env_number("FANG_VK_FPS") {
        Some(n) => 1000.0 / (n.max(1) as f64),
        None => 0.0,
    };
    let mut script: Vec<Segment> = Vec::new();
    if let Ok(v) = std::env::var("FANG_VK_SCRIPT") {
        script = parse_script(&v);
    }
    let mut resizes: Vec<(u64, i32, i32)> = Vec::new();
    if let Ok(v) = std::env::var("FANG_VK_RESIZE") {
        let nums = numbers(&v);
        let mut i = 0;
        while i + 2 < nums.len() {
            resizes.push((nums[i], nums[i + 1] as i32, nums[i + 2] as i32));
            i += 3;
        }
    }
    let capture_path: Option<String> = match std::env::var("FANG_VK_CAPTURE") {
        Ok(v) => Some(v),
        Err(_) => None,
    };
    let capture_last: Vec<i64> = match std::env::var("FANG_VK_CAPTURE_LAST") {
        Ok(v) => v.split(',').map(|w| w.trim().parse::<i64>().unwrap_or(1)).collect(),
        Err(_) => Vec::new(),
    };

    let (win_w, win_h) = window.size();
    let (init_w, init_h) = if explicit_size || (settings.fullscreen && settings.width >= 64 && settings.height >= 64) {
        (settings.width.max(64), settings.height.max(64))
    } else {
        (win_w.max(64), win_h.max(64))
    };
    let follow = if explicit_size || (settings.fullscreen && settings.width >= 64 && settings.height >= 64) {
        false
    } else {
        true
    };
    let mut gpu_opts = settings.gpu_options();
    if settings.shared() {
        gpu_opts.look = Some(true); // its houses and trees are those of the richer look for everybody: they stop a walker
    }
    let target = WindowTarget { connection: window.connection(), window: window.id() as usize };
    let mut gpu = match Gpu::new_windowed_with(init_w, init_h, &target, vsync, follow, gpu_opts) {
        Ok(g) => g,
        Err(e) => fail("cannot start Vulkan with a window", e),
    };
    let mut game = new_game(true, Some(settings));
    game.editor.sealed = play.is_some();
    match &play {
        Some(p) => game.markers.read(&p.markers),
        None => map::load_markers(&mut game, save_path.as_deref()),
    }
    game.mouse_sens = settings.mouse_sens();
    // (a tape brings its own)
    let mut base = basefile::Base::new(save_path.as_deref(), play.is_none() && game.led.is_none() && game.survival.is_some() && game.mode.builds());
    let kept = match &play {
        Some(p) => {
            game.take_kept(&p.base);
            p.base.clone()
        }
        None => base.begin(&mut game),
    };
    let mut scene = Scene::new(&game, Some(settings));
    if let Some(led) = &game.led {
        scene.online = Some(online::Online::new(&mut settings.online, led.stamp));
    }
    if settings.from_launcher && !settings.time_preset_value().is_empty() && gpu.look_on() && game.survival.is_none() && game.led.is_none() {
        scene.day.set(settings.time_preset_value());
    }
    let mut capture_fb = Framebuffer::new(1, 1); // made at the frame's size when it is wanted
    let mut hands = worldlib::padkeys::Hands::new();
    let mut seen_keys: u64 = 0; // what the input of the run came to (reported in the summary: it is how a script's keys and mouse are checked)
    let mut seen_buttons: u8 = 0;
    let mut sum_dx: i64 = 0;
    let mut sum_dy: i64 = 0;
    let mut sum_wheel: i64 = 0;
    let mut screen = screen::Screen::new();
    screen.dash.enabled = settings.dash;
    screen.debug = settings.debug_hud;
    screen.markers = settings.markers;
    let mut sound = sound::Sound::new_with(Some(headless), settings.sound, settings.volume_f32());
    let mut stats = WindowStats { frames: 0, stream_us: 0, built: 0, lag_sum: 0.0, lag_max: 0.0, lag_frames: 0, view_tris: 0, view_chunks: 0, build_max_us: 0, air_max_us: 0, filled_frames: 0, plain_sum: 0, plain_max: 0, sum_ms: 0.0, worst_ms: 0.0, poll: 0, game: 0, upload: 0, record: 0, hud: 0, wait: 0, submit: 0, acquire: 0, present: 0, triangles: 0, sim: 0, prepare: 0, pose: 0, fill: 0 };

    // the frame-rate line of the HUD, refreshed every quarter of a second
    let mut rates = Rates { fps: 0, avg_ms: 0.0, worst_ms: 0.0, fixed: explicit_size, items: Vec::new() };
    let mut hud_count: u64 = 0;
    let mut hud_sum_ms: f64 = 0.0;
    let mut hud_peak_ms: f64 = 0.0;

    // a short run (FANG_VK_FRAMES at most the warm-up) is measured whole
    let warmup = match max_frames {
        Some(n) => {
            if n <= WARMUP_FRAMES {
                0
            } else {
                WARMUP_FRAMES
            }
        }
        None => WARMUP_FRAMES,
    };
    let mut frame: u64 = 0;
    let hist_after = match env_number("FANG_VK_HIST_AFTER") {
        Some(n) => n.max(0) as f64,
        None => 5.0,
    };
    let mut log = frames::FrameLog::new(slow_ms, WARMUP_FRAMES, hist_after);
    let mut last_ms: f64 = 16.0;
    // The time step is the mean of the last STEP_MEAN frame times, not the last one: with vertical sync the pictures are shown evenly spaced,
    // while the measured times wander by a few ms, and a step that follows them makes the whole view shake at speed. A frame far from the
    // mean (a hitch, another refresh rate) starts the mean again, so the game does not fall behind the clock.
    let mut step_ms: [f64; STEP_MEAN] = [16.0; STEP_MEAN];
    let mut step_at: usize = 0;
    let mut reports = if play.is_some() { None } else { report::Reports::from_env() };
    let mut perf = perf::PerfLog::open(reports.as_ref().map(|r| r.session()), &settings.line(), &mut gpu);
    let mut record = if play.is_some() || game.led.is_some() { None } else { report::recorder(&reports, &settings.line(), &game.markers.text(), &kept, game.royale.as_ref().map(|r| r.first)) };
    // the clocks of the script and of FANG_VK_SECONDS start here, after the window, the device and the first chunks exist
    let run_start = Instant::now();
    let mut script_t0 = Instant::now();
    let mut last = Instant::now();
    // mouse capture (the Windows window; the X window never captures, so none of this happens there): a click in the window captures the
    // mouse and is not passed to the game; Escape while captured lets it go and is not a quit; losing the focus lets it go (the window does that)
    let mut prev_left = false; // the left button was down at the last frame
    let mut swallow_left = false; // the click that captured is still down: the game does not see it
    let mut swallow_esc = false; // the Escape that released the capture is still down
    let mut pointer = window.cursor(); // the system's, at the last frame, for the map's own
    let mut map_shown = false; // the map was open then
    let mut window_esc = false; // the Escape that closed the map, or survival's bag or container, is still down
    let menu_enabled = interactive || env_on("FANG_VK_MENU") || settings.from_launcher;
    let mut pause_menu = menu::Menu::new(menu::MenuKind::Pause, if game.royale.is_some() { DEFAULT_MAX_VIEW } else { game.world.rmax });
    pause_menu.open = false;
    let mut console = console::Console::new();
    if game.led.is_none() {
        console.start(&mut game, &mut scene.day, gpu.look_on());
    }
    let mut muted_buttons: u8 = 0; // the same after a report
    if env_on("FANG_MENU_LOG") {
        eprintln!(
            "worldvk: menu: session open {} cars={} houses={} relief={} survival={} ballistics={} blueprints={} decay={}",
            settings.summary(),
            if game.cars.is_some() { 1 } else { 0 },
            if game.world.houses { 1 } else { 0 },
            if game.world.relief { 1 } else { 0 },
            if game.survival.is_some() { game.mode.key } else { "none" },
            if game.survival.as_ref().map(|s| s.ballistics).unwrap_or(false) { 1 } else { 0 },
            if game.survival.as_ref().map(|s| s.mode.blueprint_build).unwrap_or(false) { 1 } else { 0 },
            game.world.decay()
        );
    }
    let mut outcome = SessionOutcome::Quit;
    let mut muted: u64 = 0; // keys that were down while the console was open: the game sees them again after they are let go
    // FANG_VK_TYPE=text (a run without a person at it): typed one character a frame from the first scripted frame on, | for Enter
    let mut to_type: Vec<char> = std::env::var("FANG_VK_TYPE").unwrap_or_default().chars().rev().collect();
    // one call, one frame: the loop's body returns at its end, and a `break` (the run is over) goes on to the report
    Box::new(move |window: &mut Window, settings: &mut settings::Settings| -> Option<SessionOutcome> {
    loop {
        let t = Instant::now();
        if let Err(e) = window.poll() {
            fail("window", e);
        }
        // `poll` returns during a drag or resize too (window_win.rs); if the window system still holds it, that time is not a frame's, so the
        // clock starts again (no long step, and nothing in the frame times)
        if micros(t) > STALL_US {
            last = Instant::now();
        }
        if window.take_resized() {
            let (w, h) = window.size();
            gpu.note_window_size(w, h);
        }
        // Alt+Enter and F11: the menu's Display Mode from anywhere. The window goes back to the place it had.
        if window.take_fullscreen_toggle() && !headless && play.is_none() {
            settings.fullscreen = !window.fullscreen();
            if let Err(e) = window.set_fullscreen(settings.fullscreen) {
                eprintln!("worldvk: fullscreen: {}", e);
            }
            apply_frame_size(settings, &mut gpu);
        }
        for i in 0..resizes.len() {
            if resizes[i].0 == frame {
                if let Err(e) = window.resize(resizes[i].1, resizes[i].2) {
                    fail("window", e);
                }
            }
        }
        if !script_started && run_start.elapsed().as_secs_f64() >= still_seconds {
            script_started = true;
            script_frame0 = frame;
            script_t0 = Instant::now();
        }
        let mut seg = NO_SEGMENT;
        if script_started {
            let at = if script_ms { script_t0.elapsed().as_millis() as u64 } else { frame - script_frame0 };
            seg = script_at(&script, at);
            if script_ms {
                let idx = script_index(&script, at);
                if idx == last_seg {
                    seg.wheel = 0;
                }
                last_seg = idx;
            }
        }
        // a script plays alone: no pad then
        let pad = match window.pad() {
            Some(p) if script.is_empty() => p,
            _ => Pad::idle(),
        };
        let pad_dt = (last_ms.max(1.0).min(100.0) / 1000.0) as f32;
        let mut pad = if pause_menu.open { hands.menu(&pad, false, pad_dt) } else { hands.step(&pad, &game, pad_dt) };
        if !menu_enabled {
            pad.keys &= !KEY_ESCAPE; // there Escape would end the run
        }
        let mut win_keys = window.keys() | pad.keys;
        let mut win_buttons = window.buttons();
        let was_open = console.open;
        let mut typed = window.take_typed();
        let mut want_menu_toggle = false;
        if script_started {
            if let Some(c) = to_type.pop() {
                typed.push(report::scripted(c));
            }
        }
        if typed.contains(typing::REPORT) {
            typed = typed.chars().filter(|c| *c != typing::REPORT).collect();
            if let (Some(r), true) = (reports.as_mut(), frame > 0) {
                r.taped = match record.as_mut() {
                    Some(t) => t.mark(&game),
                    None => false,
                };
                let menu = if pause_menu.open { Some((&pause_menu, &*settings)) } else { None };
                r.ask(window, &mut gpu, &mut game, &mut scene, &mut screen, &console, &mut rates, menu, frame, &mut to_type, headless);
                // the game goes on as if no time had passed, and does not see the keys and buttons that are still down
                last = Instant::now();
                muted = u64::MAX;
                muted_buttons = u8::MAX;
                continue;
            }
        }
        // everything that enters the game this frame, for the tape; a tape that is played puts its own in the place of the window's
        let mut step = tape::Step::new();
        if let Some(p) = &play {
            match p.step(frame) {
                Some(s) => step = s,
                None => break,
            }
            typed = step.typed.clone();
        } else {
            step.typed = typed.clone();
            if let Some(r) = record.as_mut() {
                r.typed(&typed);
            }
        }
        // while a marker of the map is named, what is typed is its name, and no key is the game's until it is let go
        let naming = screen.map.naming();
        if naming {
            screen.map.typed(&typed, &mut game);
            muted = !KEY_ESCAPE;
        } else if game.led.is_none() {
            console.feed(&typed, &mut game, &mut scene.day, gpu.look_on()); // (the console changes the world, and a shared one is the server's)
        }
        if console.take_menu() {
            want_menu_toggle = play.is_none(); // a tape has what the menu did
        }
        if play.is_none() {
            step.shut_console = console.open && win_keys & KEY_ESCAPE != 0;
        }
        if step.shut_console {
            console.open = false;
            window_esc = true;
        }
        if console.open || was_open {
            muted = u64::MAX;
            win_buttons = 0;
        }
        muted_buttons &= win_buttons;
        win_buttons &= !muted_buttons;
        muted &= win_keys;
        win_keys &= !muted;
        // with the map open, or survival's bag or a container, Escape closes it: it neither lets the mouse go nor leaves
        let escape = (win_keys | seg.keys) & KEY_ESCAPE != 0;
        if (escape && !window_esc && !pause_menu.open && play.is_none()) || step.shut_window {
            if screen.map.open {
                if naming {
                    screen.map.stop_naming();
                } else {
                    screen.map.toggle();
                }
                window_esc = true;
                step.shut_window = true;
            } else if let Some(s) = game.survival.as_mut() {
                if s.ui_open() {
                    s.act(worldlib::survive::Action::Close);
                    window_esc = true;
                    step.shut_window = true;
                }
            } else if let Some(l) = game.led.as_mut().filter(|l| l.bag_open) {
                l.bag_open = false;
                window_esc = true;
                step.shut_window = true;
            }
        }
        window_esc = window_esc && escape;
        if window_esc {
            win_keys &= !KEY_ESCAPE;
        }
        let raw_escape = (win_keys | seg.keys) & KEY_ESCAPE != 0;
        if want_menu_toggle && menu_enabled && !console.open {
            if pause_menu.open {
                pause_menu.open = false;
                if env_on("FANG_MENU_LOG") {
                    eprintln!("worldvk: menu: resume (f2)");
                }
                muted = u64::MAX;
                win_buttons = 0;
            } else {
                pause_menu.open = true;
                window.set_capture(false);
                settings.sync_view(game.world.radius, game.world.rmax);
                settings.debug_hud = screen.debug;
                pause_menu.told = game.survival.as_ref().filter(|s| s.round.is_none()).map_or(String::new(), |s| format!("Day {}, {}", s.clock.day, s.clock.label()));
                pause_menu.sync_keys(win_keys | seg.keys, win_buttons | seg.buttons);
                if env_on("FANG_MENU_LOG") {
                    eprintln!("worldvk: menu: open {}", settings.summary());
                }
            }
        }
        if !pause_menu.open && menu_enabled && raw_escape && !swallow_esc && !window_esc {
            pause_menu.open = true;
            window.set_capture(false);
            settings.sync_view(game.world.radius, game.world.rmax);
            settings.debug_hud = screen.debug;
            pause_menu.told = game.survival.as_ref().filter(|s| s.round.is_none()).map_or(String::new(), |s| format!("Day {}, {}", s.clock.day, s.clock.label()));
            pause_menu.sync_keys(win_keys | seg.keys, win_buttons | seg.buttons);
            swallow_esc = true;
            if env_on("FANG_MENU_LOG") {
                eprintln!("worldvk: menu: open (esc) {}", settings.summary());
            }
        }
        // (over the open map a mouse that is free stays free: it points there)
        if window.can_capture() && !headless && !pause_menu.open && !console.open && game.squad.is_none() && (window.captured() || !screen.map.open) {
            if window.captured() {
                if win_keys & KEY_ESCAPE != 0 {
                    window.set_capture(false);
                    swallow_esc = true;
                }
            } else if win_buttons & BUTTON_LEFT != 0 && !prev_left {
                window.set_capture(true);
                swallow_left = window.captured();
            }
            prev_left = win_buttons & BUTTON_LEFT != 0;
            if swallow_left {
                if prev_left {
                    win_buttons &= !BUTTON_LEFT;
                } else {
                    swallow_left = false;
                }
            }
        } else if !pause_menu.open {
            prev_left = win_buttons & BUTTON_LEFT != 0;
        }
        if swallow_esc {
            if raw_escape {
                win_keys &= !KEY_ESCAPE;
            } else {
                swallow_esc = false;
            }
        }
        // after the capture above: a trigger does not capture the mouse
        if !console.open && !was_open {
            win_buttons |= pad.buttons;
        }
        let mut mask = win_keys | seg.keys;
        if window_esc || swallow_esc {
            mask &= !KEY_ESCAPE;
        }
        let mut quit = window.closed() || (!menu_enabled && mask & KEY_ESCAPE != 0);
        // the frame follows the window (a no-op for a fixed size): done here so that everything below sees this frame's size
        if let Err(e) = gpu.sync_window() {
            fail("sync_window", e);
        }
        let now_ms = last_ms.max(1.0).min(100.0);
        let mut mean_ms = 0.0;
        for i in 0..STEP_MEAN {
            mean_ms += step_ms[i];
        }
        mean_ms /= STEP_MEAN as f64;
        if now_ms > mean_ms * 1.5 || now_ms < mean_ms * 0.5 {
            for i in 0..STEP_MEAN {
                step_ms[i] = now_ms;
            }
            mean_ms = now_ms;
        } else {
            mean_ms += (now_ms - step_ms[step_at]) / (STEP_MEAN as f64);
            step_ms[step_at] = now_ms;
            step_at = (step_at + 1) % STEP_MEAN;
        }
        let dt = (mean_ms / 1000.0) as f32;
        if pause_menu.open {
            let (wx, wy) = window.cursor();
            let (fx, fy) = gpu.window_to_frame(wx, wy);
            let act = pause_menu.update("", mask, win_buttons | seg.buttons, fx, fy, dt, gpu.width(), gpu.height(), settings, save_path.as_deref());
            match act {
                menu::MenuAction::Resume => {
                    pause_menu.open = false;
                    muted = u64::MAX;
                    swallow_left = (win_buttons | seg.buttons) & BUTTON_LEFT != 0;
                    swallow_esc = raw_escape;
                }
                menu::MenuAction::ReturnToLauncher => {
                    outcome = SessionOutcome::ReturnToLauncher;
                    quit = true;
                }
                menu::MenuAction::Quit => {
                    outcome = SessionOutcome::Quit;
                    quit = true;
                }
                menu::MenuAction::SettingsChanged => {
                    apply_live_settings(settings, window, &mut gpu, &mut game, &mut screen, &mut sound);
                    if let Some(r) = record.as_mut() {
                        r.settings(&settings.line());
                    }
                    if let Err(e) = gpu.sync_window() {
                        fail("sync_window", e);
                    }
                }
                _ => {}
            }
        }
        // a tape has the pauses and the changed settings, not the menu
        if let Some(line) = &step.settings {
            settings.read(line);
            apply_game_settings(settings, &mut gpu, &mut game, &mut screen);
        }
        if play.is_none() {
            step.paused = pause_menu.open && game.led.is_none(); // a shared world does not wait
        }
        let paused = step.paused;
        let still = paused || (pause_menu.open && play.is_none());
        let out_of_time = match max_seconds {
            Some(sec) => run_start.elapsed().as_secs_f64() >= still_seconds + sec,
            None => false,
        };
        let taped_out = play.as_ref().map_or(false, |p| p.last(frame));
        let final_frame = quit || out_of_time || taped_out || match max_frames {
            Some(n) => frame + 1 >= n,
            None => false,
        };
        // the last frames of a run whose length is known, one in STEP, for a clip
        let in_clip = match (&play, max_frames) {
            (Some(p), _) if capture_last.len() == 2 => p.in_last(frame, max_frames, capture_last[0], capture_last[1]),
            _ => false,
        };
        let capturing = (final_frame || in_clip) && capture_path.is_some();
        if quit && !capturing {
            break;
        }
        if let Some(0) = max_frames {
            break;
        }
        let poll_us = micros(t);

        let (mut wdx, mut wdy, mut wwheel) = window.take_mouse();
        let before = pointer;
        pointer = window.cursor();
        if screen.map.open && !window.captured() && !headless && play.is_none() {
            wdx = 0;
            wdy = 0;
            if pointer != before || window.buttons() != 0 || !map_shown {
                let (fx, fy) = gpu.window_to_frame(pointer.0, pointer.1);
                (wdx, wdy) = screen.map.toward(fx, fy, &game);
                screen.map.system = true;
            }
        } else {
            screen.map.system = false;
        }
        // (Squad is played with the free pointer: its own goes where that is)
        if let (Some(q), true) = (game.squad.as_mut(), !headless && play.is_none() && !screen.map.open) {
            if window.captured() {
                window.set_capture(false);
            }
            let (a, b) = (gpu.window_to_frame(before.0, before.1), gpu.window_to_frame(pointer.0, pointer.1));
            q.view.system = true;
            (wdx, wdy) = if window.buttons() & BUTTON_MIDDLE != 0 { (b.0 - a.0, b.1 - a.1) } else { q.view.toward(b.0, b.1) };
        }
        if pad.dx != 0 || pad.dy != 0 {
            screen.map.system = false;
        }
        map_shown = screen.map.open;
        wdx += pad.dx;
        wdy += pad.dy;
        wwheel += pad.wheel;
        if console.open || pause_menu.open {
            wdx = 0;
            wdy = 0;
            wwheel = 0;
        }
        let mut frame_keys = mask & !KEY_ESCAPE;
        if still || naming {
            frame_keys = 0;
        }
        let mut input = Input {
            keys: frame_keys,
            dt: if paused { 0.0 } else { dt },
            buttons: if still { 0 } else { win_buttons | seg.buttons },
            dx: if still { 0 } else { (wdx + seg.dx).max(-32768).min(32767) },
            dy: if still { 0 } else { (wdy + seg.dy).max(-32768).min(32767) },
            wheel: if still { 0 } else { (wwheel + seg.wheel).max(-128).min(127) },
        };
        if play.is_some() {
            input = step.input;
        } else {
            step.input = input;
            step.width = gpu.width();
            step.height = gpu.height();
            step.fill = !script_started;
            step.hold_right = !window.can_capture();
            if let Some(r) = record.as_mut() {
                r.begin(&step);
            }
        }
        seen_keys |= input.keys;
        seen_buttons |= input.buttons;
        sum_dx += input.dx as i64;
        sum_dy += input.dy as i64;
        sum_wheel += input.wheel as i64;
        let t = Instant::now();
        let mut input = input;
        let mut seen = input;
        if !paused {
            game.pointer.console = console.open || screen.map.open;
            game.pointer.hold_right = step.hold_right;
            if game.led.is_none() {
                input = worldlib::pointer::keys(&mut game, &input); // edit mode takes its clicks and keys
            }
            seen = screen.map.for_game(&input);
            if let Some(o) = scene.online.as_mut() {
                o.hear(&mut game, &mut settings.online, save_path.as_deref(), input.dt);
                seen = o.input(&mut game, &seen, step.width, step.height);
            }
            game.squad_frame(step.width, step.height);
            game.update(&seen);
            if let Some(o) = scene.online.as_mut() {
                o.say(&mut game, input.dt);
            }
            if game.led.is_none() {
                console.frame(frame + 1, &mut game, &mut scene.day, gpu.look_on());
            }
            if console.map_toggle {
                console.map_toggle = false;
                screen.map.toggle();
            }
            screen.set_size(step.width, step.height);
            screen.map.can_draw = gpu.look_on();
            screen.update(&input, &mut game);
            if play.is_none() {
                map::save_markers(&mut game, save_path.as_deref());
            }
            scene.day.update(&input, gpu.look_on());
            screen.dash.lamps = scene.day.lamps_on();
            scene.weather_step(&mut gpu, &game, input.dt);
        }
        let game_us = micros(t);
        if let Some(o) = scene.online.as_mut() {
            let list = o.heard(&mut game); // another's bell, fall or crash
            sound.told(&game, &list);
        }
        sound.frame(&game, if paused { dt } else { input.dt });
        // the chunks beyond the 3 x 3: for about stream_ms a frame, the nearest missing one (or the nearest of the wrong variant) first, and at least
        // one; the airfields the view can touch are placed here too, one step of a placement a frame (worldgen::airfield)
        let t = Instant::now();
        let mut built_now: u64 = 0;
        let mut air_us: u64 = 0;
        let mut build_us: u64 = 0;
        scene.air_placed = false;
        if game.world.airfield {
            let ta = Instant::now();
            scene.air_placed = game.world.prefetch_airfields(game.ccx, game.ccy);
            air_us = micros(ta);
        }
        let budget_us = (if script_started { stream_ms } else { 20.0 }) * 1000.0;
        let mut near_missing = false;
        if play.is_none() && air_us >= 1000 && (t.elapsed().as_micros() as f64) >= budget_us {
            for dy in -1..2 {
                for dx in -1..2 {
                    if !game.world.has(game.ccx + dx, game.ccy + dy) {
                        near_missing = true;
                        break;
                    }
                }
                if near_missing {
                    break;
                }
            }
        }
        loop {
            if play.is_some() && built_now >= step.built {
                break;
            }
            if play.is_none() && (t.elapsed().as_micros() as f64) >= budget_us && (built_now > 0 || (air_us >= 1000 && !near_missing)) {
                break;
            }
            let tb = Instant::now();
            if !game.world.build_next(game.ccx, game.ccy) {
                break;
            }
            build_us = build_us.max(micros(tb));
            built_now += 1;
            if play.is_none() && (t.elapsed().as_micros() as f64) >= budget_us {
                break;
            }
        }
        let stream_us = micros(t);
        let (front, plain) = game.world.frontier(game.ccx, game.ccy);
        let lag = ((game.world.radius + 1) as f64 - front).max(0.0);
        let t = Instant::now();
        game.update_horde(&seen);
        base.step(&mut game, input.dt);
        follow_clock(&mut scene.day, &game, gpu.look_on());
        pointerdraw::aim(&mut game, &console);
        let sim_us = micros(t);
        if let Some(p) = play.as_mut() {
            if p.unseen(frame, max_frames) {
                p.frame(built_now, &game);
                frame += 1;
                continue;
            }
        }
        let tiles_before = scene.tiles_built();
        let swaps_before = scene.swaps();
        let work_before = gpu.work;

        let t = Instant::now();
        scene.upload(&mut gpu, &mut game);
        let upload_us = micros(t);

        let t = Instant::now();
        scene.tree_fill = step.fill || play.as_ref().map_or(false, |p| p.fast);
        scene.dt = input.dt;
        scene.record(&mut gpu, &mut game);
        let record_us = sub0(micros(t), gpu.stats.wait_us);

        let t = Instant::now();
        let menu = if pause_menu.open { Some((&pause_menu, &*settings)) } else { None };
        draw_hud(&mut gpu, &game, &scene, &mut screen, &console, &mut rates, menu);
        if let Some(r) = &reports {
            r.draw_note(&mut gpu);
        }
        let hud_us = micros(t);

        if capturing && (capture_fb.width != gpu.width() || capture_fb.height != gpu.height()) {
            capture_fb = Framebuffer::new(gpu.width(), gpu.height());
        }
        let res = if capturing { gpu.end_frame_present(Some(&mut capture_fb)) } else { gpu.end_frame_present(None) };
        if let Err(e) = res {
            fail("end_frame_present", e);
        }

        // the real time of this iteration (the next one's dt, the HUD line, the summary)
        if cap_ms > 0.0 {
            while (last.elapsed().as_micros() as f64) < cap_ms * 1000.0 {}
        }
        let now = Instant::now();
        let ms = (now.duration_since(last).as_micros() as f64) / 1000.0;
        last = now;
        last_ms = ms;
        let work = gpu.work;
        let cost = frames::Frame {
            frame: frame,
            at_s: if script_started { script_t0.elapsed().as_secs_f64() } else { -1.0 },
            ms: ms,
            poll: poll_us,
            game: game_us,
            sim: sim_us,
            stream: stream_us,
            air: air_us,
            longest_build: build_us,
            upload: upload_us,
            record: record_us,
            wait: gpu.stats.wait_us,
            acquire: gpu.stats.acquire_us,
            submit: gpu.stats.submit_us,
            present: gpu.stats.present_us,
            hud: hud_us,
            built: built_now,
            split: scene.split,
            tiles: scene.tiles_built() - tiles_before,
            blocks: work.blocks - work_before.blocks,
            block_us: work.block_us - work_before.block_us,
            flush_us: work.flush_us - work_before.flush_us,
            bytes: work.bytes - work_before.bytes,
            swaps: scene.swaps() - swaps_before,
        };
        log.add(&cost);
        if let Some(r) = reports.as_mut() {
            r.frame(&cost);
        }
        if let Some(p) = perf.as_mut() {
            p.frame(&cost, &gpu, &game, scene.day.hour());
        }
        hud_count += 1;
        hud_sum_ms += ms;
        if ms > hud_peak_ms {
            hud_peak_ms = ms;
        }
        if hud_sum_ms >= 250.0 {
            rates.fps = ((hud_count as f64) * 1000.0 / hud_sum_ms + 0.5) as u64;
            rates.avg_ms = hud_sum_ms / (hud_count as f64);
            rates.worst_ms = hud_peak_ms;
            hud_count = 0;
            hud_sum_ms = 0.0;
            hud_peak_ms = 0.0;
        }
        if frame >= warmup + script_frame0 && script_started {
            stats.frames += 1;
            stats.sum_ms += ms;
            if ms > stats.worst_ms {
                stats.worst_ms = ms;
            }
            stats.poll += poll_us;
            stats.game += game_us;
            stats.upload += upload_us;
            stats.stream_us += stream_us;
            if build_us > stats.build_max_us {
                stats.build_max_us = build_us;
            }
            if air_us > stats.air_max_us {
                stats.air_max_us = air_us;
            }
            stats.built += built_now;
            if lag == 0.0 {
                view_filled = true;
            }
            if view_filled {
                stats.filled_frames += 1;
                stats.lag_sum += lag;
                if lag > stats.lag_max {
                    stats.lag_max = lag;
                }
                if lag > 0.0 {
                    stats.lag_frames += 1;
                }
            }
            stats.view_tris += scene.tris_in_view;
            stats.view_chunks += scene.in_view as u64;
            stats.plain_sum += plain as u64;
            if plain > stats.plain_max {
                stats.plain_max = plain;
            }
            stats.record += record_us;
            stats.sim += sim_us;
            stats.prepare += scene.t_prepare;
            stats.pose += scene.t_pose;
            stats.fill += scene.t_fill;
            stats.hud += hud_us;
            stats.wait += gpu.stats.wait_us;
            stats.submit += gpu.stats.submit_us;
            stats.acquire += gpu.stats.acquire_us;
            stats.present += gpu.stats.present_us;
            stats.triangles += gpu.stats.triangles as u64;
        }
        if capturing {
            if let Some(path) = capture_path.as_ref() {
                let file = if in_clip { format!("{}.{:06}.ppm", path, frame + 1) } else { path.clone() };
                if let Err(e) = write_ppm(&file, &capture_fb) {
                    fail("capture", e);
                }
            }
        }
        if let Some(r) = record.as_mut() {
            r.end(built_now, &game);
        }
        if let Some(p) = play.as_mut() {
            p.frame(built_now, &game);
        }
        frame += 1;
        if final_frame {
            break;
        }
        return None;
    }
    if let Some(mut r) = record.take() {
        r.close(&game);
    }
    if let Some(r) = &reports {
        r.close();
    }
    let same = match &play {
        Some(p) => p.close(&game),
        None => true,
    };
    base.write(&game);
    // the cursor is free during the report and the GPU teardown
    window.set_capture(false);
    sound.close();
    log.print_slow();

    let pool = gpu.pool_stats();
    let n = stats.frames.max(1);
    let mean = stats.sum_ms / (n as f64);
    eprintln!(
        "worldvk: summary: {} | present {} | {} frames ({} measured) | frame time mean {:.2} ms ({:.1} fps) worst {:.2} ms | per frame us: poll {} game {} upload {} record {} hud {} fence-wait {} acquire {} submit {} present {} | horde us: sim {} prepare {} pose {} fill {} (prepare, pose and fill are part of record) | far view: stream {} us, {} chunks built ({:.1}/s), longest chunk build {} us, longest airfield step {} us, unbuilt frontier lag (after the view was first full) mean {:.2} max {:.2} chunks ({} of {} frames behind), chunks inside the detail radius still in the far variant mean {} max {}, in view {} chunks {} triangles, pool {} blocks {} MB reserved {} MB used (view {}, max {}, detail {}) | {} triangles drawn | swapchain rebuilt {} times, now {}x{} | frame {}x{} (made again {} times, {}) | input: keys seen {:#x} buttons seen {} mouse travel dx {} dy {} wheel {}",
        gpu.device_name(),
        gpu.present_mode_name(),
        frame,
        stats.frames,
        mean,
        1000.0 / mean.max(0.000001),
        stats.worst_ms,
        stats.poll / n,
        stats.game / n,
        stats.upload / n,
        stats.record / n,
        stats.hud / n,
        stats.wait / n,
        stats.acquire / n,
        stats.submit / n,
        stats.present / n,
        stats.sim / n,
        stats.prepare / n,
        stats.pose / n,
        stats.fill / n,
        stats.stream_us / n,
        stats.built,
        (stats.built as f64) * 1000.0 / stats.sum_ms.max(0.001),
        stats.build_max_us,
        stats.air_max_us,
        stats.lag_sum / (stats.filled_frames.max(1) as f64),
        stats.lag_max,
        stats.lag_frames,
        stats.filled_frames,
        stats.plain_sum / n,
        stats.plain_max,
        stats.view_chunks / n,
        stats.view_tris / n,
        pool.0,
        pool.1 >> 20,
        pool.2 >> 20,
        game.world.radius,
        game.world.rmax,
        game.world.detail,
        stats.triangles / n,
        gpu.swapchain_recreations(),
        gpu.swapchain_size().0,
        gpu.swapchain_size().1,
        gpu.width(),
        gpu.height(),
        gpu.frame_resizes(),
        if explicit_size { "fixed size, scaled to the window" } else { "the size of the window" },
        seen_keys,
        seen_buttons,
        sum_dx,
        sum_dy,
        sum_wheel
    );
    if let Some(fv) = scene.far.as_ref() {
        fv.report();
    }
    if let Some(tf) = scene.trees.as_ref() {
        tf.report();
    }
    if let Some(hf) = scene.houses.as_ref() {
        hf.report();
        scene.house_meshes.report();
    }
    if let Some(rf) = scene.roads.as_ref() {
        rf.report();
    }
    log.print_histogram();
    if let Some(b) = scene.birds.as_ref() {
        b.report();
    }
    // the GPU resources go when this step is dropped (Shell)
    Some(if same { outcome } else { SessionOutcome::Different })
    })
}
