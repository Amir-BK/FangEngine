"""Leaves out of a session what is not needed for something to be there in its replay. Called by `tools/report.sh shorten`.

usage: shorten.py FILE OUT [--on COMMIT] [--key FAILED | --says REGEX | --ask COMMAND] [--frame N] [--minutes N]
Prints how it got shorter; OUT is the result, played once more. Status: 0 done, 1 it is not there to begin with, 2 cannot run."""

import os
import re
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor

import session as s

MOST = 400000  # frames: almost two hours
SAY = "print\nlook"  # what a script ends with when the question is about what is said


# ---- a rattlib session: frames of (keys, mouse, wheel, seconds), then the question's line ----

class Script:
    """`frames`: (keys, dx, dy, wheel, seconds as text or None for 1/60)."""

    def __init__(self, session, question):
        self.head, self.frames, self.tail, self.question = session.text.split("\n", 1)[0], [], "", question
        self.lines = session.text.split("\n")[1:]  # the first line is not counted
        for n, line in enumerate(self.lines, 1):
            try:
                self.frames += read_frames(line, MOST - len(self.frames))
            except (ValueError, IndexError):
                raise s.Stop("line %d is not a step of a session, or the session is longer than %d frames: %s" % (n, MOST, line[:80]))
        self.whole = len(self.frames)

    def cut(self, line):
        """After what the replay said about it (`fail frame=N line=M ...`, `died frame=N`): the frames up to there and the line that asked."""
        m = re.search(r"\bframe=(\d+)", line)
        if m:
            self.frames = self.frames[:int(m.group(1))]
        m = re.match(r"fail frame=\d+ line=(\d+) expect", line)
        if m:
            self.tail = self.lines[int(m.group(1)) - 1].split("#")[0].strip() if '"' not in self.lines[int(m.group(1)) - 1] else self.lines[int(m.group(1)) - 1].strip()

    def text(self, frames, end="# end"):
        out, i = [self.head], 0
        while i < len(frames):
            n = 1
            while i + n < len(frames) and frames[i + n] == frames[i] and frames[i][4] is None:
                n += 1
            out.append(step(frames[i], n))
            i += n
        return "\n".join(out + ([self.tail] if self.tail else []) + [end]) + "\n"


def to_play(session, question, frame):
    """The text to put the question to. A script says only what it is told to say."""
    if session.world or question.kind not in ("says", "ask"):
        return session.playable(question.kind == "changed")
    if not frame:
        body = session.playable(False).rstrip("\n").split("\n")
        return "\n".join((body[:-1] if body[-1].startswith("# ") else body) + [SAY, "# end"]) + "\n"
    whole = Script(session, question)
    whole.tail = SAY
    return whole.text(whole.frames[:frame])


def read_frames(line, most):
    w = line.split("#")[0].split()
    if not w or w[0] in ("print", "look", "shot", "same", "expect"):
        return []
    keys, dx, dy, wheel, seconds, n = "", 0, 0, 0, None, 1
    if w[0] == "tick":
        seconds = w[1]
        for x in w[2:]:
            if x.startswith("mouse="):
                dx, dy = (int(v) for v in x[6:].split(","))
            elif x.startswith("wheel="):
                wheel = int(x[6:])
            else:
                keys = x
    elif w[0] == "mouse":
        dx, dy, n, keys = int(w[1]), int(w[2]), int(w[3]), w[4] if len(w) > 4 else ""
    elif w[0] == "wheel":
        wheel, n, keys = int(w[1]), int(w[2]), w[3] if len(w) > 3 else ""
    else:
        keys, n = "" if w[0] == "wait" else w[0], int(w[1])
    if n > most:
        raise ValueError(n)
    return [(keys, dx, dy, wheel, seconds)] * n


def step(f, n):
    keys, dx, dy, wheel, seconds = f
    if seconds is None and not (wheel and (dx or dy)):
        if dx or dy:
            return ("mouse %d %d %d %s" % (dx, dy, n, keys)).strip()
        if wheel:
            return ("wheel %d %d %s" % (wheel, n, keys)).strip()
        return "%s %d" % (keys or "wait", n)
    words = ["tick", seconds or "0.016666668"] + ([keys] if keys else [])
    return " ".join(words + (["mouse=%d,%d" % (dx, dy)] if dx or dy else []) + (["wheel=%d" % wheel] if wheel else []))


def script_calm(f):
    return ("", 0, 0, 0, f[4])


def script_parts(frames):
    """Ways to make every frame simpler at once: (what, function)."""
    out = []
    if any(f[4] is not None for f in frames):
        out.append(("every frame 1/60 s", lambda f: f[:4] + (None,)))
    if any(f[1] or f[2] for f in frames):
        out.append(("no mouse motion", lambda f: (f[0], 0, 0) + f[3:]))
    if any(f[3] for f in frames):
        out.append(("no wheel", lambda f: f[:3] + (0, f[4])))
    for key in sorted({k for f in frames for k in f[0].split("+") if k}):
        out.append(("no " + key, lambda f, key=key: ("+".join(k for k in f[0].split("+") if k and k != key),) + f[1:]))
    return out


