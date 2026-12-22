// PNG files with no compression library. The writer puts the pixels into "stored" deflate blocks; the reader (decode) unpacks any
// deflate stream with inflate.rs.

use fang::frame::Framebuffer;

use crate::image::{Image, MAX_SIDE};
use crate::inflate::unzlib;

fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    for n in 0..256 {
        let mut c = n as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        table[n] = c;
    }
    table
}

fn crc_of(table: &[u32; 256], data: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for i in 0..data.len() {
        c = table[((c ^ data[i] as u32) & 0xff) as usize] ^ (c >> 8);
    }
    c ^ 0xffff_ffff
}

fn crc32(data: &[u8]) -> u32 {
    crc_of(&crc_table(), data)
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

// ---------------------------------------------------------------- reading

fn be32(data: &[u8], at: usize) -> u32 {
    ((data[at] as u32) << 24) | ((data[at + 1] as u32) << 16) | ((data[at + 2] as u32) << 8) | data[at + 3] as u32
}

fn is(data: &[u8], at: usize, kind: &str) -> bool {
    let k = kind.as_bytes();
    data[at] == k[0] && data[at + 1] == k[1] && data[at + 2] == k[2] && data[at + 3] == k[3]
}

// The value of the neighbour that PNG's fourth filter takes: left, above or above left, whichever is nearest to left + above - both.
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i32 + b as i32 - c as i32;
    let pa = (p - a as i32).abs();
    let pb = (p - b as i32).abs();
    let pc = (p - c as i32).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

// Undoes the row filters in place: `raw` is one filter byte and `row` bytes, `height` times.
fn unfilter(raw: &mut [u8], row: usize, height: usize, step: usize) -> Result<(), String> {
    for y in 0..height {
        let at = y * (row + 1);
        let filter = raw[at];
        if filter > 4 {
            return Err(format!("row {} has the unknown filter {}", y, filter));
        }
        for i in 0..row {
            let p = at + 1 + i;
            let a = if i >= step { raw[p - step] } else { 0 };
            let b = if y > 0 { raw[p - row - 1] } else { 0 };
            let c = if y > 0 && i >= step { raw[p - row - 1 - step] } else { 0 };
            let add = if filter == 0 {
                0
            } else if filter == 1 {
                a
            } else if filter == 2 {
                b
            } else if filter == 3 {
                ((a as u32 + b as u32) / 2) as u8
            } else {
                paeth(a, b, c)
            };
            raw[p] = raw[p].wrapping_add(add);
        }
    }
    Ok(())
}

// The picture in the bytes of a PNG file: 8 bits a channel, grey, grey and alpha, RGB, RGBA or a palette (with its transparency),
// not interlaced, each side 1 to 2048. Anything else, and any damage, is an error that says what.
pub fn decode(data: &[u8]) -> Result<Image, String> {
    let signature: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
    if data.len() < 8 {
        return Err("it is not a PNG file".to_string());
    }
    for i in 0..8 {
        if data[i] != signature[i] {
            return Err("it is not a PNG file".to_string());
        }
    }
    let table = crc_table();
    let mut at = 8;
    let mut width = 0usize;
    let mut height = 0usize;
    let mut kind = 0u8; // the colour type
    let mut palette: Vec<u8> = Vec::new(); // RGBA
    let mut key: Vec<u8> = Vec::new(); // grey or RGB: the one colour that is clear
    let mut packed: Vec<u8> = Vec::new();
    let mut data_begun = false;
    let mut data_over = false;
    let mut first = true;
    loop {
        if data.len() - at < 12 {
            return Err("the file is cut off (it has no IEND chunk)".to_string());
        }
        let len = be32(data, at) as usize;
        if len > data.len() - at - 12 {
            return Err("a chunk says it is longer than the file (cut off or damaged)".to_string());
        }
        let name = at + 4;
        let body = at + 8;
        if crc_of(&table, &data[name..body + len]) != be32(data, body + len) {
            return Err("a chunk has a wrong CRC (the file is damaged)".to_string());
        }
        at = body + len + 4;
        if first != is(data, name, "IHDR") {
            return Err("the IHDR chunk is not where it belongs, at the start".to_string());
        }
        first = false;
        if data_begun && !is(data, name, "IDAT") {
            data_over = true;
        }
        if is(data, name, "IHDR") {
            if len != 13 {
                return Err("the IHDR chunk has the wrong length".to_string());
            }
            let w = be32(data, body);
            let h = be32(data, body + 4);
            if w == 0 || h == 0 {
                return Err(format!("its size is {}x{}: a picture has at least one pixel", w, h));
            }
            if w > MAX_SIDE as u32 || h > MAX_SIDE as u32 {
                return Err(format!("its size is {}x{}: the largest is {} a side", w, h, MAX_SIDE));
            }
            let depth = data[body + 8];
            kind = data[body + 9];
            if depth != 8 {
                return Err(format!("it has {} bits a channel: save it with 8 bits a channel", depth));
            }
            if kind != 0 && kind != 2 && kind != 3 && kind != 4 && kind != 6 {
                return Err(format!("it has the unknown colour type {}", kind));
            }
            if data[body + 10] != 0 || data[body + 11] != 0 {
                return Err("it uses an unknown compression or filter method".to_string());
            }
            if data[body + 12] != 0 {
                return Err("it is interlaced: save it without interlacing".to_string());
            }
            width = w as usize;
            height = h as usize;
        } else if is(data, name, "PLTE") {
            if len == 0 || len % 3 != 0 || len > 768 || !palette.is_empty() || data_begun {
                return Err("its PLTE chunk (the palette) is wrong".to_string());
            }
            for i in 0..len / 3 {
                palette.push(data[body + 3 * i]);
                palette.push(data[body + 3 * i + 1]);
                palette.push(data[body + 3 * i + 2]);
                palette.push(255);
            }
        } else if is(data, name, "tRNS") {
            let right = if kind == 3 {
                len <= palette.len() / 4
            } else if kind == 0 {
                len == 2
            } else if kind == 2 {
                len == 6
            } else {
                false
            };
            if !right || data_begun {
                return Err("its tRNS chunk (the transparency) is wrong".to_string());
            }
            if kind == 3 {
                for i in 0..len {
                    palette[4 * i + 3] = data[body + i];
                }
            } else {
                // two bytes a channel; a high byte that is not 0 matches no 8 bit pixel
                let mut fits = true;
                for i in 0..len / 2 {
                    fits = fits && data[body + 2 * i] == 0;
                    key.push(data[body + 2 * i + 1]);
                }
                if !fits {
                    key.clear();
                }
            }
        } else if is(data, name, "IDAT") {
            if data_over {
                return Err("its IDAT chunks are not one after the other".to_string());
            }
            data_begun = true;
            packed.extend_from_slice(&data[body..body + len]);
        } else if is(data, name, "IEND") {
            break;
        } else if data[name] & 32 == 0 {
            return Err("it has a part this reader does not know and may not skip".to_string());
        }
    }
    if !data_begun {
        return Err("it has no pixel data (no IDAT chunk)".to_string());
    }
    if kind == 3 && palette.is_empty() {
        return Err("it has no palette (no PLTE chunk)".to_string());
    }
    let step: usize = if kind == 2 {
        3
    } else if kind == 4 {
        2
    } else if kind == 6 {
        4
    } else {
        1
    };
    let row = width * step;
    let mut raw = match unzlib(&packed, (row + 1) * height) {
        Ok(v) => v,
        Err(e) => return Err(format!("its pixel data is damaged: {}", e)),
    };
    unfilter(&mut raw, row, height, step)?;
    let mut rgba: Vec<u8> = vec![0; width * height * 4];
    for y in 0..height {
        for x in 0..width {
            let p = y * (row + 1) + 1 + x * step;
            let o = (y * width + x) * 4;
            let mut c = [0u8, 0, 0, 255];
            if kind == 0 || kind == 4 {
                c[0] = raw[p];
                c[1] = raw[p];
                c[2] = raw[p];
                if kind == 4 {
                    c[3] = raw[p + 1];
                } else if key.len() == 1 && raw[p] == key[0] {
                    c[3] = 0;
                }
            } else if kind == 3 {
                let i = raw[p] as usize * 4;
                if i >= palette.len() {
                    return Err(format!("a pixel names colour {} of a palette with {}", raw[p], palette.len() / 4));
                }
                c = [palette[i], palette[i + 1], palette[i + 2], palette[i + 3]];
            } else {
                c[0] = raw[p];
                c[1] = raw[p + 1];
                c[2] = raw[p + 2];
                if kind == 6 {
                    c[3] = raw[p + 3];
                } else if key.len() == 3 && raw[p] == key[0] && raw[p + 1] == key[1] && raw[p + 2] == key[2] {
                    c[3] = 0;
                }
            }
            for k in 0..4 {
                rgba[o + k] = c[k];
            }
        }
    }
    Ok(Image { width: width as i32, height: height as i32, rgba: rgba })
}
