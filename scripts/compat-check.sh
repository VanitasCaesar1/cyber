#!/bin/sh
# Check that two cyber binaries can share one index, in both directions.
#
#   scripts/compat-check.sh <old-cyber> <new-cyber>
#
# An index written by one cyber must stay readable by the other: `Index::open`
# accepts formats 1 and 2 (crates/cyber-core/src/index.rs), and a release that
# changes what it writes into `index.sqlite` must keep the previous release
# working. A throwaway CYBER_HOME is built from the repository's synthetic
# fixtures (fixtures/eval), so nothing is read from or written to a real home.
# Four scenarios run against it.
#
#   1. NEW writes the index, OLD reads it: recall, stats, doctor, brief and
#      ingest all exit 0, and OLD finds the same hits as NEW (the same
#      session and turn for every query; scores and snippets are not
#      compared, they are each binary's own ranking).
#   2. OLD writes the index, NEW opens and ingests it: the same hits.
#   3. NEW ingests, OLD ingests a changed transcript, NEW ingests another
#      change: NEW's recall and turns table equal a fresh `ingest --full` on a
#      separate copy.
#   4. A file whose size and date do not move: NEW ingests it, OLD ingests a
#      same-length edit, the bytes are put back, NEW ingests. The index must
#      equal a fresh `ingest --full`: whatever NEW remembers about the file
#      from its own ingest cannot hide what OLD wrote in between. It runs only
#      when OLD is older than 0.9.0: from 0.9.0 OLD skips that file too.
#
# In scenarios 1 and 2 one transcript is deleted after the first ingest and
# another is changed, as on a real machine (an index keeps sessions whose
# transcript is gone). After every ingest the index's PRAGMA user_version must
# still be 2: a new index format is a decision, not a side effect
# (docs/designs/). `rollup.sqlite` is not checked.
#
# Needs sqlite3. Each command runs under `env -i` with HOME, CYBER_HOME and
# CYBER_T3_STATE set per scenario, so neither binary sees ~/.claude, ~/.codex,
# ~/.cyber or the host's agent variables. Exits 1 at the first failed check,
# naming it. The scratch folder is deleted on exit; set COMPAT_KEEP=1 to keep
# it and print where it is.

set -eu

