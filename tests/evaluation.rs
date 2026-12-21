use renzy_connect_four::{Board, Engine, EngineLimits, Evaluation, SolvedOutcome};

#[test]
fn evaluators_keep_independent_cache_and_exact_mate_proofs() {
    let mut board = Board::new();
    for column in [0, 1, 0, 1, 0, 2] {
        board.play(column).unwrap();
    }
    for evaluation in [Evaluation::Classic, Evaluation::ThreatAware] {
        let mut engine = Engine::with_evaluation(65_536, evaluation);
        let report = engine.search(&board, EngineLimits::default()).unwrap();
        assert_eq!(report.solved, Some(SolvedOutcome::WinIn(1)));
        assert_eq!(report.result.column, 0);
        engine.clear_cache();
        assert_eq!(
            engine.search(&board, EngineLimits::default()).unwrap(),
            report
        );
    }
}

#[test]
fn alternate_evaluation_respects_node_budget_and_mirror_scores() {
    let mut board = Board::new();
    for column in [3, 2, 3, 4, 1, 5] {
        board.play(column).unwrap();
    }
    let limits = EngineLimits {
        max_depth: 6,
        node_budget: 100_000,
        endgame_empty_cells: 0,
        ..EngineLimits::default()
    };
    let mut engine = Engine::with_evaluation(65_536, Evaluation::ThreatAware);
    let first = engine.search(&board, limits).unwrap();
    let reflected = engine.search(&board.mirrored(), limits).unwrap();
    assert_eq!(first.result.score, reflected.result.score);
    assert!(first.total_nodes <= limits.node_budget);
    assert!(board.mirrored().can_play(reflected.result.column));
    engine.clear_cache();
    assert_eq!(engine.search(&board, limits).unwrap(), first);
}
