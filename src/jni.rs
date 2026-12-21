//! Scalar JNI bridge. JNI environment and class pointers are never dereferenced.

use crate::native::decode_history;
use crate::{
    AnalysisLine, AnalysisReport, BookMove, Engine, EngineLimits, EngineReport, GameReview,
    MoveQuality, OpeningBook, Outcome, Player, PlayerReview, ReviewedMove, SolvedOutcome,
    StopReason,
};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

struct SessionState {
    engine: Engine,
    analysis: Option<AnalysisReport>,
    game_review: Option<GameReview>,
}

type Session = Arc<Mutex<SessionState>>;
struct Registry {
    next_handle: i64,
    engines: HashMap<i64, Session>,
}

static SESSIONS: OnceLock<Mutex<Registry>> = OnceLock::new();

fn sessions() -> &'static Mutex<Registry> {
    SESSIONS.get_or_init(|| {
        Mutex::new(Registry {
            next_handle: 1,
            engines: HashMap::new(),
        })
    })
}

fn lookup(handle: i64) -> Option<Session> {
    sessions().lock().ok()?.engines.get(&handle).cloned()
}

static OPENING_BOOK: OnceLock<Option<OpeningBook>> = OnceLock::new();

fn opening_book() -> Option<&'static OpeningBook> {
    OPENING_BOOK
        .get_or_init(|| {
            let book = OpeningBook::from_bytes(include_bytes!(concat!(
                env!("OUT_DIR"),
                "/opening-book.bin"
            )))
            .ok()?;
            book.validate_coverage().ok()?;
            Some(book)
        })
        .as_ref()
}

fn pack_book(hit: BookMove) -> i64 {
    // The original JNI ABI reserves bits 54 and above. Existing fields keep
    // their meanings, except that the depth is the offline book depth.
    (hit.column as i64)
        | (i64::from(hit.depth) << 3)
        | (i64::from(hit.score as u32) << 16)
        | (1 << 54)
}

fn stop_code(reason: StopReason) -> i64 {
    match reason {
        StopReason::Completed => 0,
        StopReason::NodeBudget => 1,
        StopReason::TimeLimit => 2,
    }
}

fn outcome_code(solved: Option<SolvedOutcome>) -> (i64, u8) {
    match solved {
        None => (0, 0),
        Some(SolvedOutcome::WinIn(n)) => (1, n),
        Some(SolvedOutcome::Draw) => (2, 0),
        Some(SolvedOutcome::LossIn(n)) => (3, n),
    }
}

fn pack(report: EngineReport) -> i64 {
    let stop = stop_code(report.stop_reason);
    let (outcome, distance) = outcome_code(report.solved);
    (report.result.column as i64)
        | (i64::from(report.completed_depth) << 3)
        | (stop << 9)
        | (outcome << 11)
        | (i64::from(report.result.score as u32) << 16)
        | (i64::from(distance) << 48)
}

#[no_mangle]
pub extern "system" fn Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeApiVersion(
    _env: *mut c_void,
    _class: *mut c_void,
) -> i32 {
    1
}

#[no_mangle]
pub extern "system" fn Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeCreate(
    _env: *mut c_void,
    _class: *mut c_void,
    cache_entries: i32,
) -> i64 {
    if !(0..=(1 << 20)).contains(&cache_entries) {
        return 0;
    }
    let Ok(mut registry) = sessions().lock() else {
        return 0;
    };
    let handle = registry.next_handle;
    let Some(next) = handle.checked_add(1) else {
        return 0;
    };
    registry.next_handle = next;
    registry.engines.insert(
        handle,
        Arc::new(Mutex::new(SessionState {
            engine: Engine::new(cache_entries as usize),
            analysis: None,
            game_review: None,
        })),
    );
    handle
}

#[no_mangle]
pub extern "system" fn Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeDestroy(
    _env: *mut c_void,
    _class: *mut c_void,
    handle: i64,
) {
    if let Ok(mut registry) = sessions().lock() {
        registry.engines.remove(&handle);
    }
}

#[no_mangle]
pub extern "system" fn Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeClearCache(
    _env: *mut c_void,
    _class: *mut c_void,
    handle: i64,
) -> i32 {
    let Some(session) = lookup(handle) else {
        return 0;
    };
    let Ok(mut state) = session.lock() else {
        return 0;
    };
    state.engine.clear_cache();
    state.analysis = None;
    state.game_review = None;
    1
}

