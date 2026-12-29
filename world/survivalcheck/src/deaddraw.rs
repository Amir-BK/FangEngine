// The drawing of the dressed dead (worldlib's onslaught.rs and posecache.rs): a zombie is one figure however it is drawn, and every one in
// view is drawn from a pose region that holds something, also when there are far fewer regions than poses in use. No GPU: what the
// renderer would write into a region is noted in its place.

use fang::anim::Skeleton;
use fang::math::{Mat4, Vec3};
use fang::camera::Camera;
use fang::render::CullView;
use worldlib::onslaught::{Figure, Onslaught, BRUTE, DOLLS, LODS, RUNNER, SLOTS, WALKER};
use worldlib::people;
use worldlib::posecache::{PoseCache, FAR_REGIONS, NEAR_REGIONS};
use worldlib::ragdoll::Doll;
use worldlib::rigdata;
use worldlib::zombie_pose::{self, Slot};

use crate::harness::Check;

const EMPTY: usize = 0xFFFFFFFF;

// Zombie `id` in front of the camera, `near` of the far mesh's distance or beyond it, in pose `pose`.
fn zombie(id: u32, near: bool, pose: usize) -> Figure {
    let kind = if id % 10 == 8 { BRUTE } else if id % 10 == 9 { RUNNER } else { WALKER };
    let dress = if kind != WALKER { people::DRESS_ANY } else if id % 13 == 1 { people::DRESS_POLICE } else if id % 13 == 2 { people::DRESS_SOLDIER } else { people::DRESS_ANY };
    let across = (id % 7) as f64 * 20.0 - 60.0;
    Figure { x: across, y: if near { -250.0 } else { -1500.0 }, z: 0.0, yaw: 0.0, lean: 0.0, kind: kind as u8, variant: 0, pose: pose as u16, id: id, own: 0, doll: 0, dress: dress, taken: 0 }
}

fn figure_of(f: &Figure) -> usize {
    people::dead_figure(f.id, f.kind as usize == BRUTE, f.kind as usize == RUNNER, f.dress)
}

fn view() -> CullView {
    let mut camera = Camera::new();
    camera.position = Vec3::new(0.0, 1.0, 0.0);
    CullView::new(&camera, 1.7)
}

// One zombie by itself near, far, with bones of its own and as a body: the mesh and the look bytes are the same figure's every time.
fn one_figure(c: &mut Check, on: &mut Onslaught) {
    let skel = Skeleton::new(&rigdata::PARENTS, &rigdata::REST_POS, &rigdata::REST_ROT);
    let bones = vec![Mat4::IDENTITY; rigdata::BONES];
    let cull = view();
    let mut wrong = 0;
    let mut seen = vec![false; people::DEAD_FIGURES];
    for id in 0..120u32 {
        let figure = figure_of(&zombie(id, true, 0));
        seen[figure] = true;
        let (bytes, _wide, _tall) = people::zombie_look(id, id % 10 == 8, id % 10 == 9);
        let look = people::dead_look(bytes, figure);
        for way in 0..5 {
            let near = way != 1 && way != 4;
            let mut f = zombie(id, near, 3);
            let mut dolls: Vec<Doll> = Vec::new();
            if way == 2 {
                let mut slot = Slot::new(&skel);
                slot.id = id;
                slot.used = true;
                slot.bones = bones.clone();
                on.set_own(&[slot]);
                f.own = 1;
            }
            if way >= 3 {
                f.doll = 1;
                dolls.push(Doll::new(id, 0, f.x, f.y, f.z, &bones, 1.0));
            }
            on.prepare_figures(&[f], &dolls, &[], 0.0, 0.0, &cull, 100.0);
            let lod = if near { 0 } else { 1 };
            if on.instances.len() != 1 || on.bucket_mesh(on.instances[0].bucket as usize) != figure * LODS + lod || on.instances[0].look != look {
                wrong += 1;
            }
        }
    }
    // and the picture's switch: a near one with the far mesh
    on.force_far = true;
    on.prepare_figures(&[zombie(0, true, 3)], &[], &[], 0.0, 0.0, &cull, 100.0);
    on.force_far = false;
    if on.instances.len() != 1 || on.bucket_lod(on.instances[0].bucket as usize) != 1 {
        wrong += 1;
    }
    let all = seen.iter().filter(|s| **s).count();
    c.line(wrong == 0 && all == people::DEAD_FIGURES, &format!("the dressed dead: one figure near, far, with its own bones and as a body ({} of {} figures tried, {} wrong)", all, people::DEAD_FIGURES, wrong));
}

// What became of the planned frames of one size of cache.
struct Tally {
    undrawn: usize,   // buckets with instances that had no region, or an empty one
    twice: usize,     // regions written twice in one frame, or drawn twice for one bucket
    stand_ins: usize, // buckets drawn from another's region,
    others: usize,    // of those, another figure's
    wide: usize,      // and those in a pose more than 3 steps off,
    skins: usize,     // meshes written, all frames,
    late: usize,      // of those in the last 5 frames,
    most: usize,      // and the most in one frame, without the bodies'
}

