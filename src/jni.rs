//! Scalar JNI bridge. JNI environment and class pointers are never dereferenced.

use crate::native::decode_history;
use crate::{Engine, EngineLimits, EngineReport, SolvedOutcome, StopReason};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

type Session = Arc<Mutex<Engine>>;
static SESSIONS: OnceLock<Mutex<HashMap<i64, Session>>> = OnceLock::new();
static NEXT_HANDLE: AtomicI64 = AtomicI64::new(1);

fn sessions() -> &'static Mutex<HashMap<i64, Session>> {
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lookup(handle: i64) -> Option<Session> {
    sessions().lock().ok()?.get(&handle).cloned()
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
    let next = NEXT_HANDLE.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
        n.checked_add(1)
    });
    let Ok(handle) = next else {
        return 0;
    };
    let Ok(mut registry) = sessions().lock() else {
        return 0;
    };
    registry.insert(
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
        registry.remove(&handle);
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
    let limits = EngineLimits {
        max_depth: max_depth as u8,
        node_budget: node_budget as u64,
        time_limit: (time_millis >= 0).then(|| Duration::from_millis(time_millis as u64)),
        endgame_empty_cells: endgame_empty_cells as u8,
    };
    engine.search(&board, limits).map_or(-1, pack)
}