#[no_mangle]
#[allow(clippy::too_many_arguments)] // JNI requires this scalar signature.
pub extern "system" fn Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeSearch(
    _env: *mut c_void,
    _class: *mut c_void,
    handle: i64,
    low: i64,
    high: i64,
    count: i32,
    max_depth: i32,
    node_budget: i64,
    time_millis: i64,
    endgame_empty_cells: i32,
) -> i64 {
    search_impl(
        handle,
        low,
        high,
        count,
        max_depth,
        node_budget,
        time_millis,
        endgame_empty_cells,
        false,
    )
}

#[no_mangle]
pub extern "system" fn Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeHasOpeningBook(
    _env: *mut c_void,
    _class: *mut c_void,
) -> i32 {
    i32::from(opening_book().is_some())
}

#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeSearchWithBook(
    _env: *mut c_void,
    _class: *mut c_void,
    handle: i64,
    low: i64,
    high: i64,
    count: i32,
    max_depth: i32,
    node_budget: i64,
    time_millis: i64,
    endgame_empty_cells: i32,
) -> i64 {
    search_impl(
        handle,
        low,
        high,
        count,
        max_depth,
        node_budget,
        time_millis,
        endgame_empty_cells,
        true,
    )
}

#[allow(clippy::too_many_arguments)]
fn search_impl(
    handle: i64,
    low: i64,
    high: i64,
    count: i32,
    max_depth: i32,
    node_budget: i64,
    time_millis: i64,
    endgame_empty_cells: i32,
    use_book: bool,
) -> i64 {
    if !(0..=42).contains(&count)
        || !(1..=10).contains(&max_depth)
        || node_budget < 0
        || time_millis < -1
        || !(0..=42).contains(&endgame_empty_cells)
    {
        return -1;
    }
    let Some(board) = decode_history(low as u64, high as u64, count as u32) else {
        return -1;
    };
    let Some(session) = lookup(handle) else {
        return -1;
    };
    let Ok(mut state) = session.lock() else {
        return -1;
    };
    state.analysis = None;
    state.game_review = None;
    if use_book && node_budget > 0 && time_millis != 0 {
        if let Some(hit) = opening_book()
            .filter(|book| i32::from(book.depth()) == max_depth)
            .and_then(|book| book.lookup(&board))
        {
            return pack_book(hit);
        }
    }
    let limits = EngineLimits {
        max_depth: max_depth as u8,
        node_budget: node_budget as u64,
        time_limit: (time_millis >= 0).then(|| Duration::from_millis(time_millis as u64)),
        endgame_empty_cells: endgame_empty_cells as u8,
    };
    state.engine.search(&board, limits).map_or(-1, pack)
}

// Additive scalar MultiPV ABI. JNI version 1 and all existing symbols keep
// their original encodings. The Java wrapper reads and releases a bounded
// snapshot under its session monitor; no JNI arrays or raw pointers are used.
fn pack_analysis_header(report: &AnalysisReport) -> i64 {
    (report.fallback_column as i64)
        | (i64::from(report.completed_depth) << 3)
        | (stop_code(report.stop_reason) << 9)
        | ((report.lines.len() as i64) << 11)
}

fn pack_analysis_line(line: &AnalysisLine, quality: MoveQuality) -> i64 {
    let (outcome, distance) = outcome_code(line.solved);
    (line.column as i64)
        | ((line.pv.len() as i64) << 3)
        | (outcome << 9)
        | (i64::from(distance) << 11)
        | (i64::from(line.score as u32) << 17)
        | ((quality as i64) << 49)
}

fn pack_pv_word(pv: &[usize], offset: usize) -> i64 {
    pv.iter()
        .skip(offset)
        .take(21)
        .enumerate()
        .fold(0, |word, (index, &column)| {
            word | ((column as i64) << (index * 3))
        })
}

#[no_mangle]
pub extern "system" fn Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeHasMultiPv(
    _env: *mut c_void,
    _class: *mut c_void,
) -> i32 {
    2
}

