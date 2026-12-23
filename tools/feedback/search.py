"""Finds the first commit in which something is there in a replay (or, with --fixed, no longer there). Called by `tools/report.sh search`.

usage: search.py FILE [--key FAILED | --says REGEX | --changed | --ask COMMAND] [--frame N] [--from COMMIT] [--to COMMIT] [--fixed]
Prints what every commit that was tried says, then `unsure: ...` if it may be another one, then `found COMMIT ...`. Status: 0 found, 1 not found, 2 cannot run."""

import os
import re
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
        self.check = None  # (the check's words as the source has them, where): a build without them says `no` for want of the check

    def know_check(self, commit):
        """Where the check that failed stands in the sources of a commit that surely has it. False: it is not found there."""
        m = re.match(r'check="(.*)"$', self.question.value or "") if self.question.kind == "failed" else None
        if not m:
            return True
        words = '"%s"' % m.group(1)
        found = s.git("grep", "-l", "-F", "-e", words, commit, "--", "examples", "rattlib", "world", check=False)
        if not found:
            return False
        places = {"/".join(l.split(":", 1)[1].split("/")[:2]) for l in found.split("\n")}
        own = "examples/" + self.session.program
        self.check = (words, [own] if own in places else sorted(places))
        return True

    def lacks(self, commit):
        """What the commit lacks to play the session or to be asked, or None. Its files say so."""
        if commit not in self.able:
            if self.session.world:
                need = [["%s/worldvk/src/tape.rs" % d for d in ("world", "examples")]]  # it has moved
            else:
                need = [["examples/%s/src/main.rs" % self.session.program], ["rattlib/src/script.rs"]]
                if not self.session.scripted():
                    need.append(["rattlib/src/session.rs"])
            have = s.git("ls-tree", "-r", "--name-only", commit, "--", *[f for files in need for f in files]).split("\n")
            why = next(("it has no " + files[0] for files in need if not any(f in have for f in files)), None)
            if not why and self.check and s.git("grep", "-l", "-F", "-e", self.check[0], commit, "--", *self.check[1], check=False) is None:
                why = "it has no check " + self.check[0]
            self.able[commit] = why
        return self.able[commit]

    def can(self, commit):
        return self.lacks(commit) is None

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
        if key not in self.answers and not self.can(commit):
            self.answers[key] = (s.CANNOT, self.lacks(commit))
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
        said = {i: None for i, c in enumerate(commits) if not self.can(c)}  # index: has it, or None for cannot say
        said[len(commits) - 1] = True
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
        """good: a commit without it, bad: a later one with it. The commit that brought it, those that might have as well, and what else to say:
        (text, whether it leaves a doubt)."""
        doubt = []
        while True:
            found, unsure = self.line(s.git("rev-list", "--first-parent", "--reverse", "%s..%s" % (good, bad)).split())
            parents = s.git("log", "-1", "--format=%P", found).split()
            if len(parents) < 2:
                return found, unsure, doubt
            if unsure:
                return found, unsure, doubt + [("a merge: what it merged may have brought it as well", True)]
            # a merge: did it come into being on one of the merged branches?
            blind, had = [], []
            for p in parents[1:]:
                branch = s.git("rev-list", "--first-parent", "--reverse", "%s..%s" % (parents[0], p)).split()
                start = s.git("log", "-1", "--format=%P", branch[0]).split()[:1] if branch else []
                said = self.ask([p] + start)
                if said[0] == s.CANNOT:
                    blind.append(p)
                elif said[0] == self.want and start and said[1] == self.want:
                    had.append(p)  # it was there before the branch began: nothing on the branch brought it
                elif said[0] == self.want and start:
                    print("  it came with the merge %s: into that branch" % s.told(found)[:90], flush=True)
                    if said[1] == s.CANNOT:
                        doubt.append(("%s, where that branch began, cannot say: it may be older" % s.told(start[0])[:90], True))
                    good, bad = start[0], p
                    break
            else:
                for p in blind:
                    n = s.git("rev-list", "--count", "--no-merges", "%s..%s" % (parents[0], p))
                    doubt.append(("a merge, and the side that ends with %s cannot say: it may be any of its %s commits" % (s.told(p)[:90], n), True))
                for p in had:
                    doubt.append(("a merge: the side that ends with %s had it since before it branched off, so its commits cannot be told apart: any of them may be why the merge has it" % s.told(p)[:90], True))
                if not blind and not had:
                    doubt.append(("a merge: neither side has it alone", False))
                return found, unsure, doubt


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
        if not search.know_check(recorded or newest):
            print("note: the check's words are not in the sources of %s as they are: an older build that has no such check says `no`" % s.told(recorded or newest))
            blunt = True
        else:
            blunt = False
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
        there, gone = ("it is gone", "it is still there") if fixed else ("it is there", "it is not there")
        if ends[-1] != search.want:
            print("not found: %s in %s" % (gone if ends[-1] != s.CANNOT else "nobody can say", s.told(newest)))
            return 1
        if ends[0] == search.want:
            before = s.git("rev-parse", "--verify", "--quiet", oldest + "^", check=False)
            why = search.lacks(before) if before and "--from" not in got else None
            print("not found: %s already in the oldest commit asked, %s%s" % (there, s.told(oldest), "; the one before cannot say: " + why if why else ""))
            return 1
        if ends[0] == s.CANNOT:
            print("not found: %s cannot say; --from another commit" % s.told(oldest))
            return 1
        found, unsure, more = search.down(oldest, newest)
        for c in unsure[-10:]:
            print("might be as well (cannot say): %s" % s.told(c))
        for text, _ in more:
            print(text)
        doubts = [text for text, doubt in more if doubt]
        if unsure:
            doubts.append("one of the %d before it that cannot say may be it" % len(unsure))
        if blunt:
            doubts.append("a commit that lacks the check says `no`")
        if doubts:
            print("unsure: %s" % "; ".join(doubts))
        print("found %s" % s.told(found))
        s.prune()
        return 0


if __name__ == "__main__":
    s.main(run)
