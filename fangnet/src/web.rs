// The socket of a page in a browser (wasm32): imports of the page (web/net.mjs) over its WebSocket. What comes is queued on the page's
// side, between frames, where the limits are kept too; the program fetches it a message at a time. The browser does TLS (wss) and checks
// the server's answer to the upgrade itself; it does not say why a connection could not be made.

use super::{State, Url};

#[link(wasm_import_module = "fang")]
unsafe extern "C" {
    fn net_open(url: *const u8, length: u32) -> u32;
    fn net_state(id: u32) -> u32; // 0 opening, 1 open, 2 closed
    fn net_send(id: u32, message: *const u8, length: u32) -> u32; // 1: taken
    // The length of the next message, or -1: there is none. It is copied and taken off the queue only where it fits in `capacity`
    fn net_next(id: u32, into: *mut u8, capacity: u32) -> i32;
    fn net_unsent(id: u32) -> u32;
    fn net_why(id: u32, into: *mut u8, capacity: u32) -> u32; // the bytes copied
    fn net_close(id: u32); // and the id is free
}

pub struct Socket {
    id: u32,
}

impl Socket {
    pub fn open(url: &str, _parts: Url) -> Result<Socket, String> {
        // SAFETY: the page reads `url.len()` bytes from this address, during the call
        Ok(Socket { id: unsafe { net_open(url.as_ptr(), url.len() as u32) } })
    }

    pub fn state(&mut self) -> State {
        // SAFETY: an import of the page that takes and returns numbers
        match unsafe { net_state(self.id) } {
            0 => State::Opening,
            1 => State::Open,
            _ => State::Closed,
        }
    }

    pub fn why(&self) -> String {
        let mut text = [0u8; 128];
        // SAFETY: the page writes at most `text.len()` bytes to this address, during the call
        let n = unsafe { net_why(self.id, text.as_mut_ptr(), text.len() as u32) } as usize;
        String::from_utf8_lossy(&text[..n.min(text.len())]).into_owned()
    }

    pub fn send(&mut self, message: &[u8]) -> bool {
        // SAFETY: the page reads `message.len()` bytes from this address, during the call
        unsafe { net_send(self.id, message.as_ptr(), message.len() as u32) != 0 }
    }

    pub fn next(&mut self) -> Option<Vec<u8>> {
        let mut nothing = [0u8; 1];
        // SAFETY: with a capacity of 0 the page writes nothing
        let length = unsafe { net_next(self.id, nothing.as_mut_ptr(), 0) };
        if length < 0 {
            return None;
        }
        let mut message = vec![0u8; length as usize]; // (an empty one is taken off the queue by the call above)
        if length > 0 {
            // SAFETY: the page writes at most `message.len()` bytes to this address, during the call
            unsafe { net_next(self.id, message.as_mut_ptr(), message.len() as u32) };
        }
        Some(message)
    }

    pub fn unsent(&self) -> usize {
        // SAFETY: an import of the page that takes and returns numbers
        unsafe { net_unsent(self.id) as usize }
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        // SAFETY: an import of the page that takes a number
        unsafe { net_close(self.id) };
    }
}
