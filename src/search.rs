//! Depth-limited negamax search with alpha-beta pruning.

use crate::table::{Bound, Table};
use crate::{Board, Outcome, HEIGHT, WIDTH};

const ORDER: [usize; WIDTH] = [3, 2, 4, 1, 5, 0, 6];
const WIN: i32 = 100_000;
const INF: i32 = WIN + 1;
const ASPIRATION: i32 = 256;
const WINDOWS: [u64; 69] = windows();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchResult {
    pub column: usize,
    pub score: i32,
    pub nodes: u64,
}

/// Search result plus transposition table diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchReport {
    pub result: SearchResult,
    pub cache_hits: u64,
    pub cache_cutoffs: u64,
}

/// Limits for iterative deepening. The node budget covers all iterations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchLimits {
    pub max_depth: u8,
    pub node_budget: u64,
    pub cache_entries: usize,
}

/// Only the last fully completed depth contributes to the selected move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdaptiveReport {
    pub result: SearchResult,
    pub completed_depth: u8,
    pub total_nodes: u64,
    pub budget_exhausted: bool,
    /// Number of narrow-window searches that required a full-window retry.
    pub aspiration_researches: u64,
}

const DEFAULT_CACHE: usize = 65_536;

/// Search from the current player's perspective. Scores near ±100,000
/// indicate a forced win or loss within the completed depth.
pub fn best_move(board: &Board, depth: u8) -> Option<SearchResult> {
    search_with_cache(board, depth, DEFAULT_CACHE).map(|report| report.result)
}

/// Search with a configurable per-search table. Zero disables caching.
/// Other capacities round up to a power of two, capped at 1,048,576 entries.
pub fn search_with_cache(board: &Board, depth: u8, capacity: usize) -> Option<SearchReport> {
    if board.outcome() != Outcome::Ongoing {
        return None;
    }

    let depth = depth.clamp(1, 10);
    let mut context = SearchContext {
        table: Table::new(capacity),
        nodes: 0,
        limit: None,
        use_move_hints: false,
    };
    let result = search_depth(board, depth, &mut context, None, -INF, INF)?;
    Some(SearchReport {
        result,
        cache_hits: context.table.hits,
        cache_cutoffs: context.table.cutoffs,
    })
}

/// Iteratively search within a shared node budget. If even depth one cannot
/// finish, return a legal move (an immediate win if available) with depth zero
/// and an unknown score represented by zero.
pub fn search_adaptive(board: &Board, limits: SearchLimits) -> Option<AdaptiveReport> {
    if board.outcome() != Outcome::Ongoing {
        return None;
    }

    let (column, _) = children(board, 2, None).next()?;
    let mut result = SearchResult {
        column,
        score: 0,
        nodes: 0,
    };
    let mut completed_depth = 0;
    let mut budget_exhausted = false;
    let mut aspiration_researches = 0;
    let mut context = SearchContext {
        table: Table::new(limits.cache_entries),
        nodes: 0,
        limit: Some(limits.node_budget),
        use_move_hints: true,
    };

    for depth in 1..=limits.max_depth.clamp(1, 10) {
        let start_nodes = context.nodes;
        let preferred = (completed_depth != 0).then_some(result.column);
        let (alpha, beta) = if completed_depth >= 2 {
            (
                (result.score - ASPIRATION).max(-INF),
                (result.score + ASPIRATION).min(INF),
            )
        } else {
            (-INF, INF)
        };
        let mut attempt = search_depth(board, depth, &mut context, preferred, alpha, beta);

        if let Some(narrow) = attempt {
            if narrow.score <= alpha || narrow.score >= beta {
                aspiration_researches += 1;
                attempt = search_depth(board, depth, &mut context, Some(narrow.column), -INF, INF);
            }
        }

        match attempt {
            Some(mut next) => {
                next.nodes = context.nodes - start_nodes;
                result = next;
                completed_depth = depth;
                if result.score.abs() >= WIN - (WIDTH * HEIGHT) as i32 {
                    break;
                }
            }
            None => {
                budget_exhausted = true;
                break;
            }
        }
    }

    Some(AdaptiveReport {
        result,
        completed_depth,
        total_nodes: context.nodes,
        budget_exhausted,
        aspiration_researches,
    })
}

fn search_depth(
    board: &Board,
    depth: u8,
    context: &mut SearchContext,
    preferred: Option<usize>,
    mut alpha: i32,
    beta: i32,
) -> Option<SearchResult> {
    let start_nodes = context.nodes;
    let mut best = None;
    let mut best_score = -INF;

    for (column, child) in children(board, depth, preferred) {
        let score = -context.negamax(&child, depth - 1, 1, -beta, -alpha)?;

        if score > best_score {
            best_score = score;
            best = Some(column);
        }

        alpha = alpha.max(score);

        if alpha >= beta || score == WIN - 1 {
            break;
        }
    }

    best.map(|column| SearchResult {
        column,
        score: best_score,
        nodes: context.nodes - start_nodes,
    })
}

struct SearchContext {
    table: Table,
    nodes: u64,
    limit: Option<u64>,
    use_move_hints: bool,
}

