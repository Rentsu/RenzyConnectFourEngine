# Renzy Connect Four Engine

An independent four-in-a-row engine written in Rust.

Build 030 is an engine-only release candidate for Renzy Arcade, not an APK.
The Android ARM64 workflow packages the matching JNI wrapper, C header,
exact source archive, build metadata and SHA-256 checksums. See the
[release candidate checklist](docs/RELEASE_CANDIDATE.md).

## Build 030 — Release Candidate 1

- 64-bit bitboard representation for the standard 7 × 6 board
- Validated moves, win detection and draws
- Negamax with alpha-beta pruning and depth-limited evaluation
- Center-first move ordering and immediate-win priority
- Bitboard threat masks and safe-move pruning for depth ≥ 2
- Threat-based move ordering with extra weight for playable threats
- Exact mate-in-one, unavoidable loss-in-two, and safe double-threat win-in-three shortcuts
- Lazy child generation
- Benchmark against the pinned Build 009 commit
- Exact position keys and a bounded transposition table
- Selectable two-way associative cache with generation-aware replacement
- Canonical mirror keys with orientation-aware cached moves
- Exact, lower and upper score bounds with cache collision verification
- Reused bucket addresses across probe, move hint and recursive store
- Optional same-depth bound merging with unchanged 16-byte cache entries
- Optional cached-window tightening and exact proof restoration
- Packed dual-bound transposition entries with full position keys
- Iterative deepening with a shared node budget and legal fallback
- MultiPV analysis with ranked root scores and verified principal variations
- Same-depth move-quality review with mate-aware classification
- Full game review with shared limits and per-player accuracy/coverage
- Score-only root analysis for faster game review without PV reconstruction
- Exact mirror-score reuse at symmetric roots
- Optional advanced search profile with mirror and mate-range pruning
- Single-pass stable candidate ranking with precomputed priority keys
- Previous principal move and same-depth-parity transposition-table move hints in adaptive search
- Aspiration windows with full-window retry on failure
- Optional parity-aware aspiration windows for gameplay
- Principal variation search (PVS) for adaptive search
- Optional history and killer-move ordering heuristics
- Budgeted exact endgame solver with mate-distance pruning and solved-position caching
- Reusable engine sessions with persistent in-memory transposition tables
- Shared node/time limits and automatic endgame proofs
- Scalar C ABI and dependency-free Java JNI bridge
- ARM64-only Android build artifact with 16 KiB ELF alignment checks
- Android artifact checksums, pinned source metadata and JNI lifecycle checks
- Exact-commit source archive and engine-only RC package
- Five named difficulty levels
- Seeded paired self-play and independent endgame quality benchmark
- Optional threat-aware leaf evaluation with matched-budget A/B testing
- Original deterministic opening book generator and compact mirror-aware lookup
- Bit-parallel window evaluation with equivalent scalar scores
- Optional embedded opening book for Java JNI
- Human vs. engine terminal game
- No third-party Rust dependencies

## Build 027 cache experiments

The search computes the table bucket address once per node and reuses it
for score probes, ordering hints and stores, including after recursive calls.
Every access still checks position keys and depths. Existing constructors
retain the original replacement policy.

```rust
use renzy_connect_four::{BoundPolicy, CachePolicy, Engine, Evaluation, SearchProfile};

let engine = Engine::with_bound_policy(
    65_536,
    Evaluation::Classic,
    CachePolicy::DirectMapped,
    SearchProfile::Advanced,
    BoundPolicy::Dual,
);
```

The experimental merge policy preserves tighter same-direction bounds and
promotes equal opposing bounds to an exact score, retaining the lower-bound
move hint. Unequal opposing bounds still use replacement; no extra per-entry
storage is needed. Cache capacity and native ABI are unchanged. Compare
identical-depth scores and timings with `cargo run --release --example bound_benchmark`.
CI also compares bucket reuse against pinned Build 024 with identical node counts.

The new `Tighten` policy includes merging and uses non-cutting, same-depth
bounds strictly inside the alpha-beta window to narrow it. If the narrowed
search proves the opposite bound at the same score, the two proofs give an
exact result. The lower-bound move is retained when available; the proof
snapshot survives recursive cache replacement. Existing policies and all
native entry points keep their previous behavior.

