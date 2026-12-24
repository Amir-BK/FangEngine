// The socket of Windows: WinHTTP's own WebSocket, looked up at run time in winhttp.dll (no import library; as pad_win.rs does with
// XInput), with TLS and the system's proxy for wss. TLS certificates are checked as Windows does by default. The calls block, so each
// socket has two threads: one opens the connection and then receives, one sends what the frame loop queues. The frame loop only ever
// takes the lock, for moments. Built by rustc only.
//
// Handles. No handle is used after it was closed, and Windows says of synchronous ones that they are not to be closed while another
// thread is in a call on them. So:
// - While it opens, only the opening thread touches the handles. A socket dropped then lets the pending call end by itself (within
//   WinHTTP's own time limits), after which that thread closes everything.
// - Once open, both threads hold the handles through one Arc, and the last to let go closes them.
// - A server that does not answer our close: the receiving thread makes no receive after LAST_WORD, and ends.
// - One exception: where a receive is still pending PARKED after that, the sending thread closes the WebSocket handle, which is the
//   only way to end it. It has been pending that long, as no other was made; a receiver held up for all of PARKED between its look at
//   the clock and the call would be the case that this does not cover.
// - A thread that is still at work when the program ends is ended with it.

use super::{State, Url, LEAST_COST, MOST_MESSAGE, MOST_UNSENT, MOST_WAITING};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

// winhttp.h
const ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
const FLAG_SECURE: u32 = 0x00800000;
const OPTION_REDIRECT_POLICY: u32 = 88;
const REDIRECT_POLICY_NEVER: u32 = 0;
const OPTION_UPGRADE_TO_WEB_SOCKET: u32 = 114;
const QUERY_STATUS_CODE_AS_NUMBER: u32 = 19 | 0x20000000;
const BINARY_MESSAGE: u32 = 0;
const BINARY_FRAGMENT: u32 = 1;
const UTF8_MESSAGE: u32 = 2;
const UTF8_FRAGMENT: u32 = 3;
const CLOSE: u32 = 4;

// close codes
const NORMAL: u16 = 1000;
const UNWANTED: u16 = 1003;
const TOO_BIG: u16 = 1009;

const DROP_WAITS: Duration = Duration::from_millis(10); // for the close frame to leave, in case the program ends right after
const LAST_WORD: Duration = Duration::from_secs(3); // for the server's close, after ours
const PARKED: Duration = Duration::from_secs(2);

type HINTERNET = usize;

type OpenFn = unsafe extern "system" fn(*const u16, u32, *const u16, *const u16, u32) -> HINTERNET;
type ConnectFn = unsafe extern "system" fn(HINTERNET, *const u16, u16, u32) -> HINTERNET;
type OpenRequestFn = unsafe extern "system" fn(HINTERNET, *const u16, *const u16, *const u16, *const u16, *const *const u16, u32) -> HINTERNET;
type SetOptionFn = unsafe extern "system" fn(HINTERNET, u32, *const u8, u32) -> i32;
type SendRequestFn = unsafe extern "system" fn(HINTERNET, *const u16, u32, *const u8, u32, u32, usize) -> i32;
type ReceiveResponseFn = unsafe extern "system" fn(HINTERNET, *mut u8) -> i32;
type QueryHeadersFn = unsafe extern "system" fn(HINTERNET, u32, *const u16, *mut u8, *mut u32, *mut u32) -> i32;
type CompleteUpgradeFn = unsafe extern "system" fn(HINTERNET, usize) -> HINTERNET;
type SendFn = unsafe extern "system" fn(HINTERNET, u32, *const u8, u32) -> u32;
type ReceiveFn = unsafe extern "system" fn(HINTERNET, *mut u8, u32, *mut u32, *mut u32) -> u32;
type CloseSocketFn = unsafe extern "system" fn(HINTERNET, u16, *const u8, u32) -> u32; // WinHttpWebSocketShutdown and ..Close
type QueryCloseFn = unsafe extern "system" fn(HINTERNET, *mut u16, *mut u8, u32, *mut u32) -> u32;
type CloseHandleFn = unsafe extern "system" fn(HINTERNET) -> i32;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> usize;
    fn GetProcAddress(module: usize, name: *const u8) -> usize;
}

