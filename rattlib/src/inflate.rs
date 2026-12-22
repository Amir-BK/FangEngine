// Unpacking a zlib stream (RFC 1950 and 1951), for the PNG reader. The caller says how many bytes must come out, and nothing beyond
// that is ever made: a small file cannot grow without bound. Every step either uses up input or makes output, so a broken stream
// ends in an error and never loops. All sums are too small to overflow or wrap on purpose.

const TOO_LONG: &str = "more pixel data than the size says";
const SHORT: &str = "the compressed data ends too early";

// A canonical Huffman code: how many codes there are of each length, and the symbols in the order of their codes.
struct Code {
    count: [u32; 16],
    symbol: [u16; 320],
}

struct Stream<'a> {
    data: &'a [u8],
    at: usize,
    bits: u32, // bits of the input not yet used, the next one lowest
    have: u32, // how many
}

impl<'a> Stream<'a> {
    // The next `n` bits (n from 0 to 16) as a number, the first one lowest.
    fn take(&mut self, n: u32) -> Result<u32, &'static str> {
        while self.have < n {
            if self.at >= self.data.len() {
                return Err(SHORT);
            }
            self.bits |= (self.data[self.at] as u32) << self.have;
            self.at += 1;
            self.have += 8;
        }
        let v = self.bits & ((1u32 << n) - 1);
        self.bits >>= n;
        self.have -= n;
        Ok(v)
    }

    // The next symbol of a code: its bits come most significant first.
    fn decode(&mut self, code: &Code) -> Result<u32, &'static str> {
        let mut word = 0u32;
        let mut first = 0u32; // the first code of this length
        let mut index = 0u32; // where its symbols start
        for len in 1..16 {
            word |= self.take(1)?;
            let n = code.count[len];
            if word < first + n {
                return Ok(code.symbol[(index + (word - first)) as usize] as u32);
            }
            index += n;
            first = (first + n) << 1;
            word <<= 1;
        }
        Err("a code that means nothing")
    }
}

// The code of the lengths given (0: the symbol has none; each at most 15, at most 320 symbols).
fn build(lengths: &[u8]) -> Result<Code, &'static str> {
    let mut code = Code { count: [0; 16], symbol: [0; 320] };
    for i in 0..lengths.len() {
        code.count[lengths[i] as usize] += 1;
    }
    code.count[0] = 0;
    // never more codes of a length than there is room for
    let mut left = 1i32;
    for len in 1..16 {
        left = left * 2 - code.count[len] as i32;
        if left < 0 {
            return Err("a Huffman code with too many codes");
        }
    }
    let mut next = [0u32; 16];
    for len in 1..15 {
        next[len + 1] = next[len] + code.count[len];
    }
    for i in 0..lengths.len() {
        let len = lengths[i] as usize;
        if len != 0 {
            code.symbol[next[len] as usize] = i as u16;
            next[len] += 1;
        }
    }
    Ok(code)
}

