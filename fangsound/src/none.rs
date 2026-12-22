// No sound device on this system (Linux: ALSA is not written yet). `open` says there is none and nothing else is ever called.

pub struct Out;

impl Out {
    pub fn open(_channels: usize) -> Option<Out> {
        None
    }

    pub fn wanted(&mut self) -> Option<usize> {
        None
    }

    pub fn write(&mut self, _samples: &[i16]) {}

    pub fn story(&self) -> String {
        String::new()
    }
}
