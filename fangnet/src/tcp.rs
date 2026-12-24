// The socket of Linux, over std's TcpStream (RFC 6455, the client's side): open() connects, and from then on the stream does not block;
// every call moves what has come and what waits to go. Nothing happens between calls. No TLS, so no wss. The Rattle compiler builds this
// file too.

use super::{State, Url, LEAST_COST, MOST_MESSAGE, MOST_UNSENT, MOST_WAITING};
use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const CONNECT: Duration = Duration::from_secs(3);
const ANSWER: Duration = Duration::from_secs(30); // to the upgrade
const MOST_HEAD: usize = 8192; // the bytes of the server's answer to the upgrade
const READS: usize = 32; // of 16 KB each: what one call reads at most

const CONTINUATION: u8 = 0;
const TEXT: u8 = 1;
const BINARY: u8 = 2;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;

// close codes
const NORMAL: u16 = 1000;
const PROTOCOL: u16 = 1002;
const UNWANTED: u16 = 1003;
const TOO_BIG: u16 = 1009;

pub struct Socket {
    stream: Option<TcpStream>, // None once closed
    state: State,
    why: String,
    accept: String,  // what the server has to answer to our key
    inbox: Vec<u8>,  // read and not yet understood
    out: Vec<u8>,    // to be written
    part: Vec<u8>,   // the message that is being put together
    parts: bool,     // one is
    got: VecDeque<Vec<u8>>,
    waiting: usize, // what `got` counts for
    mask: u32,
    since: Instant,
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    let mut all = data.to_vec();
    all.push(0x80);
    while all.len() % 64 != 56 {
        all.push(0);
    }
    let bits = (data.len() as u64) * 8;
    for i in 0..8 {
        all.push((bits >> (56 - 8 * i)) as u8);
    }
    let mut w = [0u32; 80];
    for block in 0..all.len() / 64 {
        for i in 0..16 {
            let p = 64 * block + 4 * i;
            w[i] = (all[p] as u32) << 24 | (all[p + 1] as u32) << 16 | (all[p + 2] as u32) << 8 | all[p + 3] as u32;
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let mut v = h;
        for i in 0..80 {
            let (f, k) = if i < 20 {
                ((v[1] & v[2]) | (!v[1] & v[3]), 0x5a827999)
            } else if i < 40 {
                (v[1] ^ v[2] ^ v[3], 0x6ed9eba1)
            } else if i < 60 {
                ((v[1] & v[2]) | (v[1] & v[3]) | (v[2] & v[3]), 0x8f1bbcdc)
            } else {
                (v[1] ^ v[2] ^ v[3], 0xca62c1d6)
            };
            let t = v[0].rotate_left(5).wrapping_add(f).wrapping_add(v[4]).wrapping_add(k).wrapping_add(w[i]);
            v = [t, v[0], v[1].rotate_left(30), v[2], v[3]];
        }
        for i in 0..5 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    let mut out = [0u8; 20];
    for i in 0..20 {
        out[i] = (h[i / 4] >> (24 - 8 * (i % 4))) as u8;
    }
    out
}

fn base64(data: &[u8]) -> String {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0;
    while i < data.len() {
        let n = if data.len() - i < 3 { data.len() - i } else { 3 };
        let mut v: u32 = 0;
        for k in 0..3 {
            v <<= 8;
            if k < n {
                v |= data[i + k] as u32;
            }
        }
        for k in 0..4 {
            out.push(if k <= n { letters[((v >> (18 - 6 * k)) & 63) as usize] as char } else { '=' });
        }
        i += 3;
    }
    out
}

fn connect(host: &str, port: u16) -> Option<TcpStream> {
    let bare = if host.starts_with('[') { &host[1..host.len() - 1] } else { host };
    let addresses = match (bare, port).to_socket_addrs() {
        Ok(a) => a,
        Err(_) => return None,
    };
    for address in addresses {
        if let Ok(stream) = TcpStream::connect_timeout(&address, CONNECT) {
            if stream.set_nonblocking(true).is_ok() && stream.set_nodelay(true).is_ok() {
                return Some(stream);
            }
        }
    }
    None
}

impl Socket {
    pub fn open(_url: &str, url: Url) -> Result<Socket, String> {
        if url.secure {
            return Err("no wss on this platform".to_string());
        }
        let nanos = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(d) => d.as_nanos() as u64,
            Err(_) => 0,
        };
        // neither key nor mask has to be unguessable here: no page's script chooses what is sent
        let mut key = [0u8; 16];
        for i in 0..16 {
            key[i] = (nanos >> (8 * (i % 8))) as u8 ^ (i as u8).wrapping_mul(37);
        }
        let key = base64(&key);
        let mut both = key.clone();
        both.push_str("258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
        let mut socket = Socket {
            stream: connect(&url.host, url.port),
            state: State::Opening,
            why: String::new(),
            accept: base64(&sha1(both.as_bytes())),
            inbox: Vec::new(),
            out: Vec::new(),
            part: Vec::new(),
            parts: false,
            got: VecDeque::new(),
            waiting: 0,
            mask: nanos as u32,
            since: Instant::now(),
        };
        if socket.stream.is_none() {
            socket.end("could not connect");
            return Ok(socket);
        }
        let request = format!(
            "GET {} HTTP/1.1\r\nHost: {}:{}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n\r\n",
            url.path, url.host, url.port, key
        );
        socket.out.extend_from_slice(request.as_bytes());
        socket.flush();
        Ok(socket)
    }

    pub fn state(&mut self) -> State {
        self.pump();
        self.state
    }

    pub fn why(&self) -> String {
        self.why.clone()
    }

    pub fn send(&mut self, message: &[u8]) -> bool {
        self.pump();
        if self.state != State::Open || !self.frame(BINARY, message) {
            return false;
        }
        self.flush();
        true
    }

    pub fn next(&mut self) -> Option<Vec<u8>> {
        if self.got.is_empty() {
            self.pump();
        }
        let message = self.got.pop_front()?;
        self.waiting -= message.len().max(LEAST_COST);
        Some(message)
    }

    pub fn unsent(&self) -> usize {
        if self.state == State::Open {
            self.out.len()
        } else {
            0
        }
    }

    fn end(&mut self, why: &str) {
        self.state = State::Closed;
        self.why = why.to_string();
        if let Some(stream) = &self.stream {
            let _ = stream.shutdown(Shutdown::Both);
        }
        self.stream = None;
        self.inbox = Vec::new();
        self.out = Vec::new();
        self.part = Vec::new();
    }

    // Tells the server, as far as that goes without waiting, and ends
    fn fail(&mut self, code: u16, why: &str) {
        self.close_frame(code);
        self.flush();
        self.end(why);
    }

    fn close_frame(&mut self, code: u16) {
        let body = [(code >> 8) as u8, code as u8];
        self.append(CLOSE, &body);
    }

    // One frame behind what waits to go, masked as a client's have to be, each with another mask
    fn append(&mut self, opcode: u8, body: &[u8]) {
        let n = body.len();
        self.out.push(0x80 | opcode);
        if n < 126 {
            self.out.push(0x80 | n as u8);
        } else if n < 65536 {
            self.out.push(0x80 | 126);
            self.out.push((n >> 8) as u8);
            self.out.push(n as u8);
        } else {
            self.out.push(0x80 | 127);
            for i in 0..8 {
                self.out.push(((n as u64) >> (56 - 8 * i)) as u8);
            }
        }
        // an odd factor gives another mask for every count
        self.mask = self.mask.wrapping_add(1);
        let m = self.mask.wrapping_mul(0x9e3779b1);
        let mask = [(m >> 24) as u8, (m >> 16) as u8, (m >> 8) as u8, m as u8];
        self.out.extend_from_slice(&mask);
        let from = self.out.len();
        self.out.extend_from_slice(body);
        for i in 0..n {
            self.out[from + i] ^= mask[i & 3];
        }
    }

    // False: with this there would be too much unsent, and the socket has closed
    fn frame(&mut self, opcode: u8, body: &[u8]) -> bool {
        if self.out.len() + body.len() > MOST_UNSENT {
            self.fail(NORMAL, "too much unsent");
            return false;
        }
        self.append(opcode, body);
        true
    }

    // As much as the stream takes. A stream that fails here says so to the next read too, which ends the socket
    fn flush(&mut self) {
        let mut done = 0;
        if let Some(stream) = &mut self.stream {
            while done < self.out.len() {
                match stream.write(&self.out[done..]) {
                    Ok(0) => break,
                    Ok(n) => done += n,
                    Err(e) => {
                        if e.kind() != ErrorKind::Interrupted {
                            break;
                        }
                    }
                }
            }
        }
        if done > 0 {
            self.out.drain(..done);
        }
    }

    fn pump(&mut self) {
        if self.state == State::Closed {
            return;
        }
        let mut lost = false;
        let mut buffer = [0u8; 16384];
        if let Some(stream) = &mut self.stream {
            for _ in 0..READS {
                match stream.read(&mut buffer) {
                    Ok(0) => {
                        lost = true;
                        break;
                    }
                    Ok(n) => self.inbox.extend_from_slice(&buffer[..n]),
                    Err(e) => {
                        if e.kind() == ErrorKind::Interrupted {
                            continue;
                        }
                        lost = e.kind() != ErrorKind::WouldBlock;
                        break;
                    }
                }
            }
        }
        if self.state == State::Opening {
            self.answer();
        }
        if self.state == State::Open {
            self.frames();
        }
        if self.state == State::Closed {
            return;
        }
        self.flush();
        if lost {
            let why = if self.state == State::Open { "the connection was lost" } else { "could not connect" };
            self.end(why);
        } else if self.state == State::Opening && self.since.elapsed() > ANSWER {
            self.end("could not connect");
        }
    }

    // The server's answer to the upgrade, once it is all there
    fn answer(&mut self) {
        let mut end = 0;
        while end + 4 <= self.inbox.len() && &self.inbox[end..end + 4] != b"\r\n\r\n" {
            end += 1;
        }
        if end + 4 > self.inbox.len() {
            if self.inbox.len() > MOST_HEAD {
                self.end("the server's answer was not WebSocket");
            }
            return;
        }
        let mut upgrade = false;
        let mut connection = false;
        let mut accept = false;
        let mut uninvited = false;
        let mut status = String::new();
        if let Ok(head) = std::str::from_utf8(&self.inbox[..end]) {
            let mut first = true;
            for line in head.split("\r\n") {
                if first {
                    first = false;
                    if line.starts_with("HTTP/1.1 ") {
                        status.push_str(line[9..].split(' ').next().unwrap_or(""));
                    }
                    continue;
                }
                let colon = match line.find(':') {
                    Some(c) => c,
                    None => continue,
                };
                let name = line[..colon].to_ascii_lowercase();
                let value = line[colon + 1..].trim();
                if name == "upgrade" {
                    upgrade = value.eq_ignore_ascii_case("websocket");
                } else if name == "connection" {
                    connection = value.to_ascii_lowercase().split(',').any(|v| v.trim() == "upgrade");
                } else if name == "sec-websocket-accept" {
                    accept = value == self.accept.as_str();
                } else if name == "sec-websocket-extensions" || name == "sec-websocket-protocol" {
                    uninvited = true; // nothing of the kind was asked for
                }
            }
        }
        if status.len() == 3 && status != "101" {
            let why = format!("the server answered {}", status);
            self.end(&why);
        } else if status == "101" && upgrade && connection && accept && !uninvited {
            self.state = State::Open;
            self.inbox.drain(..end + 4);
        } else {
            self.end("the server's answer was not WebSocket");
        }
    }

    // Every whole frame in the inbox
    fn frames(&mut self) {
        let mut at = 0;
        loop {
            let there = self.inbox.len() - at;
            if there < 2 {
                break;
            }
            let first = self.inbox[at];
            let second = self.inbox[at + 1];
            let opcode = first & 15;
            let fin = first & 0x80 != 0;
            if first & 0x70 != 0 || second & 0x80 != 0 {
                return self.fail(PROTOCOL, "the server broke the protocol");
            }
            let mut head = 2;
            let mut length = (second & 127) as u64;
            if length >= 126 {
                let bytes = if length == 126 { 2 } else { 8 };
                if there < 2 + bytes {
                    break;
                }
                length = 0;
                for i in 0..bytes {
                    length = length << 8 | self.inbox[at + 2 + i] as u64;
                }
                head += bytes;
            }
            if opcode >= CLOSE {
                if !fin || length > 125 || opcode > PONG {
                    return self.fail(PROTOCOL, "the server broke the protocol");
                }
            } else {
                if opcode == TEXT {
                    return self.fail(UNWANTED, "a text message");
                }
                let begins = opcode == BINARY && !self.parts;
                let goes_on = opcode == CONTINUATION && self.parts;
                if !begins && !goes_on {
                    return self.fail(PROTOCOL, "the server broke the protocol");
                }
                if length > (MOST_MESSAGE - self.part.len()) as u64 {
                    return self.fail(TOO_BIG, "a message too long");
                }
            }
            let length = length as usize;
            if there < head + length {
                break;
            }
            let from = at + head;
            at = from + length;
            if opcode == CLOSE {
                let code = if length >= 2 { (self.inbox[from] as u16) << 8 | self.inbox[from + 1] as u16 } else { 0 };
                let why = if code == 0 { "the server closed".to_string() } else { format!("the server closed ({})", code) };
                self.close_frame(if code == 0 { NORMAL } else { code });
                self.flush();
                return self.end(&why);
            } else if opcode == PING {
                let body = self.inbox[from..at].to_vec();
                if !self.frame(PONG, &body) {
                    return;
                }
            } else if opcode != PONG {
                self.part.extend_from_slice(&self.inbox[from..at]);
                self.parts = !fin;
                if fin {
                    let cost = self.part.len().max(LEAST_COST);
                    if self.waiting + cost > MOST_WAITING {
                        return self.fail(NORMAL, "too much unread");
                    }
                    self.waiting += cost;
                    self.got.push_back(self.part.clone());
                    self.part.clear();
                }
            }
        }
        if at > 0 {
            self.inbox.drain(..at);
        }
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        if self.state == State::Open {
            self.close_frame(NORMAL);
            self.flush();
            // what has come is read away: a socket that is closed with bytes unread resets the connection, and the close frame with it
            let mut buffer = [0u8; 16384];
            if let Some(stream) = &mut self.stream {
                for _ in 0..READS {
                    match stream.read(&mut buffer) {
                        Ok(n) if n > 0 => {}
                        _ => break,
                    }
                }
            }
        }
    }
}