Build 027 adds `Dual`, which retains the intersection of both bounds for the
same position and depth. Two 18-bit position-relative scores share the existing
score and tag fields, so entries remain 16 bytes with the full 64-bit key,
search depth, move hint and generation intact. The probe can narrow both sides
of the window or cut off with either bound. Equal bounds become exact;
contradictory intervals are not fused. `Dual` is experimental and opt-in.

## Adaptive aspiration

```rust
use renzy_connect_four::Engine;

let mut engine = Engine::default();
engine.set_adaptive_aspiration(true);
```

Build 028 optionally predicts each gameplay score using the last completed
depth of the same parity, with a 128–1024 score-unit half-window based on
recent same-parity drift. Depths one and two use full windows. A failed
narrow search gets at most one full-window retry, charged to the shared
budget; only completed iterations are returned. Ranked analysis and default
constructors are unchanged. The fixed-depth A/B benchmark is available via
`cargo run --release --example aspiration_benchmark`.

## Android integration

Use the [ARM64 integration guide](android/README.md) and the verified package
from Android ARM64 CI. Build 029 preserves JNI API version 1 and all existing
search defaults; the new lifecycle smoke test repeatedly opens, searches,
clears and closes native sessions. Actual Android APK installation and device
runtime remain separate verification steps.

## Run

```sh
cargo run --release -- expert
# Or choose a fixed depth (1–10):
cargo run --release -- 6
```

Choose columns 1–7, or enter `q` to exit. The default preset is Hard. Named levels search within a shared node budget across all iterations.

| Level | Max depth | Node budget |
| --- | ---: | ---: |
| Easy | 2 | 128 |
| Normal | 4 | 2,048 |
| Hard | 6 | 12,000 |
| Expert | 8 | 40,000 |
| Master | 10 | 200,000 |

Numeric depths retain the fixed-depth API. The presets are not Elo-rated, and a node budget is not a wall-clock time guarantee.

## Library

```rust
use renzy_connect_four::{best_move, Board};

let mut board = Board::new();
board.play(3).unwrap(); // Library columns use zero-based indexing.
let result = best_move(&board, 6).unwrap();
board.play(result.column).unwrap();
```

## Adaptive search

```rust
use renzy_connect_four::{search_adaptive, Board, Difficulty};

let report = search_adaptive(&Board::new(), Difficulty::Expert.limits()).unwrap();
println!("Depth {}, {} total nodes", report.completed_depth, report.total_nodes);
```

A budget interruption keeps the last fully completed iteration. If none finishes,
the engine returns a legal tactical fallback with depth zero and an unknown score
represented by zero. `result.nodes` counts the selected iteration only;
`total_nodes` counts all iterations, including interrupted work. An aspiration
retry is charged to the same budget; `aspiration_researches` reports how many
narrow windows required a retry. Both fixed-depth and adaptive searches use threat-based ordering. `pvs_researches` counts
null-window probes that require a full-window retry.

The optional ordering heuristics are disabled by default because their gains
vary by position. They can be selected independently for experiments:

```rust
use renzy_connect_four::{search_adaptive_with_options, Board, Difficulty, SearchOptions};

let report = search_adaptive_with_options(
    &Board::new(),
    Difficulty::Expert.limits(),
    SearchOptions {
        history_heuristic: true,
        killer_moves: true,
        ..SearchOptions::default()
    },
).unwrap();
```

## Exact endgame solver

```rust
use renzy_connect_four::{solve_endgame, Board};

let mut board = Board::new();
for column in [2, 0, 2, 6, 4, 4] {
    board.play(column).unwrap();
}
let report = solve_endgame(&board, 1_000_000, 65_536).unwrap();
println!("{:?}", report.outcome);
```

```sh
cargo run --release -- solve 313755 1000000
```

The CLI accepts a sequence of one-based columns followed by an optional node
budget (default: 1,000,000). Unlike regular search, the solver targets every
remaining ply, even beyond depth 10. It uses mate-distance pruning and cached
exact scores or bounds from the current full-horizon proof. The result is
`WinIn(n)`, `LossIn(n)`, or `Draw` from the side-to-move perspective; if the
budget expires, the outcome is unknown and only a legal fallback is returned.
The standalone solver cache is not persistent across calls; use an `Engine` session to retain it. Solving early-game positions may
require far more nodes than the default budget.