#[derive(Clone, Copy)]
struct Api {
    open: OpenFn,
    connect: ConnectFn,
    open_request: OpenRequestFn,
    set_option: SetOptionFn,
    send_request: SendRequestFn,
    receive_response: ReceiveResponseFn,
    query_headers: QueryHeadersFn,
    complete_upgrade: CompleteUpgradeFn,
    send: SendFn,
    receive: ReceiveFn,
    shutdown: CloseSocketFn, // sends a close frame and does not wait; a receive may be pending
    close: CloseSocketFn,    // answers the server's
    query_close: QueryCloseFn,
    close_handle: CloseHandleFn,
}

fn wide(text: &str) -> Vec<u16> {
    let mut w: Vec<u16> = text.encode_utf16().collect();
    w.push(0);
    w
}

fn find(dll: usize, name: &[u8]) -> Option<usize> {
    // SAFETY: a loaded module and a name that ends in 0
    let f = unsafe { GetProcAddress(dll, name.as_ptr()) };
    if f == 0 {
        None
    } else {
        Some(f)
    }
}

fn load() -> Option<Api> {
    let name = wide("winhttp.dll");
    // SAFETY: a string that ends in 0. The DLL stays loaded for as long as the program runs
    let dll = unsafe { LoadLibraryW(name.as_ptr()) };
    if dll == 0 {
        return None;
    }
    // SAFETY: each is the function of that name, with the signature that winhttp.h gives it
    unsafe {
        Some(Api {
            open: std::mem::transmute::<usize, OpenFn>(find(dll, b"WinHttpOpen\0")?),
            connect: std::mem::transmute::<usize, ConnectFn>(find(dll, b"WinHttpConnect\0")?),
            open_request: std::mem::transmute::<usize, OpenRequestFn>(find(dll, b"WinHttpOpenRequest\0")?),
            set_option: std::mem::transmute::<usize, SetOptionFn>(find(dll, b"WinHttpSetOption\0")?),
            send_request: std::mem::transmute::<usize, SendRequestFn>(find(dll, b"WinHttpSendRequest\0")?),
            receive_response: std::mem::transmute::<usize, ReceiveResponseFn>(find(dll, b"WinHttpReceiveResponse\0")?),
            query_headers: std::mem::transmute::<usize, QueryHeadersFn>(find(dll, b"WinHttpQueryHeaders\0")?),
            complete_upgrade: std::mem::transmute::<usize, CompleteUpgradeFn>(find(dll, b"WinHttpWebSocketCompleteUpgrade\0")?),
            send: std::mem::transmute::<usize, SendFn>(find(dll, b"WinHttpWebSocketSend\0")?),
            receive: std::mem::transmute::<usize, ReceiveFn>(find(dll, b"WinHttpWebSocketReceive\0")?),
            shutdown: std::mem::transmute::<usize, CloseSocketFn>(find(dll, b"WinHttpWebSocketShutdown\0")?),
            close: std::mem::transmute::<usize, CloseSocketFn>(find(dll, b"WinHttpWebSocketClose\0")?),
            query_close: std::mem::transmute::<usize, QueryCloseFn>(find(dll, b"WinHttpWebSocketQueryCloseStatus\0")?),
            close_handle: std::mem::transmute::<usize, CloseHandleFn>(find(dll, b"WinHttpCloseHandle\0")?),
        })
    }
}

// A handle that is closed once: when it is dropped, or before by close()
struct Handle {
    h: HINTERNET,
    close_handle: CloseHandleFn,
    closed: AtomicBool,
}

impl Handle {
    // None for the handle 0, which is how the calls that make one fail
    fn new(api: &Api, h: HINTERNET) -> Option<Handle> {
        if h == 0 {
            None
        } else {
            Some(Handle { h: h, close_handle: api.close_handle, closed: AtomicBool::new(false) })
        }
    }

