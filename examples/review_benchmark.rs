//! Identical workload for Build 021 and later; fixed depth and limited budget.
use renzy_connect_four::{Board, Engine, EngineLimits, Outcome, SolvedOutcome, StopReason};
use std::time::Instant;

fn seeded_game(mut seed: u64) -> Vec<usize> {
    let mut board = Board::new();
    let mut history = Vec::new();
    while board.outcome() == Outcome::Ongoing {
        let legal = board.legal_moves();
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let column = legal[(seed % legal.len() as u64) as usize];
        board.play(column).unwrap();
        history.push(column);
    }
    history
}

fn outcome_code(outcome: Option<SolvedOutcome>) -> String {
    match outcome {
        None => "u".into(),
        Some(SolvedOutcome::Draw) => "d".into(),
        Some(SolvedOutcome::WinIn(n)) => format!("w{n}"),
        Some(SolvedOutcome::LossIn(n)) => format!("l{n}"),
    }
}

fn main() {
    let mut histories: Vec<Vec<usize>> = vec![
        vec![0, 1, 0, 1, 0, 1, 0],
        "15315642026425334503106546664320522031"
            .bytes()
            .map(|digit| usize::from(digit - b'0'))
            .collect(),
    ];
    for seed in 1..=6 {
        histories.push(seeded_game(0x22_2026_abcd ^ seed));
    }

    println!("game,mode,plies,nodes,rated,depth_sum,red,yellow,micros,assessments");
    for (index, history) in histories.iter().enumerate() {
        for (mode, budget) in [("fixed", 30_000_000), ("limited", 80_000)] {
            let limits = EngineLimits {
                max_depth: 7,
                node_budget: budget,
                time_limit: None,
                endgame_empty_cells: 0,
            };
            let mut engine = Engine::default();
            let start = Instant::now();
            let review = engine.review_game(history, limits).unwrap();
            let micros = start.elapsed().as_micros();
            assert!(review.total_nodes <= budget);
            if mode == "fixed" {
                assert_eq!(review.stop_reason, StopReason::Completed);
            }
            let rated = review.red.rated_moves + review.yellow.rated_moves;
            let mut depth_sum = 0u32;
            let mut rows = Vec::new();
            for row in &review.moves {
                if let Some(a) = row.assessment {
                    depth_sum += u32::from(a.completed_depth);
                    rows.push(format!(
                        "{}:{}:{}:{}:{}:{}:{}:{}",
                        a.completed_depth,
                        a.best_column,
                        a.played_column,
                        a.best_score,
                        a.played_score,
                        a.quality as u8,
                        outcome_code(a.best_outcome),
                        outcome_code(a.played_outcome)
                    ));
                } else {
                    rows.push("u".to_string());
                }
            }
            println!(
                "{index},{mode},{},{},{rated},{depth_sum},{},{},{micros},{}",
                history.len(),
                review.total_nodes,
                review.red.accuracy.map_or(-1, i32::from),
                review.yellow.accuracy.map_or(-1, i32::from),
                rows.join("|")
            );
        }
    }
}
