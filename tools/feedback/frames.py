"""Takes the last frames of a session on two builds, for tools/feedback/clip.mjs. Called by `tools/report.sh clip`.

usage: frames.py FILE FOLDER [--before COMMIT] [--after COMMIT] [--frame N] [--seconds N]
Writes FOLDER/before/NUMBER.png and FOLDER/after/NUMBER.png (.ppm for the world). Status: 0 done, 2 cannot run."""

import os
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

import session as s
import shorten

STEP = 4  # one frame in four: 15 a second


def script(session, program, frame, last, folder):
    whole = shorten.Script(session, None)
    frames = whole.frames[:frame]
    with tempfile.TemporaryDirectory(prefix="fang-clip.") as work:  # a script's file names have no spaces
        lines, n = [whole.head], len(frames)
        for i, f in enumerate(frames, 1):
            lines.append(shorten.step(f, 1))
            if n - i < last and (n - i) % STEP == 0:
                lines.append("shot %s/%06d.png" % (work, i))
        path = os.path.join(work, "script")
        with open(path, "w") as f:
            f.write("\n".join(lines) + "\n")
        env = {k: v for k, v in os.environ.items() if not k.startswith("FANG_")}
        r = subprocess.run([program, "--run", path], cwd=s.ROOT, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=env, text=True, errors="replace")
        for name in os.listdir(work):
            if name.endswith(".png"):
                shutil.move(os.path.join(work, name), folder)
        return r.stdout


def tape(path, program, frame, last, folder, moments):
    words = ["bash", os.path.join(s.ROOT, "tools", "tape.sh"), "play", path, "--clip"]
    env = dict(os.environ, BIN=program)

    def one(clip, n):
        return subprocess.run(words + [clip, folder, "--frame", str(n)], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=env, text=True, errors="replace").stdout

    if not moments:
        return one("%d,%d" % (last, STEP), frame)
    with ThreadPoolExecutor(3) as pool:
        return list(pool.map(lambda n: one("1,1", n), moments))[-1]


def clips(commit):
    """Does this build of the world know how to give its last frames in one replay?"""
    text = s.git("show", commit + ":world/worldvk/src/tape.rs", check=False)
    return text is not None and "fn in_last" in text


def side(session, path, name, commit, frame, last, folder, moments):
    program, problem = s.program_at(commit, session.program)
    if problem:
        raise s.Stop("%s, %s: %s" % (name, s.told(commit), problem))
    os.makedirs(folder)
    said = tape(path, program, frame, last, folder, moments) if session.world else script(session, program, frame, last, folder)
    n = len(os.listdir(folder))
    if n == 0:
        raise s.Stop("%s, %s: no picture: %s" % (name, s.told(commit), s.why(said.split("\n"), 0)))
    return "%-6s %s: %d pictures" % (name, s.told(commit), n)


def run(words):
    usage = "usage: clip FILE FOLDER [--before COMMIT] [--after COMMIT] [--frame N] [--seconds N]"
    if len(words) < 2 or len(words) % 2 != 0:
        raise s.Stop(usage)
    path, folder, got = words[0], words[1], dict(zip(words[2::2], words[3::2]))
    odd = [w for w in got if w not in ("--before", "--after", "--frame", "--seconds")]
    if odd:
        raise s.Stop("%s? %s" % (odd[0], usage))
    for w in ("--frame", "--seconds"):
        if w in got and (not got[w].isdigit() or int(got[w]) < 1):
            raise s.Stop("%s %s: a whole number from 1" % (w, got[w]))
    session = s.Session(path)
    if "--before" not in got and not session.commit:
        raise s.Stop("which build is before? The session does not say: --before COMMIT")
    before, after = s.commit_of(got.get("--before", session.commit)), s.commit_of(got.get("--after", "HEAD"))
    if s.source_key(before) == s.source_key(after):
        raise s.Stop("before and after are the same program: %s" % s.told(before))
    frame = int(got["--frame"]) if "--frame" in got else len((shorten.Tape if session.world else lambda x: shorten.Script(x, None))(session).frames)
    last = min(int(got.get("--seconds", "2")), 4) * 60  # a fast replay of the world draws its last 240 frames
    moments = []
    if session.world and not (clips(before) and clips(after)):
        # an older build gives one picture a replay: the same six moments on both
        moments = sorted({max(1, frame - last * k // 5) for k in range(6)})
        print("one of the builds gives one picture a replay: %d moments" % len(moments), flush=True)
    with ThreadPoolExecutor(2) as pool:
        both = [pool.submit(side, session, path, n, c, frame, last, os.path.join(folder, n), moments) for n, c in (("before", before), ("after", after))]
        for b in both:
            print(b.result(), flush=True)
    s.prune()
    return 0


if __name__ == "__main__":
    s.main(run)
