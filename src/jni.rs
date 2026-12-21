//! Scalar JNI bridge. JNI environment and class pointers are never dereferenced.

use crate::native::decode_history;
use crate::{BookMove, Engine, EngineLimits, EngineReport, OpeningBook, SolvedOutcome, StopReason};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

type Session = Arc<Mutex<Engine>>;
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

fn pack(report: EngineReport) -> i64 {
    let stop = match report.stop_reason {
        StopReason::Completed => 0,
        StopReason::NodeBudget => 1,
        StopReason::TimeLimit => 2,
    };
    let (outcome, distance) = match report.solved {
        None => (0, 0),
        Some(SolvedOutcome::WinIn(n)) => (1, n),
        Some(SolvedOutcome::Draw) => (2, 0),
        Some(SolvedOutcome::LossIn(n)) => (3, n),
    };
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
        Arc::new(Mutex::new(Engine::new(cache_entries as usize))),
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
    let Ok(mut engine) = session.lock() else {
        return 0;
    };
    engine.clear_cache();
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
    let Ok(mut engine) = session.lock() else {
        return -1;
    };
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
    engine.search(&board, limits).map_or(-1, pack)
}
