use renzy_connect_four::{
    best_move, search_adaptive, search_with_cache, Board, Outcome, SearchLimits, HEIGHT, WIDTH,
};

fn position(moves: &[usize]) -> Board {
    let mut board = Board::new();
    for &column in moves {
        board.play(column).unwrap();
    }
    board
}

#[test]
fn reflection_preserves_board_state_and_cells() {
    let board = position(&[0, 6, 0, 6, 0, 6, 0]);
    let mirror = board.mirrored();
    assert_eq!(mirror.mirrored(), board);
    assert_eq!(mirror.outcome(), board.outcome());
    assert_eq!(mirror.turn(), board.turn());
    assert_eq!(mirror.move_count(), board.move_count());

    for column in 0..WIDTH {
        for row in 0..HEIGHT {
            assert_eq!(
                board.cell(column, row),
                mirror.cell(WIDTH - 1 - column, row)
            );
        }
    }
}

#[test]
fn canonical_keys_preserve_sentinel_bits_in_full_columns() {
    let board = position(&[0, 0, 0, 0, 0, 0, 2]);
    let mirror = board.mirrored();
    assert_ne!(board.position_key(), mirror.position_key());
    let (key, reflected) = board.canonical_position_key();
    let (mirror_key, mirror_reflected) = mirror.canonical_position_key();
    assert_eq!(key, mirror_key);
    assert_ne!(reflected, mirror_reflected);
    let different = position(&[0, 0, 0, 0, 0, 0, 3]);
    assert_ne!(key, different.canonical_position_key().0);
}

#[test]
fn symmetric_positions_keep_the_direct_orientation() {
    let board = position(&[3, 3, 3, 3]);
    assert_eq!(board, board.mirrored());
    assert_eq!(
        board.canonical_position_key(),
        (board.position_key(), false)
    );
}

#[test]
fn unique_winning_moves_reflect_correctly() {
    let board = position(&[0, 1, 0, 1, 0, 2]);
    let mirror = board.mirrored();
    let original = best_move(&board, 8).unwrap();
    let reflected = best_move(&mirror, 8).unwrap();
    assert_eq!(original.column, 0);
    assert_eq!(reflected.column, WIDTH - 1);
    assert_eq!(original.score, reflected.score);
}

#[test]
fn reflected_search_scores_agree_with_uncached_results() {
    let cases: &[&[usize]] = &[&[], &[3, 2, 3, 4], &[6, 0, 6, 0, 5, 0]];
    for moves in cases {
        let board = position(moves);
        let plain = search_with_cache(&board, 6, 0).unwrap();
        for candidate in [board, board.mirrored()] {
            let cached = search_with_cache(&candidate, 6, 65_536).unwrap();
            assert_eq!(cached.result.score, plain.result.score);
            assert!(candidate.can_play(cached.result.column));
        }
    }
}

#[test]
fn adaptive_reflected_scores_match_at_completed_depth() {
    let board = position(&[3, 2, 3, 4, 2, 4, 1, 5]);
    for candidate in [board, board.mirrored()] {
        assert_eq!(candidate.outcome(), Outcome::Ongoing);
        let report = search_adaptive(
            &candidate,
            SearchLimits {
                max_depth: 8,
                node_budget: 100_000,
                cache_entries: 65_536,
            },
        )
        .unwrap();
        assert!(!report.budget_exhausted);
        let reference = search_with_cache(&board, report.completed_depth, 0).unwrap();
        assert_eq!(report.result.score, reference.result.score);
        assert!(candidate.can_play(report.result.column));
    }
}

#[test]
fn canonical_keys_only_merge_identical_or_reflected_boards() {
    use std::collections::HashMap;

    fn visit(board: Board, depth: u8, seen: &mut HashMap<u64, Board>) {
        let (key, reflected) = board.canonical_position_key();
        let normalized = if reflected { board.mirrored() } else { board };
        if let Some(previous) = seen.insert(key, normalized) {
            assert_eq!(previous, normalized);
        }

        if depth > 0 {
            for column in board.legal_moves() {
                let mut child = board;
                child.play(column).unwrap();
                visit(child, depth - 1, seen);
            }
        }
    }

    let mut seen = HashMap::new();
    visit(Board::new(), 5, &mut seen);
    assert!(seen.len() > 1_000);
}
