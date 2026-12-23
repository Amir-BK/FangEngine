// fang::anim - skeletal animation: a bone hierarchy with a rest pose, sampled looping clips, cross-fading between two clips
// and forward kinematics. Pair it with fang::skin (a rigidly skinned mesh) and Renderer::draw_skinned to draw the result.
//
// Conventions (glTF's): a bone's pose is a rotation and, for the root bone only, a translation, all local to its parent;
// quaternions are (x, y, z, w) unit quaternions; Mat4 is column-major with column vectors (see fang::math). A bone's
// translation in the clips is fixed at its rest value (only bone 0 may move), which is what character clips need.

use crate::math::{Mat4, Quat, Vec3};

fn smoothstep(t: f32) -> f32 {
    let u = t.max(0.0).min(1.0);
    u * u * (3.0 - 2.0 * u)
}

// A bone hierarchy. Parents come before their children (parents[i] < i, -1 for the root bone, which is bone 0).
pub struct Skeleton {
    pub parents: Vec<i32>,
    pub rest_pos: Vec<Vec3>, // local to the parent
    pub rest_rot: Vec<Quat>,
    pub bind_world: Vec<Mat4>, // model-space matrix of every bone in the rest pose
}

impl Skeleton {
    // From flat arrays: parents[bones], rest_pos[bones * 3] (x, y, z), rest_rot[bones * 4] (x, y, z, w).
    pub fn new(parents: &[i32], rest_pos: &[f32], rest_rot: &[f32]) -> Skeleton {
        let n = parents.len();
        let mut s = Skeleton { parents: Vec::new(), rest_pos: Vec::new(), rest_rot: Vec::new(), bind_world: Vec::new() };
        if rest_pos.len() < n * 3 || rest_rot.len() < n * 4 {
            return s;
        }
        for i in 0..n {
            let mut p = parents[i];
            if p >= (i as i32) {
                p = -1; // refuse a parent that comes later: treat the bone as a root
            }
            s.parents.push(p);
            s.rest_pos.push(Vec3::new(rest_pos[i * 3], rest_pos[i * 3 + 1], rest_pos[i * 3 + 2]));
            s.rest_rot.push(Quat::new(rest_rot[i * 4], rest_rot[i * 4 + 1], rest_rot[i * 4 + 2], rest_rot[i * 4 + 3]).normalized());
        }
        let rest = s.rest_pose();
        let mut w: Vec<Mat4> = Vec::new();
        s.world(&rest, &mut w);
        s.bind_world = w;
        s
    }

    pub fn len(&self) -> usize {
        self.parents.len()
    }

    pub fn rest_pose(&self) -> Pose {
        let n = self.parents.len();
        let mut p = Pose { rot: Vec::new(), root: Vec3::ZERO };
        for i in 0..n {
            p.rot.push(self.rest_rot[i]);
        }
        if n > 0 {
            p.root = self.rest_pos[0];
        }
        p
    }

    // Forward kinematics: the model-space matrix of every bone in `pose` (out is resized to the bone count).
    pub fn world(&self, pose: &Pose, out: &mut Vec<Mat4>) {
        let n = self.parents.len();
        out.clear();
        for i in 0..n {
            let mut t = self.rest_pos[i];
            if i == 0 {
                t = pose.root;
            }
            let q = if i < pose.rot.len() { pose.rot[i] } else { self.rest_rot[i] };
            let local = Mat4::trs(t, q, 1.0);
            let p = self.parents[i];
            if p < 0 {
                out.push(local);
            } else {
                let m = out[p as usize].mul(&local);
                out.push(m);
            }
        }
    }

    // The inverse of a bone's rest-pose matrix: takes a bind-pose point into the bone's own space.
    pub fn inverse_bind(&self, bone: usize) -> Mat4 {
        self.bind_world[bone].inverse_rigid()
    }
}

// One local pose: a rotation per bone and the translation of the root bone.
pub struct Pose {
    pub rot: Vec<Quat>,
    pub root: Vec3,
}