impl SearchContext {
    fn negamax(
        &mut self,
        board: &Board,
        depth: u8,
        ply: i32,
        mut alpha: i32,
        beta: i32,
    ) -> Option<i32> {
        if self.limit.is_some_and(|limit| self.nodes >= limit) {
            return None;
        }

        self.nodes += 1;

        match board.outcome() {
            Outcome::Win(winner) => {
                return Some(if winner == board.turn() {
                    WIN - ply
                } else {
                    ply - WIN
                });
            }
            Outcome::Draw => return Some(0),
            Outcome::Ongoing => {}
        }

        let key = board.position_key();

        if let Some(score) = self.table.probe(key, depth, alpha, beta) {
            return Some(score);
        }

        if depth == 0 {
            let score = evaluate(board);
            self.table.store(key, depth, score, Bound::Exact, None);
            return Some(score);
        }

        let original_alpha = alpha;
        let mut best = -INF;
        let mut best_column = None;
        let preferred = if self.use_move_hints {
            self.table.move_hint(key, depth)
        } else {
            None
        };

        for (column, child) in children(board, depth, preferred) {
            let score = -self.negamax(&child, depth - 1, ply + 1, -beta, -alpha)?;
            if score > best {
                best = score;
                best_column = Some(column);
            }
            alpha = alpha.max(score);

            if alpha >= beta || best == WIN - ply - 1 {
                break;
            }
        }

        let bound = if best <= original_alpha {
            Bound::Upper
        } else if best >= beta {
            Bound::Lower
        } else {
            Bound::Exact
        };

        self.table.store(key, depth, best, bound, best_column);
        Some(best)
    }
}

/// Generate only tactically relevant moves when the search can see the reply.
/// At depth one, preserve the original static evaluation behavior.
fn children(
    board: &Board,
    depth: u8,
    preferred: Option<usize>,
) -> impl Iterator<Item = (usize, Board)> + '_ {
    const BOTTOM: u64 = 0x40810204081;
    const PLAYABLE: u64 = BOTTOM * ((1u64 << HEIGHT) - 1);

    let own = board.bits(board.turn());
    let opponent = board.bits(board.turn().opponent());
    let occupied = own | opponent;
    let legal = (occupied + BOTTOM) & PLAYABLE;
    let immediate = winning_squares(own) & legal;
    let mut candidates = legal;

    if immediate != 0 {
        candidates = immediate;
    } else if depth >= 2 {
        let threats = winning_squares(opponent) & PLAYABLE & !occupied;
        let forced = legal & threats;
        let safe = if forced.count_ones() > 1 {
            0
        } else {
            let blocks = if forced != 0 { forced } else { legal };
            // A piece directly below a winning square makes it playable.
            blocks & !(threats >> 1)
        };

        if safe != 0 {
            candidates = safe;
        } else {
            // Every legal move allows mate in one. Keep one representative,
            // in the same center-first order used by the baseline search.
            candidates = first_column_bit(legal);
        }
    }

    if immediate != 0 {
        candidates = first_column_bit(candidates);
    }

    let mut order = ORDER;
    if let Some(index) = preferred.and_then(|column| order.iter().position(|&c| c == column)) {
        order[..=index].rotate_right(1);
    }

    order.into_iter().filter_map(move |column| {
        let mask = ((1u64 << HEIGHT) - 1) << (column * (HEIGHT + 1));

        if candidates & mask == 0 {
            return None;
        }

        let mut child = *board;
        child.play(column).expect("candidate is legal");
        Some((column, child))
    })
}

fn first_column_bit(bits: u64) -> u64 {
    for column in ORDER {
        let mask = ((1u64 << HEIGHT) - 1) << (column * (HEIGHT + 1));
        let bit = bits & mask;
        if bit != 0 {
            return bit;
        }
    }
    0
}

/// Every square that completes four of this player's pieces.
/// Callers intersect the result with the playable or threat mask.
fn winning_squares(bits: u64) -> u64 {
    let mut wins = 0;

    for shift in [1, HEIGHT, HEIGHT + 1, HEIGHT + 2] {
        wins |= (bits >> shift) & (bits >> (2 * shift)) & (bits >> (3 * shift));
        wins |= (bits << shift) & (bits >> shift) & (bits >> (2 * shift));
        wins |= (bits << (2 * shift)) & (bits << shift) & (bits >> shift);
        wins |= (bits << (3 * shift)) & (bits << (2 * shift)) & (bits << shift);
    }

    wins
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_window_failures_can_be_researched_exactly() {
        let board = Board::new();
        let expected = best_move(&board, 4).unwrap();
        let mut context = SearchContext {
            table: Table::new(DEFAULT_CACHE),
            nodes: 0,
            limit: None,
            use_move_hints: true,
        };

        let score = expected.score;
        let low = search_depth(&board, 4, &mut context, None, score + 1, score + 2).unwrap();
        assert!(low.score <= score + 1);
        let high = search_depth(&board, 4, &mut context, None, score - 2, score - 1).unwrap();
        assert!(high.score >= score - 1);

        let exact = search_depth(&board, 4, &mut context, Some(high.column), -INF, INF).unwrap();
        assert_eq!(exact.score, expected.score);
    }
}
