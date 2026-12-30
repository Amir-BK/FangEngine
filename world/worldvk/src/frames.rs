// worldvk::frames - what the frames of a window run cost, kept in memory while it runs and written out when it is over: writing during the
// run would be measured itself (a line to a file on a Windows drive, from WSL, costs milliseconds: each piece of it is a write of its own).
//
// Kept: the frames slower than FANG_VK_SLOW_MS (their lines, as before), and of all frames from FANG_VK_HIST_AFTER seconds (default 5) after
// the script started, how many took over 4, 8, 16, 33 and 100 ms, in how many streaming
// or the game took over 3 ms, and the five worst, with where their time went.

const SLOW_KEPT: usize = 100_000; // the most slow frames listed; later ones are only counted
const WORST: usize = 5;
const EDGES_MS: [f64; 5] = [4.0, 8.0, 16.0, 33.0, 100.0];
const LONG_US: u64 = 3000; // a part of a frame (streaming, the game) longer than this is counted

// Where the time inside `record` went, microseconds.
#[derive(Clone, Copy)]
pub struct Split {
    pub far: u64,      // the far maps: made, baked a step, swapped in
    pub trees: u64,    // the stand-ins' tiles: the trees, the houses, the roads
    pub houses: u64,
    pub roads: u64,
    pub begin: u64,    // begin_frame, the wait for the last frame not counted
    pub chunks: u64,   // the far pass's and the chunks' draw calls
    pub standins: u64, // the stand-ins' draw calls
    pub dynamic: u64,  // the figure, the plane, the zombies: posed and drawn
}

pub const NO_SPLIT: Split = Split { far: 0, trees: 0, houses: 0, roads: 0, begin: 0, chunks: 0, standins: 0, dynamic: 0 };

#[derive(Clone, Copy)]
pub struct Frame {
    pub frame: u64,
    pub at_s: f64, // seconds since the script started, negative before
    pub ms: f64,
    pub poll: u64, // microseconds, all of these
    pub game: u64,
    pub sim: u64,
    pub stream: u64,
    pub air: u64,
    pub longest_build: u64,
    pub upload: u64,
    pub record: u64,
    pub wait: u64,
    pub acquire: u64,
    pub submit: u64,
    pub present: u64,
    pub hud: u64,
    pub built: u64, // chunks
    pub split: Split,
    // what else happened in the frame
    pub tiles: u64,  // stand-in tiles built
    pub blocks: u64, // blocks the mesh pool got from the driver, and how long that took
    pub block_us: u64,
    pub flush_us: u64, // staged uploads sent and waited for
    pub bytes: u64,    // bytes of meshes and tiles uploaded
    pub swaps: u64,    // far maps swapped in
}

const NO_FRAME: Frame = Frame { frame: 0, at_s: 0.0, ms: 0.0, poll: 0, game: 0, sim: 0, stream: 0, air: 0, longest_build: 0, upload: 0, record: 0, wait: 0, acquire: 0, submit: 0, present: 0, hud: 0, built: 0, split: NO_SPLIT, tiles: 0, blocks: 0, block_us: 0, flush_us: 0, bytes: 0, swaps: 0 };

pub struct FrameLog {
    slow_ms: f64, // 0: no list
    warmup: u64,  // the first frames are not listed
    after_s: f64,
    slow: Vec<Frame>,
    slow_omitted: u64,
    counted: u64,
    over: [u64; 5],
    long_stream: u64,
    long_game: u64,
    worst: [Frame; WORST], // the worst first
    all: Vec<f32>, // every counted frame, ms: how even they are
}

impl FrameLog {
    pub fn new(slow_ms: f64, warmup: u64, after_s: f64) -> FrameLog {
        let slow: Vec<Frame> = if slow_ms > 0.0 { Vec::with_capacity(4096) } else { Vec::new() };
        FrameLog { slow_ms: slow_ms, warmup: warmup, after_s: after_s, slow: slow, slow_omitted: 0, counted: 0, over: [0; 5], long_stream: 0, long_game: 0, worst: [NO_FRAME; WORST], all: Vec::with_capacity(1 << 17) }
    }

