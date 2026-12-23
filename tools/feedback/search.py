"""Finds the first commit in which something is there in a replay (or, with --fixed, no longer there). Called by `tools/report.sh search`.

usage: search.py FILE [--key FAILED | --says REGEX | --changed | --ask COMMAND] [--frame N] [--from COMMIT] [--to COMMIT] [--fixed]
Prints what every commit that was tried says, then `found COMMIT ...`. Status: 0 found, 1 not found, 2 cannot run."""

import os
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

import session as s
import shorten

AT_ONCE = 3


class Search:
    def __init__(self, session, question, frame, path, fixed):
        self.session, self.question, self.frame, self.path = session, question, frame, path
        self.want = s.NO if fixed else s.YES  # what the later commits say
        self.answers = {}  # by the sources, which many commits share
        self.able = {}

    def can(self, commit):
        """Does the commit have what it takes to play the session? Its files say so."""
        if commit not in self.able:
            if self.session.world:
                need = [("world/worldvk/src/tape.rs", "examples/worldvk/src/tape.rs")]  # it has moved
            else:
                need = [("examples/%s/src/main.rs" % self.session.program,), ("rattlib/src/script.rs",)]
                if not self.session.scripted():
                    need.append(("rattlib/src/session.rs",))
            have = s.git("ls-tree", "-r", "--name-only", commit, "--", *[f for files in need for f in files]).split("\n")
            self.able[commit] = all(any(f in have for f in files) for files in need)
        return self.able[commit]

    def oldest(self, newest):
        """The first commit that can play it on the way to `newest`, along the first parents."""
        line = s.git("rev-list", "--first-parent", newest).split()
        n = 0
        while n < len(line) and self.can(line[n]):
            n += 1
        if n == 0:
            raise s.Stop("%s cannot play this session" % s.told(newest))
        return line[n - 1]

    def one(self, commit):
        key = s.source_key(commit)
        if key not in self.answers:
            program, problem = s.program_at(commit, self.session.program)
            self.answers[key] = (s.CANNOT, problem) if problem else s.put(self.question, program, self.path, self.frame)
        answer = self.answers[key]
        print("  %-10s %s\n             %s" % (answer[0], s.told(commit)[:110], answer[1][:200]), flush=True)
        return answer[0]

    def ask(self, commits):
        # those that share their sources are asked once
        first = {}
        for c in commits:
            first.setdefault(s.source_key(c), c)
        with ThreadPoolExecutor(AT_ONCE) as pool:
            said = dict(zip(first, pool.map(self.one, first.values())))
        return [said[s.source_key(c)] for c in commits]

    def line(self, commits):
        """The first of `commits` (oldest first, the last one is known to have it) that has it, and those before it that cannot say."""
        said = {len(commits) - 1: True}  # index: has it, or None for cannot say
        while True:
            high = min(i for i in said if said[i])
            low = max([i for i in said if said[i] is False and i < high], default=-1)
            open_ones = [i for i in range(low + 1, high) if i not in said]
            if not open_ones:
                return commits[high], [commits[i] for i in range(low + 1, high)]
            n = min(AT_ONCE, len(open_ones))
            picks = sorted({open_ones[(k + 1) * len(open_ones) // (n + 1)] for k in range(n)})
            for i, a in zip(picks, self.ask([commits[i] for i in picks])):
                said[i] = None if a == s.CANNOT else a == self.want

    def down(self, good, bad):
        """good: a commit without it, bad: a later one with it. The commit that brought it, and those that might have as well."""
        while True:
            commits = s.git("rev-list", "--first-parent", "--reverse", "%s..%s" % (good, bad)).split()
            old = [c for c in commits if c != bad and not self.can(c)]
            commits = [c for c in commits if c not in old]
            found, unsure = self.line(commits)
            parents = s.git("log", "-1", "--format=%P", found).split()
            if len(parents) < 2 or unsure:
                return found, unsure, ""
            # a merge: does one of the merged branches have it by itself?
            for p in parents[1:]:
                if self.can(p) and self.ask([p]) == [self.want]:
                    print("  it came with the merge %s: into that branch" % s.told(found)[:90], flush=True)
                    # the branch's own commits: from where it left the line it was merged into
                    good, bad = parents[0], p
                    break
            else:
                blind = [p for p in parents if not self.can(p)]
                if blind:
                    others = [p for p in parents if p not in blind]
                    n = s.git("rev-list", "--count", "--no-merges", blind[0], *["^" + p for p in others])
                    return found, unsure, "a merge, and the side that ends with %s cannot play this session: it may be any of its %s commits" % (s.told(blind[0])[:90], n)
                return found, unsure, "a merge: neither side has it alone"


def run(words):
    session, question, frame, got = s.options(words, "usage: search FILE [question] [--from COMMIT] [--to COMMIT] [--fixed]", ["--fixed"], ["--from", "--to"])
    fixed = "--fixed" in got
    recorded = None
    if session.commit:
        recorded = s.git("rev-parse", "--verify", "--quiet", session.commit + "^{commit}", check=False)
        if recorded and session.changed:
            print("note: it was recorded with changes that are in no commit")
    with tempfile.TemporaryDirectory(prefix="fang-search.") as work:
        path = os.path.join(work, "session")
        with open(path, "w") as f:
            f.write(shorten.to_play(session, question, frame))
        search = Search(session, question, frame if session.world or question.kind == "changed" else None, path, fixed)
        head = s.commit_of("HEAD")
        newest = s.commit_of(got["--to"]) if "--to" in got else (head if fixed else recorded or head)
        if "--from" in got:
            oldest = s.commit_of(got["--from"])
        elif fixed:
            if not recorded:
                raise s.Stop("--fixed: from which commit? The session's own is not known here: --from COMMIT")
            oldest = recorded
        else:
            oldest = search.oldest(newest)
        print("%s: %s? %s commits%s" % (session.program, question.words(), s.git("rev-list", "--count", "%s..%s" % (oldest, newest)), ", when was it gone" if fixed else ""), flush=True)
        if oldest != newest and not s.contains(newest, oldest):
            raise s.Stop("%s is not a later commit than %s" % (s.told(newest), s.told(oldest)))
        if question.kind == "died":
            # where it dies: asked of the program that surely does
            program, problem = s.program_at(oldest if fixed else newest, session.program)
            if program:
                question.place = s.panicked(s.play(program, path)[1], False)
        ends = search.ask([oldest, newest] if oldest != newest else [newest])
        while ends[-1] == search.want and ends[0] == search.want and "--from" not in got and not fixed:
            # there already in the merge that brought the sessions: further back in the branch it came from
            branch = [p for p in s.git("log", "-1", "--format=%P", oldest).split()[1:] if search.can(p)]
            if not branch:
                break
            newest, oldest = branch[0], search.oldest(branch[0])
            print("  there already in the oldest merge: into the branch it came from", flush=True)
            ends = search.ask([oldest, newest] if oldest != newest else [newest])
        s.prune()
        there, gone = ("it is gone", "it is still there") if fixed else ("it is there", "it is not there")
        if ends[-1] != search.want:
            print("not found: %s in %s" % (gone if ends[-1] != s.CANNOT else "nobody can say", s.told(newest)))
            return 1
        if ends[0] == search.want:
            print("not found: %s already in the oldest commit asked, %s" % (there, s.told(oldest)))
            return 1
        if ends[0] == s.CANNOT:
            print("not found: %s cannot say; --from another commit" % s.told(oldest))
            return 1
        found, unsure, more = search.down(oldest, newest)
        s.prune()
        for c in unsure:
            print("might be as well (cannot say): %s" % s.told(c))
        if more:
            print(more)
        print("found %s%s" % (s.told(found), "" if not unsure else " (or one of the %d before it that cannot say)" % len(unsure)))
        return 0


if __name__ == "__main__":
    s.main(run)
