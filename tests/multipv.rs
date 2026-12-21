use renzy_connect_four::{Board, Engine, EngineLimits, Outcome, StopReason, WIDTH};
use std::time::Duration;

fn limits(depth: u8, budget: u64) -> EngineLimits {
    EngineLimits {
        max_depth: depth,
        node_budget: budget,
        time_limit: None,
        endgame_empty_cells: 0,
    }
}

fn position(moves: &[usize]) -> Board {
    let mut board = Board::new();
    for &column in moves {
        board.play(column).unwrap();
    }
    board
}

#[test]
fn immediate_win_does_not_hide_other_legal_moves() {
    let board = position(&[0, 1, 0, 1, 0, 2]);
    let report = Engine::default()
        .analyze(&board, limits(4, 100_000), 7)
        .unwrap();
    assert_eq!(report.completed_depth, 4);
    assert_eq!(report.lines.len(), WIDTH);
    assert_eq!(report.lines[0].column, 0);
    assert_eq!(report.lines[0].score, 99_999);
    assert_eq!(report.lines[0].pv, vec![0]);
    assert!(report
        .lines
        .windows(2)
        .all(|pair| pair[0].score >= pair[1].score));
    for line in &report.lines {
        let mut child = board;
        for &column in &line.pv {
            child.play(column).unwrap();
        }
        assert!(line.pv.len() == 4 || child.outcome() != Outcome::Ongoing);
    }
}

#[test]
fn all_and_top_three_rankings_agree_and_skip_full_columns() {
    let board = position(&[0, 0, 0, 0, 0, 0]);
    let all = Engine::new(0)
        .analyze(&board, limits(4, 100_000), 99)
        .unwrap();
    let top = Engine::new(0)
        .analyze(&board, limits(4, 100_000), 3)
        .unwrap();
    let single = Engine::new(0)
        .analyze(&board, limits(4, 100_000), 0)
        .unwrap();
    assert_eq!(all.lines.len(), 6);
    assert!(all.lines.iter().all(|line| line.column != 0));
    assert_eq!(top.lines, all.lines[..3]);
    assert_eq!(single.lines, all.lines[..1]);
}

#[test]
fn incomplete_iteration_never_replaces_completed_ranking() {
    let board = Board::new();
    let first = Engine::new(0)
        .analyze(&board, limits(1, 100_000), 3)
        .unwrap();
    let budget = first.total_nodes + 1;
    let report = Engine::new(0)
        .analyze(&board, limits(8, budget), 3)
        .unwrap();
    assert_eq!(report.stop_reason, StopReason::NodeBudget);
    assert_eq!(report.total_nodes, budget);
    assert_eq!(report.completed_depth, 1);
    assert_eq!(report.lines, first.lines);
    assert_eq!(report.fallback_column, report.lines[0].column);
}

#[test]
fn zero_budget_and_zero_time_have_no_scored_lines() {
    let board = position(&[0, 1, 0, 1, 0, 2]);
    let mut engine = Engine::default();
    let zero = engine.analyze(&board, limits(8, 0), 3).unwrap();
    assert_eq!(zero.completed_depth, 0);
    assert_eq!(zero.total_nodes, 0);
    assert_eq!(zero.stop_reason, StopReason::NodeBudget);
    assert!(zero.lines.is_empty());
    assert_eq!(zero.fallback_column, 0);
    let timed = engine
        .analyze(
            &board,
            EngineLimits {
                time_limit: Some(Duration::ZERO),
                ..limits(8, 100_000)
            },
            3,
        )
        .unwrap();
    assert_eq!(timed.stop_reason, StopReason::TimeLimit);
    assert_eq!(timed.completed_depth, 0);
    assert!(timed.lines.is_empty());
}

#[test]
fn exact_extension_proves_every_returned_move() {
    let mut board = Board::new();
    for digit in "15315642026425334503106546664320522031".bytes() {
        board.play(usize::from(digit - b'0')).unwrap();
    }
    assert_eq!(board.outcome(), Outcome::Ongoing);
    let report = Engine::default()
        .analyze(
            &board,
            EngineLimits {
                endgame_empty_cells: 4,
                ..limits(1, 100_000)
            },
            7,
        )
        .unwrap();
    assert_eq!(report.completed_depth, 4);
    assert_eq!(report.stop_reason, StopReason::Completed);
    assert_eq!(report.lines.len(), board.legal_moves().len());
    for line in report.lines {
        assert!(line.solved.is_some());
        let mut child = board;
        for column in line.pv {
            child.play(column).unwrap();
        }
        assert_ne!(child.outcome(), Outcome::Ongoing);
    }
}

#[test]
fn terminal_positions_have_no_analysis() {
    let board = position(&[0, 1, 0, 1, 0, 1, 0]);
    assert!(Engine::default()
        .analyze(&board, limits(4, 100_000), 3)
        .is_none());
}

#[test]
fn cli_reports_ranked_lines_and_rejects_invalid_arguments() {
    let binary = env!("CARGO_BIN_EXE_renzy-connect-four");
    let valid = std::process::Command::new(binary)
        .args(["analyze", "-", "2", "3", "100000"])
        .output()
        .unwrap();
    assert!(valid.status.success());
    let stdout = String::from_utf8(valid.stdout).unwrap();
    assert!(stdout.contains("Depth 2"));
    assert_eq!(stdout.matches(" | PV ").count(), 3);

    let invalid = std::process::Command::new(binary)
        .args(["analyze", "8", "2"])
        .output()
        .unwrap();
    assert!(!invalid.status.success());
}