## Reusable engine session

```rust
use renzy_connect_four::{Board, Engine, EngineLimits};
use std::time::Duration;

let mut engine = Engine::default();
let mut board = Board::new();
let limits = EngineLimits {
    time_limit: Some(Duration::from_millis(100)),
    ..EngineLimits::default()
};
if let Some(report) = engine.search(&board, limits) {
    board.play(report.result.column).unwrap();
}
```

Keep the same engine instance between turns. The cache is bounded and stored in
memory; `clear_cache()` resets it. Cached mate scores are normalized to the
position so that a new root does not corrupt distances. The default session
attempts an exact proof with at most 14 empty cells, after iterative deepening,
using the same node budget and time limit. A failed proof retains the last
completed depth. Time limits are cooperative and may have small scheduling
overhead. Existing standalone search APIs retain their behavior. The named CLI presets reuse a session; Expert and Master also enable automatic endgame proofs.

## MultiPV analysis

```sh
cargo run --release -- analyze 4315 8 3 1000000
# Analyze an empty board:
cargo run --release -- analyze - 6 7 1000000
```

Arguments are the one-based move sequence (or `-`), maximum depth (1–10),
number of lines (1–7), and shared node budget. Defaults are depth 8, three
lines and one million nodes; CLI analysis disables automatic exact extension.

```rust
use renzy_connect_four::{Board, Engine, EngineLimits};

let report = Engine::default()
    .analyze(&Board::new(), EngineLimits::default(), 3)
    .unwrap();
for line in report.lines {
    println!("Column {}: {} {:?}", line.column, line.score, line.pv);
}
```

All legal root moves are scored with independent full windows, including
forced losses and non-blocking moves. The requested number of lines is
clamped to 1–7, or fewer if fewer columns are legal. The best scores come
first; ties at the root use center-first ordering. Each PV includes the root
move and a legal optimal continuation at the completed depth (or game over).
Rust columns are zero-based; CLI columns are one-based. Scores and optional
proven outcomes are relative to the original side to move.

Ranking and PV reconstruction share the node/time budget across iterations.
On interruption, the last complete set of lines is returned, never a mix of
depths. Depth zero has no scored lines and supplies a legal fallback column.
Automatic exact endgame extension is supported through `EngineLimits`; an
interrupted extension preserves the regular analysis. MultiPV is more costly
than single-move search and does not change normal gameplay or its defaults.
Analysis is available through Rust, the CLI and the [Java JNI wrapper](android/README.md).
The scalar C ABI and existing JNI search methods are unchanged.

## Move quality review

Review the position **before** the played move and request all seven lines
so the move is included. The engine compares its score to the best score
from the same completed iteration:

```rust
use renzy_connect_four::{Board, Engine, EngineLimits};

let report = Engine::default()
    .analyze(&Board::new(), EngineLimits::default(), 7)
    .unwrap();
if let Some(review) = report.assess_move(3) {
    println!("{:?}: loss {}", review.quality, review.score_loss);
}
```

Every tied best move is Best. For ordinary heuristic scores, raw score loss
uses these initial thresholds (engine evaluation units, **not** centipawns):

| Score loss | Quality |
| ---: | --- |
| 0 | Best |
| 1–5 | Excellent |
| 6–15 | Good |
| 16–35 | Inaccuracy |
| 36–75 | Mistake |
| 76+ | Blunder |

Proven outcome changes take precedence: a proven losing alternative when the
best line is not a proven loss, or a proven draw instead of a proven win,
is a Blunder. A missing winning proof with an unknown alternative outcome
is a Mistake at this depth, not proof that the win is permanently lost.
When both moves retain the same proven win or loss, mate-distance differences
of 1–2, 3–4, and 5+ plies are Excellent, Good, and Inaccuracy respectively.
These labels are heuristic and depth/evaluator dependent; they are not
calibrated Elo estimates, win probabilities, or perfect-play judgments.
A depth-zero result or non-returned move has no assessment. The existing
`analyze` CLI prints the label and raw loss for each line.

## Full game review

```sh
cargo run --release -- review 1212121 8 2000000
```

