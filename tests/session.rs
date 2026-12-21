use renzy_connect_four::{
    best_move, solve_endgame, Board, Engine, EngineLimits, SolvedOutcome, StopReason,
};
use std::time::Duration;

fn position(moves: &str) -> Board {
    let mut board = Board::new();
    for digit in moves.bytes() {
        board.play(usize::from(digit - b'0')).unwrap();
    }
    board
}

fn regular_limits() -> EngineLimits {
    EngineLimits {
        max_depth: 6,
        node_budget: 100_000,
        time_limit: None,
        endgame_empty_cells: 0,
    }
}

#[test]
fn repeated_search_reuses_cache_and_clear_restores_cold_search() {
    let board = Board::new();
    let mut engine = Engine::default();
    let first = engine.search(&board, regular_limits()).unwrap();
    let second = engine.search(&board, regular_limits()).unwrap();

    assert_eq!(first.result.score, second.result.score);
    assert_eq!(first.completed_depth, second.completed_depth);
    assert!(second.cache_hits > 0);
    assert!(second.total_nodes < first.total_nodes);

    engine.clear_cache();
    let cold = engine.search(&board, regular_limits()).unwrap();
    assert_eq!(cold, first);
}

#[test]
fn changing_root_preserves_mate_distances_and_scores() {
    let mut board = position("4516132621600600012306651542");
    let mut engine = Engine::default();
    let limits = EngineLimits {
        max_depth: 4,
        node_budget: 100_000,
        ..EngineLimits::default()
    };

    for _ in 0..4 {
        let report = engine.search(&board, limits).unwrap();
        let reference = solve_endgame(&board, 100_000, 0).unwrap();
        assert_eq!(report.solved, reference.outcome);
        assert!(board.can_play(report.result.column));
        board.play(report.result.column).unwrap();
    }
}

#[test]
fn automatic_endgame_proves_loss_beyond_ten_plies() {
    let board = position("4516132621600600012306651542");
    let limits = EngineLimits {
        max_depth: 4,
        node_budget: 100_000,
        ..EngineLimits::default()
    };
    let report = Engine::default().search(&board, limits).unwrap();
    assert_eq!(report.solved, Some(SolvedOutcome::LossIn(12)));
    assert_eq!(report.completed_depth, 14);
    assert_eq!(report.stop_reason, StopReason::Completed);
}

#[test]
fn zero_time_returns_legal_unproven_fallback() {
    let limits = EngineLimits {
        time_limit: Some(Duration::ZERO),
        ..EngineLimits::default()
    };
    let board = Board::new();
    let report = Engine::default().search(&board, limits).unwrap();
    assert_eq!(report.stop_reason, StopReason::TimeLimit);
    assert_eq!(report.completed_depth, 0);
    assert_eq!(report.total_nodes, 0);
    assert_eq!(report.solved, None);
    assert!(board.can_play(report.result.column));
}

#[test]
fn aborted_search_resets_budget_and_keeps_valid_cache_entries() {
    let board = Board::new();
    let mut engine = Engine::default();
    let short = EngineLimits {
        node_budget: 7,
        ..regular_limits()
    };
    let interrupted = engine.search(&board, short).unwrap();
    assert_eq!(interrupted.stop_reason, StopReason::NodeBudget);
    assert_eq!(interrupted.total_nodes, 7);
    let full = engine.search(&board, regular_limits()).unwrap();
    assert_eq!(full.stop_reason, StopReason::Completed);
    assert_eq!(full.result.score, best_move(&board, 6).unwrap().score);
}

#[test]
fn terminal_search_returns_none() {
    let board = position("0101010");
    assert!(Engine::default()
        .search(&board, EngineLimits::default())
        .is_none());
}
