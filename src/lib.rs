//! Renzy Connect Four Engine — dependency-free bitboard rules and search.

mod board;
mod search;

pub use board::{perft, Board, MoveError, Outcome, Player, HEIGHT, WIDTH};
pub use search::{best_move, SearchResult};
