use renzy_connect_four::{best_move, Board};

fn position(moves: &[usize]) -> Board {
    let mut board = Board::new();
    for &column in moves {
        board.play(column).unwrap();
    }
    board
}

#[test]
fn only_safe_response_is_searched() {
    let board = position(&[6, 0, 6, 0, 5, 0]);
    let result = best_move(&board, 2).unwrap();
    assert_eq!(result.column, 0);
    assert!(result.nodes <= 8);
}

#[test]
fn two_unblockable_threats_score_as_forced_loss() {
    let board = position(&[5, 0, 1, 1, 4, 5, 3]);
    let result = best_move(&board, 2).unwrap();
    assert_eq!(result.score, -99_998);
    assert!(board.can_play(result.column));
    assert!(result.nodes <= 2);
}

#[test]
fn shallow_search_remains_legal() {
    let board = position(&[5, 0, 1, 1, 4, 5, 3]);
    let result = best_move(&board, 1).unwrap();
    assert!(board.can_play(result.column));
    assert!(result.score.abs() < 99_000);
}
