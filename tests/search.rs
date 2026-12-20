use renzy_connect_four::{best_move, Board};

fn position(moves: &[usize]) -> Board {
    let mut board = Board::new();
    for &column in moves {
        board.play(column).unwrap();
    }
    board
}

#[test]
fn finds_immediate_wins_for_both_players() {
    assert_eq!(
        best_move(&position(&[0, 1, 0, 1, 0, 2]), 1)
            .unwrap()
            .column,
        0
    );
    assert_eq!(
        best_move(&position(&[0, 1, 0, 1, 2, 1, 2]), 1)
            .unwrap()
            .column,
        1
    );
}

#[test]
fn blocks_forced_threat() {
    let board = position(&[6, 0, 6, 0, 5, 0]);
    assert_eq!(best_move(&board, 2).unwrap().column, 0);
}

#[test]
fn favors_center_on_empty_board() {
    assert_eq!(best_move(&Board::new(), 1).unwrap().column, 3);
}

#[test]
fn terminal_position_has_no_move() {
    assert!(best_move(&position(&[0, 1, 0, 1, 0, 1, 0]), 5).is_none());
}

#[test]
fn zero_depth_is_clamped_to_a_legal_search() {
    let board = position(&[3, 3, 3, 3, 3, 3]);
    let result = best_move(&board, 0).unwrap();
    assert!(board.can_play(result.column));
    assert!(result.nodes > 0);
}
