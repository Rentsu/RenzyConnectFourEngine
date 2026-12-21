//! Compare bound fusion at equal cache size, profile and completed depth.
use renzy_connect_four::{
    Board, BoundPolicy, CachePolicy, Engine, EngineLimits, Evaluation, RootScore, SearchProfile,
    SolvedOutcome, StopReason,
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

#[derive(PartialEq, Eq, Debug)]
enum Reference {
    Score(u8, i32, Option<SolvedOutcome>),
    Ranked(u8, Vec<RootScore>),
}

fn main() {
    let boards = positions();
    let limits = EngineLimits {
        max_depth: 8,
        node_budget: 2_000_000,
        time_limit: None,
        endgame_empty_cells: 0,
    };
    println!("capacity,mode,policy,positions,nodes,micros");
    for capacity in [1024, 65_536] {
        for mode in ["gameplay", "ranked"] {
            let mut reference = Vec::new();
            for (name, bound_policy) in [
                ("original", BoundPolicy::Original),
                ("merge", BoundPolicy::Merge),
                ("tighten", BoundPolicy::Tighten),
                ("dual", BoundPolicy::Dual),
            ] {
                let mut engine = Engine::with_bound_policy(
                    capacity,
                    Evaluation::Classic,
                    CachePolicy::DirectMapped,
                    SearchProfile::Advanced,
                    bound_policy,
                );
                let mut nodes = 0u64;
                let start = Instant::now();
                for (index, board) in boards.iter().enumerate() {
                    let result = if mode == "gameplay" {
                        let report = engine.search(board, limits).unwrap();
                        assert_eq!(report.stop_reason, StopReason::Completed);
                        assert!(board.can_play(report.result.column));
                        nodes += report.total_nodes;
                        Reference::Score(report.completed_depth, report.result.score, report.solved)
                    } else {
                        let report = engine.analyze_scores(board, limits, 7).unwrap();
                        assert_eq!(report.stop_reason, StopReason::Completed);
                        nodes += report.total_nodes;
                        Reference::Ranked(report.completed_depth, report.lines)
                    };
                    if bound_policy == BoundPolicy::Original {
                        reference.push(result);
                    } else {
                        assert_eq!(reference[index], result, "position {index}");
                    }
                }
                println!(
                    "{capacity},{mode},{name},{},{nodes},{}",
                    boards.len(),
                    start.elapsed().as_micros()
                );
            }
        }
    }
}