if [ $# -ne 2 ]; then
  echo "usage: $0 <old-cyber> <new-cyber>" >&2
  exit 2
fi
here=$(cd "$(dirname "$0")" && pwd)
fixtures=$here/../fixtures/eval
abs() { case $1 in /*) printf '%s' "$1" ;; *) printf '%s/%s' "$PWD" "$1" ;; esac; }
OLD=$(abs "$1")
NEW=$(abs "$2")
for b in "$OLD" "$NEW"; do
  [ -x "$b" ] || { echo "not an executable: $b" >&2; exit 2; }
done
command -v sqlite3 >/dev/null || { echo "sqlite3 is needed" >&2; exit 2; }
[ -d "$fixtures/transcripts" ] || { echo "no fixtures at $fixtures" >&2; exit 2; }

root=$(mktemp -d "${TMPDIR:-/tmp}/cyber-compat.XXXXXX")
cleanup() {
  if [ "${COMPAT_KEEP:-}" = 1 ]; then echo "kept $root"; else rm -rf "$root"; fi
}
trap cleanup EXIT

fail() { echo "FAIL: $*" >&2; exit 1; }
step() { printf '  %s\n' "$*"; }

# run <binary> <scenario> <args...>: one cyber command inside a scenario's sandbox.
run() {
  bin=$1 sc=$2
  shift 2
  env -i HOME="$root/$sc" CYBER_HOME="$root/$sc/home" CYBER_T3_STATE="$root/$sc/none" \
    PATH=/usr/bin:/bin LANG=C.UTF-8 "$bin" "$@"
}
# ok <binary> <scenario> <args...>: the command must exit 0.
ok() {
  b=$1 s=$2
  shift 2
  if ! out=$(run "$b" "$s" "$@" 2>&1); then
    fail "$(basename "$b") $* (in $s): $out"
  fi
}

# mk <scenario>: a home, a workspace with the eval notes, the eval transcripts.
mk() {
  sc=$1
  mkdir -p "$root/$sc/ws" "$root/$sc/home"
  cp -R "$fixtures/notes" "$root/$sc/ws/notes"
  cp -R "$fixtures/transcripts" "$root/$sc/tr"
  # Old files: a binary that skips a file by its size and time (stat) trusts
  # only a file not modified in the last minutes, so files made just now would
  # leave that path unexercised.
  find "$root/$sc/tr" -type f -exec touch -t 202611010000 {} +
  run "$NEW" "$sc" init --workspace "$root/$sc/ws" --notes-dir notes \
    --entry-note "notes/START HERE.md" >/dev/null
  printf 'workspace = "%s/ws"\ntranscript_roots = ["%s/tr"]\n' "$root/$sc" "$root/$sc" \
    >"$root/$sc/home/config.toml"
}

# The words the queries search for: topics from most of the fixtures' sessions,
# plus the words the changes add.
queries="thumbnail upload backup deploy logins release expire search cache compatchurnone compatchurntwo"

# recall <binary> <scenario>: every query's hits, as JSON lines.
recall() {
  for q in $queries; do
    echo "== $q"
    run "$1" "$2" recall "$q" --json --limit 200
  done
}
# ids <binary> <scenario>: which turns every query finds, one "session ordinal"
# per hit, sorted within a query (the order of ties is not part of the index).
ids() {
  for q in $queries; do
    echo "== $q"
    out=$(run "$1" "$2" recall "$q" --json --limit 200 2>&1) || { echo "$out"; return 1; }
    printf '%s\n' "$out" |
      sed -n 's/.*"ordinal":\([0-9]*\),.*"session":"\([^"]*\)".*/\2 \1/p' | sort
  done
}
# same_recall <scenario> <label> <binary> <expected-file> [full]: the hits must
# equal the file's. With `full` the whole JSON must, scores included; that is
# for one binary compared with itself.
same_recall() {
  if [ "${5:-}" = full ]; then
    recall "$3" "$1" >"$root/got.txt" 2>&1 || fail "recall exited nonzero with $(basename "$3") ($2): $(tail -3 "$root/got.txt")"
  else
    ids "$3" "$1" >"$root/got.txt" 2>&1 || fail "recall exited nonzero with $(basename "$3") ($2): $(tail -3 "$root/got.txt")"
  fi
  if ! cmp -s "$root/got.txt" "$4"; then
    diff "$4" "$root/got.txt" | head -10 >&2 || true
    fail "recall hits differ ($2)"
  fi
}
# sessions <scenario>: the sessions table, in a fixed order.
sessions() { sqlite3 "$root/$1/home/index.sqlite" 'SELECT * FROM sessions ORDER BY 1'; }
# has_hits <ids-file> <word>: the word's query found at least one turn.
has_hits() {
  awk -v w="== $2" '$0 == w { f = 1; next } /^==/ { f = 0 } f { n++ } END { exit !n }' "$1"
}
# turns <scenario>: every indexed turn, in a fixed order.
turns() {
  sqlite3 "$root/$1/home/index.sqlite" \
    'SELECT session_id, ordinal, role, ts, tool_name, text FROM turns ORDER BY session_id, CAST(ordinal AS INTEGER)'
}
# fresh_copy <scenario>: scenario `fresh` gets the same transcripts, notes and
# config and no index; `ingest --full` there is what the index should equal.
fresh_copy() {
  rm -rf "$root/fresh"
  mkdir -p "$root/fresh/ws" "$root/fresh/home"
  cp -R "$root/$1/ws/." "$root/fresh/ws/"
  cp -R "$root/$1/home/." "$root/fresh/home/"
  rm -f "$root/fresh/home/index.sqlite" "$root/fresh/home/index.sqlite-"*
  cp -Rp "$root/$1/tr" "$root/fresh/tr"
  sed "s|$root/$1|$root/fresh|g" "$root/$1/home/config.toml" >"$root/fresh/home/config.toml"
  ok "$NEW" fresh ingest --full
  version fresh "fresh --full"
}
version() {
  v=$(sqlite3 "$root/$1/home/index.sqlite" 'PRAGMA user_version')
  [ "$v" = 2 ] || fail "user_version is $v after: $2 (in $1); the index format is 2"
}

# remove_one / change <scenario> <n> <word>: the churn of a real machine. A
# changed file is dated again (another day per file) as old as the rest.
remove_one() { rm "$root/$1/tr/claude-code/eval-08.jsonl"; }
change() {
  sc=$1 n=$2 word=$3
  printf '%s\n' "{\"parentUuid\":null,\"isSidechain\":false,\"userType\":\"external\",\"cwd\":\"/work/tern\",\"sessionId\":\"eval-$n\",\"version\":\"0.0.0-synthetic\",\"gitBranch\":\"main\",\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"a later question about $word\"},\"uuid\":\"0000000$n-0000-4000-8000-0000000000ff\",\"timestamp\":\"2026-11-09T10:00:00.000Z\"}" \
    >>"$root/$sc/tr/claude-code/eval-$n.jsonl"
  touch -t "202611${n}0000" "$root/$sc/tr/claude-code/eval-$n.jsonl"
}

# reads <old-or-new binary> <scenario> <label> <expected-file>: the read commands
# a scheduled job and a person use, and then ingest, all exiting 0.
reads() {
  bin=$1 sc=$2 label=$3 expected=$4
  same_recall "$sc" "$label: recall" "$bin" "$expected"
  ok "$bin" "$sc" stats repeats
  ok "$bin" "$sc" doctor
  ok "$bin" "$sc" brief --task thumbnail
  before=$(sessions "$sc")
  ok "$bin" "$sc" ingest
  [ "$before" = "$(sessions "$sc")" ] || fail "ingest changed the sessions table ($label)"
  same_recall "$sc" "$label: recall after ingest" "$bin" "$expected"
  version "$sc" "$label"
}

echo "old: $("$OLD" --version)   new: $("$NEW" --version)"
# Scenario 4 needs an OLD that indexes every changed file. From 0.9.0, ingest
# also skips a file whose size, date and inode did not move, so OLD leaves the
# edit alone and the scenario has nothing to test.
old_version=$("$OLD" --version | awk '{print $2}')
case $old_version in
  [0-9]*.[0-9]*.[0-9]*) ;;
  *) fail "cannot read the old cyber's version from: $("$OLD" --version)" ;;
