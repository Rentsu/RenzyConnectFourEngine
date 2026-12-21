use renzy_connect_four::{
    Board, Engine, EngineLimits, MoveError, MoveQuality, Outcome, Player, StopReason,
};
use std::time::Duration;

fn limits(depth: u8, budget: u64) -> EngineLimits {
    EngineLimits {
        max_depth: depth,
        node_budget: budget,
        time_limit: None,
        endgame_empty_cells: 0,
    }
}

const WIN: [usize; 7] = [0, 1, 0, 1, 0, 1, 0];

#[test]
fn reviews_complete_game_and_preserves_move_order() {
    let mut engine = Engine::default();
    let report = engine.review_game(&WIN, limits(4, 1_000_000)).unwrap();
    assert_eq!(report.outcome, Outcome::Win(Player::Red));
    assert_eq!(report.moves.len(), 7);
    assert_eq!(report.red.total_moves, 4);
    assert_eq!(report.yellow.total_moves, 3);
    assert_eq!(report.red.rated_moves, 4);
    assert_eq!(report.yellow.rated_moves, 3);
    assert_eq!(report.stop_reason, StopReason::Completed);
    let mut board = Board::new();
    for (index, row) in report.moves.iter().enumerate() {
        assert_eq!(row.ply, index + 1);
        assert_eq!(row.column, WIN[index]);
        assert_eq!(row.player, board.turn());
        let assessment = row.assessment.unwrap();
        let same_depth = Engine::new(0)
            .analyze(&board, limits(assessment.completed_depth, 1_000_000), 7)
            .unwrap();
        assert_eq!(assessment, same_depth.assess_move(row.column).unwrap());
        board.play(row.column).unwrap();
    }
    assert_eq!(
        report.moves[6].assessment.unwrap().quality,
        MoveQuality::Best
    );
    assert_eq!(
        report.moves[5].assessment.unwrap().quality,
        MoveQuality::Blunder
    );
    assert_eq!(
        report.total_nodes,
        report.moves.iter().map(|row| row.total_nodes).sum::<u64>()
    );
    assert_eq!(report.red.quality_counts.iter().sum::<u8>(), 4);
    assert_eq!(report.yellow.quality_counts.iter().sum::<u8>(), 3);
    assert!(report.red.accuracy.unwrap() <= 100);
    assert!(report.yellow.accuracy.unwrap() <= 100);
}

#[test]
fn shared_budget_and_time_retain_unrated_rows() {
    let mut engine = Engine::new(0);
    for budget in [0, 1, 50, 150, 1000] {
        let report = engine.review_game(&WIN, limits(8, budget)).unwrap();
        assert_eq!(report.moves.len(), WIN.len());
        assert!(report.total_nodes <= budget);
        assert_eq!(
            report.total_nodes,
            report.moves.iter().map(|row| row.total_nodes).sum::<u64>()
        );
        assert_eq!(
            usize::from(report.red.rated_moves + report.yellow.rated_moves),
            report
                .moves
                .iter()
                .filter(|row| row.assessment.is_some())
                .count()
        );
        if budget == 0 {
            assert_eq!(report.red.accuracy, None);
            assert_eq!(report.yellow.accuracy, None);
            assert_eq!(report.stop_reason, StopReason::NodeBudget);
        }
    }
    let timed = engine
        .review_game(
            &WIN,
            EngineLimits {
                time_limit: Some(Duration::ZERO),
                ..limits(8, 1_000_000)
            },
        )
        .unwrap();
    assert_eq!(timed.stop_reason, StopReason::TimeLimit);
    assert_eq!(timed.total_nodes, 0);
    assert!(timed.moves.iter().all(|row| row.assessment.is_none()));
}

#[test]
fn empty_and_partial_games_are_valid() {
    let mut engine = Engine::default();
    let empty = engine.review_game(&[], limits(4, 0)).unwrap();
    assert_eq!(empty.outcome, Outcome::Ongoing);
    assert!(empty.moves.is_empty());
    assert_eq!(empty.red.accuracy, None);
    assert_eq!(empty.yellow.accuracy, None);
    assert_eq!(empty.stop_reason, StopReason::Completed);
    let partial = engine.review_game(&[3, 2, 3], limits(3, 100_000)).unwrap();
    assert_eq!(partial.outcome, Outcome::Ongoing);
    assert_eq!(partial.red.total_moves, 2);
    assert_eq!(partial.yellow.total_moves, 1);
}

#[test]
fn invalid_history_reports_first_bad_ply() {
    let mut engine = Engine::new(0);
    let invalid = engine.review_game(&[3, 7], limits(4, 1)).unwrap_err();
    assert_eq!(invalid.ply, 2);
    assert_eq!(invalid.error, MoveError::InvalidColumn);
    let full = engine.review_game(&[0; 7], limits(4, 1)).unwrap_err();
    assert_eq!(full.ply, 7);
    assert_eq!(full.error, MoveError::FullColumn);
    let mut terminal = WIN.to_vec();
    terminal.push(2);
    let after = engine.review_game(&terminal, limits(4, 1)).unwrap_err();
    assert_eq!(after.ply, 8);
    assert_eq!(after.error, MoveError::GameOver);
}

#[test]
fn cli_reports_player_coverage_and_rejects_impossible_history() {
    let binary = env!("CARGO_BIN_EXE_renzy-connect-four");
    let valid = std::process::Command::new(binary)
        .args(["review", "1212121", "3", "100000"])
        .output()
        .unwrap();
    assert!(valid.status.success());
    let stdout = String::from_utf8(valid.stdout).unwrap();
    assert!(stdout.contains("Red: accuracy"));
    assert!(stdout.contains("Yellow: accuracy"));
    assert!(stdout.contains("Win(Red)"));
    assert!(stdout.contains("rated 4/4"));
    let invalid = std::process::Command::new(binary)
        .args(["review", "12121212", "3", "0"])
        .output()
        .unwrap();
    assert!(!invalid.status.success());
}