# ---- a tape of the world: the head's lines, then frames of {word: value} with what was typed or changed before each ----

class Tape:
    def __init__(self, session):
        head, _, body = session.text.partition("\ngo\n")
        self.head, self.frames = head.split("\n"), []
        carried, before = {"t": None, "s": None, "r": None}, []
        for line in body.split("\n"):
            if line.startswith("f"):
                words = dict(w.split("=", 1) for w in line.split()[1:])
                for k in carried:  # written only when they change
                    carried[k] = words.pop(k, carried[k])
                words.update({k: v for k, v in carried.items() if v is not None})
                self.frames.append((tuple(before), tuple(sorted(words.items()))))
                before = []
            elif line.startswith("y ") or line.startswith("settings "):
                before.append(line)
        self.loose = before  # typed, and it died before that frame's line
        self.whole = len(self.frames)

    def cut(self, line):
        pass  # it ends where it died, or at --frame

    def text(self, frames, head=None):
        out = list(head or self.head) + ["go"]
        for before, words in frames:
            out += before
            out.append("f %s c=%s" % (" ".join("%s=%s" % w for w in words if w[0] != "c"), dict(words)["c"]))
        return "\n".join(out + list(self.loose)) + ("\n" if not out[-1].endswith("c=") or self.loose else "")


def tape_without(frames, a, b):
    """The chunks built in the frames left out are built in the next one, so that the world is there all the same."""
    left = sum(int(dict(f[1])["c"] or 0) for f in frames[a:b])
    rest = frames[b:]
    if rest and left and dict(rest[0][1])["c"]:
        before, words = rest[0]
        rest = [(before, tuple((k, str(int(v) + left)) if k == "c" else (k, v) for k, v in words))] + rest[1:]
    return frames[:a] + rest


def tape_calm(f):
    return (f[0], tuple(w for w in f[1] if w[0] in ("t", "s", "r", "c", "l", "p")))


def tape_parts(frames):
    out = [("nothing typed", lambda f: (tuple(l for l in f[0] if not l.startswith("y ")), f[1]))] if any(l.startswith("y ") for f in frames for l in f[0]) else []
    for word, name in (("m", "no mouse motion"), ("w", "no wheel"), ("b", "no mouse buttons")):
        if any(w[0] == word for f in frames for w in f[1]):
            out.append((name, lambda f, word=word: (f[0], tuple(w for w in f[1] if w[0] != word))))
    return out


# ---- leaving out ----

