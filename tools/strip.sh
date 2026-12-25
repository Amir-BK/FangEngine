#!/bin/bash
# Writes the Rust for our clients of the crates that are plain Rattle: world/NAME/src/*.rt without contracts and proofs, to world/NAME_rs/src/*.rs.
# Those files are committed, so that rustc's builds need nothing of Rattle; never edit them. A word it does not know stops it.
#   bash tools/strip.sh          writes them
#   bash tools/strip.sh --check  only says whether they are up to date (exit status 1: they are not)
#   bash tools/strip.sh --file FROM.rt TO.rs   one file, for a check
[ "${1:-}" = "--help" ] && { sed -n '2,6p' "$0"; exit 0; }
set -euo pipefail
cd "$(dirname "$0")/.."
CRATES="wire gamerules"
MODE=${1:-write}
case "$MODE$#" in write0 | --check1 | --file3) ;; *) echo "usage: strip.sh [--check | --file FROM.rt TO.rs]" >&2; exit 2 ;; esac
PY=python3; python3 -c "" 2>/dev/null || PY=python  # (Windows has a python3 that only opens its shop)
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
cat > "$T/strip.py" <<'PY'
import re, sys

# comments, strings, characters, words, white space, anything else
TOKEN = re.compile(r'//[^\n]*|/\*.*?\*/|b?"(?:\\.|[^"\\])*"|b?\'(?:\\.|[^\'\\])\'|[^\W\d]\w*|\s+|.', re.S)
MARKS = {'total', 'partial', 'never_panics', 'unconfined'}
PROOF_WORDS = {'panics_only_if', 'spec', 'always', 'asm', 'unproved', 'logic'}


def is_space(t):
    return t.isspace() or t.startswith('//') or t.startswith('/*')


def skip(t, i):
    while i < len(t) and is_space(t[i]):
        i += 1
    return i


def behind(t, i, a, b):
    """t[i] is the bracket a: the index behind the b that closes it"""
    if t[i] != a:
        raise SystemExit('strip: %r expected, not %r' % (a, t[i]))
    n = 0
    while True:
        n += (t[i] == a) - (t[i] == b)
        i += 1
        if n == 0:
            return i


def erase(source, name):
    t = TOKEN.findall(source)
    out, i = [], 0

    def back_to_line():
        while out and out[-1].isspace():
            out.pop()

    while i < len(t):
        w = t[i]
        if w == '#':
            j = i + 1 + (t[i + 1] == '!')
            end = behind(t, j, '[', ']')
            body = ''.join(t[j + 1:end - 1]).strip()
            if body in MARKS or body.startswith('targets('):
                i = end
                while i < len(t) and t[i].isspace():
                    i += 1
                continue
            m = re.fullmatch(r'derive\((.*)\)', body, re.S)
            if m:
                keep = [x.strip() for x in m.group(1).split(',') if x.strip() not in ('', 'Drop')]
                i = end
                if keep:
                    out.append('#[derive(' + ', '.join(keep) + ')]')
                else:
                    while i < len(t) and t[i].isspace():
                        i += 1
                continue
            raise SystemExit('strip: %s: unknown attribute %s' % (name, body))
        if w in ('requires', 'ensures'):
            j = skip(t, i + 1)
            if t[j] != '{':
                j = skip(t, j + 1)  # the clause's name
            i = behind(t, j, '{', '}')
            back_to_line()
            continue
        if w == 'ghost':
            j = i + 1
            while t[j] != '{':
                j += 1
            j = skip(t, behind(t, j, '{', '}'))
            i = j + 1 if t[j] in (',', ';') else j
            back_to_line()
            continue
        if w == 'prove' and t[i + 1] == '!':
            j = skip(t, behind(t, skip(t, i + 2), '{', '}'))
            i = j + 1 if t[j] == ';' else j
            back_to_line()
            continue
        if w == 'impl':
            j = skip(t, i + 1)
            if t[j] == '<':
                j = skip(t, behind(t, j, '<', '>'))
            if t[j] == 'Model':
                while t[j] != '{':
                    j += 1
                i = behind(t, j, '{', '}')
                back_to_line()
                continue
        if w == 'use':
            j = i
            while t[j] != ';':
                j += 1
            if ''.join(t[i:j]).split() == ['use', 'std::marker::Model']:
                i = j + 1
                back_to_line()
                continue
        if w in PROOF_WORDS or (ord(w[0]) > 127 and not is_space(w)):
            raise SystemExit('strip: %s: do not know what to do with %r' % (name, w))
        out.append(w)
        i += 1
    text = ''.join(out)
    # a brace that stood below the contract goes back to its line, and a label that only named an invariant goes
    text = re.sub(r'(?m)^( *(?:pub )?(?:const )?fn [^\n]*?) *\n *\{ *$', r'\1 {', text)
    for label in set(re.findall(r"'(\w+): (?:while|loop|for)\b", text)):
        if not re.search(r"\b(?:break|continue) '" + label + r'\b', text):
            text = re.sub(r"'" + label + r': (?=while|loop|for)', '', text)
    return re.sub(r'\n(\s*\n)+', '\n\n', text).strip() + '\n'


name, source, target = sys.argv[1:]
with open(source, encoding='utf-8') as f:
    text = erase(f.read(), name)
# what a crate or a file says of itself stays on top
lines = text.split('\n')
n = 0
while n < len(lines) and lines[n].startswith('//!'):
    n += 1
note = '// Made from %s by tools/strip.sh: change that file, not this one.' % name
text = '\n'.join(lines[:n] + ([''] if n else []) + [note, ''] + lines[n:])
with open(target, 'w', encoding='utf-8', newline='\n') as f:
    f.write(re.sub(r'\n\n\n+', '\n\n', text))
PY
if [ "$MODE" = --file ]; then "$PY" "$T/strip.py" "$2" "$2" "$3"; exit; fi
status=0
for c in $CRATES; do
  mkdir -p "$T/$c"
  for f in "world/$c/src/"*.rt; do "$PY" "$T/strip.py" "$f" "$f" "$T/$c/$(basename "${f%.rt}").rs"; done
  if [ "$MODE" = --check ]; then
    if diff -r "$T/$c" "world/${c}_rs/src" > "$T/diff"; then echo "PASS world/${c}_rs is what world/$c gives"; else
      echo "FAIL world/${c}_rs is out of date (bash tools/strip.sh):"; head -10 "$T/diff"; status=1; fi
  else
    mkdir -p "world/${c}_rs"
    rm -rf "world/${c}_rs/src" && cp -r "$T/$c" "world/${c}_rs/src"
    echo "world/${c}_rs: $(ls "$T/$c" | wc -l) files"
  fi
done
exit $status