impl Pose {
    pub fn new(bones: usize) -> Pose {
        let mut rot = Vec::new();
        for _i in 0..bones {
            rot.push(Quat::IDENTITY);
        }
        Pose { rot: rot, root: Vec3::ZERO }
    }

    // out = a blended towards b by w (0 = a, 1 = b): nlerp per bone, lerp for the root.
    pub fn blend(a: &Pose, b: &Pose, w: f32, out: &mut Pose) {
        let n = a.rot.len().min(b.rot.len());
        while out.rot.len() < n {
            out.rot.push(Quat::IDENTITY);
        }
        for i in 0..n {
            out.rot[i] = a.rot[i].nlerp(b.rot[i], w);
        }
        out.root = a.root.lerp(b.root, w);
    }

    // Moves this pose towards `o`, each bone by its own share: `w` times `mask[bone]` (a bone the mask has not is left alone). The root's
    // translation goes by the root bone's. A clip for the arms and the trunk over legs that keep walking.
    pub fn layer(&mut self, o: &Pose, mask: &[f32], w: f32) {
        let n = self.rot.len().min(o.rot.len()).min(mask.len());
        for i in 0..n {
            let k = w * mask[i];
            if k > 0.0 {
                self.rot[i] = self.rot[i].nlerp(o.rot[i], k.min(1.0));
            }
        }
        if n > 0 && w * mask[0] > 0.0 {
            self.root = self.root.lerp(o.root, (w * mask[0]).min(1.0));
        }
    }

    pub fn copy_from(&mut self, o: &Pose) {
        while self.rot.len() < o.rot.len() {
            self.rot.push(Quat::IDENTITY);
        }
        for i in 0..o.rot.len() {
            self.rot[i] = o.rot[i];
        }
        self.root = o.root;
    }
}

// A looping clip: `frames` frames at `fps`, a rotation per bone per frame and the root bone's translation per frame.
// Frame `frames` is frame 0 again.
pub struct Clip {
    pub fps: f32,
    pub frames: usize,
    pub bones: usize,
    pub rot: Vec<Quat>,  // frames * bones
    pub root: Vec<Vec3>, // frames
}

impl Clip {
    // From flat arrays: rot[frames * bones * 4] (x, y, z, w per bone, bones of a frame together), root[frames * 3].
    pub fn from_flat(fps: f32, frames: usize, bones: usize, rot: &[f32], root: &[f32]) -> Clip {
        let mut c = Clip { fps: fps, frames: frames, bones: bones, rot: Vec::new(), root: Vec::new() };
        if rot.len() < frames * bones * 4 || root.len() < frames * 3 {
            c.frames = 0;
            return c;
        }
        for i in 0..(frames * bones) {
            c.rot.push(Quat::new(rot[i * 4], rot[i * 4 + 1], rot[i * 4 + 2], rot[i * 4 + 3]).normalized());
        }
        for f in 0..frames {
            c.root.push(Vec3::new(root[f * 3], root[f * 3 + 1], root[f * 3 + 2]));
        }
        c
    }

    pub fn duration(&self) -> f32 {
        if self.fps <= 0.0 {
            return 0.0;
        }
        (self.frames as f32) / self.fps
    }

    // The pose at a point of the loop: phase 0..1 (any value is wrapped). Neighbouring frames are nlerped.
    pub fn sample(&self, phase: f32, out: &mut Pose) {
        if self.frames == 0 {
            return;
        }
        let x = phase - phase.floor();
        let pos = x * (self.frames as f32);
        let mut f0 = pos.floor() as usize;
        if f0 >= self.frames {
            f0 = self.frames - 1;
        }
        let u = pos - (f0 as f32);
        let f1 = if f0 + 1 >= self.frames { 0 } else { f0 + 1 };
        while out.rot.len() < self.bones {
            out.rot.push(Quat::IDENTITY);
        }
        for b in 0..self.bones {
            out.rot[b] = self.rot[f0 * self.bones + b].nlerp(self.rot[f1 * self.bones + b], u);
        }
        out.root = self.root[f0].lerp(self.root[f1], u);
    }

