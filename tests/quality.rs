use renzy_connect_four::{Board, Engine, EngineLimits, MoveQuality, SolvedOutcome};

fn board(moves: &[usize]) -> Board {
    let mut board = Board::new();
    for &column in moves {
        board.play(column).unwrap();
    }
    board
}

fn limits(depth: u8, budget: u64) -> EngineLimits {
    EngineLimits {
        max_depth: depth,
        node_budget: budget,
        time_limit: None,
        endgame_empty_cells: 0,
    }
}

#[test]
fn every_tied_winning_move_is_best() {
    let board = board(&[1, 6, 2, 6, 3, 5]);
    let report = Engine::default()
        .analyze(&board, limits(3, 100_000), 7)
        .unwrap();
    for column in [0, 4] {
        let review = report.assess_move(column).unwrap();
        assert_eq!(review.quality, MoveQuality::Best);
        assert_eq!(review.score_loss, 0);
        assert_eq!(review.played_outcome, Some(SolvedOutcome::WinIn(1)));
    }
}

#[test]
fn missing_mandatory_block_is_a_proven_loss() {
    let board = board(&[1, 0, 2, 0, 1, 0]);
    let report = Engine::default()
        .analyze(&board, limits(2, 100_000), 7)
        .unwrap();
    assert_eq!(report.assess_move(0).unwrap().quality, MoveQuality::Best);
    for column in 1..7 {
        let review = report.assess_move(column).unwrap();
        assert_eq!(review.quality, MoveQuality::Blunder);
        assert_eq!(review.played_outcome, Some(SolvedOutcome::LossIn(2)));
        assert_eq!(review.score_loss, review.best_score - review.played_score);
        assert_eq!(review.completed_depth, report.completed_depth);
    }
}

#[test]
fn incomplete_or_omitted_moves_are_not_rated() {
    let board = Board::new();
    let mut engine = Engine::default();
    let zero = engine.analyze(&board, limits(6, 0), 7).unwrap();
    assert!(zero.assess_move(zero.fallback_column).is_none());

    let top = engine.analyze(&board, limits(4, 100_000), 1).unwrap();
    let best = top.lines[0].column;
    assert_eq!(top.assess_move(best).unwrap().quality, MoveQuality::Best);
    assert!(top.assess_move((best + 1) % 7).is_none());
    assert!(top.assess_move(7).is_none());
}

#[test]
fn reflected_moves_keep_review_scores_and_labels() {
    let board = board(&[3, 2, 3, 4, 1, 5]);
    let mut engine = Engine::default();
    let left = engine.analyze(&board, limits(4, 100_000), 7).unwrap();
    let right = engine
        .analyze(&board.mirrored(), limits(4, 100_000), 7)
        .unwrap();
    for line in &left.lines {
        let a = left.assess_move(line.column).unwrap();
        let b = right.assess_move(6 - line.column).unwrap();
        assert_eq!(a.score_loss, b.score_loss);
        assert_eq!(a.quality, b.quality);
        assert_eq!(a.played_outcome, b.played_outcome);
    }
}

#[test]
fn interrupted_review_uses_only_the_last_completed_iteration() {
    let board = Board::new();
    let first = Engine::new(0)
        .analyze(&board, limits(1, 100_000), 7)
        .unwrap();
    let interrupted = Engine::new(0)
        .analyze(&board, limits(8, first.total_nodes + 1), 7)
        .unwrap();
    assert_eq!(interrupted.completed_depth, 1);
    for column in 0..7 {
        assert_eq!(interrupted.assess_move(column), first.assess_move(column));
    }
}
