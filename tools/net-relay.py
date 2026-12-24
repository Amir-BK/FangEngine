# Lets the probes of tools/check-net.sh in WSL reach net-echo.mjs on Windows, whose firewall lets nothing in from the distro: the server
# dials in (Windows to WSL goes through 127.0.0.1) and waits, and every client is joined to one of those lines. A line is greeted with a
# "+" when it gets here, so that the server drops one that was opened and leads nowhere.
# Usage (in WSL): python3 -B tools/net-relay.py      prints "FRONT n BACK m DEAD k" (clients go to n, the server dials m, k has nobody),
# and ends when the server's lines are all gone, or after two minutes.
import random, selectors, socket, sys, time

ROOM = 65536  # held for one direction: a side that does not read stops the other


class Line:
    def __init__(self, s):
        self.s, self.peer, self.out, self.done, self.shut = s, None, bytearray(), False, False


# a free port below those that either system hands out by itself: Windows must not have another listener on the number
def listen():
    s = socket.socket()
    while True:
        try:
            s.bind(("127.0.0.1", random.randrange(20000, 32000)))
            break
        except OSError:
            pass
    s.listen(64)
    s.setblocking(False)
    return s


def main():
    front, back, free = listen(), listen(), listen()
    dead = free.getsockname()[1]
    free.close()
    print("FRONT", front.getsockname()[1], "BACK", back.getsockname()[1], "DEAD", dead, flush=True)
    idle, waiting, lines = [], [], set()
    select = selectors.DefaultSelector()
    select.register(front, selectors.EVENT_READ, "front")
    select.register(back, selectors.EVENT_READ, "back")
    watched = {}

    def close(line):
        for one in (line, line.peer):
            if one is None or one not in lines:
                continue
            lines.discard(one)
            if one in watched:
                select.unregister(one.s)
                del watched[one]
            one.s.close()
            for where in (idle, waiting):
                if one in where:
                    where.remove(one)

    start, alone, served = time.monotonic(), None, False
    while time.monotonic() - start < 120:
        while idle and waiting:
            a, b = waiting.pop(0), idle.pop(0)
            a.peer, b.peer = b, a
        for line in list(lines):
            if line not in lines:
                continue
            want = 0
            if line.peer is None:
                want = selectors.EVENT_READ if line in idle else 0
            else:
                if not line.done and len(line.peer.out) < ROOM:
                    want |= selectors.EVENT_READ
                if line.out:
                    want |= selectors.EVENT_WRITE
                elif line.peer.done and not line.shut:
                    line.shut = True
                    try:
                        line.s.shutdown(socket.SHUT_WR)
                    except OSError:
                        pass
            if line.peer is not None and line.done and line.peer.done and not line.out and not line.peer.out:
                close(line)
            elif want != watched.get(line, 0):
                if not want:
                    select.unregister(line.s)
                    del watched[line]
                else:
                    (select.modify if line in watched else select.register)(line.s, want, line)
                    watched[line] = want
        for key, events in select.select(0.1):
            if key.data in ("front", "back"):
                s, _ = key.fileobj.accept()
                s.setblocking(False)
                line = Line(s)
                lines.add(line)
                (waiting if key.data == "front" else idle).append(line)
                if key.data == "back":
                    served = True
                    s.send(b"+")
                continue
            line = key.data
            if line not in lines:
                continue
            if line.peer is None:
                close(line)  # a waiting server line says nothing first: it has gone
                continue
            if events & selectors.EVENT_READ:
                try:
                    got = line.s.recv(ROOM)
                except OSError:
                    got = b""
                if got:
                    line.peer.out += got
                else:
                    line.done = True
            if events & selectors.EVENT_WRITE:
                try:
                    del line.out[: line.s.send(line.out)]
                except OSError:
                    line.out.clear()
                    line.peer.done = True
        # the server's side is every idle line and every joined one
        if served and not idle and not any(x.peer for x in lines):
            alone = alone or time.monotonic()
            if time.monotonic() - alone > 1.5:
                break
        else:
            alone = None


if __name__ == "__main__":
    if "--help" in sys.argv:
        print("usage: python3 -B tools/net-relay.py")
    else:
        main()
