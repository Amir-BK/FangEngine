// The default output through winmm's waveOut: hand-written declarations (mmeapi.h) and a ring of short buffers. The frame loop
// asks how much is wanted to have TARGET samples ahead of the device's play position, mixes that and hands it over; a buffer
// the driver has played is marked done in its header, which is read on the next frame. A frame that is late by less than what is
// ahead is not heard; a later one leaves a gap, and the sound goes on.

const BUFFER: usize = 441; // samples: 10 ms
const BUFFERS: usize = 16;
const TARGET: usize = 6 * BUFFER; // kept ahead of the play position: a new sound is that much late, 60 ms
const MOST_QUEUED: usize = 9; // whatever the position says, no more than this many buffers wait

const WAVE_MAPPER: u32 = u32::MAX; // the default device
const WAVE_FORMAT_PCM: u16 = 1;
const CALLBACK_NULL: u32 = 0;
const WHDR_DONE: u32 = 1;
const TIME_SAMPLES: u32 = 2;

type HWAVEOUT = usize;

// WAVEFORMATEX (packed in the header; the fields fall on the same places)
#[repr(C)]
struct WaveFormat {
    format_tag: u16,
    channels: u16,
    samples_a_second: u32,
    bytes_a_second: u32,
    block_align: u16,
    bits: u16,
    extra: u16,
}

// WAVEHDR
#[repr(C)]
struct WaveHeader {
    data: *mut i16,
    length: u32, // bytes
    recorded: u32,
    user: usize,
    flags: u32, // the driver writes this while the buffer is queued
    loops: u32,
    next: usize,
    reserved: usize,
}

// MMTIME, read as samples
#[repr(C)]
struct Time {
    kind: u32,
    value: u32,
    rest: u32,
}

#[link(name = "winmm")]
unsafe extern "system" {
    fn waveOutOpen(out: *mut HWAVEOUT, device: u32, format: *const WaveFormat, callback: usize, instance: usize, flags: u32) -> u32;
    fn waveOutPrepareHeader(out: HWAVEOUT, header: *mut WaveHeader, size: u32) -> u32;
    fn waveOutUnprepareHeader(out: HWAVEOUT, header: *mut WaveHeader, size: u32) -> u32;
    fn waveOutWrite(out: HWAVEOUT, header: *mut WaveHeader, size: u32) -> u32;
    fn waveOutGetPosition(out: HWAVEOUT, time: *mut Time, size: u32) -> u32;
    fn waveOutReset(out: HWAVEOUT) -> u32;
    fn waveOutClose(out: HWAVEOUT) -> u32;
}

fn header_size() -> u32 {
    std::mem::size_of::<WaveHeader>() as u32
}

pub struct Out {
    device: HWAVEOUT,
    channels: usize, // a sample is so many numbers
    // the driver holds pointers into these two: neither is ever resized
    headers: Vec<WaveHeader>,
    data: Vec<i16>, // BUFFERS pieces of BUFFER samples
    busy: [bool; BUFFERS],
    waiting: Vec<i16>, // handed over and not yet in a buffer
    failed: bool,
    written: u64, // samples given to the driver
    dry: u64,     // times the queue was empty when it was looked at
    ahead: u64,   // the most samples ever between what was written and what was played
    least: u64,   // and the fewest at the start of a frame, after the first ones: 0 is a gap
    frames: u64,
}

impl Out {
    pub fn open(channels: usize) -> Option<Out> {
        let format = WaveFormat { format_tag: WAVE_FORMAT_PCM, channels: channels as u16, samples_a_second: 44100, bytes_a_second: 88200 * channels as u32, block_align: 2 * channels as u16, bits: 16, extra: 0 };
        let mut device: HWAVEOUT = 0;
        // SAFETY: a valid out pointer and format; no callback
        if unsafe { waveOutOpen(&mut device, WAVE_MAPPER, &format, 0, 0, CALLBACK_NULL) } != 0 {
            return None;
        }
        let mut o = Out { device: device, channels: channels, headers: Vec::new(), data: vec![0i16; BUFFER * BUFFERS * channels], busy: [false; BUFFERS], waiting: Vec::new(), failed: false, written: 0, dry: 0, ahead: 0, least: TARGET as u64, frames: 0 };
        let base = o.data.as_mut_ptr();
        for i in 0..BUFFERS {
            // SAFETY: piece i lies inside `data`
            let data = unsafe { base.add(i * BUFFER * channels) };
            o.headers.push(WaveHeader { data: data, length: (BUFFER * channels * 2) as u32, recorded: 0, user: 0, flags: 0, loops: 0, next: 0, reserved: 0 });
        }
        for i in 0..BUFFERS {
            // SAFETY: a valid device; the header and its samples stay where they are until it is unprepared in drop
            if unsafe { waveOutPrepareHeader(o.device, &mut o.headers[i], header_size()) } != 0 {
                o.failed = true;
                return None; // drop unprepares and closes
            }
        }
        Some(o)
    }

