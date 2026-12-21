// A PNG writer with no compression library: the pixels go into "stored" deflate blocks.

use fang::frame::Framebuffer;

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for n in 0..256 {
        let mut c = n as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        table[n] = c;
    }
    let mut c = 0xffff_ffffu32;
    for i in 0..data.len() {
        c = table[((c ^ data[i] as u32) & 0xff) as usize] ^ (c >> 8);
    }
    c ^ 0xffff_ffff
}

fn adler32(data: &[u8]) -> u32 {
    let mut a = 1u32;
    let mut b = 0u32;
    for i in 0..data.len() {
        a = (a + data[i] as u32) % 65521;
        b = (b + a) % 65521;
    }
    b * 65536 + a
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.push((v >> 24) as u8);
    out.push((v >> 16) as u8);
    out.push((v >> 8) as u8);
    out.push(v as u8);
}

fn chunk(out: &mut Vec<u8>, kind: &str, data: &[u8]) {
    push_u32(out, data.len() as u32);
    let mut body: Vec<u8> = Vec::new();
    body.extend_from_slice(kind.as_bytes());
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    push_u32(out, crc32(&body));
}

// The frame as the bytes of an RGB PNG file.
pub fn encode(fb: &Framebuffer) -> Vec<u8> {
    let w = fb.width as usize;
    let h = fb.height as usize;
    let mut raw: Vec<u8> = Vec::new();
    for y in 0..h {
        raw.push(0); // no filter
        for x in 0..w {
            let o = (y * w + x) * 4;
            raw.push(fb.color[o]);
            raw.push(fb.color[o + 1]);
            raw.push(fb.color[o + 2]);
        }
    }
    let mut z: Vec<u8> = vec![0x78, 0x01];
    let mut at = 0;
    while at < raw.len() {
        let len = (raw.len() - at).min(65535);
        z.push(if at + len == raw.len() { 1 } else { 0 });
        z.push(len as u8);
        z.push((len >> 8) as u8);
        z.push(!(len as u8));
        z.push(!((len >> 8) as u8));
        z.extend_from_slice(&raw[at..at + len]);
        at += len;
    }
    push_u32(&mut z, adler32(&raw));
    let mut head: Vec<u8> = Vec::new();
    push_u32(&mut head, fb.width as u32);
    push_u32(&mut head, fb.height as u32);
    head.extend_from_slice(&[8, 2, 0, 0, 0]); // 8 bits, RGB
    let mut out: Vec<u8> = vec![137, 80, 78, 71, 13, 10, 26, 10];
    chunk(&mut out, "IHDR", &head);
    chunk(&mut out, "IDAT", &z);
    chunk(&mut out, "IEND", &[]);
    out
}
