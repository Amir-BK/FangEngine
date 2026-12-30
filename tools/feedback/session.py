"""What tools/report.sh's search, shorten and clip share: programs built from any commit, and the question whether something is there in a replay.
Runs on Linux. docs/design/feedback.md, "Step 4"."""

import hashlib
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
import traceback

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
KEPT = os.path.join(os.environ.get("XDG_CACHE_HOME") or os.path.expanduser("~/.cache"), "fang", "programs")
SOURCES = ["fang", "fangvk", "fangsound", "fangsynth", "fangecho", "rattlib", "rattlib-vk", "world", "examples", "sounds", "tools/crates.sh", "tools/build-rattlib.sh", "tools/build-rustc.sh", "tools/build-vk-rustc.sh"]
YES, NO, CANNOT = "yes", "no", "cannot say"


LONGEST = 300  # seconds that one build or one replay may take


class Stop(Exception):
    """What to tell the user; status 2."""


# ---- running builds and replays: never for ever, and none left behind when this is stopped ----

running, lock, stopped = set(), threading.Lock(), False


def run_it(words, seconds=LONGEST, **more):
    """(status, what it said); the status is None when it took too long and was ended."""
    with lock:
        if stopped:
            raise Stop("stopped")
        p = subprocess.Popen(words, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace", start_new_session=True, **more)
        running.add(p)
    try:
        try:
            said = p.communicate(timeout=seconds)[0]
            return p.returncode, said
        except subprocess.TimeoutExpired:
            end(p)
            return None, p.communicate()[0]
    finally:
        with lock:
            running.discard(p)


def end(p):
    try:
        os.killpg(p.pid, signal.SIGKILL)
    except OSError:
        pass


def on_stop(*_):
    global stopped
    stopped = True
    for p in list(running):
        end(p)
    raise KeyboardInterrupt


# ---- git: read only, and of any worktree, whose .git may be a file with a Windows path ----

def git_folder():
    path = os.path.join(ROOT, ".git")
    if os.path.isfile(path):
        path = open(path).read().replace("gitdir:", "").strip()
        if re.match(r"[A-Za-z]:", path):
            path = subprocess.run(["wslpath", path], capture_output=True, text=True).stdout.strip()
    return path


GIT = ["git", "--git-dir=" + git_folder(), "-c", "safe.directory=*"]


def git(*words, check=True):
    r = subprocess.run(GIT + list(words), capture_output=True, text=True, errors="replace")
    if r.returncode != 0:
        if check:
            raise Stop("git %s: %s" % (" ".join(words), r.stderr.strip()))
        return None
    return r.stdout.strip()


def commit_of(name):
    if name.startswith("-"):
        raise Stop("not a commit: %s" % name)
    c = git("rev-parse", "--verify", "--quiet", name + "^{commit}", check=False)
    if not c:
        raise Stop("not a commit of this repository: %s" % name)
    return c


def contains(commit, older):
    return subprocess.run(GIT + ["merge-base", "--is-ancestor", older, commit]).returncode == 0


def told(commit):
    return git("log", "-1", "--format=%h %cd %s", "--date=short", commit)


# ---- programs ----

def source_key(commit):
    """The same for two commits whose programs are made from the same files (pages apart)."""
    lines = [l for l in git("ls-tree", "-r", commit, "--", *SOURCES).split("\n") if not l.endswith(".md")]
    return hashlib.sha1("\n".join(lines).encode()).hexdigest()[:16]


def program_at(commit, name):
    """The program of that commit, built if need be: (its path, None) or (None, why not)."""
    os.makedirs(KEPT, exist_ok=True)
    kept = os.path.join(KEPT, "%s-%s" % (name, source_key(commit)))
    if os.path.exists(kept):
        os.utime(kept)
        return kept, None
    script = "tools/build-vk-rustc.sh" if name == "worldvk" else "tools/build-rattlib.sh"
    have = git("ls-tree", "--name-only", commit, "--", script, "examples/%s/src/main.rs" % name)
    if script not in have or (name != "worldvk" and "examples/" not in have):
        return None, "this commit has no %s" % name
    work = tempfile.mkdtemp(prefix="fang-build.")
    try:
        tree = subprocess.Popen(GIT + ["archive", commit], stdout=subprocess.PIPE, cwd="/")
        subprocess.run(["tar", "-x", "-C", work], stdin=tree.stdout, check=True)
        if tree.wait() != 0:
            raise Stop("git archive %s failed" % commit)
        status, said = run_it(["bash", script], cwd=work, env=dict(os.environ, EXAMPLES=name) if name != "worldvk" else None)
        made = os.path.join(work, "build", name + "-rustc")
        if status != 0 or not os.path.exists(made):
            errors = [l for l in said.split("\n") if l.startswith("error")]
            return None, "it does not build: %s" % (errors[0] if errors else "it takes longer than %d s" % LONGEST if status is None else "status %d" % status)
        part = tempfile.mktemp(dir=KEPT, prefix="part.")
        with open(kept + ".build", "w") as f:
            f.write("commit=%s changed=no\n" % commit[:12])
        shutil.copy2(made, part)
        os.replace(part, kept)
        return kept, None
    finally:
        shutil.rmtree(work, ignore_errors=True)


def prune():
    """Keeps the 60 programs used last. Another run may be doing the same."""
    def age(f):
        try:
            return time.time() - os.path.getmtime(f)
        except OSError:
            return 0

    try:
        all_of = [os.path.join(KEPT, f) for f in os.listdir(KEPT) if not f.endswith(".build")]
    except OSError:
        return
    parts = [f for f in all_of if os.path.basename(f).startswith("part.")]
    programs = sorted((f for f in all_of if f not in parts), key=age)
    for old in programs[60:] + [f for f in parts if age(f) > 3600]:
        for f in (old, old + ".build"):
            try:
                os.remove(f)
            except OSError:
                pass


# ---- sessions ----

class Session:
    def __init__(self, path):
        self.text = open(path, errors="replace").read().replace("\r\n", "\n")
        first = self.text.split("\n", 1)[0]
        self.world = first == "tape 1"
        if self.world:
            self.program = "worldvk"
            build = re.search(r"^build commit=([0-9a-f]+) changed=(\S+)$", self.text, re.M)
        else:
            m = re.search(r"(?:^|\s)program=([A-Za-z0-9_-]+)(?:\s|$)", first)
            if not first.startswith("# session 1 ") or not m:
                raise Stop("not a session: its first line is neither `tape 1` nor `# session 1 program=NAME ...`")
            self.program = m.group(1)
            build = re.search(r"commit=([0-9a-f]+) changed=(\S+)", first)
        self.commit, self.changed = (build.group(1), build.group(2) != "no") if build else (None, False)
        last = self.text.rstrip("\n").rsplit("\n", 1)[-1]
        self.died = last != "# end" and not self.scripted() if not self.world else not last.startswith("end ")
        self.died = self.died or last.startswith("# died ")

    def scripted(self):
        """A script somebody wrote: it has no recorded frame."""
        return not self.world and not re.search(r"^tick\s", self.text, re.M)

    def playable(self, compare):
        """The text to play. Without `compare` a script loses its `same` steps, and it never writes a picture."""
        if self.world:
            return self.text
        out = []
        for line in self.text.split("\n"):
            word = (line.split() or [""])[0]
            out.append("#" if word == "shot" or (word == "same" and not compare) else line)  # the line numbers stay
        return "\n".join(out)


class Question:
    """Is it there? `kind`: failed, died, says, changed, ask."""

    def __init__(self, kind, value=None):
        self.kind, self.value = kind, value
        self.place = None  # died: where, once it is known
        self.exact = False
        self.got = None  # failed: the value found, if it has to be the same one

    def words(self):
        if self.kind == "failed":
            return self.value
        if self.kind == "died":
            return "it dies" + (" in " + self.place if self.place else "")
        return {"says": "it says /%s/", "changed": "it is no longer the recorded run%s", "ask": "%s ends with 1"}[self.kind] % (self.value or "")

    def found(self, line):
        """`got ...` of the failed `expect`."""
        return line.split(self.value, 1)[1]

    def answer(self, status, text):
        """(YES, NO or CANNOT, a line about it)"""
        if status is None:
            return CANNOT, "it takes longer than it may"
        lines = text.split("\n")
        ended = [l for l in lines if l.startswith("done frames=") or l.startswith("state frame=")]
        if self.kind == "failed":
            for l in lines:
                m = re.match(r"fail frame=\d+ (?:line=\d+ )?(.*)$", l)
                if m and (m.group(1) + " ").startswith(self.value + " "):
                    if self.got is not None and self.found(l) != self.got:
                        return NO, l
                    return (CANNOT if "got nothing: there is no" in l else YES), l
            return (NO, ended[-1]) if ended else (CANNOT, why(lines, status))
        if self.kind == "died":
            if status not in (3, 4):
                return (NO, ended[-1]) if ended else (CANNOT, why(lines, status))
            place = panicked(text, self.exact)
            if self.place and place and place != self.place:
                return CANNOT, "it dies in %s, which is something else" % place
            return YES, "died" + (" in " + place if place else "")
        if self.kind == "says":
            for l in lines:
                if re.search(self.value, l):
                    return YES, l
            return (NO, ended[-1]) if ended else (CANNOT, why(lines, status))
        if self.kind == "changed":
            if status in (0, 1):
                part = [l for l in lines if l.startswith("diverged ") or " same: " in l]
                return (YES if status == 1 else NO), (part or ended or [""])[0]
            return CANNOT, why(lines, status)
        raise AssertionError(self.kind)


def panicked(text, exact):
    m = re.search(r"panicked at (\S+?\.rs):(\d+)", text)
    return None if not m else m.group(1) + (":" + m.group(2) if exact else "")


def why(lines, status):
    lines = [l for l in lines if l and not l.startswith("note: ")]
    return (lines[-1] if lines else "it said nothing") + " (status %d)" % status


def play(program, path, frame=None, seconds=LONGEST):
    """Plays the file through tools/tape.sh: (status, text)."""
    words = ["bash", os.path.join(ROOT, "tools", "tape.sh"), "play", path]
    if frame:
        words += ["--frame", str(frame)]
    return run_it(words, seconds, env=dict(os.environ, BIN=program))


def put(question, program, path, frame=None, seconds=LONGEST):
    """Puts the question to a program: (answer, line)."""
    if question.kind == "ask":
        env = dict(os.environ, PROGRAM=program, SESSION=path, FRAME=str(frame or ""))
        status, said = run_it(["bash", "-c", question.value], seconds, cwd=ROOT, env=env)
        lines = [l for l in said.split("\n") if l]
        return {0: NO, 1: YES}.get(status, CANNOT), (lines[-1] if lines else "") + (" (status %d)" % status if status is not None else " (it takes longer than it may)")
    return question.answer(*play(program, path, frame, seconds))


# ---- the command line that search and shorten share ----

def options(words, usage, flags=(), values=()):
    """FILE and the options; the question's are always understood. Gives (session, question, frame, {option: value})."""
    known = {"--says", "--ask", "--key", "--frame"} | set(values)
    got, files, i = {}, [], 0
    while i < len(words):
        w = words[i]
        if w in known:
            if i + 1 >= len(words):
                raise Stop("%s needs a value" % w)
            got[w] = words[i + 1]
            i += 1
        elif w in flags or w == "--changed":
            got[w] = True
        elif w.startswith("--"):
            raise Stop("%s? %s" % (w, usage))
        else:
            files.append(w)
        i += 1
    if len(files) != 1 or not os.path.isfile(files[0]):
        raise Stop(usage if len(files) != 1 else "no such file: %s" % files[0])
    session = Session(files[0])
    asked = [k for k in ("--says", "--ask", "--changed") if k in got]
    if len(asked) > 1:
        raise Stop("one question at a time: %s" % " ".join(asked))
    frame = got.get("--frame")
    if frame is not None and (not frame.isdigit() or int(frame) < 1):
        raise Stop("--frame %s: a number of frames" % frame)
    if asked:
        kind = asked[0][2:]
        if kind == "says":
            try:
                re.compile(got["--says"])
            except re.error as e:
                raise Stop("--says: %s" % e)
        question = Question(kind, None if kind == "changed" else got[asked[0]])
    elif got.get("--key"):
        question = Question("failed", got["--key"])
        frame = None  # on another build it may come a little later
    elif session.died:
        question = Question("died")
        frame = None
    else:
        raise Stop("what is to be looked for? This session neither died nor has a failed check: --says REGEX, --changed or --ask COMMAND")
    return session, question, int(frame) if frame else None, got


def main(run):
    if sys.platform != "linux":
        print("runs on Linux: through tools/wsl.sh, as tools/report.sh does", file=sys.stderr)
        sys.exit(2)
    signal.signal(signal.SIGINT, on_stop)
    signal.signal(signal.SIGTERM, on_stop)
    try:
        sys.exit(run(sys.argv[1:]))
    except Stop as e:
        print(e, file=sys.stderr)
        sys.exit(2)
    except KeyboardInterrupt:
        sys.exit(130)
    except Exception:  # status 1 is an answer, and this is none
        traceback.print_exc()
        sys.exit(2)
