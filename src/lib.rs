//! Renzy Connect Four Engine — dependency-free bitboard rules and search.

mod board;
mod book;
mod difficulty;
mod jni;
pub mod native;
mod quality;
mod review;
mod search;
mod table;

pub use board::{perft, Board, MoveError, Outcome, Player, HEIGHT, WIDTH};
pub use book::{BookError, BookMove, OpeningBook};
pub use difficulty::Difficulty;
pub use quality::{MoveAssessment, MoveQuality};
pub use review::{GameReview, PlayerReview, ReviewError, ReviewedMove};
pub use search::{
    best_move, search_adaptive, search_adaptive_with_options, search_with_cache, solve_endgame,
    AdaptiveReport, AnalysisLine, AnalysisReport, EndgameReport, Engine, EngineLimits,
    EngineReport, Evaluation, RootScore, ScoreReport, SearchLimits, SearchOptions, SearchProfile,
    SearchReport, SearchResult, SolvedOutcome, StopReason,
};
pub use table::{BoundPolicy, CachePolicy};
