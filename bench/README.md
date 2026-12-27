# Benchmarking

| File | Purpose |
| --- | --- |
| `src/bench.rs` | Benchmark mode inside the app: scripted camera and CSV output |
| `src/main.rs` | Calls into `bench.rs`: picks the camera, records each frame, exits when done |
| `bench/ab.sh` | Builds two commits and alternates runs between them |
| `bench/compare.py` | Prints the comparison from the CSVs (`ab.sh` runs it for you) |

## Measure one build

```bash
RUSTERIZER_BENCH_FRAMES=2000 cargo run --release
```

A window opens, plays the camera path and closes. Always use `--release`.

| Variable | Default | Meaning |
| --- | --- | --- |
| `RUSTERIZER_BENCH_FRAMES` | unset | Frames to measure. Unset means normal interactive mode |
| `RUSTERIZER_BENCH_OUT` | `bench.csv` | Where to write the CSV |

### The camera path

The camera position depends only on the frame number, never on input or time, so every build is asked to draw the same frames. The FPS limit is turned off.

1. `warmup`: 120 extra frames standing still. They are in the CSV, but `compare.py` ignores them.
2. `orbit` (first half): circles the model. Nothing reaches the near plane.
3. `fly` (second half): moves straight through the model, so near-plane clipping is active. For almost half of these frames the model is already behind the camera and there is nothing to draw.

### CSV columns

Times are in microseconds.

| Column | Meaning |
| --- | --- |
| `frame` | Frame number, starting at 0 with the warmup |
| `segment` | `warmup`, `orbit` or `fly` |
| `transform_us` | Clearing the screen, moving vertices into view space, clipping and projecting |
| `triangle_us` | The pixel loop: edge tests, depth test, texture and lighting |
| `frame_us` | Both of the above plus uploading the image to raylib |
| `tris` | Triangles sent to the pixel loop, after clipping |

`frame_us` stops before raylib draws the window, so it is not the same as 1 / FPS.

## Compare two commits

```bash
bench/ab.sh [A] [B]     # defaults: main HEAD
```

Needs `python3`. **Only committed code is measured**, so commit your change first (a local commit is enough).

| Variable | Default | Meaning |
| --- | --- | --- |
| `FRAMES` | 3000 | Measured frames per run |
| `ROUNDS` | 3 | Runs per commit |
| `AB_DIR` | `target/ab-bench` | Where builds and CSVs go |
| `HARNESS_COMMIT` | the commit that added `src/bench.rs` | Where the benchmark code is taken from |

What it does:

1. Checks out each commit into its own git worktree, `target/ab-bench/A` and `B`. Your own files and branch are not touched.
2. If a commit has no `src/bench.rs`, copies it in and patches the calls into `main.rs`. This is why the benchmark must stay in a commit of its own: the patch is that commit's change to `main.rs`.
3. Builds both with the toolchain from `rust-toolchain.toml`.
4. Alternates the runs (A B, B A, A B, ...), so that heat or background load affects both sides.
5. Prints the comparison. The CSVs stay in `target/ab-bench/results` until the next run.

## Read the results

```
  metric           A med    B med    ...  Δ med            95% CI   A mean   B mean   Δ mean    A p95    B p95   per-run medians A | B
  triangle_us       1280      934    ... -27.0%  [-27.4%, -26.7%]     1304      949   -27.2%     1494     1089   1279 1281 1281 | 932 934 937
```

- **Δ** is B compared with A. Negative means B is faster.
- **med** is the typical frame, **mean** is the average, and **p95** is the time that 95% of frames stay under, which shows slow frames.
- **95% CI** covers noise between frames, not between runs. If it includes 0%, no difference was shown.
- **per-run medians** show the noise between runs. Trust a difference only if it is clearly bigger than the spread within A and within B.
- **mean triangles** should match between A and B. If not, they are not drawing the same thing.

For `orbit`, use the median. For `fly`, use the mean or p95: its frames are either expensive or almost free, so the median falls between the two groups and jumps around.

This measures speed only. It does not check that both commits draw the same image.

## Get reliable numbers

- Plug in the laptop and close other apps.
- Keep the display awake and leave the window alone while it runs.
- Compare numbers from the same `ab.sh` run, not from different days or machines.

## Problems

| Symptom | Cause |
| --- | --- |
| `Failed to determine Monitor` in a log, or no CSV written | The display is asleep. Logs are in `target/ab-bench/results/*.log` |
| `src/bench.rs is not committed on this branch` | Commit the benchmark, or set `HARNESS_COMMIT` |
| `harness patch failed to apply` | That commit's `main.rs` is too different, for example the old `simd` branch |

To remove the worktrees:

```bash
git worktree remove --force target/ab-bench/A
git worktree remove --force target/ab-bench/B
```
