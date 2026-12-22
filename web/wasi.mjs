// The part of wasi_snapshot_preview1 that worldvk.wasm needs, by hand: clocks, random numbers, arguments and environment, stdout and
// stderr a line at a time, and a read-only file system in memory. Anything else the program asks for answers ENOSYS.
// No DOM here: tools/check-web-host.mjs runs it under node.

const OK = 0, EBADF = 8, EINVAL = 28, ENOENT = 44, ENOSYS = 52, EROFS = 69;
const DIRECTORY = 3, REGULAR = 4;
const ROOT = 3; // the one preopened directory, "/"
const O_CREAT = 1, O_TRUNC = 8;
const FD_WRITE_RIGHT = 64n;
const ALL_RIGHTS = 0x3fffffffn; // every right of preview1: the C library asks a directory for them before it opens in it

export class Exit extends Error {
  constructor(code) {
    super(`the program exited with code ${code}`);
    this.code = code;
  }
}

// env, args: what the program sees. files: Map of path (no leading slash) to Uint8Array. out, err: called with one line.
export function createWasi({ env = {}, args = ['worldvk'], files = new Map(), out = console.log, err = console.error } = {}) {
  let memory = null;
  const open = new Map(); // fd -> { data, at }
  let nextFd = ROOT + 1;
  const encoder = new TextEncoder();
  const view = () => new DataView(memory.buffer); // made anew each time: the buffer changes when the memory grows
  const bytes = (ptr, length) => new Uint8Array(memory.buffer, ptr >>> 0, length >>> 0);
  const string = (ptr, length) => new TextDecoder().decode(bytes(ptr, length).slice());

  const streams = [null, sink(out), sink(err)];
  function sink(say) {
    const decoder = new TextDecoder();
    let pending = '';
    return {
      write(chunk) {
        const lines = (pending + decoder.decode(chunk, { stream: true })).split('\n');
        pending = lines.pop();
        for (const line of lines) say(line);
      },
      flush() {
        if (pending) say(pending);
        pending = '';
      },
    };
  }

  const environ = () => Object.entries(env).map(([k, v]) => `${k}=${v}`);
  function sizes(list, countPtr, sizePtr) {
    view().setUint32(countPtr, list.length, true);
    view().setUint32(sizePtr, list.reduce((n, s) => n + encoder.encode(s).length + 1, 0), true);
    return OK;
  }
  function strings(list, pointers, buffer) {
    for (const s of list) {
      const b = encoder.encode(s);
      view().setUint32(pointers, buffer, true);
      bytes(buffer, b.length).set(b);
      view().setUint8(buffer + b.length, 0);
      pointers += 4;
      buffer += b.length + 1;
    }
    return OK;
  }

  // a path under the preopened directory, as the files map knows it
  function normal(path) {
    const parts = [];
    for (const p of path.split('/')) {
      if (p === '..') parts.pop();
      else if (p !== '' && p !== '.') parts.push(p);
    }
    return parts.join('/');
  }
  function lookup(path) {
    const data = files.get(path);
    if (data) return { type: REGULAR, data };
    const isDir = path === '' || [...files.keys()].some((k) => k.startsWith(path + '/'));
    return isDir ? { type: DIRECTORY, data: new Uint8Array(0) } : null;
  }
  function filestat(ptr, type, size) {
    bytes(ptr, 64).fill(0);
    view().setUint8(ptr + 16, type);
    view().setBigUint64(ptr + 24, 1n, true); // links
    view().setBigUint64(ptr + 32, BigInt(size), true);
    return OK;
  }
  function vectors(iovs, count) {
    const list = [];
    for (let i = 0; i < count; i++) list.push(bytes(view().getUint32(iovs + 8 * i, true), view().getUint32(iovs + 8 * i + 4, true)));
    return list;
  }

  const functions = {
    args_sizes_get: (countPtr, sizePtr) => sizes(args, countPtr, sizePtr),
    args_get: (pointers, buffer) => strings(args, pointers, buffer),
    environ_sizes_get: (countPtr, sizePtr) => sizes(environ(), countPtr, sizePtr),
    environ_get: (pointers, buffer) => strings(environ(), pointers, buffer),
    clock_time_get(id, _precision, ptr) {
      const ms = id === 0 ? Date.now() : performance.now();
      view().setBigUint64(ptr, BigInt(Math.round(ms * 1e6)), true);
      return OK;
    },
    random_get(ptr, length) {
      const b = bytes(ptr, length);
      for (let at = 0; at < b.length; at += 65536) crypto.getRandomValues(b.subarray(at, at + 65536));
      return OK;
    },
    fd_write(fd, iovs, count, writtenPtr) {
      const s = streams[fd];
      if (!s) return EBADF;
      let n = 0;
      for (const chunk of vectors(iovs, count)) {
        s.write(chunk);
        n += chunk.length;
      }
      view().setUint32(writtenPtr, n, true);
      return OK;
    },
    fd_fdstat_get(fd, ptr) {
      const type = fd < ROOT ? 2 : fd === ROOT ? DIRECTORY : open.get(fd)?.type;
      if (type === undefined) return EBADF;
      bytes(ptr, 24).fill(0);
      view().setUint8(ptr, type);
      view().setBigUint64(ptr + 8, ALL_RIGHTS, true);
      view().setBigUint64(ptr + 16, ALL_RIGHTS, true);
      return OK;
    },
    fd_prestat_get(fd, ptr) {
      if (fd !== ROOT) return EBADF;
      view().setUint32(ptr, 0, true); // a directory
      view().setUint32(ptr + 4, 1, true); // the length of its name
      return OK;
    },
    fd_prestat_dir_name(fd, ptr, length) {
      if (fd !== ROOT || length < 1) return EINVAL;
      view().setUint8(ptr, '/'.charCodeAt(0));
      return OK;
    },
    path_open(dir, _dirflags, pathPtr, pathLength, oflags, rights, _inheriting, _fdflags, fdPtr) {
      if (dir !== ROOT) return EBADF;
      if (oflags & (O_CREAT | O_TRUNC) || BigInt.asUintN(64, rights) & FD_WRITE_RIGHT) return EROFS;
      const found = lookup(normal(string(pathPtr, pathLength)));
      if (!found) return ENOENT;
      open.set(nextFd, { data: found.data, type: found.type, at: 0 });
      view().setUint32(fdPtr, nextFd++, true);
      return OK;
    },
    path_filestat_get(dir, _flags, pathPtr, pathLength, ptr) {
      if (dir !== ROOT) return EBADF;
      const found = lookup(normal(string(pathPtr, pathLength)));
      return found ? filestat(ptr, found.type, found.data.length) : ENOENT;
    },
    fd_filestat_get(fd, ptr) {
      if (fd === ROOT) return filestat(ptr, DIRECTORY, 0);
      const f = open.get(fd);
      return f ? filestat(ptr, f.type, f.data.length) : EBADF;
    },
    fd_read(fd, iovs, count, readPtr) {
      const f = open.get(fd);
      if (!f && fd !== 0) return EBADF;
      let n = 0;
      for (const chunk of vectors(iovs, count)) {
        if (!f) break; // stdin is empty
        const part = f.data.subarray(f.at, f.at + chunk.length);
        chunk.set(part);
        f.at += part.length;
        n += part.length;
      }
      view().setUint32(readPtr, n, true);
      return OK;
    },
    fd_seek(fd, offset, whence, ptr) {
      const f = open.get(fd);
      if (!f) return EBADF;
      const base = whence === 0 ? 0 : whence === 1 ? f.at : f.data.length;
      const at = base + Number(offset);
      if (at < 0) return EINVAL;
      f.at = at;
      view().setBigUint64(ptr, BigInt(at), true);
      return OK;
    },
    fd_close(fd) {
      return open.delete(fd) ? OK : EBADF;
    },
    proc_exit(code) {
      streams[1].flush();
      streams[2].flush();
      throw new Exit(code);
    },
  };

  return {
    functions,
    // the import object for one module: what it asks for of the above, and ENOSYS for the rest
    importsFor(module) {
      const imports = {};
      for (const { module: from, name, kind } of WebAssembly.Module.imports(module)) {
        if (from === 'wasi_snapshot_preview1' && kind === 'function') imports[name] = functions[name] ?? (() => ENOSYS);
      }
      return imports;
    },
    attach(wasmMemory) {
      memory = wasmMemory;
    },
    // what was written without a newline
    flush() {
      streams[1].flush();
      streams[2].flush();
    },
  };
}
