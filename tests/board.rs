use renzy_connect_four::{perft, Board, MoveError, Outcome, Player};

fn position(moves: &[usize]) -> Board {
    let mut board = Board::new();
    for &column in moves {
        board.play(column).unwrap();
    }
    board
}

#[test]
fn initial_position_and_gravity() {
    let mut board = Board::new();
    assert_eq!(board.turn(), Player::Red);
    assert_eq!(board.legal_moves(), (0..7).collect::<Vec<_>>());
    assert_eq!(board.outcome(), Outcome::Ongoing);
    board.play(3).unwrap();
    board.play(3).unwrap();
    assert_eq!(board.cell(3, 0), Some(Player::Red));
    assert_eq!(board.cell(3, 1), Some(Player::Yellow));
    assert_eq!(board.cell(3, 2), None);
    assert_eq!(board.turn(), Player::Red);
    assert_eq!(board.move_count(), 2);
}

#[test]
fn invalid_and_full_columns_preserve_state() {
    let mut board = position(&[0, 0, 0, 0, 0, 0]);
    let original = board;
    assert_eq!(board.play(usize::MAX), Err(MoveError::InvalidColumn));
    assert_eq!(board.play(7), Err(MoveError::InvalidColumn));
    assert_eq!(board.play(0), Err(MoveError::FullColumn));
    assert_eq!(board, original);
    assert_eq!(board.cell(7, 0), None);
    assert_eq!(board.cell(0, 6), None);
    assert!(!board.legal_moves().contains(&0));
}

#[test]
fn detects_wins_in_all_directions() {
    for moves in [
        &[0, 1, 0, 1, 0, 1, 0][..],
        &[0, 0, 1, 1, 2, 2, 3][..],
        &[0, 1, 1, 2, 4, 2, 2, 3, 4, 3, 5, 3, 3][..],
        &[6, 5, 5, 4, 2, 4, 4, 3, 2, 3, 1, 3, 3][..],
    ] {
        let mut board = position(moves);
        assert_eq!(board.outcome(), Outcome::Win(Player::Red));
        assert!(board.legal_moves().is_empty());
        let original = board;
        assert_eq!(board.play(6), Err(MoveError::GameOver));
        assert_eq!(board, original);
    }
}

#[test]
fn detects_yellow_win() {
    assert_eq!(
        position(&[0, 1, 0, 1, 2, 1, 2, 1]).outcome(),
        Outcome::Win(Player::Yellow)
    );
}

#[test]
fn full_board_draw() {
    let board = position(&[
        5, 3, 4, 0, 3, 2, 4, 3, 1, 6, 0, 5, 2, 3, 4, 4, 2, 1, 1, 6, 6, 3, 6, 4, 2, 0, 6, 2, 2, 1,
        4, 6, 5, 0, 0, 0, 3, 5, 5, 5, 1, 1,
    ]);
    assert_eq!(board.outcome(), Outcome::Draw);
    assert!(board.legal_moves().is_empty());
    assert_eq!(board.move_count(), 42);
}

#[test]
fn empty_board_perft() {
    for (depth, expected) in [1, 7, 49, 343, 2401, 16807].into_iter().enumerate() {
        assert_eq!(perft(&Board::new(), depth as u8), expected);
    }
}
