use renzy_connect_four::{
    Board, CachePolicy, Engine, EngineLimits, Evaluation, SearchProfile, StopReason,
};

fn limits(depth: u8, budget: u64) -> EngineLimits {
    EngineLimits {
        max_depth: depth,
        node_budget: budget,
        time_limit: None,
        endgame_empty_cells: 0,
    }
}

#[test]
fn mirror_reuse_keeps_all_root_columns_and_saves_nodes_without_cache() {
    let board = Board::new();
    assert!(board.is_symmetric());
    let report = Engine::new(0)
        .analyze_scores(&board, limits(1, 100), 7)
        .unwrap();
    assert_eq!(report.lines.len(), 7);
    assert_eq!(report.total_nodes, 4);
    for line in &report.lines {
        let other = report
            .lines
            .iter()
            .find(|other| other.column == 6 - line.column)
            .unwrap();
        assert_eq!(line.score, other.score);
        assert_eq!(line.solved, other.solved);
    }

    let mut asymmetric = Board::new();
    asymmetric.play(0).unwrap();
    asymmetric.play(6).unwrap();
    // Occupied squares are symmetric, but colors are not.
    assert!(!asymmetric.is_symmetric());
    let report = Engine::new(0)
        .analyze_scores(&asymmetric, limits(1, 100), 7)
        .unwrap();
    assert_eq!(report.total_nodes, 7);

    let mut symmetric = Board::new();
    for column in [0, 3, 6, 3] {
        symmetric.play(column).unwrap();
    }
    assert!(symmetric.is_symmetric());
}

#[test]
fn advanced_profile_matches_baseline_fixed_depth_scores_and_assessments() {
    for evaluation in [Evaluation::Classic, Evaluation::ThreatAware] {
        for policy in [CachePolicy::DirectMapped, CachePolicy::TwoWay] {
            for capacity in [0, 16, 1024] {
                let mut base = Engine::with_search_profile(
                    capacity,
                    evaluation,
                    policy,
                    SearchProfile::Baseline,
                );
                let mut advanced = Engine::with_search_profile(
                    capacity,
                    evaluation,
                    policy,
                    SearchProfile::Advanced,
                );
                let mut board = Board::new();
                for next in [3, 2, 3, 4, 1, 5, 2, 2] {
                    let limits = limits(5, 1_000_000);
                    let a = base.analyze_scores(&board, limits, 7).unwrap();
                    let b = advanced.analyze_scores(&board, limits, 7).unwrap();
                    assert_eq!(a.stop_reason, StopReason::Completed);
                    assert_eq!(b.stop_reason, StopReason::Completed);
                    assert_eq!(a.completed_depth, b.completed_depth);
                    assert_eq!(a.lines, b.lines);
                    for column in 0..7 {
                        assert_eq!(a.assess_move(column), b.assess_move(column));
                    }
                    let pv = advanced.analyze(&board, limits, 7).unwrap();
                    assert_eq!(pv.completed_depth, b.completed_depth);
                    for line in pv.lines {
                        let mut copy = board;
                        for column in line.pv {
                            copy.play(column).unwrap();
                        }
                    }
                    board.play(next).unwrap();
                }
            }
        }
    }
}

#[test]
fn advanced_profile_matches_exact_endgame_and_preserves_budget() {
    let mut board = Board::new();
    for digit in "15315642026425334503106546664320522031".bytes() {
        board.play(usize::from(digit - b'0')).unwrap();
    }
    let limits = EngineLimits {
        endgame_empty_cells: 4,
        ..limits(1, 100_000)
    };
    let mut advanced = Engine::with_search_profile(
        1024,
        Evaluation::Classic,
        CachePolicy::TwoWay,
        SearchProfile::Advanced,
    );
    let full = advanced.analyze_scores(&board, limits, 7).unwrap();
    let base = Engine::new(0).analyze_scores(&board, limits, 7).unwrap();
    assert_eq!(full.completed_depth, 4);
    assert_eq!(full.lines, base.lines);
    let exact = advanced.search(&board, limits).unwrap();
    assert_eq!(exact.result.score, full.lines[0].score);
    assert_eq!(exact.solved, full.lines[0].solved);

    let stopped = advanced
        .analyze_scores(
            &board,
            EngineLimits {
                node_budget: 0,
                ..limits
            },
            7,
        )
        .unwrap();
    assert!(stopped.lines.is_empty());
    assert!(board.can_play(stopped.fallback_column));
    assert_eq!(stopped.total_nodes, 0);
    assert_eq!(stopped.stop_reason, StopReason::NodeBudget);
}

#[test]
fn advanced_gameplay_scores_match_baseline_at_completed_depth() {
    let mut base = Engine::new(1024);
    let mut advanced = Engine::with_search_profile(
        1024,
        Evaluation::Classic,
        CachePolicy::DirectMapped,
        SearchProfile::Advanced,
    );
    let mut board = Board::new();
    for next in [3, 2, 3, 4, 1, 5, 2, 2] {
        let limits = limits(8, 1_000_000);
        let a = base.search(&board, limits).unwrap();
        let b = advanced.search(&board, limits).unwrap();
        assert_eq!(a.completed_depth, b.completed_depth);
        assert_eq!(a.result.score, b.result.score);
        assert_eq!(a.solved, b.solved);
        assert!(board.can_play(b.result.column));
        board.play(next).unwrap();
    }
}