    fn close(&self) {
        if !self.closed.swap(true, Ordering::SeqCst) {
            // SAFETY: a handle of WinHTTP that has not been closed, as the flag says
            unsafe { (self.close_handle)(self.h) };
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.close();
    }
}

// An open connection; the fields are closed in this order
struct Connection {
    socket: Handle,
    _connect: Handle,
    _session: Handle,
}

#[derive(Clone, Copy)]
enum Farewell {
    Ours(u16),  // our close frame, with this code
    Reply(u16), // the answer to the server's, after which nothing is received
}

struct Inner {
    state: State,
    why: String,
    got: VecDeque<Vec<u8>>,
    waiting: usize, // what `got` counts for
    queue: VecDeque<Vec<u8>>,
    unsent: usize, // of the queue and of what is being sent
    opened: bool,  // the two threads are at work on a connection
    dropped: bool,
    farewell: Option<Farewell>,
    said: bool,          // it has been sent, or will not be
    last: Option<Instant>, // after this no receive is made
    receiver_done: bool, // no receive is pending or will be made
}

impl Inner {
    // Closes, if not closed yet: nothing more goes out but the farewell
    fn end(&mut self, why: &str, farewell: Option<Farewell>) {
        if self.state == State::Closed {
            return;
        }
        self.state = State::Closed;
        self.why = why.to_string();
        self.queue.clear();
        self.unsent = 0;
        self.farewell = farewell;
    }
}

struct Shared {
    inner: Mutex<Inner>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn end(&self, why: &str, farewell: Option<Farewell>) {
        self.lock().end(why, farewell);
        self.changed.notify_all();
    }

