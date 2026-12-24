// net-probe - fangnet from a frame loop, for tools/check-net.sh: it goes through its cases against tools/net-echo.mjs (the url's path says
// which way the server behaves), prints a PASS or FAIL line for each, and last whether any call of the loop took longer than 20 ms.
// What the server saw of it (close frames, masks, lines that ended) the script reads in the server's log. NET_PROBE_URL is the server
// (ws://host:port), NET_PROBE_DEAD a port with nobody on it. In wasm the loop is the host's (tools/net-wasm.mjs), which calls
// net_probe_step: nothing comes in while the program runs.

use fangnet::{Socket, State};
use std::time::{Duration, Instant};

#[cfg(target_arch = "wasm32")]
const BROWSER: bool = true;
#[cfg(not(target_arch = "wasm32"))]
const BROWSER: bool = false;
#[cfg(any(windows, target_arch = "wasm32"))]
const HAS_WSS: bool = true;
#[cfg(not(any(windows, target_arch = "wasm32")))]
const HAS_WSS: bool = false;

const SLOWEST: Duration = Duration::from_millis(20);
const PATIENCE: Duration = Duration::from_secs(10); // for one case
const SIZES: [usize; 6] = [0, 1, 125, 126, 65535, 65536];
const CASES: [&str; 16] = [
    "urls that are none are refused",
    "messages of 0 to 65536 bytes there and back",
    "a thousand small ones, in order",
    "a message in fragments, with a ping between them",
    "closed by the server with 4001: what came before is still read",
    "a server that vanishes",
    "a port with nobody on it",
    "404 to the upgrade",
    "a wrong Sec-WebSocket-Accept",
    "a message too long",
    "a message too long in fragments",
    "a text message",
    "more than 4 MB unread",
    "more than 1 MB unsent",
    "dropped while a send is stuck",
    "dropped while opening, and while open",
];

// The same bytes as the server makes for a length
fn pattern(n: usize) -> Vec<u8> {
    let mut v = vec![0u8; n];
    for i in 0..n {
        v[i] = ((n + i * 7) % 256) as u8;
    }
    v
}

fn numbered(i: usize) -> Vec<u8> {
    let mut v = vec![(i % 256) as u8, (i / 256) as u8];
    for k in 0..i % 50 {
        v.push(((i + k) % 256) as u8);
    }
    v
}

struct Probe {
    base: String,
    dead: String,
    case: usize,
    phase: u32,
    count: usize,
    since: Instant, // when the case began
    mark: Instant,  // for waits inside one
    socket: Option<Socket>,
    failed: u32,
    worst: Duration,
    worst_call: &'static str,
    worst_case: usize,
}

// None: not through yet
type Verdict = Option<Result<(), String>>;

fn fail(text: &str) -> Verdict {
    Some(Err(text.to_string()))
}

impl Probe {
    fn new() -> Probe {
        Probe {
            base: std::env::var("NET_PROBE_URL").unwrap_or_default(),
            dead: std::env::var("NET_PROBE_DEAD").unwrap_or_default(),
            case: 0,
            phase: 0,
            count: 0,
            since: Instant::now(),
            mark: Instant::now(),
            socket: None,
            failed: 0,
            worst: Duration::from_secs(0),
            worst_call: "none",
            worst_case: 0,
        }
    }

    // ---- the calls, each timed
    fn took(&mut self, call: &'static str, from: Instant) {
        let t = from.elapsed();
        if t > self.worst {
            self.worst = t;
            self.worst_call = call;
            self.worst_case = self.case.min(CASES.len() - 1);
        }
    }

    fn open(&mut self, path: &str) -> Result<(), String> {
        let url = if path.starts_with("ws") { path.to_string() } else { format!("{}{}", self.base, path) };
        self.close();
        let t = Instant::now();
        let opened = Socket::open(&url);
        self.took("open", t);
        self.socket = Some(opened?);
        Ok(())
    }

    fn close(&mut self) {
        let t = Instant::now();
        self.socket = None;
        self.took("drop", t);
    }

    fn state(&mut self) -> State {
        let t = Instant::now();
        let s = match &mut self.socket {
            Some(s) => s.state(),
            None => State::Closed,
        };
        self.took("state", t);
        s
    }

    fn send(&mut self, message: &[u8]) -> bool {
        let t = Instant::now();
        let sent = match &mut self.socket {
            Some(s) => s.send(message),
            None => false,
        };
        self.took("send", t);
        sent
    }

    fn next(&mut self) -> Option<Vec<u8>> {
        let t = Instant::now();
        let message = match &mut self.socket {
            Some(s) => s.next(),
            None => None,
        };
        self.took("next", t);
        message
    }

    fn why(&mut self) -> String {
        let t = Instant::now();
        let why = match &self.socket {
            Some(s) => s.why(),
            None => String::new(),
        };
        self.took("why", t);
        why
    }

    fn unsent(&mut self) -> usize {
        let t = Instant::now();
        let n = match &self.socket {
            Some(s) => s.unsent(),
            None => 0,
        };
        self.took("unsent", t);
        n
    }