class Shorten:
    def __init__(self, question, program, minutes, work, at_once):
        self.question, self.program, self.work, self.at_once = question, program, work, at_once
        self.until = time.time() + minutes * 60
        self.plays, self.seen, self.late = 0, {}, False

    def holds(self, text):
        if text in self.seen:
            return self.seen[text]
        if time.time() > self.until:
            self.late = True
            return False
        self.plays += 1
        path = os.path.join(self.work, str(self.plays))
        with open(path, "w") as f:
            f.write(text)
        # a try much slower than the whole session was is none
        self.seen[text] = s.put(self.question, self.program, path, None, max(5, min(s.LONGEST, self.until - time.time() + 10)))[0] == s.YES
        os.remove(path)
        return self.seen[text]

    def first(self, texts):
        """The index of the first of the texts that holds, or None. As many at a time as the machine takes."""
        for i in range(0, len(texts), self.at_once):
            with ThreadPoolExecutor(self.at_once) as pool:
                for j, yes in enumerate(pool.map(self.holds, texts[i:i + self.at_once])):
                    if yes:
                        return i + j
        return None

    def pieces(self, items, change, text):
        """In pieces of half the items, a quarter and so on down to one: `change(items, a, b)` without those from a to b, kept when it holds."""
        size = max(1, len(items) // 2)
        while True:
            a = 0
            while a < len(items):
                # several places at a time; the first that holds is taken and the rest asked again
                starts = [k for k in range(a, len(items), size)][:self.at_once]
                tries = [change(items, k, min(k + size, len(items))) for k in starts]
                real = [i for i in range(len(starts)) if tries[i] != items and tries[i]]
                got = self.first([text(tries[i]) for i in real])
                if got is None:
                    a = starts[-1] + size
                else:
                    shorter = len(tries[real[got]]) < len(items)
                    items = tries[real[got]]
                    a = starts[real[got]] + (0 if shorter else size)
                if self.late:
                    return items
            if size == 1:
                return items
            size //= 2


def without(items, a, b):
    return items[:a] + items[b:]


def run(words):
    usage = "usage: shorten FILE OUT [question] [--on COMMIT|here] [--minutes N]"
    if len(words) < 2 or words[1].startswith("--"):
        raise s.Stop(usage)
    out = words.pop(1)
    session, question, frame, got = s.options(words, usage, [], ["--on", "--minutes"])
    if question.kind == "changed":
        raise s.Stop("--changed says nothing about a session that is made shorter: --says or --ask")
    where = got.get("--on") or (session.commit if session.commit and s.git("rev-parse", "--verify", "--quiet", session.commit + "^{commit}", check=False) else "HEAD")
    if where == "here":
        program, problem = os.path.abspath(os.path.join("build", session.program + "-rustc")), None
        if not os.path.isfile(program):
            raise s.Stop("--on here: no %s" % program)
        print("on %s" % program, flush=True)
    else:
        program, problem = s.program_at(s.commit_of(where), session.program)
        print("on %s" % s.told(s.commit_of(where)), flush=True)
        if problem:
            raise s.Stop(problem)
    try:
        minutes = float(got.get("--minutes", "4"))
    except ValueError:
        raise s.Stop("--minutes %s: a number" % got["--minutes"])
    question.exact = True
    with tempfile.TemporaryDirectory(prefix="fang-shorten.") as work:
        path = os.path.join(work, "whole")
        with open(path, "w") as f:
            f.write(to_play(session, question, frame))
        if question.kind == "died":
            question.place = s.panicked(s.play(program, path)[1], True)
        answer, line = s.put(question, program, path, frame if session.world else None)
        print("%s: %s? %s: %s" % (session.program, question.words(), answer, line[:200]), flush=True)
        if answer != s.YES:
            print("nothing to shorten: it is not there on this build")
            return 1
        me = Shorten(question, program, minutes, work, 6 if session.world else 8)  # a replay of the world is mostly the start of its graphics, which many share well
        if session.world:
            whole = Tape(session)
            if frame:
                whole.frames, whole.loose = whole.frames[:frame], []
            text = whole.text
            skip, calm, parts = tape_without, tape_calm, tape_parts
        else:
            whole = Script(session, question)
            whole.cut(line)
            if question.kind in ("says", "ask"):
                whole.tail = SAY
            if frame:
                whole.frames = whole.frames[:frame]
            text, skip, calm, parts = whole.text, without, script_calm, script_parts
        frames = whole.frames
        if not frames or not me.holds(text(frames)):
            raise s.Stop("it is not there once the lines are written anew; the session is left as it is")

        if question.kind == "failed" and question.value.startswith("expect="):
            # an `expect` that also fails when nothing is done says little by itself: then the value it got has to stay as well
            idle = [text([("", 0, 0, 0, None)] * n) for n in {1, len(frames)}]
            if me.first(idle) is not None:
                question.got = question.found(line)
                me.seen = {}
                print("  it fails without doing anything, too: `%s` has to stay" % question.got.strip()[:80])
                if not me.holds(text(frames)):
                    raise s.Stop("it is not there once the lines are written anew; the session is left as it is")

        def tell(what):
            print("  %4d frames after %d replays: %s" % (len(frames), me.plays, what), flush=True)

        def simpler():
            nonlocal frames
            for what, change in parts(frames):
                changed = [change(f) for f in frames]
                if changed != frames and me.holds(text(changed)):
                    frames = changed
                    tell(what)

        tell("up to where it is there")
        for _ in range(3):
            before = frames
            simpler()
            frames = me.pieces(frames, skip, text)
            tell("without the frames that do not matter")
            frames = me.pieces(frames, lambda items, a, b: items[:a] + [calm(f) for f in items[a:b]] + items[b:], text)
            tell("nothing pressed where it does not matter")
            if frames == before or me.late:
                break
        if session.world:
            head = me.pieces(whole.head, lambda items, a, b: items[:a] + [l for l in items[a:b] if keep(l)] + items[b:], lambda h: text(frames, counted(h)))
            print("  %4d lines before the first frame, of %d" % (len(head), len(whole.head)))
            final = text(frames, counted(head))
        else:
            final = text(frames)
            if question.kind == "died":
                final = text(frames, "# died frame=%d" % len(frames))
        with open(out, "w") as f:
            f.write(final)
        answer, line = s.put(question, program, out)
        if answer != s.YES:
            os.remove(out)
            raise s.Stop("the short one does not hold when it is played once more: %s" % line)
        print("%d frames of %d, %d replays%s; played once more: %s" % (len(frames), whole.whole, me.plays, ", stopped by the clock (--minutes N gives it more, or shorten the short one again)" if me.late else "", line[:200]))
        return 0


def keep(line):
    """The lines of a tape's head that are not for leaving out one by one: the version, the build, how many edits there are."""
    return line.startswith(("tape ", "build ", "settings ", "edits "))


def counted(head):
    n = sum(1 for l in head if l.startswith("|"))
    return [("edits %d" % n if l.startswith("edits ") else l) for l in head if n or not l.startswith("edits ")]


if __name__ == "__main__":
    s.main(run)