Review a one-based move history (or `-` for an empty history), maximum
per-move depth (1–10) and total node budget. CLI defaults are depth 8
and two million nodes; it disables automatic endgame extension.

```rust
use renzy_connect_four::{Engine, EngineLimits};

let history = [0, 1, 0, 1, 0, 1, 0];
let report = Engine::default()
    .review_game(&history, EngineLimits {
        node_budget: 2_000_000,
        ..EngineLimits::default()
    })
    .unwrap();
println!("Red: {:?}, Yellow: {:?}", report.red.accuracy, report.yellow.accuracy);
```

Both complete and unfinished histories are accepted. Invalid columns, full
columns and moves after a terminal position are rejected before any analysis;
the Rust error identifies the first invalid ply. The report retains every
move in order, with side to move, played column, stop reason, nodes and an
optional same-depth assessment. The final board's outcome is also included.

Node and cooperative time limits are shared across the entire review, split
among remaining moves; unspent budget is redistributed to subsequent positions.
Each position uses the same reusable cache. If a position cannot complete
depth one, its row is unrated rather than inventing a score. Per-move search
depths may differ, and an aggregate stop reason indicates any interrupted
per-move search, even if later moves finish. No opening-book scores are used.

Per-player accuracy is a rounded mean of label weights over **rated moves only**:

| Label | Weight |
| --- | ---: |
| Best | 100 |
| Excellent | 95 |
| Good | 85 |
| Inaccuracy | 65 |
| Mistake | 35 |
| Blunder | 0 |

The report includes total/rated/unrated moves and all six label counts.
No rated moves means unknown accuracy, not zero percent. Compare accuracy
only with the review depth and coverage in mind; it is a heuristic quality
index, not a win probability, calibrated Elo, or perfect-play score.
The Java JNI wrapper exposes the same native game review and summaries.

## Score-only analysis

```rust
use renzy_connect_four::{Board, Engine, EngineLimits};

let report = Engine::default()
    .analyze_scores(&Board::new(), EngineLimits::default(), 7)
    .unwrap();
if let Some(review) = report.assess_move(3) {
    println!("{:?}: loss {}", review.quality, review.score_loss);
}
```

Score-only analysis shares the same full-window root scoring, sorting,
iterative-deepening, proof and move-quality logic as full MultiPV. Its
`RootScore` records have no principal variation. It completes an iteration
when every legal root score is available; full MultiPV additionally requires
verified continuations. Game review now uses score-only analysis internally,
so no Java API change is needed. Single-position `analyze()` still returns
complete verified PVs. Under finite budgets, review may finish a different
depth, so labels and coverage may change; same-depth scores are equivalent.

```sh
cargo run --release --example review_benchmark
```

CI runs the identical seeded workload against pinned Build 021 at fixed
depth and a limited node budget. It checks all fixed-depth assessments
and same-depth limited-budget assessments, gates aggregate fixed-depth
node count, and reports coverage, depth sums and elapsed time. Download
the `renzy-connect-four-review-report` artifact for the CSVs. Timing
depends on the machine and is informational, not Android latency.

## Advanced search profile

```rust
use renzy_connect_four::{Board, CachePolicy, Engine, EngineLimits, Evaluation, SearchProfile};

let mut engine = Engine::with_search_profile(
    65_536,
    Evaluation::Classic,
    CachePolicy::DirectMapped,
    SearchProfile::Advanced,
);
let report = engine.search(&Board::new(), EngineLimits::default());
```

All ranked analysis now reuses exact mirror-sibling scores on a board that
is identical under horizontal reflection, retaining both columns even with
the cache disabled. The opt-in Advanced profile also skips equivalent
internal branches, prefers playable threats over floating threats, uses
history/killer tie-breaking, and applies safe mate-distance score bounds
to depth-limited searches. It never uses speculative reductions or
forward-pruning of unsolved moves. The evaluator and cache policy are
independently selectable; existing constructors and native defaults retain
the Baseline profile.

```sh
cargo run --release --example ordering_benchmark
```

CI tests complete-depth score/proof parity across seeded positions,
evaluators and cache policies. The ordering report compares gameplay and
ranked analysis at two cache sizes. Node and timing gains vary by workload;
the profile remains opt-in until device-level results justify a default
change.

