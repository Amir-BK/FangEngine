// worldgen::keymap - a small hash table from a u64 key to a u32, for the memos of rivers.rs. Open addressing over two Vecs.
// It is only ever asked for one key at a time and never walked, so nothing depends on the order it keeps them in.

const EMPTY: u64 = u64::MAX;

pub struct KeyMap {
    keys: Vec<u64>,
    vals: Vec<u32>,
    used: usize,
}

impl KeyMap {
    pub fn new() -> KeyMap {
        KeyMap { keys: vec![EMPTY; 64], vals: vec![0u32; 64], used: 0 }
    }

    // The slot that holds `key`, or the free one where it would go.
    fn slot(&self, key: u64) -> usize {
        let mask = self.keys.len() - 1;
        let mut at = (key.wrapping_mul(0x9E3779B97F4A7C15) >> 32) as usize & mask;
        while self.keys[at] != EMPTY && self.keys[at] != key {
            at = (at + 1) & mask;
        }
        at
    }

    pub fn get(&self, key: u64) -> Option<u32> {
        let at = self.slot(key);
        if self.keys[at] == EMPTY {
            return None;
        }
        Some(self.vals[at])
    }

    pub fn has(&self, key: u64) -> bool {
        let at = self.slot(key);
        self.keys[at] != EMPTY
    }

    pub fn set(&mut self, key: u64, val: u32) {
        if 2 * (self.used + 1) > self.keys.len() {
            let n = 2 * self.keys.len();
            let old_keys = self.keys.clone();
            let old_vals = self.vals.clone();
            self.keys = vec![EMPTY; n];
            self.vals = vec![0u32; n];
            for i in 0..old_keys.len() {
                if old_keys[i] != EMPTY {
                    let at = self.slot(old_keys[i]);
                    self.keys[at] = old_keys[i];
                    self.vals[at] = old_vals[i];
                }
            }
        }
        let at = self.slot(key);
        if self.keys[at] == EMPTY {
            self.used += 1;
        }
        self.keys[at] = key;
        self.vals[at] = val;
    }
}

// The same with an f64 for a value.
pub struct KeyFloats {
    at: KeyMap,
    vals: Vec<f64>,
}

impl KeyFloats {
    pub fn new() -> KeyFloats {
        KeyFloats { at: KeyMap::new(), vals: Vec::new() }
    }

    pub fn get(&self, key: u64) -> Option<f64> {
        match self.at.get(key) {
            Some(i) => Some(self.vals[i as usize]),
            None => None,
        }
    }

    pub fn set(&mut self, key: u64, val: f64) {
        self.at.set(key, self.vals.len() as u32);
        self.vals.push(val);
    }
}
