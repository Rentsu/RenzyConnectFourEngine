use renzy_connect_four::{solve_endgame, Board, Outcome, SolvedOutcome};

fn position(moves: &str) -> Board {
    let mut board = Board::new();
    for digit in moves.bytes() {
        board.play(usize::from(digit - b'0')).unwrap();
    }
    board
}

// Deliberately independent, uncached exhaustive minimax reference.
fn reference(board: Board, ply: i32) -> i32 {
    match board.outcome() {
        Outcome::Win(_) => return ply - 100_000,
        Outcome::Draw => return 0,
        Outcome::Ongoing => {}
    }

    board
        .legal_moves()
        .into_iter()
        .map(|column| {
            let mut child = board;
            child.play(column).unwrap();
            -reference(child, ply + 1)
        })
        .max()
        .unwrap()
}

fn score(outcome: SolvedOutcome) -> i32 {
    match outcome {
        SolvedOutcome::WinIn(n) => 100_000 - i32::from(n),
        SolvedOutcome::Draw => 0,
        SolvedOutcome::LossIn(n) => i32::from(n) - 100_000,
    }
}

#[test]
fn solves_beyond_the_regular_depth_limit() {
    let board = position("4516132621600600012306651542");
    assert_eq!(board.move_count(), 28);
    let report = solve_endgame(&board, 1_000_000, 65_536).unwrap();
    assert_eq!(report.outcome, Some(SolvedOutcome::LossIn(12)));
    assert!(!report.budget_exhausted);
    assert!(board.can_play(report.column));

    let mut child = board;
    child.play(report.column).unwrap();
    assert_eq!(-reference(child, 1), -99_988);
}

#[test]
fn solves_draw_and_win_against_exhaustive_reference() {
    for moves in [
        "6520220611112041432436133023656055",
        "45161326216006000123066515421243",
        "16345234200540460522566220435306315461",
    ] {
        let board = position(moves);
        let expected = reference(board, 0);
        for capacity in [0, 1, 65_536] {
            let report = solve_endgame(&board, 100_000, capacity).unwrap();
            let outcome = report.outcome.expect("position solved");
            assert_eq!(score(outcome), expected);
            let mut child = board;
            child.play(report.column).unwrap();
            assert_eq!(-reference(child, 1), expected);
        }
    }
}

#[test]
fn budget_exhaustion_does_not_claim_a_solution() {
    let board = position("4516132621600600012306651542");
    for budget in [0, 1, 2, 5] {
        let report = solve_endgame(&board, budget, 64).unwrap();
        assert!(report.nodes <= budget);
        assert!(report.budget_exhausted);
        assert_eq!(report.outcome, None);
        assert!(board.can_play(report.column));
    }
}

#[test]
fn mirrored_endgame_has_same_exact_result() {
    let board = position("4516132621600600012306651542");
    let report = solve_endgame(&board, 1_000_000, 65_536).unwrap();
    let mirror = solve_endgame(&board.mirrored(), 1_000_000, 65_536).unwrap();
    assert_eq!(report.outcome, mirror.outcome);
    assert!(board.mirrored().can_play(mirror.column));
    assert!(report.cache_hits > 0);
}

#[test]
fn terminal_positions_do_not_need_solving() {
    let board = position("0101010");
    assert!(solve_endgame(&board, 100, 1).is_none());
}
