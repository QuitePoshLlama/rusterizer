#!/usr/bin/env bash
# A/B benchmark two commits of rusterizer on the same scripted camera path.
#
#   bench/ab.sh [BASE_REF] [TEST_REF]     (defaults: main, HEAD)
#
# Env knobs:
#   FRAMES=3000      measured frames per run (half orbit, half fly-through), plus 120 warmup frames
#   ROUNDS=3         runs per build, interleaved A B B A A B ... to spread out thermal drift
#   AB_DIR=target/ab-bench   where the worktrees, builds and CSVs go
#   HARNESS_COMMIT=<sha>     commit the harness is taken from (default: the one that added src/bench.rs)
#
# Each ref is checked out into its own git worktree. If it lacks src/bench.rs, the harness is
# patched in from the commit that added it. Only committed code is measured. Both builds use this repo's rust-toolchain.toml so the compiler is
# identical even for commits that predate the toolchain pin.
set -euo pipefail

ROOT="$(git rev-parse --show-toplevel)"
cd "$ROOT"
BASE_REF="${1:-main}"
TEST_REF="${2:-HEAD}"
FRAMES="${FRAMES:-3000}"
ROUNDS="${ROUNDS:-3}"
AB_DIR="$(mkdir -p "${AB_DIR:-target/ab-bench}" && cd "${AB_DIR:-target/ab-bench}" && pwd)"
HARNESS_COMMIT="${HARNESS_COMMIT:-$(git log --diff-filter=A --format=%H -- src/bench.rs | tail -1)}"
[ -n "$HARNESS_COMMIT" ] || { echo "src/bench.rs is not committed on this branch" >&2; exit 1; }
TOOLCHAIN="$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)"

PATCH="$AB_DIR/harness-main.patch"
git diff "$HARNESS_COMMIT^" "$HARNESS_COMMIT" -- src/main.rs > "$PATCH"

prepare() { # label ref
  local label="$1" ref="$2" wt="$AB_DIR/$1"
  local sha; sha="$(git rev-parse --verify "$ref^{commit}")"
  if [ -d "$wt" ]; then
    git -C "$wt" reset --quiet --hard   # also clears a half-applied patch from a failed earlier run
    git -C "$wt" clean --quiet -fd      # copied-in harness files would block the checkout
    git -C "$wt" checkout --quiet --detach "$sha"
  else
    git worktree add --quiet --detach "$wt" "$sha"
  fi
  cp rust-toolchain.toml "$wt/"
  if [ ! -f "$wt/src/bench.rs" ]; then
    git show "$HARNESS_COMMIT:src/bench.rs" > "$wt/src/bench.rs"
    if [ -s "$PATCH" ]; then
      git -C "$wt" apply --3way "$PATCH" || { echo "harness patch failed to apply on $ref" >&2; exit 1; }
    fi
  fi
  echo "== building $label ($ref = ${sha:0:7}) with $TOOLCHAIN"
  (cd "$wt" && cargo +"$TOOLCHAIN" build --release --quiet)
}

run() { # label round
  local label="$1" round="$2" wt="$AB_DIR/$1"
  echo "-- run $label round $round"
  (cd "$wt" && RUSTERIZER_BENCH_FRAMES="$FRAMES" RUSTERIZER_BENCH_OUT="$AB_DIR/results/${label}_r${round}.csv" \
     ./target/release/rusterizer > "$AB_DIR/results/${label}_r${round}.log" 2>&1)
}

prepare A "$BASE_REF"
prepare B "$TEST_REF"
rm -rf "$AB_DIR/results" && mkdir -p "$AB_DIR/results"

for ((r = 1; r <= ROUNDS; r++)); do
  if (( r % 2 )); then run A "$r"; run B "$r"; else run B "$r"; run A "$r"; fi
done

python3 "$ROOT/bench/compare.py" "$AB_DIR/results" --a-label "A: $BASE_REF" --b-label "B: $TEST_REF"