esac
lower=$(printf '%s\n0.9.0\n' "$old_version" | sort -t. -k1,1n -k2,2n -k3,3n | head -n 1)
if [ "$lower" = 0.9.0 ]; then old_skips_unchanged=yes; else old_skips_unchanged=no; fi

echo "1. new writes, old reads"
mk one
ok "$NEW" one ingest
remove_one one
change one 03 compatchurnone
ok "$NEW" one ingest
version one "new ingest"
ids "$NEW" one >"$root/one.txt"
has_hits "$root/one.txt" compatchurnone || fail "the change was not indexed by the new binary"
[ "$(sqlite3 "$root/one/home/index.sqlite" "SELECT count(*) FROM sessions WHERE id = 'eval-08'")" = 1 ] || fail "the deleted transcript's session left the index"
reads "$OLD" one "old reads new's index" "$root/one.txt"
step "ok"

echo "2. old writes, new opens"
mk two
ok "$OLD" two ingest
remove_one two
change two 03 compatchurnone
ok "$OLD" two ingest
version two "old ingest"
ids "$OLD" two >"$root/two.txt"
has_hits "$root/two.txt" compatchurnone || fail "the change was not indexed by the old binary"
reads "$NEW" two "new opens old's index" "$root/two.txt"
step "ok"

echo "3. new, old ingests a change, new: equals a fresh --full"
mk three
ok "$NEW" three ingest
change three 03 compatchurnone
ok "$OLD" three ingest
version three "old ingest of a change"
change three 05 compatchurntwo
ok "$NEW" three ingest
version three "new ingest after old's"
ids "$NEW" three >"$root/three-ids.txt"
has_hits "$root/three-ids.txt" compatchurnone || fail "old's change is missing from the index"
has_hits "$root/three-ids.txt" compatchurntwo || fail "new's change is missing from the index"
recall "$NEW" three >"$root/three.txt"
fresh_copy three
same_recall fresh "incremental result equals a fresh --full" "$NEW" "$root/three.txt" full
[ "$(turns three)" = "$(turns fresh)" ] || fail "the turns table differs from a fresh --full (scenario 3)"
step "ok"

echo "4. a file whose size and date do not move: new, old edits it, new"
if [ "$old_skips_unchanged" = yes ]; then
  step "skipped: cyber $old_version also skips a file whose size and date did not move"
  echo "compat-check: all scenarios passed"
  exit 0
fi
mk four
f=$root/four/tr/claude-code/eval-02.jsonl
grep -q thumbnail "$f" || fail "fixture eval-02 no longer mentions thumbnail"
cp -p "$f" "$root/eval-02.orig"
ok "$NEW" four ingest
# The same length, the same inode, the same date: only the bytes change.
sed 's/thumbnail/thumbzzzz/g' "$f" >"$root/eval-02.edit"
[ "$(wc -c <"$root/eval-02.edit")" = "$(wc -c <"$f")" ] || fail "the edit changed the file's size"
cat "$root/eval-02.edit" >"$f"
touch -t 202611010000 "$f"
ok "$OLD" four ingest
version four "old ingest of an edit that kept size and date"
turns four | grep -q 'thumbzzzz' || fail "old did not index the same-length edit, so this scenario proves nothing"
cat "$root/eval-02.orig" >"$f"
touch -t 202611010000 "$f"
ok "$NEW" four ingest
version four "new ingest after old's"
fresh_copy four
[ "$(turns four)" = "$(turns fresh)" ] || fail "the turns table differs from a fresh --full (scenario 4): new kept what old wrote for a file it believed unchanged"
step "ok"

echo "compat-check: all scenarios passed"
