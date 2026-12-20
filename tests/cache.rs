use renzy_connect_four::{best_move, search_with_cache, Board};

fn position(moves: &[usize]) -> Board {
    let mut board = Board::new();
    for &column in moves {
        board.play(column).unwrap();
    }
    board
}

#[test]
fn commuting_moves_share_a_position_key() {
    let first = position(&[0, 1, 2, 3]);
    let second = position(&[2, 3, 0, 1]);
    assert_eq!(first, second);
    assert_eq!(first.position_key(), second.position_key());
    assert_ne!(first.position_key(), position(&[0, 1, 2, 4]).position_key());
}

#[test]
fn cache_preserves_results_and_reduces_nodes() {
    let board = Board::new();
    let plain = search_with_cache(&board, 8, 0).unwrap();
    let cached = search_with_cache(&board, 8, 65_536).unwrap();
    assert_eq!(cached.result.column, plain.result.column);
    assert_eq!(cached.result.score, plain.result.score);
    assert!(cached.cache_hits > 0);
    assert!(cached.cache_cutoffs > 0);
    assert!(cached.result.nodes < plain.result.nodes);
    assert_eq!(plain.cache_hits, 0);
    assert_eq!(plain.cache_cutoffs, 0);
    assert_eq!(best_move(&board, 8), Some(cached.result));
}

#[test]
fn tiny_cache_collisions_never_change_minimax() {
    for moves in [&[][..], &[3, 2, 3, 4][..], &[5, 0, 1, 1, 4, 5, 3][..]] {
        let board = position(moves);
        let plain = search_with_cache(&board, 6, 0).unwrap();
        let tiny = search_with_cache(&board, 6, 1).unwrap();
        assert_eq!(tiny.result.column, plain.result.column);
        assert_eq!(tiny.result.score, plain.result.score);
    }
}

#[test]
fn terminal_positions_do_not_start_searches() {
    let board = position(&[0, 1, 0, 1, 0, 1, 0]);
    assert!(search_with_cache(&board, 8, 65_536).is_none());
}
