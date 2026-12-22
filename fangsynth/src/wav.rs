// The samples of a Mixer (left and right in turn, 16 bits, RATE pairs a second) as a WAV file, and back.

use crate::RATE;

const HEAD: usize = 44;

fn push(out: &mut Vec<u8>, v: u32, bytes: usize) {
    for i in 0..bytes {
        out.push((v >> (8 * i)) as u8);
    }
}

pub fn encode(samples: &[i16]) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice("RIFF".as_bytes());
    push(&mut out, 36 + data, 4);
    out.extend_from_slice("WAVEfmt ".as_bytes());
    push(&mut out, 16, 4);
    push(&mut out, 1, 2); // PCM
    push(&mut out, 2, 2); // channels
    push(&mut out, RATE as u32, 4);
    push(&mut out, (RATE * 4) as u32, 4);
    push(&mut out, 4, 2);
    push(&mut out, 16, 2);
    out.extend_from_slice("data".as_bytes());
    push(&mut out, data, 4);
    for s in samples {
        push(&mut out, *s as u16 as u32, 2);
    }
    out
}

// Only what `encode` writes; None for any other file.
pub fn decode(b: &[u8]) -> Option<Vec<i16>> {
    if b.len() < HEAD {
        return None;
    }
    let head = encode(&[]);
    for i in 0..HEAD {
        let size = (i >= 4 && i < 8) || i >= 40;
        if !size && b[i] != head[i] {
            return None;
        }
    }
    let mut out: Vec<i16> = Vec::new();
    let mut i = HEAD;
    while i + 1 < b.len() {
        out.push(((b[i] as u16) | ((b[i + 1] as u16) << 8)) as i16);
        i += 2;
    }
    Some(out)
}