    pub fn add(&mut self, f: &Frame) {
        if self.slow_ms > 0.0 && f.ms >= self.slow_ms && f.frame >= self.warmup {
            if self.slow.len() < SLOW_KEPT {
                self.slow.push(*f);
            } else {
                self.slow_omitted += 1;
            }
        }
        if f.at_s < self.after_s {
            return;
        }
        self.counted += 1;
        if self.all.len() < self.all.capacity() {
            self.all.push(f.ms as f32);
        }
        if f.stream > LONG_US {
            self.long_stream += 1;
        }
        if f.game > LONG_US {
            self.long_game += 1;
        }
        for k in 0..EDGES_MS.len() {
            if f.ms > EDGES_MS[k] {
                self.over[k] += 1;
            }
        }
        for k in 0..WORST {
            if f.ms > self.worst[k].ms {
                let mut j = WORST - 1;
                while j > k {
                    self.worst[j] = self.worst[j - 1];
                    j -= 1;
                }
                self.worst[k] = *f;
                break;
            }
        }
    }

    // The slow frames' lines, in one write.
    pub fn print_slow(&self) {
        if self.slow.is_empty() {
            return;
        }
        let mut s = String::new();
        for i in 0..self.slow.len() {
            let f = self.slow[i];
            if i > 0 {
                s.push_str("\n");
            }
            s.push_str(&format!("worldvk: slow frame {}: {:.1} ms (game {} stream {} [airfield {} longest build {}] upload {} record {} wait {} acquire {} submit {} present {} hud {} us, {} chunks built)", f.frame, f.ms, f.game, f.stream, f.air, f.longest_build, f.upload, f.record, f.wait, f.acquire, f.submit, f.present, f.hud, f.built));
        }
        if self.slow_omitted > 0 {
            s.push_str(&format!("\nworldvk: {} more slow frames not listed", self.slow_omitted));
        }
        eprintln!("{}", s);
    }

    // How even the frames were: the usual one, the slowest in a hundred and in a thousand, and the step from one to the next. FANG_VK_TIMES=FILE: each of them, a line.
    fn even(&self) -> String {
        let n = self.all.len();
        if n < 100 {
            return String::new();
        }
        if let Ok(name) = std::env::var("FANG_VK_TIMES") {
            let lines: Vec<String> = self.all.iter().map(|ms| format!("{:.3}", ms)).collect();
            if let Err(e) = std::fs::write(&name, lines.join("\n")) {
                eprintln!("worldvk: {}: {}", name, e);
            }
        }
        let at = |list: &Vec<f32>, part: f64| list[((list.len() - 1) as f64 * part) as usize];
        let sorted = |mut list: Vec<f32>| {
            list.sort_by(|a, b| a.total_cmp(b));
            list
        };
        let ms = sorted(self.all.clone());
        let step = sorted((1..n).map(|i| (self.all[i] - self.all[i - 1]).abs()).collect());
        format!("\nworldvk: even: usual {:.2} ms, 1 in 100 over {:.2}, 1 in 1000 over {:.2}, worst {:.2}; from one frame to the next usually {:.2}, 1 in 100 over {:.2}; {} frames", at(&ms, 0.5), at(&ms, 0.99), at(&ms, 0.999), ms[n - 1], at(&step, 0.5), at(&step, 0.99), n)
    }

    // The histogram and the worst frames.
    pub fn print_histogram(&self) {
        let mut s = format!("worldvk: frames over 4/8/16/33/100 ms from {} s of the script: {}/{}/{}/{}/{} of {}", self.after_s, self.over[0], self.over[1], self.over[2], self.over[3], self.over[4], self.counted);
        s.push_str(&format!("; stream over 3 ms in {}, game over 3 ms in {}", self.long_stream, self.long_game));
        s.push_str(&self.even());
        for k in 0..WORST {
            let f = self.worst[k];
            if f.ms <= 0.0 {
                break;
            }
            let p = f.split;
            let known = f.poll + f.game + f.sim + f.stream + f.upload + f.record + f.wait + f.acquire + f.submit + f.present + f.hud;
            let whole = (f.ms * 1000.0) as u64;
            let rest = if whole > known { whole - known } else { 0 };
            s.push_str(&format!("\nworldvk: worst frame {}: frame {} at {:.2} s: {:.1} ms (us: poll {} game {} sim {} stream {} upload {} record {} [far {} trees {} houses {} roads {} begin {} chunks {} standins {} dynamic {}] wait {} acquire {} submit {} present {} hud {} other {}; {} chunks and {} tiles built, {} bytes uploaded, {} new pool blocks ({} us), flush {} us, {} far swaps)", k + 1, f.frame, f.at_s, f.ms, f.poll, f.game, f.sim, f.stream, f.upload, f.record, p.far, p.trees, p.houses, p.roads, p.begin, p.chunks, p.standins, p.dynamic, f.wait, f.acquire, f.submit, f.present, f.hud, rest, f.built, f.tiles, f.bytes, f.blocks, f.block_us, f.flush_us, f.swaps));
        }
        eprintln!("{}", s);
    }
}
