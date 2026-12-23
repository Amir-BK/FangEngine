// The sound of a page in a browser (wasm32): two imports of the page (web/sound.mjs), which plays what it is handed through an
// AudioWorklet at 44100 samples a second. The frame loop asks how much is wanted to have TARGET samples queued, mixes that and hands
// it over, as with winmm.rs; a browser lets the sound start only after a click or a key, and until then the page lets what it is
// handed go by at the pace it would have played, so that nothing old is heard later.

const TARGET: usize = 3528; // samples kept queued: 80 ms, which a frame may be late by without a gap

#[link(wasm_import_module = "fang")]
unsafe extern "C" {
    #[link_name = "sound"]
    fn fang_sound(samples: *const i16, frames: u32, channels: u32);
    #[link_name = "sound_queued"]
    fn fang_sound_queued() -> u32;
}

pub struct Out {
    channels: usize, // a sample is so many numbers
    written: u64,    // samples given to the page
    dry: u64,        // times the queue was empty when it was looked at
}

impl Out {
    pub fn open(channels: usize) -> Option<Out> {
        Some(Out { channels: channels, written: 0, dry: 0 })
    }

    pub fn wanted(&mut self) -> Option<usize> {
        // SAFETY: an import of the page that returns a number
        let queued = unsafe { fang_sound_queued() } as usize;
        if queued == 0 && self.written > 0 {
            self.dry += 1;
        }
        Some(TARGET.saturating_sub(queued))
    }

    pub fn write(&mut self, samples: &[i16]) {
        let frames = samples.len() / self.channels;
        if frames == 0 {
            return;
        }
        self.written += frames as u64;
        // SAFETY: the page reads `frames * channels` numbers from this address, during the call
        unsafe { fang_sound(samples.as_ptr(), frames as u32, self.channels as u32) };
    }

    pub fn story(&self) -> String {
        format!("written={} ran_dry={}", self.written, self.dry)
    }
}
