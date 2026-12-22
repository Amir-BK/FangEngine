// WAV files: 16-bit PCM. Written mono at synth::RATE; read mono or stereo at any usual rate and turned into that. A file is
// whatever somebody gave the program, so every size in it is checked before it is used.

use crate::synth::{MAX_SAMPLES, RATE};

fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.push(v as u8);
    out.push((v >> 8) as u8);
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    push_u16(out, v as u16);
    push_u16(out, (v >> 16) as u16);
}

fn push_word(out: &mut Vec<u8>, w: &str) {
    out.extend_from_slice(w.as_bytes());
}

// The samples (mono, synth::RATE a second) as the bytes of a WAV file.
pub fn encode(samples: &[i16]) -> Vec<u8> {
    let data = (samples.len() as u64 * 2).min(0xffff_ff00) as u32;
    let mut out: Vec<u8> = Vec::new();
    push_word(&mut out, "RIFF");
    push_u32(&mut out, 36 + data);
    push_word(&mut out, "WAVE");
    push_word(&mut out, "fmt ");
    push_u32(&mut out, 16);
    push_u16(&mut out, 1); // PCM
    push_u16(&mut out, 1); // mono
    push_u32(&mut out, RATE);
    push_u32(&mut out, RATE * 2);
    push_u16(&mut out, 2);
    push_u16(&mut out, 16);
    push_word(&mut out, "data");
    push_u32(&mut out, data);
    for i in 0..(data / 2) as usize {
        push_u16(&mut out, samples[i] as u16);
    }
    out
}

fn u16_at(b: &[u8], at: usize) -> u32 {
    (b[at] as u32) | ((b[at + 1] as u32) << 8)
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u16_at(b, at) | (u16_at(b, at + 2) << 16)
}

fn word_at(b: &[u8], at: usize, w: &str) -> bool {
    let w = w.as_bytes();
    b[at] == w[0] && b[at + 1] == w[1] && b[at + 2] == w[2] && b[at + 3] == w[3]
}

// The samples of a WAV file as mono at synth::RATE, or what is wrong with it.
pub fn decode(b: &[u8]) -> Result<Vec<i16>, String> {
    if b.len() < 12 || !word_at(b, 0, "RIFF") || !word_at(b, 8, "WAVE") {
        return Err("it is not a WAV file (no RIFF ... WAVE at its start)".to_string());
    }
    let mut channels = 0usize;
    let mut rate = 0u32;
    let mut at = 12;
    while at + 8 <= b.len() {
        let size = u32_at(b, at + 4) as usize;
        let body = at + 8;
        if size > b.len() - body {
            return Err("it is cut short (a part says it is longer than the file)".to_string());
        }
        if word_at(b, at, "fmt ") {
            if size < 16 {
                return Err("its fmt part is too short".to_string());
            }
            let mut format = u16_at(b, body);
            if format == 0xfffe && size >= 26 {
                format = u16_at(b, body + 24); // the extensible form: the kind of samples is further in
            }
            channels = u16_at(b, body + 2) as usize;
            rate = u32_at(b, body + 4);
            let bits = u16_at(b, body + 14);
            if format != 1 || bits != 16 {
                return Err(format!("it holds {}-bit samples of kind {}; only 16-bit PCM is read (kind 1)", bits, format));
            }
            if channels < 1 || channels > 2 {
                return Err(format!("it has {} channels; mono and stereo are read", channels));
            }
            if rate < 4000 || rate > 192000 {
                return Err(format!("its rate is {} samples a second; 4000 to 192000 are read", rate));
            }
        } else if word_at(b, at, "data") {
            if channels == 0 {
                return Err("its samples come before the fmt part that says what they are".to_string());
            }
            let frames = size / (2 * channels);
            if frames == 0 {
                return Err("it has no samples".to_string());
            }
            let out_len = (frames as u64) * (RATE as u64) / (rate as u64);
            if out_len > MAX_SAMPLES as u64 {
                return Err("it is longer than five minutes".to_string());
            }
            let mut mono: Vec<i16> = Vec::new();
            for i in 0..frames {
                let mut sum = 0i32;
                for c in 0..channels {
                    sum += u16_at(b, body + (i * channels + c) * 2) as u16 as i16 as i32;
                }
                mono.push((sum / channels as i32) as i16);
            }
            if rate == RATE {
                return Ok(mono);
            }
            // to RATE by straight lines between neighbours
            let mut out: Vec<i16> = Vec::new();
            for i in 0..(out_len as u64).max(1) {
                let src = i * (rate as u64);
                let k = (src / (RATE as u64)) as usize;
                let frac = (src % (RATE as u64)) as i64;
                let a = mono[k.min(frames - 1)] as i64;
                let c = mono[(k + 1).min(frames - 1)] as i64;
                out.push((a + (c - a) * frac / (RATE as i64)) as i16);
            }
            return Ok(out);
        }
        at = body + size + (size & 1);
    }
    Err("it has no data part".to_string())
}
