use renzy_connect_four::{best_move, Board};
use std::time::Instant;

fn main() {
    let cases: [(&str, &[usize], u8); 5] = [
        ("opening", &[], 8),
        ("midgame", &[3, 2, 3, 4, 2, 4, 1, 5], 8),
        ("forced_block", &[6, 0, 6, 0, 5, 0], 8),
        ("double_threat", &[5, 0, 1, 1, 4, 5, 3], 8),
        ("crowded", &[3, 3, 2, 2, 4, 4, 3, 3, 2, 2, 4, 4], 8),
    ];

    println!("position,depth,column,score,nodes,micros");

    for (name, moves, depth) in cases {
        let mut board = Board::new();
        for &column in moves {
            board.play(column).expect("valid benchmark fixture");
        }

        let start = Instant::now();
        let result = best_move(&board, depth).expect("ongoing position");
        let micros = start.elapsed().as_micros();

        println!(
            "{name},{depth},{},{},{},{micros}",
            result.column + 1,
            result.score,
            result.nodes
        );
    }
}
