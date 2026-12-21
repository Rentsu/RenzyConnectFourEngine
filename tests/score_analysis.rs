use renzy_connect_four::{
    Board, CachePolicy, Engine, EngineLimits, Evaluation, RootScore, StopReason,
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

#[test]
fn score_only_matches_full_pv_across_evaluators_and_cache_policies() {
    for evaluation in [Evaluation::Classic, Evaluation::ThreatAware] {
        for policy in [CachePolicy::DirectMapped, CachePolicy::TwoWay] {
            for capacity in [0, 16, 1024] {
                let mut scores = Engine::with_cache_policy(capacity, evaluation, policy);
                let mut pv = Engine::with_cache_policy(capacity, evaluation, policy);
                let mut board = Board::new();
                for next in [3, 2, 3, 4, 1, 5, 2, 2] {
                    let limits = limits(5, 1_000_000);
                    let a = scores.analyze_scores(&board, limits, 7).unwrap();
                    let b = pv.analyze(&board, limits, 7).unwrap();
                    assert_eq!(a.completed_depth, b.completed_depth);
                    assert_eq!(a.stop_reason, StopReason::Completed);
                    assert_eq!(b.stop_reason, StopReason::Completed);
                    assert_eq!(a.fallback_column, b.fallback_column);
                    assert_eq!(
                        a.lines,
                        b.lines
                            .iter()
                            .map(|line| RootScore {
                                column: line.column,
                                score: line.score,
                                solved: line.solved,
                            })
                            .collect::<Vec<_>>()
                    );
                    for column in 0..7 {
                        assert_eq!(a.assess_move(column), b.assess_move(column));
                    }
                    board.play(next).unwrap();
                }
            }
        }
    }
}

#[test]
fn score_only_avoids_pv_work_without_cache() {
    let board = Board::new();
    let limits = limits(6, 1_000_000);
    let scores = Engine::new(0).analyze_scores(&board, limits, 7).unwrap();
    let pv = Engine::new(0).analyze(&board, limits, 7).unwrap();
    assert_eq!(scores.completed_depth, pv.completed_depth);
    assert!(scores.total_nodes < pv.total_nodes);

    let limited = Engine::new(0)
        .analyze_scores(
            &board,
            EngineLimits {
                node_budget: scores.total_nodes,
                ..limits
            },
            7,
        )
        .unwrap();
    assert_eq!(limited, scores);
}

#[test]
fn score_only_preserves_last_completed_iteration_and_fallback() {
    let board = Board::new();
    let one = Engine::new(0)
        .analyze_scores(&board, limits(1, 100_000), 7)
        .unwrap();
    let interrupted = Engine::new(0)
        .analyze_scores(&board, limits(8, one.total_nodes + 1), 7)
        .unwrap();
    assert_eq!(interrupted.completed_depth, 1);
    assert_eq!(interrupted.lines, one.lines);
    assert_eq!(interrupted.stop_reason, StopReason::NodeBudget);
    assert_eq!(interrupted.total_nodes, one.total_nodes + 1);
    let zero = Engine::default()
        .analyze_scores(&board, limits(8, 0), 7)
        .unwrap();
    assert!(zero.lines.is_empty());
    assert!(zero.assess_move(zero.fallback_column).is_none());
    assert!(board.can_play(zero.fallback_column));
    let timed = Engine::default()
        .analyze_scores(
            &board,
            EngineLimits {
                time_limit: Some(Duration::ZERO),
                ..limits(8, 100_000)
            },
            7,
        )
        .unwrap();
    assert_eq!(timed.stop_reason, StopReason::TimeLimit);
    assert!(timed.lines.is_empty());
}

#[test]
fn score_only_exact_extension_matches_full_pv_proofs() {
    let mut board = Board::new();
    for digit in "15315642026425334503106546664320522031".bytes() {
        board.play(usize::from(digit - b'0')).unwrap();
    }
    let limits = EngineLimits {
        endgame_empty_cells: 4,
        ..limits(1, 100_000)
    };
    let a = Engine::default().analyze_scores(&board, limits, 7).unwrap();
    let b = Engine::default().analyze(&board, limits, 7).unwrap();
    assert_eq!(a.completed_depth, 4);
    assert_eq!(b.completed_depth, 4);
    for line in &a.lines {
        assert!(line.solved.is_some());
        assert_eq!(a.assess_move(line.column), b.assess_move(line.column));
    }
}

#[test]
fn score_only_top_lines_and_terminal_match_full_analysis() {
    let mut board = Board::new();
    for column in [0, 0, 0, 0, 0, 0] {
        board.play(column).unwrap();
    }
    let all = Engine::new(0)
        .analyze_scores(&board, limits(4, 100_000), 7)
        .unwrap();
    let top = Engine::new(0)
        .analyze_scores(&board, limits(4, 100_000), 3)
        .unwrap();
    assert_eq!(all.lines.len(), 6);
    assert_eq!(top.lines, all.lines[..3]);
    assert_eq!(top.total_nodes, all.total_nodes);
    assert!(all.lines.iter().all(|line| line.column != 0));

    let mut won = Board::new();
    for column in [0, 1, 0, 1, 0, 1, 0] {
        won.play(column).unwrap();
    }
    assert!(Engine::default()
        .analyze_scores(&won, limits(4, 100_000), 7)
        .is_none());
}
