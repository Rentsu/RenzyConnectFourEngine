# Renzy Connect Four Engine

An independent four-in-a-row engine written in Rust.

## Build 008

- 64-bit bitboard representation for the standard 7 × 6 board
- Validated moves, win detection and draws
- Negamax with alpha-beta pruning and depth-limited evaluation
- Center-first move ordering and immediate-win priority
- Bitboard threat masks and safe-move pruning for depth ≥ 2
- Threat-based move ordering with extra weight for playable threats
- Exact mate-in-one, unavoidable loss-in-two, and safe double-threat win-in-three shortcuts
- Lazy child generation
- Benchmark against the pinned Build 007 commit
- Exact position keys and a bounded transposition table
- Canonical mirror keys with orientation-aware cached moves
- Exact, lower and upper score bounds with cache collision verification
- Iterative deepening with a shared node budget and legal fallback
- Previous principal move and same-depth-parity transposition-table move hints in adaptive search
- Aspiration windows with full-window retry on failure
- Principal variation search (PVS) for adaptive search
- Optional history and killer-move ordering heuristics
- Five named difficulty levels
- Human vs. engine terminal game
- No third-party Rust dependencies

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

## Checks

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

Build 008 is a depth-limited engine, not a perfect solver. The tactical shortcuts preserve the depth horizon; full endgame solving and Android bindings are planned for later builds.

## Benchmark

```sh
cargo run --release --example benchmark
```

The benchmark reports searched nodes, scores, selected columns, and elapsed microseconds for five fixed positions at depth 8. CI compares scores and aggregate node count against the pinned Build 002 commit. Times vary by machine. The adaptive benchmark compares completed depth, score,
and total nodes against the pinned Build 006 commit.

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
equivalent. The cache is still per search, not persistent across turns.

## Cache diagnostics

```rust
use renzy_connect_four::{search_with_cache, Board};

let result = search_with_cache(&Board::new(), 8, 65_536).unwrap();
println!("{} hits, {} saved searches", result.cache_hits, result.cache_cutoffs);
```

The default table has 65,536 entries (about 1 MiB of entry storage). Pass 0 to disable it. The table is recreated for every search; it is not persisted between turns.