## Lightweight move ordering

Build 024 replaces the two stable ordering passes with one stack-based
insertion pass over at most seven valid candidates. Each priority key is
computed only once, preserving the previous PV/cache, threat, killer,
history and center-first tie order. The single-candidate path avoids
ranking altogether. No search depth, evaluation, proof or pruning rules
are changed. Both search profiles benefit; the experimental Advanced
profile remains opt-in.

CI compares the candidate order against the previous stable sorting
algorithm on seeded legal positions and compares actual engine workloads
against pinned Build 023 (the same 85-position suite and cache sizes).
The benchmark checks exact node-count parity and reports median time
over three paired runs; timings are informational and not Android
device measurements. Download the `renzy-connect-four-lightweight-report`
artifact for the raw CSVs and summary.

## Native integration

`cargo build --release --lib` builds the Rust library and a native shared
library. The scalar C ABI in `include/renzy_connect_four.h` is suitable
for wrapping with Android JNI. It accepts packed move sequences and supplies
a legal column or an error sentinel. The C ABI is stateless; Java JNI and Rust sessions retain their caches.

For Android, use the [Java wrapper and ARM64 build instructions](android/README.md).
The Android ARM64 workflow packages the shared library and Java sources.

## Checks

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

Build 030 is a depth-limited engine, not a perfect solver. The regular engine remains depth-limited. The separate exact solver can prove an outcome across all remaining plies, subject to its node budget. The Java JNI bridge exposes reusable search sessions and their result metadata.

## Benchmark

```sh
cargo run --release --example benchmark
```

The benchmark reports searched nodes, scores, selected columns, and elapsed microseconds for five fixed positions at depth 8. CI compares scores and aggregate node count against the pinned Build 009 commit. Times vary by machine. The adaptive benchmark compares completed depth, score,
and total nodes against the pinned Build 009 commit.

```sh
cargo run --release --example adaptive_benchmark
```

## Mirror symmetry

`Board::position_key()` retains its exact, orientation-specific encoding.
`Board::canonical_position_key()` returns a shared key for mirrored boards
along with a reflection flag. Cached columns are stored in canonical orientation
and converted back before being used for move ordering. `Board::mirrored()`
returns a reflected copy without changing the turn, outcome or move count.

Equally scored moves may differ between mirrored positions; their scores remain
equivalent. Standalone functions use per-search caches; reusable sessions retain them.

## Cache diagnostics

```rust
use renzy_connect_four::{search_with_cache, Board};

let result = search_with_cache(&Board::new(), 8, 65_536).unwrap();
println!("{} hits, {} saved searches", result.cache_hits, result.cache_cutoffs);
```

The default table has 65,536 entries (about 1 MiB of entry storage). Pass 0 to disable it. Standalone searches recreate the table for every search; reusable sessions keep it between turns.

## Difficulty calibration

```sh
cargo run --release --example strength_benchmark -- target/strength 12
```

A fixed seed generates unique, legal, nonterminal openings of 4–8 plies.
Adjacent CLI and Build 012 Arcade presets play each same opening twice,
swapping colors. Each player has its own persistent cache, reset between
games. The report records higher-level wins, draws, losses, score percentage,
nodes, turns, depth sums, and interrupted searches. The three Arcade profiles
mirror the app's depth/node/endgame settings, but time limits are deliberately
disabled for reproducibility; this is not an Android latency benchmark.

A second suite generates 24 unique late-game positions with 10–14 empty cells,
retaining only positions with no immediate win and at least two safe moves
with different win/draw/loss outcomes. An independent exhaustive minimax
using the board rules and its own exact memo evaluates every legal column
without engine search, evaluation, or search-table reuse.
Each preset gets a fresh cache per oracle position. The resulting CSV files
record per-position optimal choices and aggregate accuracy.

CI runs 24 paired openings per match-up (288 games total) plus 192 oracle
searches. Download `renzy-connect-four-strength-report` from the Rust CI
workflow. The sample is small and internal to this engine: score percentages
are not Elo ratings, and no strict strength ordering is guaranteed by depth
or node budget. Do not adjust a preset solely on this sample. No preset
settings or Android JNI interface were changed in this build.