#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeAnalyze(
    _env: *mut c_void,
    _class: *mut c_void,
    handle: i64,
    low: i64,
    high: i64,
    count: i32,
    max_depth: i32,
    node_budget: i64,
    time_millis: i64,
    endgame_empty_cells: i32,
    max_lines: i32,
) -> i64 {
    let Some(session) = lookup(handle) else {
        return -1;
    };
    let Ok(mut state) = session.lock() else {
        return -1;
    };
    state.analysis = None;
    state.game_review = None;
    if !(0..=42).contains(&count)
        || !(1..=10).contains(&max_depth)
        || node_budget < 0
        || time_millis < -1
        || !(0..=42).contains(&endgame_empty_cells)
        || !(1..=7).contains(&max_lines)
    {
        return -1;
    }
    let Some(board) = decode_history(low as u64, high as u64, count as u32) else {
        return -1;
    };
    let limits = EngineLimits {
        max_depth: max_depth as u8,
        node_budget: node_budget as u64,
        time_limit: (time_millis >= 0).then(|| Duration::from_millis(time_millis as u64)),
        endgame_empty_cells: endgame_empty_cells as u8,
    };
    let Some(report) = state.engine.analyze(&board, limits, max_lines as usize) else {
        return -1;
    };
    let header = pack_analysis_header(&report);
    state.analysis = Some(report);
    header
}

#[no_mangle]
pub extern "system" fn Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeReadAnalysis(
    _env: *mut c_void,
    _class: *mut c_void,
    handle: i64,
    field: i32,
    index: i32,
) -> i64 {
    let Some(session) = lookup(handle) else {
        return -1;
    };
    let Ok(state) = session.lock() else {
        return -1;
    };
    let Some(report) = &state.analysis else {
        return -1;
    };

    // All counters are at most the nonnegative signed JNI node budget.
    match field {
        0 => report.total_nodes as i64,
        1 => report.cache_hits as i64,
        2 => report.cache_cutoffs as i64,
        3..=5 => {
            let Some(line) = report.lines.get(index as usize) else {
                return -1;
            };
            match field {
                3 => report.assess_move(line.column).map_or(-1, |assessment| {
                    pack_analysis_line(line, assessment.quality)
                }),
                4 => pack_pv_word(&line.pv, 0),
                _ => pack_pv_word(&line.pv, 21),
            }
        }
        _ => -1,
    }
}

#[no_mangle]
pub extern "system" fn Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeReleaseAnalysis(
    _env: *mut c_void,
    _class: *mut c_void,
    handle: i64,
) {
    if let Some(session) = lookup(handle) {
        if let Ok(mut state) = session.lock() {
            state.analysis = None;
        }
    }
}

// Whole-game review uses another bounded scalar snapshot. Counters are
// signed-JNI-safe because every search shares the original node budget.
fn pack_game_header(review: &GameReview) -> i64 {
    let outcome = match review.outcome {
        Outcome::Ongoing => 0,
        Outcome::Draw => 1,
        Outcome::Win(Player::Red) => 2,
        Outcome::Win(Player::Yellow) => 3,
    };
    (review.moves.len() as i64) | (outcome << 6) | (stop_code(review.stop_reason) << 8)
}

fn pack_player_review(summary: PlayerReview) -> i64 {
    let mut packed = i64::from(summary.total_moves)
        | (i64::from(summary.rated_moves) << 6)
        | (i64::from(summary.accuracy.unwrap_or(127)) << 48);
    for (index, count) in summary.quality_counts.into_iter().enumerate() {
        packed |= i64::from(count) << (12 + 6 * index);
    }
    packed
}

fn pack_reviewed_move(row: &ReviewedMove) -> i64 {
    let mut packed = (row.column as i64)
        | (i64::from(row.player == Player::Yellow) << 3)
        | (stop_code(row.stop_reason) << 10);
    if let Some(assessment) = row.assessment {
        let (played, played_distance) = outcome_code(assessment.played_outcome);
        let (best, best_distance) = outcome_code(assessment.best_outcome);
        packed |= (i64::from(assessment.completed_depth) << 4)
            | ((assessment.quality as i64) << 12)
            | ((assessment.best_column as i64) << 15)
            | (played << 18)
            | (i64::from(played_distance) << 20)
            | (best << 26)
            | (i64::from(best_distance) << 28);
    }
    packed
}

#[no_mangle]
pub extern "system" fn Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeHasGameReview(
    _env: *mut c_void,
    _class: *mut c_void,
) -> i32 {
    1
}

