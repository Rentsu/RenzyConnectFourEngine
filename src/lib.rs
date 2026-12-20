//! Renzy Connect Four Engine — dependency-free bitboard rules and search.

mod board;
mod difficulty;
mod search;
mod table;

pub use board::{perft, Board, MoveError, Outcome, Player, HEIGHT, WIDTH};
pub use difficulty::Difficulty;
pub use search::{
    best_move, search_adaptive, search_adaptive_with_options, search_with_cache, solve_endgame,
    AdaptiveReport, EndgameReport, SearchLimits, SearchOptions, SearchReport, SearchResult,
    SolvedOutcome,
};