    fn dropped(&self) -> bool {
        self.lock().dropped
    }
}

pub struct Socket {
    shared: Arc<Shared>,
}

// The upgrade, up to the open WebSocket. Every handle made on the way belongs to this thread alone
fn connect(api: &Api, url: &Url, shared: &Shared) -> Result<Connection, String> {
    let failed = || "could not connect".to_string();
    let agent = wide("fangnet");
    let none = std::ptr::null(); // no proxy named: the access type says where it comes from
    // SAFETY: a string that ends in 0, and null where nothing is meant
    let session = Handle::new(api, unsafe { (api.open)(agent.as_ptr(), ACCESS_TYPE_AUTOMATIC_PROXY, none, none, 0) }).ok_or_else(failed)?;
    let host = wide(&url.host);
    // SAFETY: a session and a string that ends in 0
    let server = Handle::new(api, unsafe { (api.connect)(session.h, host.as_ptr(), url.port, 0) }).ok_or_else(failed)?;
    let get = wide("GET");
    let path = wide(&url.path);
    let flags = if url.secure { FLAG_SECURE } else { 0 };
    let types = std::ptr::null();
    // SAFETY: a connection, strings that end in 0, and null where the defaults are meant
    let opened = unsafe { (api.open_request)(server.h, get.as_ptr(), path.as_ptr(), none, none, types, flags) };
    let request = Handle::new(api, opened).ok_or_else(failed)?;
    let never = REDIRECT_POLICY_NEVER.to_ne_bytes();
    // SAFETY: a request; the option's value is a DWORD of 4 bytes
    unsafe { (api.set_option)(request.h, OPTION_REDIRECT_POLICY, never.as_ptr(), 4) };
    // SAFETY: a request; this option has no value
    if unsafe { (api.set_option)(request.h, OPTION_UPGRADE_TO_WEB_SOCKET, std::ptr::null(), 0) } == 0 || shared.dropped() {
        return Err(failed());
    }
    // SAFETY: a request without headers or a body of our own
    if unsafe { (api.send_request)(request.h, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) } == 0 || shared.dropped() {
        return Err(failed());
    }
    // SAFETY: a request that has been sent
    if unsafe { (api.receive_response)(request.h, std::ptr::null_mut()) } == 0 || shared.dropped() {
        return Err(failed());
    }
    let mut status = 0u32;
    let mut length = 4u32;
    // SAFETY: the number is a DWORD, and `length` says so
    let told = unsafe {
        let number = &mut status as *mut u32 as *mut u8;
        (api.query_headers)(request.h, QUERY_STATUS_CODE_AS_NUMBER, std::ptr::null(), number, &mut length, std::ptr::null_mut())
    };
    if told != 0 && status != 101 {
        return Err(format!("the server answered {}", status));
    }
    // SAFETY: a request whose response has been received
    let upgraded = unsafe { (api.complete_upgrade)(request.h, 0) };
    let socket = Handle::new(api, upgraded).ok_or_else(|| "the server's answer was not WebSocket".to_string())?;
    Ok(Connection { socket: socket, _connect: server, _session: session })
}

// Receives until the connection ends. A socket that gives up on what comes still receives, and throws it away, until the server's close:
// a handle that is closed right after the shutdown may take the close frame with it
fn receive(api: &Api, connection: &Connection, shared: &Shared) {
    let mut buffer = vec![0u8; 16384];
    let mut part: Vec<u8> = Vec::new();
    let mut given_up = false;
    loop {
        let last = shared.lock().last;
        if connection.socket.closed.load(Ordering::SeqCst) || last.is_some_and(|t| Instant::now() >= t) {
            return shared.end("the connection was lost", None);
        }
        let mut n = 0u32;
        let mut kind = 0u32;
        // SAFETY: an open WebSocket, on which only this thread receives, and a buffer of the length given
        let error = unsafe { (api.receive)(connection.socket.h, buffer.as_mut_ptr(), buffer.len() as u32, &mut n, &mut kind) };
        if error != 0 {
            return shared.end("the connection was lost", None);
        }
        let mut refused: Option<(&str, u16)> = None;
        if kind == BINARY_MESSAGE || kind == BINARY_FRAGMENT {
            if given_up {
                continue;
            }
            if n as usize > MOST_MESSAGE - part.len() {
                refused = Some(("a message too long", TOO_BIG));
            } else {
                part.extend_from_slice(&buffer[..n as usize]);
                if kind == BINARY_MESSAGE {
                    let message = std::mem::take(&mut part);
                    let mut inner = shared.lock();
                    if inner.state == State::Open {
                        let cost = message.len().max(LEAST_COST);
                        if inner.waiting + cost > MOST_WAITING {
                            refused = Some(("too much unread", NORMAL));
                        } else {
                            inner.waiting += cost;
                            inner.got.push_back(message);
                        }
                    }
                }
            }
        } else if kind == UTF8_MESSAGE || kind == UTF8_FRAGMENT {
            if given_up {
                continue;
            }
            refused = Some(("a text message", UNWANTED));
        } else if kind == CLOSE {
            let mut code = 0u16;
            let mut reason = [0u8; 123];
            let mut used = 0u32;
            // SAFETY: a WebSocket that has received a close, and room for the longest reason there is
            let told = unsafe { (api.query_close)(connection.socket.h, &mut code, reason.as_mut_ptr(), reason.len() as u32, &mut used) };
            // (1005: the close frame had no code)
            let why = if told != 0 || code == 1005 { "the server closed".to_string() } else { format!("the server closed ({})", code) };
            return shared.end(&why, Some(Farewell::Reply(NORMAL)));
        } else {
            return shared.end("the connection was lost", None);
        }
        if let Some((why, code)) = refused {
            given_up = true;
            part = Vec::new();
            shared.end(why, Some(Farewell::Ours(code)));
        }
    }
}

// Sends what is queued, then the farewell, and sees to it that the receiving ends
fn send(api: Api, connection: Arc<Connection>, shared: Arc<Shared>) {
    let mut broken = false;
    let mut inner = shared.lock();
    loop {
        if let Some(message) = inner.queue.pop_front() {
            drop(inner);
            // (an empty message goes with a null pointer: an empty vector's own is refused)
            let data = if message.is_empty() { std::ptr::null() } else { message.as_ptr() };
            // SAFETY: an open WebSocket, on which only this thread sends, and a message of the length given
            let error = unsafe { (api.send)(connection.socket.h, BINARY_MESSAGE, data, message.len() as u32) };
            inner = shared.lock();
            inner.unsent = inner.unsent.saturating_sub(message.len());
            if error != 0 {
                // the receiving thread knows more about why, and may have messages from before the end to read
                broken = true;
                inner.queue.clear();
                inner.unsent = 0;
                break;
            }
            continue;
        }
        if inner.farewell.is_some() || inner.receiver_done {
            break;
        }
        inner = shared.changed.wait(inner).unwrap_or_else(|e| e.into_inner());
    }
    let farewell = inner.farewell;
    drop(inner);
    if !broken {
        // SAFETY: an open WebSocket; this thread alone sends, and a reply comes only when the other has stopped receiving
        unsafe {
            match farewell {
                Some(Farewell::Ours(code)) => (api.shutdown)(connection.socket.h, code, std::ptr::null(), 0),
                Some(Farewell::Reply(code)) => (api.close)(connection.socket.h, code, std::ptr::null(), 0),
                None => 0,
            };
        }
    }
    let mut inner = shared.lock();
    inner.said = true;
    shared.changed.notify_all();
    if farewell.is_none() && !broken {
        return;
    }
    let last = Instant::now() + LAST_WORD;
    inner.last = Some(last);
    let until = last + PARKED;
    while !inner.receiver_done {
        let now = Instant::now();
        if now >= until {
            inner.end("the connection was lost", None);
            drop(inner);
            connection.socket.close(); // ends the other's receive
            return;
        }
        inner = shared.changed.wait_timeout(inner, until - now).unwrap_or_else(|e| e.into_inner()).0;
    }
}

// The life of a connection, on the thread that receives
fn run(url: Url, shared: Arc<Shared>) {
    let api = match load() {
        Some(a) => a,
        None => return shared.end("could not connect", None),
    };
    let connection = match connect(&api, &url, &shared) {
        Ok(c) => Arc::new(c),
        Err(why) => return shared.end(&why, None),
    };
    {
        let mut inner = shared.lock();
        inner.opened = true;
        if inner.dropped {
            inner.farewell = Some(Farewell::Ours(NORMAL)); // dropped as it opened: the server is still told
        } else {
            inner.state = State::Open;
        }
    }
    let other = (connection.clone(), shared.clone());
    if std::thread::Builder::new().name("fangnet send".to_string()).spawn(move || send(api, other.0, other.1)).is_err() {
        return shared.end("could not connect", None);
    }
    receive(&api, &connection, &shared);
    shared.lock().receiver_done = true;
    shared.changed.notify_all();
}

impl Socket {
    pub fn open(_url: &str, url: Url) -> Result<Socket, String> {
        let inner = Inner {
            state: State::Opening,
            why: String::new(),
            got: VecDeque::new(),
            waiting: 0,
            queue: VecDeque::new(),
            unsent: 0,
            opened: false,
            dropped: false,
            farewell: None,
            said: false,
            last: None,
            receiver_done: false,
        };
        let shared = Arc::new(Shared { inner: Mutex::new(inner), changed: Condvar::new() });
        let theirs = shared.clone();
        if std::thread::Builder::new().name("fangnet".to_string()).spawn(move || run(url, theirs)).is_err() {
            shared.end("could not connect", None);
        }
        Ok(Socket { shared: shared })
    }

