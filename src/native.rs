//! Scalar-only C ABI. No borrowed pointers or handles.

use crate::{search_adaptive, Board, SearchLimits, WIDTH};

/// ABI version 1.0 (major in the high 16 bits).
#[no_mangle]
pub extern "C" fn renzy_c4_api_version() -> u32 {
    0x0001_0000
}

/// Each word holds 21 zero-based columns, three bits per move, low bits first.
/// Return a zero-based legal column, or -1 for invalid or terminal input.
/// The node budget is honored; depth zero is clamped to one.
#[no_mangle]
pub extern "C" fn renzy_c4_best_move(
    low: u64,
    high: u64,
    count: u32,
    max_depth: u8,
    node_budget: u64,
) -> i32 {
    let Some(board) = decode_history(low, high, count) else {
        return -1;
    };

    let limits = SearchLimits {
        max_depth,
        node_budget,
        cache_entries: 65_536,
    };

    search_adaptive(&board, limits).map_or(-1, |report| report.result.column as i32)
}

pub(crate) fn decode_history(low: u64, high: u64, count: u32) -> Option<Board> {
    if count > 42 {
        return None;
    }

    let mut board = Board::new();
    for index in 0..count {
        let word = if index < 21 { low } else { high };
        let column = ((word >> (3 * (index % 21))) & 7) as usize;
        if column >= WIDTH || board.play(column).is_err() {
            return None;
        }
    }
    Some(board)
}
