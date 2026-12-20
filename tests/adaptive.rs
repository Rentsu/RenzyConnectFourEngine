use renzy_connect_four::{
    best_move, search_adaptive, search_adaptive_with_options, Board, Difficulty, SearchLimits,
    SearchOptions,
};

fn position(moves: &[usize]) -> Board {
    let mut board = Board::new();
    for &column in moves {
        board.play(column).unwrap();
    }
    board
}

#[test]
fn difficulty_presets_increase_limits() {
    for pair in Difficulty::ALL.windows(2) {
        let first = pair[0].limits();
        let second = pair[1].limits();
        assert!(first.max_depth < second.max_depth);
        assert!(first.node_budget < second.node_budget);
    }
    assert_eq!(Difficulty::parse("EXPERT"), Some(Difficulty::Expert));
    assert_eq!(Difficulty::parse("unknown"), None);
}

#[test]
fn interrupted_search_returns_last_completed_depth() {
    let board = Board::new();
    let report = search_adaptive(
        &board,
        SearchLimits {
            max_depth: 10,
            node_budget: 7,
            cache_entries: 1024,
        },
    )
    .unwrap();
    assert_eq!(report.completed_depth, 1);
    assert_eq!(report.total_nodes, 7);
    assert!(report.budget_exhausted);
    assert_eq!(report.result.column, best_move(&board, 1).unwrap().column);
    assert_eq!(report.result.score, best_move(&board, 1).unwrap().score);
}

#[test]
fn zero_budget_still_returns_legal_tactical_fallback() {
    let board = position(&[0, 1, 0, 1, 0, 2]);
    let report = search_adaptive(
        &board,
        SearchLimits {
            max_depth: 10,
            node_budget: 0,
            cache_entries: 0,
        },
    )
    .unwrap();
    assert_eq!(report.result.column, 0);
    assert_eq!(report.completed_depth, 0);
    assert_eq!(report.total_nodes, 0);
    assert!(report.budget_exhausted);
}

#[test]
fn completed_adaptive_search_matches_fixed_depth() {
    let board = Board::new();
    let report = search_adaptive(
        &board,
        SearchLimits {
            max_depth: 6,
            node_budget: 100_000,
            cache_entries: 65_536,
        },
    )
    .unwrap();
    let fixed = best_move(&board, report.completed_depth).unwrap();
    assert_eq!(report.completed_depth, 6);
    assert_eq!(report.result.column, fixed.column);
    assert_eq!(report.result.score, fixed.score);
    assert!(!report.budget_exhausted);
}

#[test]
fn preset_budgets_are_respected() {
    let board = Board::new();
    for difficulty in Difficulty::ALL {
        let limits = difficulty.limits();
        let report = search_adaptive(&board, limits).unwrap();
        assert!(report.total_nodes <= limits.node_budget);
        assert!(report.completed_depth <= limits.max_depth);
        assert!(board.can_play(report.result.column));
    }
}

#[test]
fn terminal_board_returns_none() {
    let board = position(&[0, 1, 0, 1, 0, 1, 0]);
    assert!(search_adaptive(&board, Difficulty::Master.limits()).is_none());
}

#[test]
fn adaptive_scores_match_full_window_for_multiple_positions() {
    let cases: &[&[usize]] = &[
        &[],
        &[3, 2, 3, 4, 2, 4, 1, 5],
        &[6, 0, 6, 0, 5, 0],
        &[5, 0, 1, 1, 4, 5, 3],
        &[3, 3, 2, 2, 4, 4, 3, 3, 2, 2, 4, 4],
    ];

    for moves in cases {
        let board = position(moves);
        let report = search_adaptive(
            &board,
            SearchLimits {
                max_depth: 8,
                node_budget: 1_000_000,
                cache_entries: 65_536,
            },
        )
        .unwrap();
        let fixed = best_move(&board, report.completed_depth).unwrap();
        assert_eq!(report.result.score, fixed.score, "{moves:?}");
        assert!(board.can_play(report.result.column));
        assert!(!report.budget_exhausted);
    }
}

#[test]
fn interrupted_iterations_never_publish_a_bound() {
    let board = position(&[3, 2, 3, 4, 2, 4]);
    for budget in [1, 7, 32, 128, 512, 2_048] {
        let report = search_adaptive(
            &board,
            SearchLimits {
                max_depth: 8,
                node_budget: budget,
                cache_entries: 256,
            },
        )
        .unwrap();
        assert!(report.total_nodes <= budget);
        assert!(board.can_play(report.result.column));
        if report.completed_depth > 0 {
            let fixed = best_move(&board, report.completed_depth).unwrap();
            assert_eq!(report.result.score, fixed.score, "budget {budget}");
        }
    }
}

#[test]
fn all_search_strategies_preserve_scores() {
    let board = position(&[3, 2, 3, 4, 2, 4, 1, 5]);
    let limits = SearchLimits {
        max_depth: 6,
        node_budget: 100_000,
        cache_entries: 4_096,
    };

    for mask in 0..8 {
        let options = SearchOptions {
            principal_variation: mask & 1 != 0,
            history_heuristic: mask & 2 != 0,
            killer_moves: mask & 4 != 0,
        };
        let report = search_adaptive_with_options(&board, limits, options).unwrap();
        let fixed = best_move(&board, report.completed_depth).unwrap();
        assert_eq!(report.result.score, fixed.score, "{options:?}");
        assert!(!report.budget_exhausted);
        assert!(board.can_play(report.result.column));
    }
}

#[test]
fn pvs_retries_respect_the_shared_node_budget() {
    let board = position(&[3, 2, 3, 4, 2, 4, 1, 5]);
    let options = SearchOptions {
        principal_variation: true,
        history_heuristic: true,
        killer_moves: true,
    };
    for budget in [0, 1, 13, 64, 256, 1_024] {
        let limits = SearchLimits {
            max_depth: 10,
            node_budget: budget,
            cache_entries: 64,
        };
        let report = search_adaptive_with_options(&board, limits, options).unwrap();
        assert!(report.total_nodes <= budget);
        if report.completed_depth > 0 {
            let fixed = best_move(&board, report.completed_depth).unwrap();
            assert_eq!(report.result.score, fixed.score);
        }
    }
}

#[test]
fn default_pvs_researches_some_nodes() {
    let board = position(&[3, 2, 3, 4, 2, 4, 1, 5]);
    let report = search_adaptive(&board, Difficulty::Expert.limits()).unwrap();
    assert!(report.pvs_researches > 0);
}
