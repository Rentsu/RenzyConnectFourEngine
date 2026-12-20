# Renzy Connect Four Engine

An independent four-in-a-row engine written in Rust.

## Build 003

- 64-bit bitboard representation for the standard 7 × 6 board
- Validated moves, win detection and draws
- Negamax with alpha-beta pruning and depth-limited evaluation
- Center-first move ordering and immediate-win priority
- Bitboard threat masks and safe-move pruning for depth ≥ 2
- Lazy child generation
- Benchmark against the pinned Build 002 commit
- Exact position keys and a bounded transposition table
- Exact, lower and upper score bounds with cache collision verification
- Human vs. engine terminal game
- No third-party Rust dependencies

## Run

```sh
cargo run --release -- 6
```

Choose columns 1–7, or enter `q` to exit. Depth ranges from 1–10.

## Library

```rust
use renzy_connect_four::{best_move, Board};

let mut board = Board::new();
board.play(3).unwrap(); // Library columns use zero-based indexing.
let result = best_move(&board, 6).unwrap();
board.play(result.column).unwrap();
```

## Checks

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

Build 003 is a depth-limited engine, not a perfect solver. Difficulty levels, endgame solving and Android bindings are planned for later builds.

## Benchmark

```sh
cargo run --release --example benchmark
```

The benchmark reports searched nodes, scores, selected columns, and elapsed microseconds for five fixed positions at depth 8. CI compares scores and aggregate node count against the pinned Build 002 commit. Times vary by machine.

## Cache diagnostics

```rust
use renzy_connect_four::{search_with_cache, Board};

let result = search_with_cache(&Board::new(), 8, 65_536).unwrap();
println!("{} hits, {} saved searches", result.cache_hits, result.cache_cutoffs);
```

The default table has 65,536 entries (about 1 MiB of entry storage). Pass 0 to disable it. The table is recreated for every search; it is not persisted between turns.