fn crowd_of(t: usize, many: u32) -> Vec<Figure> {
    let mut out = Vec::new();
    for id in 0..many {
        let near = id % 3 == 0;
        let pose = (zombie_pose::SHARED_SHAMBLE + (id as usize * 7 + t) % 60) % zombie_pose::SHARED_DEATH;
        out.push(zombie(id, near, pose));
    }
    out
}

// `frames` frames of a crowd of `many` through a cache of `near` and `far` regions, the poses moving on if `moving`, with a few bodies.
fn run(on: &mut Onslaught, near: usize, far: usize, many: u32, frames: usize, moving: bool) -> Tally {
    let bones = vec![Mat4::IDENTITY; rigdata::BONES];
    let cull = view();
    let mut cache = PoseCache::new(on.buckets(), near, far);
    let mut holds = vec![EMPTY; SLOTS + near + far];
    let mut t = Tally { undrawn: 0, twice: 0, stand_ins: 0, others: 0, wide: 0, skins: 0, late: 0, most: 0 };
    for frame in 0..frames {
        let mut figures = crowd_of(if moving { frame } else { 0 }, many);
        let mut dolls: Vec<Doll> = Vec::new();
        for k in 0..DOLLS.min(12) {
            let mut f = zombie(1000 + k as u32, k % 2 == 0, 1);
            f.doll = (k + 1) as u8;
            dolls.push(Doll::new(f.id, k, f.x, f.y, f.z, &bones, 1.0));
            figures.push(f);
        }
        on.prepare_figures(&figures, &dolls, &[], 0.0, 0.0, &cull, 100.0);
        cache.plan(on);
        let mut written = vec![false; holds.len()];
        for k in 0..cache.skins.len() {
            let (r, b) = cache.skins[k];
            if written[r] {
                t.twice += 1;
            }
            written[r] = true;
            holds[r] = b;
        }
        t.skins += cache.skins.len();
        t.most = t.most.max(cache.skins.iter().filter(|s| s.0 >= SLOTS).count());
        if frame + 5 >= frames {
            t.late += cache.skins.len();
        }
        let mut drawn = vec![0; on.buckets()];
        for k in 0..cache.draws.len() {
            let (b, r) = cache.draws[k];
            drawn[b] += 1;
            if holds[r] == EMPTY {
                t.undrawn += 1;
                continue;
            }
            if holds[r] != b {
                t.stand_ins += 1;
                if (on.bucket_pose(holds[r]) as i32 - on.bucket_pose(b) as i32).abs() > 3 {
                    t.wide += 1;
                }
                if on.bucket_mesh(holds[r]) / LODS != on.bucket_mesh(b) / LODS {
                    t.others += 1;
                }
            }
        }
        for b in 0..on.buckets() {
            let (a, e) = on.bucket_range(b);
            if a != e && drawn[b] == 0 {
                t.undrawn += 1;
            } else if drawn[b] > 1 {
                t.twice += 1;
            }
        }
    }
    t
}

fn cache(c: &mut Check, on: &mut Onslaught) {
    let fits = run(on, NEAR_REGIONS, FAR_REGIONS, 90, 20, false);
    c.line(fits.undrawn == 0 && fits.twice == 0 && fits.others == 0 && fits.skins > 0 && fits.late == 0, &format!("the dressed dead: a crowd that stands still has all its poses after a few frames and writes none again ({} written, {} drawn from another pose until then)", fits.skins, fits.stand_ins));
    let moving = run(on, NEAR_REGIONS, FAR_REGIONS, 600, 30, true);
    c.line(moving.undrawn == 0 && moving.twice == 0 && moving.others == 0 && moving.most <= 96, &format!("the dressed dead: 600 on the move are all drawn, each as its own figure ({} from another pose, {} of them more than 3 steps off, {} meshes written in 30 frames, at most {} in one)", moving.stand_ins, moving.wide, moving.skins, moving.most));
    // a region for every figure in each class, and no more
    let tight = run(on, people::DEAD_FIGURES, people::DEAD_FIGURES, 600, 8, true);
    c.line(tight.undrawn == 0 && tight.twice == 0 && tight.others == 0 && tight.stand_ins > 0, &format!("the dressed dead: with 12 regions near and 12 far all are drawn as their own figure ({} from another pose)", tight.stand_ins));
    let tiny = run(on, 2, 3, 600, 8, true);
    c.line(tiny.undrawn == 0 && tiny.twice == 0 && tiny.others > 0, &format!("the dressed dead: with 2 regions near and 3 far none vanishes ({} from another's region)", tiny.stand_ins));
}

pub fn run_all(c: &mut Check) {
    let mut on = Onslaught::new();
    on.set_rich(true);
    on.lod_dist = worldlib::onslaught::LOD_DIST;
    one_figure(c, &mut on);
    cache(c, &mut on);
    // and the plain look has the buckets it had
    on.set_rich(false);
    c.line(on.buckets() == worldlib::onslaught::CLAY_POSES * LODS + DOLLS, &format!("the dressed dead: without the richer look there are the buckets there were ({})", on.buckets()));
}
