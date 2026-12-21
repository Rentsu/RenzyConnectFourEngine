use renzy_connect_four::{best_move, Board, BookError, OpeningBook};

fn visit(board: Board, plies: u8, book: &OpeningBook, checked: &mut usize) {
    let hit = book.lookup(&board).expect("all opening positions covered");
    assert!(board.can_play(hit.column));
    assert_eq!(hit.depth, book.depth());
    assert_eq!(hit.score, best_move(&board, book.depth()).unwrap().score);
    let mirrored = board.mirrored();
    let other = book.lookup(&mirrored).unwrap();
    assert_eq!(hit.score, other.score);
    if board != mirrored {
        assert_eq!(hit.column + other.column, 6);
    }
    *checked += 1;
    if board.move_count() == plies {
        return;
    }
    for column in board.legal_moves() {
        let mut next = board;
        next.play(column).unwrap();
        visit(next, plies, book, checked);
    }
}

#[test]
fn exhaustive_small_book_matches_search_and_reflection() {
    let (book, nodes) = OpeningBook::generate(2, 4).unwrap();
    assert!(nodes > 0);
    assert_eq!(book.len(), 30);
    let bytes = book.to_bytes();
    assert_eq!(bytes.len(), 16 + book.len() * 16);
    let loaded = OpeningBook::from_bytes(&bytes).unwrap();
    assert_eq!(book, loaded);
    loaded.validate_coverage().unwrap();
    assert_eq!(OpeningBook::generate(2, 4).unwrap().0.to_bytes(), bytes);

    let mut checked = 0;
    visit(Board::new(), 2, &loaded, &mut checked);
    assert_eq!(checked, 57);
}

#[test]
fn book_misses_outside_coverage_and_terminal_boards() {
    let (book, _) = OpeningBook::generate(0, 2).unwrap();
    assert!(!book.is_empty());
    assert_eq!(book.max_plies(), 0);
    let mut board = Board::new();
    assert!(book.lookup(&board).is_some());
    board.play(3).unwrap();
    assert!(book.lookup(&board).is_none());
    let mut terminal = Board::new();
    for column in [0, 1, 0, 1, 0, 1, 0] {
        terminal.play(column).unwrap();
    }
    assert!(book.lookup(&terminal).is_none());
}

#[test]
fn invalid_configuration_and_corrupt_books_are_rejected() {
    assert_eq!(
        OpeningBook::generate(6, 4).unwrap_err(),
        BookError::InvalidConfiguration
    );
    assert_eq!(
        OpeningBook::generate(0, 11).unwrap_err(),
        BookError::InvalidConfiguration
    );
    let bytes = OpeningBook::generate(1, 2).unwrap().0.to_bytes();
    for size in 0..bytes.len() {
        assert!(OpeningBook::from_bytes(&bytes[..size]).is_err());
    }
    for (offset, value) in [(0, 0), (12, 6), (13, 0), (14, 1), (28, 7), (29, 1)] {
        let mut corrupt = bytes.clone();
        corrupt[offset] = value;
        assert!(OpeningBook::from_bytes(&corrupt).is_err());
    }
    let mut missing = bytes.clone();
    missing.truncate(missing.len() - 16);
    missing[8..12].copy_from_slice(&4u32.to_le_bytes());
    assert_eq!(
        OpeningBook::from_bytes(&missing)
            .unwrap()
            .validate_coverage(),
        Err(BookError::InvalidEntry)
    );
    let mut duplicate = bytes.clone();
    let first = bytes[16..24].to_vec();
    duplicate[32..40].copy_from_slice(&first);
    assert_eq!(
        OpeningBook::from_bytes(&duplicate).unwrap_err(),
        BookError::InvalidEntry
    );
}