    // Opens `path` and waits until it is open: true from then on
    fn ready(&mut self, path: &str) -> Result<bool, String> {
        if self.phase == 0 {
            self.open(path)?;
            self.phase = 1;
        }
        match self.state() {
            State::Open => Ok(true),
            State::Opening => Ok(false),
            State::Closed => Err(format!("closed: {}", self.why())),
        }
    }

    // Opens `path` and waits until it is closed: the reason from then on. Nothing is fetched meanwhile
    fn closed(&mut self, path: &str) -> Result<Option<String>, String> {
        if self.phase == 0 {
            self.open(path)?;
            self.phase = 1;
        }
        if self.state() != State::Closed {
            return Ok(None);
        }
        let why = self.why();
        if why.is_empty() {
            return Err("closed, and no word why".to_string());
        }
        if self.send(b"late") || self.unsent() != 0 {
            return Err("a closed socket takes a message".to_string());
        }
        Ok(Some(why))
    }

    // Closed with a reason that says `says`, after exactly these messages
    fn ends(&mut self, path: &str, messages: &[&[u8]], says: &str) -> Result<Option<()>, String> {
        let why = match self.closed(path)? {
            Some(w) => w,
            None => return Ok(None),
        };
        for i in 0..messages.len() {
            match self.next() {
                Some(m) => {
                    if m != messages[i] {
                        return Err(format!("message {} is another, of {} bytes", i, m.len()));
                    }
                }
                None => return Err(format!("only {} of {} messages can be read ({})", i, messages.len(), why)),
            }
        }
        if let Some(m) = self.next() {
            return Err(format!("one message too many, of {} bytes", m.len()));
        }
        if !why.contains(says) {
            return Err(format!("why says: {}", why));
        }
        Ok(Some(()))
    }

    fn run_case(&mut self) -> Result<Option<()>, String> {
        match self.case {
            0 => {
                let none = [
                    "", "http://a/", "ws://", "ws:///x", "ws://a:/", "ws://a:0/", "ws://a:65536/", "ws://a b/", "ws://a/\r\nX: y", "ws://::1/",
                    "ws://u@a/", "ws://a/#b",
                ];
                for url in none.iter() {
                    if Socket::open(url).is_ok() {
                        return Err(format!("taken: {:?}", url));
                    }
                }
                if !HAS_WSS && Socket::open("wss://127.0.0.1/").is_ok() {
                    return Err("wss is taken where it cannot be done".to_string());
                }
                Ok(Some(()))
            }
            1 => {
                if !self.ready("/echo")? {
                    return Ok(None);
                }
                if self.phase == 1 {
                    for n in SIZES.iter() {
                        if !self.send(&pattern(*n)) {
                            return Err(format!("{} bytes are not taken: {}", n, self.why()));
                        }
                    }
                    self.phase = 2;
                }
                while let Some(m) = self.next() {
                    if m != pattern(SIZES[self.count]) {
                        return Err(format!("for {} bytes came {} others", SIZES[self.count], m.len()));
                    }
                    self.count += 1;
                    if self.count == SIZES.len() {
                        return Ok(Some(()));
                    }
                }
                Ok(None)
            }
            2 => {
                if !self.ready("/echo")? {
                    return Ok(None);
                }
                if self.phase == 1 {
                    for i in 0..1000 {
                        if !self.send(&numbered(i)) {
                            return Err(format!("message {} is not taken: {}", i, self.why()));
                        }
                    }
                    self.phase = 2;
                }
                while let Some(m) = self.next() {
                    if m != numbered(self.count) {
                        return Err(format!("message {} is another", self.count));
                    }
                    self.count += 1;
                }
                Ok(if self.count == 1000 && self.unsent() == 0 { Some(()) } else { None })
            }
            3 => {
                if !self.ready("/fragments")? {
                    return Ok(None);
                }
                while let Some(m) = self.next() {
                    let good = if self.count == 0 { m == pattern(7000) } else { m == b"pong ok" };
                    if !good {
                        return Err(format!("message {} is another, of {} bytes", self.count, m.len()));
                    }
                    self.count += 1;
                    if self.count == 2 {
                        return Ok(Some(()));
                    }
                }
                Ok(None)
            }
            4 => {
                let big = pattern(65536);
                self.ends("/close", &[b"first", &big, b"last"], "4001")
            }
            5 => self.ends("/vanish", &[b"hello"], ""),
            6 => {
                let dead = self.dead.clone();
                self.ends(&dead, &[], "")
            }
            7 => self.ends("/404", &[], if BROWSER { "" } else { "404" }),
            8 => {
                if self.phase == 1 && self.state() == State::Open {
                    return Err("it opened".to_string());
                }
                self.ends("/badaccept", &[], "")
            }
            9 => self.ends("/toolong", &[b"first"], "too long"),
            10 => self.ends("/toolongparts", &[b"first"], "too long"),
            11 => self.ends("/text", &[b"first"], "text"),
            12 => {
                let why = match self.closed("/flood")? {
                    Some(w) => w,
                    None => return Ok(None),
                };
                let mut read = 0;
                while let Some(m) = self.next() {
                    if m != pattern(65536) {
                        return Err("another message".to_string());
                    }
                    read += 1;
                }
                if read != 64 || !why.contains("unread") {
                    return Err(format!("{} messages of 65536 bytes can be read, why says: {}", read, why));
                }
                Ok(Some(()))
            }
            13 => {
                if !self.ready("/deaf")? {
                    return Ok(None);
                }
                let message = pattern(65536);
                for _ in 0..16 {
                    self.count += 1;
                    if !self.send(&message) {
                        let why = self.why();
                        if self.state() != State::Closed || !why.contains("unsent") {
                            return Err(format!("message {} is not taken: {}", self.count, why));
                        }
                        return Ok(Some(()));
                    }
                    if self.unsent() > 1024 * 1024 + 1024 {
                        return Err(format!("{} bytes unsent", self.unsent()));
                    }
                }
                if self.count > 2000 {
                    return Err("128 MB were taken".to_string());
                }
                Ok(None)
            }
            14 => {
                if !self.ready("/deaf")? {
                    return Ok(None);
                }
                // queued until half of what may wait does not leave any more: then dropped, still open
                if self.unsent() < 512 * 1024 {
                    if !self.send(&pattern(65536)) {
                        return Err(format!("not taken: {}", self.why()));
                    }
                    self.count += 1;
                    self.mark = Instant::now();
                } else if self.mark.elapsed() > Duration::from_millis(200) {
                    self.close();
                    return Ok(Some(()));
                }
                Ok(None)
            }
            _ => {
                match self.phase {
                    // dropped at once, before anything has happened
                    0 => {
                        for path in ["/slow", "/late"].iter() {
                            self.open(path)?;
                            if self.state() != State::Opening || self.send(b"early") || self.next().is_some() || !self.why().is_empty() {
                                return Err("an opening socket behaves like another".to_string());
                            }
                            self.close();
                        }
                        self.open("/slow")?;
                        self.mark = Instant::now();
                        self.phase = 1;
                    }
                    // dropped while the request waits for its answer
                    1 => {
                        if self.state() != State::Opening {
                            return Err("open without an answer".to_string());
                        }
                        if self.mark.elapsed() > Duration::from_millis(200) {
                            self.close();
                            self.open("/drop")?;
                            self.phase = 2;
                        }
                    }
                    2 => match self.state() {
                        State::Open => {
                            if !self.send(b"bye") {
                                return Err("not taken".to_string());
                            }
                            self.close();
                            self.mark = Instant::now();
                            self.phase = 3;
                        }
                        State::Closed => return Err(format!("closed: {}", self.why())),
                        State::Opening => {}
                    },
                    // the /late server answers meanwhile
                    _ => {
                        if self.mark.elapsed() > Duration::from_millis(600) {
                            return Ok(Some(()));
                        }
                    }
                }
                Ok(None)
            }
        }
    }