const LENGTH_BASE: [u32; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LENGTH_EXTRA: [u32; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DISTANCE_BASE: [u32; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DISTANCE_EXTRA: [u32; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
// the order in which the lengths of the code-length code are written
const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

// The literals and matches of one block, up to its end mark.
fn block(s: &mut Stream, literals: &Code, distances: &Code, out: &mut Vec<u8>, size: usize) -> Result<(), &'static str> {
    loop {
        let sym = s.decode(literals)?;
        if sym < 256 {
            if out.len() >= size {
                return Err(TOO_LONG);
            }
            out.push(sym as u8);
        } else if sym == 256 {
            return Ok(());
        } else {
            let i = (sym - 257) as usize;
            if i >= 29 {
                return Err("an unknown length code");
            }
            let length = (LENGTH_BASE[i] + s.take(LENGTH_EXTRA[i])?) as usize;
            let d = s.decode(distances)? as usize;
            if d >= 30 {
                return Err("an unknown distance code");
            }
            let back = (DISTANCE_BASE[d] + s.take(DISTANCE_EXTRA[d])?) as usize;
            if back > out.len() {
                return Err("a copy from before the start");
            }
            if length > size - out.len() {
                return Err(TOO_LONG);
            }
            // byte by byte: the copy may overlap what it writes
            for _ in 0..length {
                let b = out[out.len() - back];
                out.push(b);
            }
        }
    }
}

// The codes of a block that brings its own.
fn own_codes(s: &mut Stream) -> Result<(Code, Code), &'static str> {
    let literals = s.take(5)? as usize + 257;
    let distances = s.take(5)? as usize + 1;
    let lengths_of_lengths = s.take(4)? as usize + 4;
    if literals > 286 || distances > 30 {
        return Err("a block with too many codes");
    }
    let mut small = [0u8; 19];
    for i in 0..lengths_of_lengths {
        small[ORDER[i]] = s.take(3)? as u8;
    }
    let lengths_code = build(&small)?;
    let total = literals + distances;
    let mut lengths = [0u8; 320];
    let mut i = 0;
    while i < total {
        let sym = s.decode(&lengths_code)?;
        let mut value = 0u8;
        let times;
        if sym < 16 {
            value = sym as u8;
            times = 1;
        } else if sym == 16 {
            if i == 0 {
                return Err("a repeat of nothing");
            }
            value = lengths[i - 1];
            times = 3 + s.take(2)? as usize;
        } else if sym == 17 {
            times = 3 + s.take(3)? as usize;
        } else {
            times = 11 + s.take(7)? as usize;
        }
        if times > total - i {
            return Err("more code lengths than codes");
        }
        for _ in 0..times {
            lengths[i] = value;
            i += 1;
        }
    }
    if lengths[256] == 0 {
        return Err("a block with no end mark");
    }
    Ok((build(&lengths[..literals])?, build(&lengths[literals..total])?))
}

fn fixed_codes() -> Result<(Code, Code), &'static str> {
    let mut l = [0u8; 288];
    for i in 0..288 {
        l[i] = if i < 144 { 8 } else if i < 256 { 9 } else if i < 280 { 7 } else { 8 };
    }
    let d = [5u8; 30];
    Ok((build(&l)?, build(&d)?))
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

// The `size` bytes that the zlib stream `data` holds. A stream that holds more or fewer, or is damaged, is an error.
pub fn unzlib(data: &[u8], size: usize) -> Result<Vec<u8>, &'static str> {
    if data.len() < 6 {
        return Err(SHORT);
    }
    let cmf = data[0] as u32;
    let flags = data[1] as u32;
    if cmf & 15 != 8 || cmf >> 4 > 7 || (cmf * 256 + flags) % 31 != 0 || flags & 32 != 0 {
        return Err("not a zlib stream");
    }
    let mut s = Stream { data: data, at: 2, bits: 0, have: 0 };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = s.take(1)?;
        let kind = s.take(2)?;
        if kind == 0 {
            // stored: the rest of the byte is skipped
            s.bits = 0;
            s.have = 0;
            let len = s.take(16)? as usize;
            let not = s.take(16)? as usize;
            if len != 65535 - not {
                return Err("a stored block with a bad length");
            }
            if len > data.len() - s.at {
                return Err(SHORT);
            }
            if len > size - out.len() {
                return Err(TOO_LONG);
            }
            out.extend_from_slice(&data[s.at..s.at + len]);
            s.at += len;
        } else if kind == 1 {
            let (literals, distances) = fixed_codes()?;
            block(&mut s, &literals, &distances, &mut out, size)?;
        } else if kind == 2 {
            let (literals, distances) = own_codes(&mut s)?;
            block(&mut s, &literals, &distances, &mut out, size)?;
        } else {
            return Err("a block of an unknown kind");
        }
        if last == 1 {
            break;
        }
    }
    if out.len() != size {
        return Err("less pixel data than the size says");
    }
    // the check sum starts at the next whole byte
    if data.len() - s.at < 4 {
        return Err(SHORT);
    }
    let at = s.at;
    let sum = ((data[at] as u32) << 24) | ((data[at + 1] as u32) << 16) | ((data[at + 2] as u32) << 8) | data[at + 3] as u32;
    if sum != adler32(&out) {
        return Err("the check sum of the pixel data is wrong");
    }
    Ok(out)
}
