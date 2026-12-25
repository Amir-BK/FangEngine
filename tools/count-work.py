#!/usr/bin/env python3
# Runs a program and counts the instructions it executes itself (not the kernel's), with the processor's counter: no slowdown.
# Usage (Linux): python3 tools/count-work.py OUT PROGRAM [ARG ...]     appends "main N all M" to the file OUT: its first thread, and all threads
#   and children; the program's exit status is kept. With the software Vulkan driver the other threads are the ones that draw.
import ctypes, os, struct, sys
if len(sys.argv) < 3: sys.exit("usage: count-work.py OUT PROGRAM [ARG ...]")
libc = ctypes.CDLL(None, use_errno=True)
def attr(inherit):
    a = bytearray(128)
    struct.pack_into("IIQ", a, 0, 0, 128, 1)  # hardware event, instructions
    struct.pack_into("Q", a, 40, 1 | inherit | 32 | 64 | 4096)  # off until exec; without kernel and hypervisor
    return (ctypes.c_char * 128).from_buffer(a)
ready_r, ready_w = os.pipe()
pid = os.fork()
if pid == 0:
    os.close(ready_w); os.read(ready_r, 1); os.close(ready_r)
    try: os.execvp(sys.argv[2], sys.argv[2:])
    except OSError as e: print(f"count-work.py: {sys.argv[2]}: {e}", file=sys.stderr); os._exit(127)
fds = [libc.syscall(298, attr(i), pid, -1, -1, 8) for i in (0, 2)]
if min(fds) < 0: print("count-work.py: no instruction counter: " + os.strerror(ctypes.get_errno()), file=sys.stderr)
os.close(ready_r); os.write(ready_w, b"x"); os.close(ready_w)
_, st = os.waitpid(pid, 0)
if min(fds) >= 0:
    n = [struct.unpack("Q", os.read(fd, 8))[0] for fd in fds]
    with open(sys.argv[1], "a") as f: f.write(f"main {n[0]} all {n[1]}\n")
sys.exit(os.waitstatus_to_exitcode(st) if os.WIFEXITED(st) else 1)