    // One turn of the loop: Some(the exit status) when all is done
    fn step(&mut self) -> Option<i32> {
        if self.case < CASES.len() {
            let mut verdict: Verdict = match self.run_case() {
                Ok(Some(())) => Some(Ok(())),
                Ok(None) => None,
                Err(e) => Some(Err(e)),
            };
            if verdict.is_none() && self.since.elapsed() > PATIENCE {
                verdict = fail("nothing more happens");
            }
            if let Some(v) = verdict {
                match v {
                    Ok(()) => println!("PASS {}", CASES[self.case]),
                    Err(e) => {
                        println!("FAIL {}: {}", CASES[self.case], e);
                        self.failed += 1;
                    }
                }
                self.close();
                self.case += 1;
                self.phase = 0;
                self.count = 0;
                self.since = Instant::now();
            }
            return None;
        }
        let ms = self.worst.as_micros() as f64 / 1000.0;
        let during = CASES[self.worst_case];
        if self.worst > SLOWEST {
            println!("FAIL no call took longer than 20 ms: {} took {:.1} ms ({})", self.worst_call, ms, during);
            self.failed += 1;
        } else {
            println!("PASS no call took longer than 20 ms (the longest: {}, {:.1} ms, {})", self.worst_call, ms, during);
        }
        println!("{}", if self.failed == 0 { "ALL PASS" } else { "FAILED" });
        Some(if self.failed == 0 { 0 } else { 1 })
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    let mut probe = Probe::new();
    loop {
        if let Some(status) = probe.step() {
            std::process::exit(status);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static PROBE: std::cell::RefCell<Option<Probe>> = std::cell::RefCell::new(None);
}

#[cfg(target_arch = "wasm32")]
fn main() {
    PROBE.with(|p| *p.borrow_mut() = Some(Probe::new()));
}

// -1: call again; else the exit status
#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn net_probe_step() -> i32 {
    PROBE.with(|p| match p.borrow_mut().as_mut() {
        Some(probe) => probe.step().unwrap_or(-1),
        None => 1,
    })
}
