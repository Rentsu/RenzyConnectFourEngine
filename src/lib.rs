//! Renzy Connect Four Engine — dependency-free bitboard rules and search.

mod board;
mod search;
mod table;

pub use board::{perft, Board, MoveError, Outcome, Player, HEIGHT, WIDTH};
pub use search::{best_move, search_with_cache, SearchReport, SearchResult};
