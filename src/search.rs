//! Depth-limited negamax search with alpha-beta pruning.

use crate::{Board, Outcome, HEIGHT, WIDTH};

const ORDER: [usize; WIDTH] = [3, 2, 4, 1, 5, 0, 6];
const WIN: i32 = 100_000;
const INF: i32 = WIN + 1;
const WINDOWS: [u64; 69] = windows();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchResult {
    pub column: usize,
    pub score: i32,
    pub nodes: u64,
}

/// Search from the current player's perspective. Scores near ±100,000
/// indicate a forced win or loss within the completed depth.
pub fn best_move(board: &Board, depth: u8) -> Option<SearchResult> {
    if board.outcome() != Outcome::Ongoing {
        return None;
    }

    let depth = depth.clamp(1, 10);
    let mut nodes = 0;
    let mut best = None;
    let mut alpha = -INF;

    for (column, child) in children(board) {
        let score = -negamax(&child, depth - 1, 1, -INF, -alpha, &mut nodes);

        if score > alpha {
            alpha = score;
            best = Some(column);
        }

        if score == WIN - 1 {
            break;
        }
    }

    best.map(|column| SearchResult {
        column,
        score: alpha,
        nodes,
    })
}

fn negamax(board: &Board, depth: u8, ply: i32, mut alpha: i32, beta: i32, nodes: &mut u64) -> i32 {
    *nodes += 1;

    match board.outcome() {
        Outcome::Win(winner) => {
            return if winner == board.turn() {
                WIN - ply
            } else {
                ply - WIN
            };
        }
        Outcome::Draw => return 0,
        Outcome::Ongoing => {}
    }

    if depth == 0 {
        return evaluate(board);
    }

    let mut best = -INF;

    for (_, child) in children(board) {
        let score = -negamax(&child, depth - 1, ply + 1, -beta, -alpha, nodes);
        best = best.max(score);
        alpha = alpha.max(score);

        if alpha >= beta || best == WIN - ply - 1 {
            break;
        }
    }

    best
}

/// Returns an immediate winning move first, excluding all inferior
/// alternatives because the earliest win is optimal.
fn children(board: &Board) -> impl Iterator<Item = (usize, Board)> {
    let mut positions = [None; WIDTH];

    for (index, column) in ORDER.into_iter().enumerate() {
        let mut child = *board;

        if child.play(column).is_ok() {
            if child.outcome() == Outcome::Win(board.turn()) {
                positions = [None; WIDTH];
                positions[0] = Some((column, child));
                break;
            }

            positions[index] = Some((column, child));
        }
    }

    positions.into_iter().flatten()
}

fn evaluate(board: &Board) -> i32 {
    let own = board.bits(board.turn());
    let opponent = board.bits(board.turn().opponent());
    evaluate_bits(own, opponent)
}

fn evaluate_bits(own: u64, opponent: u64) -> i32 {
    let weights = [0, 1, 8, 48, 0];
    let center = ((1u64 << HEIGHT) - 1) << (3 * (HEIGHT + 1));
    let mut score =
        3 * ((own & center).count_ones() as i32 - (opponent & center).count_ones() as i32);

    for mask in WINDOWS {
        let a = (own & mask).count_ones() as usize;
        let b = (opponent & mask).count_ones() as usize;

        if b == 0 {
            score += weights[a];
        }

        if a == 0 {
            score -= weights[b];
        }
    }

    score
}

const fn windows() -> [u64; 69] {
    let mut masks = [0; 69];
    let directions = [(1, 0), (0, 1), (1, 1), (1, -1)];
    let mut index = 0;
    let mut column = 0;

    while column < WIDTH {
        let mut row = 0;

        while row < HEIGHT {
            let mut d = 0;

            while d < directions.len() {
                let (dc, dr) = directions[d];
                let end_column = column as i32 + dc * 3;
                let end_row = row as i32 + dr * 3;

                if end_column >= 0
                    && end_column < WIDTH as i32
                    && end_row >= 0
                    && end_row < HEIGHT as i32
                {
                    let mut mask = 0;
                    let mut step = 0;

                    while step < 4 {
                        let c = (column as i32 + dc * step) as usize;
                        let r = (row as i32 + dr * step) as usize;
                        mask |= 1u64 << (c * (HEIGHT + 1) + r);
                        step += 1;
                    }

                    masks[index] = mask;
                    index += 1;
                }

                d += 1;
            }

            row += 1;
        }

        column += 1;
    }

    masks
}