    // The pose `t` seconds into a clip that is played through once: before its start its first frame, after its end its last.
    pub fn sample_once(&self, t: f32, out: &mut Pose) {
        if self.frames == 0 {
            return;
        }
        let last = self.frames - 1;
        let pos = (t * self.fps).max(0.0).min(last as f32);
        let f0 = (pos.floor() as usize).min(last);
        let f1 = (f0 + 1).min(last);
        let u = pos - (f0 as f32);
        while out.rot.len() < self.bones {
            out.rot.push(Quat::IDENTITY);
        }
        for b in 0..self.bones {
            out.rot[b] = self.rot[f0 * self.bones + b].nlerp(self.rot[f1 * self.bones + b], u);
        }
        out.root = self.root[f0].lerp(self.root[f1], u);
    }

    // Seconds from the first frame of a clip that is played through once to its last.
    pub fn length_once(&self) -> f32 {
        if self.fps <= 0.0 || self.frames < 2 {
            return 0.0;
        }
        ((self.frames - 1) as f32) / self.fps
    }
}

// Plays clips and cross-fades from one to the next. `pose` holds the result after `advance`.
pub struct Animator {
    pub pose: Pose,
    cur: usize,
    cur_phase: f32,
    prev: usize,
    prev_phase: f32,
    fade: f32,     // seconds into the fade
    fade_len: f32, // seconds the fade lasts (0 = no fade in progress)
    a: Pose,
    b: Pose,
}

impl Animator {
    pub fn new(skel: &Skeleton, clip: usize) -> Animator {
        let n = skel.len();
        Animator { pose: skel.rest_pose(), cur: clip, cur_phase: 0.0, prev: clip, prev_phase: 0.0, fade: 0.0, fade_len: 0.0, a: Pose::new(n), b: Pose::new(n) }
    }

    pub fn current(&self) -> usize {
        self.cur
    }
    pub fn previous(&self) -> usize {
        self.prev
    }
    // Phase (0..1) of the clip being faded to (or played).
    pub fn phase(&self) -> f32 {
        self.cur_phase
    }
    // Weight of the new clip in the pose (1 when no fade is running).
    pub fn weight(&self) -> f32 {
        if self.fade_len <= 0.0 {
            return 1.0;
        }
        smoothstep(self.fade / self.fade_len)
    }

    // Starts playing `clip` at `phase`, cross-fading from what is playing over `fade_seconds`. The old clip keeps running
    // until the fade is over. Asking for the clip that is already current does nothing.
    pub fn play(&mut self, clip: usize, phase: f32, fade_seconds: f32) {
        if clip == self.cur {
            return;
        }
        self.prev = self.cur;
        self.prev_phase = self.cur_phase;
        self.cur = clip;
        self.cur_phase = phase - phase.floor();
        if fade_seconds > 0.0 {
            self.fade = 0.0;
            self.fade_len = fade_seconds;
        } else {
            self.fade_len = 0.0;
        }
    }

    // Moves time on by dt seconds, the clip being faded to at `rate` times normal speed (the one being faded out at
    // `prev_rate`), and fills `pose`.
    pub fn advance(&mut self, clips: &[Clip], dt: f32, rate: f32, prev_rate: f32) {
        if self.cur >= clips.len() || self.prev >= clips.len() {
            return;
        }
        let dc = clips[self.cur].duration();
        if dc > 0.0 {
            self.cur_phase += dt * rate / dc;
            self.cur_phase -= self.cur_phase.floor();
        }
        if self.fade_len > 0.0 {
            let dp = clips[self.prev].duration();
            if dp > 0.0 {
                self.prev_phase += dt * prev_rate / dp;
                self.prev_phase -= self.prev_phase.floor();
            }
            self.fade += dt;
            if self.fade >= self.fade_len {
                self.fade_len = 0.0;
            }
        }
        clips[self.cur].sample(self.cur_phase, &mut self.a);
        if self.fade_len > 0.0 {
            clips[self.prev].sample(self.prev_phase, &mut self.b);
            let w = smoothstep(self.fade / self.fade_len);
            Pose::blend(&self.b, &self.a, w, &mut self.pose);
        } else {
            self.pose.copy_from(&self.a);
        }
    }
}