#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeReviewGame(
    _env: *mut c_void,
    _class: *mut c_void,
    handle: i64,
    low: i64,
    high: i64,
    count: i32,
    max_depth: i32,
    node_budget: i64,
    time_millis: i64,
    endgame_empty_cells: i32,
) -> i64 {
    let Some(session) = lookup(handle) else {
        return -1;
    };
    let Ok(mut state) = session.lock() else {
        return -1;
    };
    state.analysis = None;
    state.game_review = None;
    if !(0..=42).contains(&count)
        || !(1..=10).contains(&max_depth)
        || node_budget < 0
        || time_millis < -1
        || !(0..=42).contains(&endgame_empty_cells)
    {
        return -1;
    }
    let history: Vec<usize> = (0..count)
        .map(|index| {
            let word = if index < 21 { low } else { high };
            ((word as u64 >> (3 * (index % 21))) & 7) as usize
        })
        .collect();
    let limits = EngineLimits {
        max_depth: max_depth as u8,
        node_budget: node_budget as u64,
        time_limit: (time_millis >= 0).then(|| Duration::from_millis(time_millis as u64)),
        endgame_empty_cells: endgame_empty_cells as u8,
    };
    let Ok(review) = state.engine.review_game(&history, limits) else {
        return -1;
    };
    let header = pack_game_header(&review);
    state.game_review = Some(review);
    header
}

#[no_mangle]
pub extern "system" fn Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeReadGameReview(
    _env: *mut c_void,
    _class: *mut c_void,
    handle: i64,
    field: i32,
    index: i32,
) -> i64 {
    let Some(session) = lookup(handle) else {
        return -1;
    };
    let Ok(state) = session.lock() else {
        return -1;
    };
    let Some(review) = &state.game_review else {
        return -1;
    };
    match field {
        0 => review.total_nodes as i64,
        1 => pack_player_review(review.red),
        2 => pack_player_review(review.yellow),
        3..=6 => {
            let Some(row) = review.moves.get(index as usize) else {
                return -1;
            };
            match field {
                3 => pack_reviewed_move(row),
                4 => row.total_nodes as i64,
                5 => row
                    .assessment
                    .map_or(-1, |a| i64::from(a.best_score as u32)),
                _ => row
                    .assessment
                    .map_or(-1, |a| i64::from(a.played_score as u32)),
            }
        }
        _ => -1,
    }
}

#[no_mangle]
pub extern "system" fn Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeReleaseGameReview(
    _env: *mut c_void,
    _class: *mut c_void,
    handle: i64,
) {
    if let Some(session) = lookup(handle) {
        if let Ok(mut state) = session.lock() {
            state.game_review = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_analysis_supports_signed_scores_and_two_pv_words() {
        let pv: Vec<_> = (0..42).map(|index| index % 7).collect();
        let line = AnalysisLine {
            column: 0,
            score: -99_958,
            solved: Some(SolvedOutcome::LossIn(42)),
            pv,
        };
        let packed = pack_analysis_line(&line, MoveQuality::Inaccuracy);
        assert_eq!((packed >> 17) as i32, line.score);
        assert_eq!((packed >> 3) & 63, 42);
        assert_eq!((packed >> 9) & 3, 3);
        assert_eq!((packed >> 11) & 63, 42);
        assert_eq!((packed >> 49) & 7, MoveQuality::Inaccuracy as i64);

        for index in 0..42 {
            let word = pack_pv_word(&line.pv, if index < 21 { 0 } else { 21 });
            assert_eq!(((word >> (3 * (index % 21))) & 7) as usize, line.pv[index]);
        }
    }

    #[test]
    fn analysis_snapshot_is_bounded_to_its_session_and_released() {
        let null = std::ptr::null_mut();
        let handle = Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeCreate(null, null, 0);
        let other = Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeCreate(null, null, 0);
        let header = Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeAnalyze(
            null, null, handle, 0, 0, 0, 2, 10_000, -1, 0, 3,
        );
        assert_eq!((header >> 11) & 7, 3);
        let read = |handle, field, index| {
            Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeReadAnalysis(
                null, null, handle, field, index,
            )
        };
        assert!(read(handle, 0, 0) > 0);
        assert_eq!((read(handle, 3, 0) >> 49) & 7, MoveQuality::Best as i64);
        assert_eq!(read(handle, 3, -1), -1);
        assert_eq!(read(handle, 3, 3), -1);
        assert_eq!(read(handle, 6, 0), -1);
        assert_eq!(read(other, 0, 0), -1);
        Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeReleaseAnalysis(null, null, handle);
        assert_eq!(read(handle, 0, 0), -1);

        let header = Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeAnalyze(
            null, null, handle, 0, 0, 0, 2, 10_000, -1, 0, 3,
        );
        assert!(header >= 0);
        Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeClearCache(null, null, handle);
        assert_eq!(read(handle, 0, 0), -1);
        Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeDestroy(null, null, handle);
        Java_com_renzy_connectfour_RenzyConnectFourEngine_nativeDestroy(null, null, other);
        assert_eq!(read(handle, 0, 0), -1);
    }
}
