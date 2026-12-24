// fangnet - a WebSocket client that a program's frame loop can use without ever waiting: binary messages to and from one server.
// Windows: WinHTTP, on threads of its own (winhttp.rs), wss too. In a browser (wasm32): the page's WebSocket (web.rs, web/net.mjs).
// Elsewhere (Linux): std's TcpStream, pumped by the calls themselves (tcp.rs), ws only. It needs nothing but std. All `unsafe` of the
// network is in here.
//
// Limits, the same everywhere: a message from the server has at most MOST_MESSAGE bytes, those that have come and are not fetched
// MOST_WAITING together, and what is handed over and has not left MOST_UNSENT. Past one of them, and at a text message, the socket closes.

#[cfg(windows)]
#[path = "winhttp.rs"]
mod sys;
#[cfg(target_arch = "wasm32")]
#[path = "web.rs"]
mod sys;
#[cfg(not(any(windows, target_arch = "wasm32")))]
#[path = "tcp.rs"]
mod sys;

const MOST_MESSAGE: usize = 65536;
const MOST_WAITING: usize = 4 * 1024 * 1024;
const MOST_UNSENT: usize = 1024 * 1024;
const LEAST_COST: usize = 16; // what a shorter message counts for in MOST_WAITING, so that empty ones cannot pile up without end

#[derive(Clone, Copy, PartialEq)]
pub enum State {
    Opening,
    Open,
    Closed,
}

// A url, taken apart
struct Url {
    secure: bool,
    host: String, // as written: an IPv6 address keeps its brackets
    port: u16,
    path: String, // starts with '/'
}

pub struct Socket {
    inner: sys::Socket,
}

// ws://host[:port]/path or wss://host[:port]/path. Nothing that could end a line of the request gets through.
fn parse(url: &str) -> Option<Url> {
    if url.bytes().any(|b| b <= 32 || b >= 127 || b == b'#') {
        return None;
    }
    let (secure, rest) = if let Some(r) = url.strip_prefix("ws://") {
        (false, r)
    } else if let Some(r) = url.strip_prefix("wss://") {
        (true, r)
    } else {
        return None;
    };
    let bytes = rest.as_bytes();
    let mut cut = 0;
    while cut < bytes.len() && bytes[cut] != b'/' && bytes[cut] != b'?' {
        cut += 1;
    }
    let at = &rest[..cut];
    let (host, port) = match at.rfind(':') {
        Some(i) if !at[i..].contains(']') => (&at[..i], Some(&at[i + 1..])),
        _ => (at, None),
    };
    let bracketed = host.len() > 2 && host.starts_with('[') && host.ends_with(']');
    if host.is_empty() || host.contains('@') || (!bracketed && (host.contains(':') || host.contains('[') || host.contains(']'))) {
        return None;
    }
    let port = match port {
        None => {
            if secure {
                443
            } else {
                80
            }
        }
        Some(p) => {
            if p.is_empty() || p.bytes().any(|b| b < b'0' || b > b'9') {
                return None;
            }
            match p.parse::<u16>() {
                Ok(n) if n > 0 => n,
                _ => return None,
            }
        }
    };
    let mut path = String::new();
    if !rest[cut..].starts_with('/') {
        path.push('/');
    }
    path.push_str(&rest[cut..]);
    Some(Url { secure: secure, host: host.to_string(), port: port, path: path })
}

// Whether open() takes this url.
pub fn is_url(url: &str) -> bool {
    parse(url).is_some()
}

impl Socket {
    // Returns at once where the platform can (browser, Windows; on Linux it connects first, 3 s at most). Err only for a url that is none
    // or one this platform cannot do (wss on Linux). Everything that goes wrong later shows as State::Closed and why().
    pub fn open(url: &str) -> Result<Socket, String> {
        let parts = match parse(url) {
            Some(p) => p,
            None => return Err(format!("not a ws:// or wss:// url: {}", url)),
        };
        Ok(Socket { inner: sys::Socket::open(url, parts)? })
    }

    pub fn state(&mut self) -> State {
        self.inner.state()
    }

    // Why it closed, in a few plain words; empty while it has not
    pub fn why(&self) -> String {
        self.inner.why()
    }

    // One binary message; false if it is not open. Never waits
    pub fn send(&mut self, message: &[u8]) -> bool {
        self.inner.send(message)
    }

    // The next whole binary message that has come, in order. Never waits. What came before a close can still be read after it
    pub fn next(&mut self) -> Option<Vec<u8>> {
        self.inner.next()
    }

    // Bytes handed over that have not left yet, as far as the platform knows
    pub fn unsent(&self) -> usize {
        self.inner.unsent()
    }
}
