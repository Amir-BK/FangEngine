//! Numbers and texts as bytes, lowest byte first, and back. A `Rest` never reads past the end, whatever it is given.

// Made from world/wire/src/bytes.rt by tools/strip.sh: change that file, not this one.

/// What is left to read of a message.
pub struct Rest<'a> {
    bytes: &'a [u8],
}

// Each reader has the same two promises. `whole`: what the writer of the same name put there is read. `only`: nothing else is.
impl<'a> Rest<'a> {
    pub fn of(bytes: &'a [u8]) -> Rest<'a> {
        Rest { bytes: bytes }
    }

    /// Whether everything has been read.
    pub fn done(&self) -> bool {
        self.bytes.len() == 0
    }

    pub fn u8(&mut self) -> Option<u8> {
        if self.bytes.len() < 1 {
            return None;
        }
        let v = self.bytes[0];
        self.bytes = &self.bytes[1..];
        Some(v)
    }

    pub fn u16(&mut self) -> Option<u16> {
        if self.bytes.len() < 2 {
            return None;
        }
        let v = u16::from_le_bytes([self.bytes[0], self.bytes[1]]);
        self.bytes = &self.bytes[2..];
        Some(v)
    }

    pub fn u32(&mut self) -> Option<u32> {
        if self.bytes.len() < 4 {
            return None;
        }
        let v = u32::from_le_bytes([self.bytes[0], self.bytes[1], self.bytes[2], self.bytes[3]]);
        self.bytes = &self.bytes[4..];
        Some(v)
    }

    pub fn u64(&mut self) -> Option<u64> {
        if self.bytes.len() < 8 {
            return None;
        }
        let b = self.bytes;
        let v = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
        self.bytes = &self.bytes[8..];
        Some(v)
    }

    /// Exactly n bytes.
    pub fn some(&mut self, n: usize) -> Option<Vec<u8>> {
        if self.bytes.len() < n {
            return None;
        }
        let mut v: Vec<u8> = Vec::new();
        v.extend_from_slice(&self.bytes[..n]);
        self.bytes = &self.bytes[n..];
        Some(v)
    }

    /// A text of at most `most` bytes, after its length.
    pub fn text(&mut self, most: u8) -> Option<Vec<u8>> {
        let n = match self.u8() {
            Some(n) => n,
            None => return None,
        };
        if n > most {
            return None;
        }
        self.some(n as usize)
    }

    /// A byte with nothing after it.
    pub fn last_u8(mut self) -> Option<u8> {
        let v = self.u8()?;
        if !self.done() {
            return None;
        }
        Some(v)
    }

    /// A u16 with nothing after it.
    pub fn last_u16(mut self) -> Option<u16> {
        let v = self.u16()?;
        if !self.done() {
            return None;
        }
        Some(v)
    }

    /// A u32 with nothing after it.
    pub fn last_u32(mut self) -> Option<u32> {
        let v = self.u32()?;
        if !self.done() {
            return None;
        }
        Some(v)
    }

    /// A text with nothing after it.
    pub fn last_text(mut self, most: u8) -> Option<Vec<u8>> {
        let v = self.text(most)?;
        if !self.done() {
            return None;
        }
        Some(v)
    }
}

pub fn put_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub fn put_text(out: &mut Vec<u8>, v: &[u8]) {
    out.push(v.len() as u8);
    out.extend_from_slice(v);
}
