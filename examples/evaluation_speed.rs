//! Compare equivalent fixed-depth searches, using the same workload each run.
use renzy_connect_four::{search_with_cache, Board};
use std::time::Instant;

fn main() {
    let positions = ["", "43453526", "713716", "5242554", "443355443355"];
    let boards: Vec<_> = positions
        .iter()
        .map(|history| {
            let mut board = Board::new();
            for digit in history.bytes() {
                board.play(usize::from(digit - b'1')).unwrap();
            }
            board
        })
        .collect();

    println!("sample,nodes,score_checksum,micros");
    for sample in 0..3 {
        let start = Instant::now();
        let mut nodes = 0u64;
        let mut checksum = 0i64;
        for _ in 0..200 {
            for board in &boards {
                let report = search_with_cache(board, 8, 16_384).expect("ongoing fixture");
                nodes += report.result.nodes;
                checksum += i64::from(report.result.score);
            }
        }
        println!(
            "{sample},{nodes},{checksum},{}",
            start.elapsed().as_micros()
        );
    }
}