    // Takes back the buffers the driver has finished, and counts the ones still queued.
    fn queued(&mut self) -> usize {
        let mut n = 0;
        for i in 0..BUFFERS {
            if self.busy[i] {
                // SAFETY: a field of a live header, written by the driver
                let flags = unsafe { std::ptr::read_volatile(&self.headers[i].flags) };
                if flags & WHDR_DONE != 0 {
                    self.busy[i] = false;
                } else {
                    n += 1;
                }
            }
        }
        n
    }

    pub fn wanted(&mut self) -> Option<usize> {
        if self.failed {
            return None;
        }
        self.frames += 1;
        let n = self.queued();
        if n == 0 && self.written > 0 {
            self.dry += 1;
        }
        // What is not yet played. The driver marks buffers done late, so the play position is the closer figure; where it
        // says more than the buffers that wait hold (or says nothing), the buffers are believed.
        let mut unplayed = n * BUFFER;
        let mut time = Time { kind: TIME_SAMPLES, value: 0, rest: 0 };
        // SAFETY: a valid device and out pointer of the size given
        if unsafe { waveOutGetPosition(self.device, &mut time, std::mem::size_of::<Time>() as u32) } == 0 && time.kind == TIME_SAMPLES {
            // the position is 32 bits and wraps after a day
            let ahead = (self.written as u32).wrapping_sub(time.value) as u64;
            if ahead <= (BUFFER * BUFFERS) as u64 {
                unplayed = unplayed.min(ahead as usize);
                self.ahead = self.ahead.max(ahead);
                if self.frames > 30 {
                    self.least = self.least.min(ahead);
                }
            }
        }
        let short = TARGET.saturating_sub(unplayed);
        let want = ((short + BUFFER - 1) / BUFFER).min(MOST_QUEUED.saturating_sub(n)) * BUFFER;
        Some(want.saturating_sub(self.waiting.len() / self.channels))
    }

    pub fn write(&mut self, samples: &[i16]) {
        if self.failed {
            return;
        }
        self.waiting.extend_from_slice(samples);
        let mut used = 0;
        let numbers = BUFFER * self.channels;
        while used + numbers <= self.waiting.len() {
            let mut free = BUFFERS;
            for i in 0..BUFFERS {
                if !self.busy[i] {
                    free = i;
                    break;
                }
            }
            if free == BUFFERS {
                used = self.waiting.len(); // more than was asked for: let it go
                break;
            }
            // SAFETY: the buffer is not queued, so the driver does not read it; it holds `numbers` of them
            unsafe { std::ptr::copy_nonoverlapping(self.waiting.as_ptr().add(used), self.headers[free].data, numbers) };
            // SAFETY: a valid device and a prepared header that is not queued
            if unsafe { waveOutWrite(self.device, &mut self.headers[free], header_size()) } != 0 {
                self.failed = true;
                break;
            }
            self.busy[free] = true;
            self.written += BUFFER as u64;
            used += numbers;
        }
        self.waiting.drain(..used.min(self.waiting.len()));
    }

    pub fn story(&self) -> String {
        format!("written={} ran_dry={} most_ahead_ms={} least_ahead_ms={} failed={}", self.written, self.dry, self.ahead * 1000 / 44100, self.least * 1000 / 44100, self.failed)
    }
}

impl Drop for Out {
    fn drop(&mut self) {
        // SAFETY: a valid device; reset returns every queued buffer
        unsafe { waveOutReset(self.device) };
        for i in 0..self.headers.len() {
            // SAFETY: after the reset no buffer is queued; a header that was never prepared is accepted
            unsafe { waveOutUnprepareHeader(self.device, &mut self.headers[i], header_size()) };
        }
        // SAFETY: every header is unprepared
        unsafe { waveOutClose(self.device) };
    }
}