    pub fn state(&mut self) -> State {
        self.shared.lock().state
    }

    pub fn why(&self) -> String {
        self.shared.lock().why.clone()
    }

    pub fn send(&mut self, message: &[u8]) -> bool {
        let copy = if message.len() <= MOST_UNSENT { message.to_vec() } else { Vec::new() };
        let mut inner = self.shared.lock();
        if inner.state != State::Open {
            return false;
        }
        let taken = inner.unsent + message.len() <= MOST_UNSENT;
        if taken {
            inner.unsent += copy.len();
            inner.queue.push_back(copy);
        } else {
            inner.end("too much unsent", Some(Farewell::Ours(NORMAL)));
        }
        drop(inner);
        self.shared.changed.notify_all();
        taken
    }

    pub fn next(&mut self) -> Option<Vec<u8>> {
        let mut inner = self.shared.lock();
        let message = inner.got.pop_front()?;
        inner.waiting -= message.len().max(LEAST_COST);
        Some(message)
    }

    pub fn unsent(&self) -> usize {
        self.shared.lock().unsent
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        let mut inner = self.shared.lock();
        inner.dropped = true;
        inner.got.clear();
        inner.waiting = 0;
        let open = inner.state == State::Open;
        if open {
            // what is queued still goes, then the close frame
            inner.farewell = Some(Farewell::Ours(NORMAL));
        }
        inner.state = State::Closed;
        self.shared.changed.notify_all();
        // (by sleeping: a condition variable's time limit ends with the system's next tick, up to 16 ms later)
        let until = Instant::now() + DROP_WAITS;
        while open && !inner.said && Instant::now() < until {
            drop(inner);
            std::thread::sleep(Duration::from_millis(1));
            inner = self.shared.lock();
        }
    }
}
