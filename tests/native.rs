use renzy_connect_four::native::{renzy_c4_api_version, renzy_c4_best_move};

#[test]
fn native_version_and_legal_move() {
    let packed = [0u64, 1, 0, 1, 0, 2]
        .into_iter()
        .enumerate()
        .fold(0, |word, (index, column)| word | (column << (index * 3)));
    assert_eq!(renzy_c4_api_version(), 0x0001_0000);
    assert_eq!(renzy_c4_best_move(packed, 0, 6, 6, 100), 0);
}

#[test]
fn native_rejects_invalid_and_terminal_positions() {
    assert_eq!(renzy_c4_best_move(7, 0, 1, 6, 100), -1);
    assert_eq!(renzy_c4_best_move(0, 0, 43, 6, 100), -1);
    assert_eq!(renzy_c4_best_move(0, 0, 7, 6, 100), -1);
    let terminal = 1 << 3 | 1 << 9 | 1 << 15;
    assert_eq!(renzy_c4_best_move(terminal, 0, 7, 6, 100), -1);
}