## Experimental threat-aware evaluation

```rust
use renzy_connect_four::{Board, Engine, EngineLimits, Evaluation};

let mut engine = Engine::with_evaluation(65_536, Evaluation::ThreatAware);
let result = engine.search(&Board::new(), EngineLimits::default());
```

This evaluator weights distinct winning squares once, giving extra weight to
playable threats and threats that need one more supporting token. It also
scores central columns and open one-/two-token windows. It is not an exact
opening book or a proof of a forced win. Each session fixes its evaluator so
transposition-table scores cannot be mixed across evaluators. The classic
evaluator remains the default, including the C and JNI entry points.

```sh
cargo run --release --example strength_benchmark -- target/evaluation 48 evaluation
```

The A/B mode uses a different opening seed from the difficulty calibration
suite. It compares identical Arcade depth/node/cache/endgame settings, with
paired colors and independent sessions. The 288 games and 144 independent
endgame checks are an internal strength comparison, not Elo or a timing
benchmark. Time limits are disabled to isolate search quality.

## Opening book

Generate a book containing every legal canonical position up to five plies,
using the engine's own classic fixed-depth search:

```sh
cargo run --release --example generate_opening_book -- target/opening-book.bin 5 8
cargo run --release -- expert --book target/opening-book.bin
```

The Rust CI workflow also publishes a generated depth-8 book. Book moves
require zero live search nodes and use a mirror-aware binary search. On a
miss, normal engine search resumes. The terminal game checks the book's
depth against the selected depth or named difficulty. Because the book is
generated with an offline fixed-depth search, a book hit may be stronger
than the corresponding budget-limited live preset; use it only when desired.

```rust
use renzy_connect_four::{Board, OpeningBook};

let data = std::fs::read("target/opening-book.bin").unwrap();
let book = OpeningBook::from_bytes(&data).unwrap();
book.validate_coverage().unwrap();
let recommendation = book.lookup(&Board::new());
```

The binary consists of a 16-byte versioned header and sorted 16-byte records.
The header stores the number of records, covered plies and classic search
depth. Records store canonical position key, signed score and zero-based
column; reserved bytes are zero. The loader checks bounds and structural
integrity; the coverage validator checks each expected legal position and
recommended column. Only load trusted books; format validation does not
authenticate content or prove heuristic scores. The generated book is not
a perfect-play opening database; depth-limited scores are not solved results.

The Rust library, terminal game and Java JNI support explicit book lookup.
The ARM64 artifact embeds a generated depth-8 book. Regular JNI search and
C ABI defaults are unchanged; no external book assets or third-party datasets
are used. See [Android integration](android/README.md).

## Evaluation performance

The standard and threat-aware evaluators now score the four directions using
parallel bit planes instead of scanning 69 windows individually. The exact
window weights, scores and search decisions are unchanged. Tests compare both
weight sets against the previous scalar implementation over 20,000 disjoint
bitboard pairs. CI compares the same fixed-depth workload against Build 015;
the timing report is informational because wall-clock measurements vary.

## Transposition-table policies

```rust
use renzy_connect_four::{Board, CachePolicy, Engine, EngineLimits, Evaluation};

let mut engine = Engine::with_cache_policy(
    65_536,
    Evaluation::Classic,
    CachePolicy::TwoWay,
);
let report = engine.search(&Board::new(), EngineLimits::default());
```

The two-way policy can keep two conflicting positions (or two depth-specific
entries for one position) in the same bucket. Bounds still require a matching
full key and exact search depth. Deeper, exact and recent results are retained
preferentially; stale entries yield to active positions, and weaker updates
cannot overwrite an exact or tighter same-direction bound. The generation
counter advances once per root search, clearing on wrap to avoid stale-age
aliasing. The same 16-byte entry size and total entry capacity are retained.

```sh
cargo run --release --example cache_benchmark
```

The benchmark compares both policies at 1,024, 16,384 and 65,536 entries
using identical positions and search limits. It checks exact score, completed
depth and proven outcome parity, and reports nodes, hits, cutoffs and elapsed
microseconds for cold, persistent and repeated searches. Timing is informative.
The original direct policy remains available; the new policy does not change
opening-book format, Java signatures, or difficulty settings.
