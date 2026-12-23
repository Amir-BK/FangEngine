// fangsound - the sound device of a program's window: mono (or stereo: open_stereo) 16-bit samples at 44100 a second, asked for and handed over by the
// frame loop (no thread, no callback, no lock). Windows: winmm's waveOut (winmm.rs). In a browser (wasm32): the page's Web Audio
// (web.rs). Elsewhere there is no device yet (none.rs), which is not an error: the program runs silent, as it does on a machine with
// no sound card. All `unsafe` of sound is in here; only what opens a window links this one (rattlib-vk, and the world's sound.rs,
// which keeps the device in a thread of its own, or in a browser on the frame loop).
//
// Environment: FANG_SOUND=0 opens no device. FANG_SOUND_VOLUME=0..1 scales what is sent (0: the device runs and gets silence).
// FANG_SOUND_LOG=1 says at the end, on stderr, what was sent and how far ahead of the device it ran. A window that is not shown
// (a test run) is always sent silence.

#[cfg(windows)]
#[path = "winmm.rs"]
mod out;
#[cfg(target_arch = "wasm32")]
#[path = "web.rs"]
mod out;
#[cfg(not(any(windows, target_arch = "wasm32")))]
#[path = "none.rs"]
mod out;

const UNIT: i32 = 256; // the gain of volume 1

pub struct Device {
    out: out::Out,
    gain: i32,
    hidden: bool,
    log: bool,
    channels: usize,
    sent: u64,
    peak: i32, // of what was sent
    scaled: Vec<i16>,
}

fn variable(name: &str) -> Option<String> {
    match std::env::var(name) {
        Ok(v) => Some(v),
        Err(_) => None,
    }
}

// The gain, UNIT at most: FANG_SOUND_VOLUME, and nothing where the window is hidden. A value that is no number is silence.
fn gain_of(hidden: bool, volume: Option<String>) -> i32 {
    if hidden {
        return 0;
    }
    match volume {
        None => UNIT,
        Some(v) => match v.parse::<f32>() {
            Ok(x) if x >= 0.0 => (x.min(1.0) * (UNIT as f32) + 0.5) as i32,
            _ => {
                eprintln!("fangsound: FANG_SOUND_VOLUME={} is not a number from 0 to 1; the sound is off", v);
                0
            }
        },
    }
}

impl Device {
    // The default device, or None: FANG_SOUND=0, or there is none. `hidden`: the window is not shown.
    pub fn open(hidden: bool) -> Option<Device> {
        Device::start(hidden, 1, None)
    }

    // The same with two channels: a sample is then a pair, left and right in turn, wherever samples are counted.
    pub fn open_stereo(hidden: bool) -> Option<Device> {
        Device::start(hidden, 2, None)
    }

    // The same with two channels and an optional initial volume (0..1); None reads FANG_SOUND_VOLUME.
    pub fn open_stereo_with_volume(hidden: bool, volume: Option<f32>) -> Option<Device> {
        Device::start(hidden, 2, volume)
    }

    fn start(hidden: bool, channels: usize, volume: Option<f32>) -> Option<Device> {
        if let Some(v) = variable("FANG_SOUND") {
            if v == "0" {
                return None;
            }
        }
        let gain = match volume {
            Some(v) => {
                if hidden {
                    0
                } else {
                    (v.max(0.0).min(1.0) * (UNIT as f32) + 0.5) as i32
                }
            }
            None => gain_of(hidden, variable("FANG_SOUND_VOLUME")),
        };
        let log = match variable("FANG_SOUND_LOG") {
            Some(v) => v == "1",
            None => false,
        };
        match out::Out::open(channels) {
            Some(out) => Some(Device { out: out, gain: gain, hidden: hidden, log: log, channels: channels, sent: 0, peak: 0, scaled: Vec::new() }),
            None => {
                if log {
                    eprintln!("fangsound: no sound device");
                }
                None
            }
        }
    }

    // Updates the output volume (0..1) live. A hidden window always outputs silence.
    pub fn set_volume(&mut self, volume: f32) {
        if self.hidden {
            self.gain = 0;
        } else {
            let v = volume.max(0.0).min(1.0);
            self.gain = (v * (UNIT as f32) + 0.5) as i32;
        }
    }

    // How many samples the device takes now; None once it has failed (it was unplugged, say).
    pub fn wanted(&mut self) -> Option<usize> {
        self.out.wanted()
    }

    // As many samples as wanted asked for (of a stereo device: pairs, twice as many numbers).
    pub fn push(&mut self, samples: &[i16]) {
        self.scaled.clear();
        for i in 0..samples.len() {
            let v = ((samples[i] as i32) * self.gain / UNIT) as i16;
            self.peak = self.peak.max((v as i32).abs());
            self.scaled.push(v);
        }
        self.sent += (self.scaled.len() / self.channels) as u64;
        self.out.write(&self.scaled);
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        if self.log {
            eprintln!("fangsound: closing: samples={} peak={} {}", self.sent, self.peak, self.out.story());
        }
    }
}
