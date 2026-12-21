//! Compare table policies with identical capacities and root sequences.
use renzy_connect_four::{Board, CachePolicy, Engine, EngineLimits, Evaluation, Outcome};
use std::time::Instant;

fn sample_positions() -> Vec<Board> {
    let mut boards = Vec::new();
    let mut seed = 0x17ca_5e89_1234_5678_u64;
    // Independent game sequences: opening, midgame, then changing roots.
    for _ in 0..12 {
        let mut board = Board::new();
        for ply in 0..16 {
            if ply % 2 == 0 {
                boards.push(board);
            }
            let mut candidates = Vec::new();
            for column in board.legal_moves() {
                let mut child = board;
                child.play(column).unwrap();
                if child.outcome() == Outcome::Ongoing {
                    candidates.push(child);
                }
            }
            if candidates.is_empty() {
                break;
            }
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            board = candidates[(seed % candidates.len() as u64) as usize];
        }
    }
    boards
}

fn main() {
    let boards = sample_positions();
    let limits = EngineLimits {
        max_depth: 8,
        node_budget: 1_000_000,
        time_limit: None,
        endgame_empty_cells: 0,
    };
    println!("capacity,policy,phase,positions,nodes,hits,cutoffs,micros");
    for capacity in [1024, 16_384, 65_536] {
        let mut reference = Vec::new();
        for (name, policy) in [
            ("direct", CachePolicy::DirectMapped),
            ("two_way", CachePolicy::TwoWay),
        ] {
            let mut index = 0;
            for phase in ["cold", "persistent", "repeat"] {
                let mut engine = Engine::with_cache_policy(capacity, Evaluation::Classic, policy);
                let (mut nodes, mut hits, mut cutoffs) = (0, 0, 0);
                let start = Instant::now();
                let count = boards.len() * if phase == "repeat" { 2 } else { 1 };
                for board in &boards {
                    if phase != "persistent" {
                        engine.clear_cache();
                    }
                    let repetitions = if phase == "repeat" { 2 } else { 1 };
                    for _ in 0..repetitions {
                        let report = engine.search(board, limits).unwrap();
                        assert!(board.can_play(report.result.column));
                        assert_eq!(
                            report.stop_reason,
                            renzy_connect_four::StopReason::Completed
                        );
                        let result = (report.result.score, report.completed_depth, report.solved);
                        if policy == CachePolicy::DirectMapped {
                            reference.push(result);
                        } else {
                            assert_eq!(result, reference[index]);
                        }
                        index += 1;
                        nodes += report.total_nodes;
                        hits += report.cache_hits;
                        cutoffs += report.cache_cutoffs;
                    }
                }
                println!(
                    "{capacity},{name},{phase},{count},{nodes},{hits},{cutoffs},{}",
                    start.elapsed().as_micros()
                );
            }
        }
    }
}
