use renzy_connect_four::{
    search_with_cache, Board, BoundPolicy, CachePolicy, Engine, EngineLimits, Evaluation,
    SearchProfile,
};

fn session(capacity: usize, policy: CachePolicy) -> Engine {
    Engine::with_cache_policy(capacity, Evaluation::Classic, policy)
}

#[test]
fn two_way_preserves_fixed_depth_scores_on_collisions_and_root_changes() {
    let limits = EngineLimits {
        max_depth: 6,
        node_budget: 1_000_000,
        time_limit: None,
        endgame_empty_cells: 0,
    };
    for capacity in [0, 1, 2, 16, 1024] {
        let mut engine = session(capacity, CachePolicy::TwoWay);
        let mut board = Board::new();
        for column in [3, 2, 3, 4, 1, 5, 2, 2] {
            let report = engine.search(&board, limits).unwrap();
            let reference = search_with_cache(&board, report.completed_depth, 0).unwrap();
            assert_eq!(report.result.score, reference.result.score);
            assert!(board.can_play(report.result.column));
            assert!(report.total_nodes <= limits.node_budget);
            board.play(column).unwrap();
        }
    }
}

#[test]
fn two_way_reuses_cache_and_clear_restores_cold_search() {
    let board = Board::new();
    let limits = EngineLimits {
        max_depth: 8,
        node_budget: 1_000_000,
        ..EngineLimits::default()
    };
    let mut engine = session(65_536, CachePolicy::TwoWay);
    let cold = engine.search(&board, limits).unwrap();
    let warm = engine.search(&board, limits).unwrap();
    assert_eq!(cold.result.score, warm.result.score);
    assert_eq!(cold.completed_depth, warm.completed_depth);
    assert!(warm.cache_hits > 0 && warm.total_nodes < cold.total_nodes);
    engine.clear_cache();
    assert_eq!(engine.search(&board, limits).unwrap(), cold);
}

#[test]
fn both_policies_preserve_exact_endgame_outcome() {
    let mut board = Board::new();
    for digit in "4516132621600600012306651542".bytes() {
        board.play(usize::from(digit - b'0')).unwrap();
    }
    let limits = EngineLimits {
        max_depth: 4,
        node_budget: 1_000_000,
        ..EngineLimits::default()
    };
    let direct = session(1024, CachePolicy::DirectMapped)
        .search(&board, limits)
        .unwrap();
    let two_way = session(1024, CachePolicy::TwoWay)
        .search(&board, limits)
        .unwrap();
    assert!(direct.solved.is_some());
    assert_eq!(direct.solved, two_way.solved);
    assert_eq!(direct.result.score, two_way.result.score);
}

#[test]
fn optimized_bounds_match_uncached_scores_across_root_changes() {
    let limits = EngineLimits {
        max_depth: 6,
        node_budget: 1_000_000,
        time_limit: None,
        endgame_empty_cells: 0,
    };
    for policy in [CachePolicy::DirectMapped, CachePolicy::TwoWay] {
        for bound_policy in [BoundPolicy::Merge, BoundPolicy::Tighten, BoundPolicy::Dual] {
            for capacity in [0, 1, 16, 1024] {
                let mut engine = Engine::with_bound_policy(
                    capacity,
                    Evaluation::Classic,
                    policy,
                    SearchProfile::Advanced,
                    bound_policy,
                );
                let mut board = Board::new();
                for column in [3, 2, 3, 4, 1, 5, 2, 2] {
                    let report = engine.search(&board, limits).unwrap();
                    assert_eq!(
                        report.stop_reason,
                        renzy_connect_four::StopReason::Completed
                    );
                    let reference = search_with_cache(&board, report.completed_depth, 0).unwrap();
                    assert_eq!(report.result.score, reference.result.score);
                    assert!(board.can_play(report.result.column));
                    let repeat = engine.search(&board, limits).unwrap();
                    assert_eq!(repeat.result.score, report.result.score);
                    board.play(column).unwrap();
                }
            }
        }
    }
}

#[test]
fn tightening_preserves_exact_endgame_proofs() {
    let mut board = Board::new();
    for digit in "4516132621600600012306651542".bytes() {
        board.play(usize::from(digit - b'0')).unwrap();
    }
    let limits = EngineLimits {
        max_depth: 4,
        node_budget: 1_000_000,
        ..EngineLimits::default()
    };
    let reference = session(1024, CachePolicy::DirectMapped)
        .search(&board, limits)
        .unwrap();
    assert!(reference.solved.is_some());
    for policy in [CachePolicy::DirectMapped, CachePolicy::TwoWay] {
        let mut engine = Engine::with_bound_policy(
            1024,
            Evaluation::Classic,
            policy,
            SearchProfile::Advanced,
            BoundPolicy::Dual,
        );
        let report = engine.search(&board, limits).unwrap();
        assert_eq!(report.solved, reference.solved);
        assert_eq!(report.result.score, reference.result.score);
    }
}
