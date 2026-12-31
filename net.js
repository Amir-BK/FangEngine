// The page's side of fangnet's web.rs: WebSockets by number. What comes is queued here until the program fetches it, a message at a time,
// within fangnet's limits (lib.rs): past one, and at a text message, the socket is closed. No DOM here: tools/check-net.sh runs it under
// node, which has a WebSocket of its own.

const OPENING = 0, OPEN = 1, CLOSED = 2;
const MOST_MESSAGE = 65536;
const MOST_WAITING = 4 * 1024 * 1024;
const MOST_UNSENT = 1024 * 1024;
const LEAST_COST = 16; // what a shorter message counts for in MOST_WAITING
const NORMAL = 1000; // the one close code of the protocol's own that a script may send

// Socket: the WebSocket to use. Returns { imports, attach(memory) }: the imports go into the module "fang".
export function createNet({ Socket = globalThis.WebSocket } = {}) {
  let memory = null;
  let next = 1;
  const sockets = new Map();
  const bytes = (ptr, length) => new Uint8Array(memory.buffer, ptr >>> 0, length >>> 0);

  function close(s) {
    try {
      s.socket?.close(NORMAL);
    } catch (e) {
      console.warn(`closing a socket: ${e.message}`);
    }
  }
  function end(s, why) {
    if (s.state === CLOSED) return;
    s.state = CLOSED;
    s.why = why;
    close(s);
  }
  function take(s, data) {
    if (s.state !== OPEN) return;
    if (typeof data === 'string') return end(s, 'a text message');
    if (data.byteLength > MOST_MESSAGE) return end(s, 'a message too long');
    const cost = Math.max(data.byteLength, LEAST_COST);
    if (s.waiting + cost > MOST_WAITING) return end(s, 'too much unread');
    s.waiting += cost;
    s.got.push(new Uint8Array(data));
  }

  function open(url) {
    const s = { socket: null, state: OPENING, why: '', got: [], waiting: 0 };
    try {
      s.socket = new Socket(url);
    } catch (e) {
      // ws:// from a page of https://, say
      console.warn(`no socket to ${url}: ${e.message}`);
      end(s, 'could not connect');
      return s;
    }
    s.socket.binaryType = 'arraybuffer';
    s.socket.onopen = () => {
      if (s.state === OPENING) s.state = OPEN;
    };
    s.socket.onmessage = (e) => take(s, e.data);
    s.socket.onerror = () => {
      if (s.state === OPENING) end(s, 'could not connect'); // (of an open one, onclose says more)
    };
    s.socket.onclose = (e) => {
      if (s.state === CLOSED) return;
      if (s.state === OPENING) s.why = 'could not connect';
      else if (e.code === 1006) s.why = 'the connection was lost';
      else s.why = e.code === 1005 ? 'the server closed' : `the server closed (${e.code})`; // (1005: the close frame had no code)
      s.state = CLOSED;
    };
    return s;
  }

  const imports = {
    net_open(ptr, length) {
      const id = next++;
      sockets.set(id, open(new TextDecoder().decode(bytes(ptr, length).slice())));
      return id;
    },
    net_state: (id) => sockets.get(id)?.state ?? CLOSED,
    net_send(id, ptr, length) {
      const s = sockets.get(id);
      if (s?.state !== OPEN || s.socket.readyState !== 1) return 0;
      if (s.socket.bufferedAmount + (length >>> 0) > MOST_UNSENT) {
        end(s, 'too much unsent');
        return 0;
      }
      s.socket.send(bytes(ptr, length).slice());
      return 1;
    },
    net_next(id, ptr, capacity) {
      const s = sockets.get(id);
      const message = s?.got[0];
      if (!message) return -1;
      if (message.length <= capacity >>> 0) {
        bytes(ptr, message.length).set(message);
        s.got.shift();
        s.waiting -= Math.max(message.length, LEAST_COST);
      }
      return message.length;
    },
    net_unsent(id) {
      const s = sockets.get(id);
      return s?.state === OPEN ? s.socket.bufferedAmount : 0;
    },
    net_why(id, ptr, capacity) {
      const text = new TextEncoder().encode(sockets.get(id)?.why ?? '').subarray(0, capacity >>> 0);
      bytes(ptr, text.length).set(text);
      return text.length;
    },
    net_close(id) {
      const s = sockets.get(id);
      if (s && s.state !== CLOSED) close(s);
      sockets.delete(id);
    },
  };

  return {
    imports,
    attach(wasmMemory) {
      memory = wasmMemory;
    },
  };
}
