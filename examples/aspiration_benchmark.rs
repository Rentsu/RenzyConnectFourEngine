//! Compare fixed and parity-aware aspiration at equal search depth.
use renzy_connect_four::{
    Board, CachePolicy, Engine, EngineLimits, Evaluation, SearchProfile, StopReason,
};
use std::time::Instant;

fn positions() -> Vec<Board> {
    let mut boards = Vec::new();
    for game in 1..=12u64 {
        let mut seed = 0x23_2026_abcd ^ game;
        let mut board = Board::new();
        for ply in 0..16 {
            if ply % 2 == 0 {
                boards.push(board);
            }
            let legal = board.legal_moves();
            if legal.is_empty() {
                break;
            }
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            board
                .play(legal[(seed % legal.len() as u64) as usize])
                .unwrap();
            if board.legal_moves().is_empty() {
                break;
            }
        }
    }
    boards
}

fn main() {
    let boards = positions();
    let limits = EngineLimits {
        max_depth: 8,
        node_budget: 2_000_000,
        time_limit: None,
        endgame_empty_cells: 0,
    };
    println!("capacity,profile,window,positions,nodes,micros");
    for capacity in [1024, 65_536] {
        for (profile_name, profile) in [
            ("baseline", SearchProfile::Baseline),
            ("advanced", SearchProfile::Advanced),
        ] {
            let mut reference = Vec::new();
            for adaptive in [false, true] {
                let mut engine = Engine::with_search_profile(
                    capacity,
                    Evaluation::Classic,
                    CachePolicy::DirectMapped,
                    profile,
                );
                engine.set_adaptive_aspiration(adaptive);
                let start = Instant::now();
                let mut nodes = 0u64;
                for (index, board) in boards.iter().enumerate() {
                    let report = engine.search(board, limits).unwrap();
                    assert_eq!(report.stop_reason, StopReason::Completed);
                    assert!(board.can_play(report.result.column));
                    nodes += report.total_nodes;
                    let result = (report.completed_depth, report.result.score, report.solved);
                    if adaptive {
                        assert_eq!(reference[index], result, "position {index}");
                    } else {
                        reference.push(result);
                    }
                }
                let window = if adaptive { "adaptive" } else { "fixed" };
                println!(
                    "{capacity},{profile_name},{window},{},{nodes},{}",
                    boards.len(),
                    start.elapsed().as_micros()
                );
            }
        }
    }
}
