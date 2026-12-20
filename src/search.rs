//! Depth-limited negamax search with alpha-beta pruning.

use crate::table::{Bound, Table};
use crate::{Board, Outcome, HEIGHT, WIDTH};
use std::cmp::Reverse;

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

/// Optional search strategies. PVS is enabled by default; the ordering
/// heuristics are experimental and can be benchmarked independently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchOptions {
    pub principal_variation: bool,
    pub history_heuristic: bool,
    pub killer_moves: bool,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            principal_variation: true,
            history_heuristic: false,
            killer_moves: false,
        }
    }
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
    /// Null-window searches that required a full-window retry.
    pub pvs_researches: u64,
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
    let mut context = SearchContext::new(
        capacity,
        None,
        SearchOptions {
            principal_variation: false,
            ..SearchOptions::default()
        },
    );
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
    search_adaptive_with_options(board, limits, SearchOptions::default())
}

/// Adaptive search with individually selectable PVS and move-ordering strategies.
pub fn search_adaptive_with_options(
    board: &Board,
    limits: SearchLimits,
    options: SearchOptions,
) -> Option<AdaptiveReport> {
    if board.outcome() != Outcome::Ongoing {
        return None;
    }

    let (column, _) = ordered_children(board, 2, ORDER).next()?;
    let mut result = SearchResult {
        column,
        score: 0,
        nodes: 0,
    };
    let mut completed_depth = 0;
    let mut budget_exhausted = false;
    let mut aspiration_researches = 0;
    let mut context = SearchContext::new(limits.cache_entries, Some(limits.node_budget), options);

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
        pvs_researches: context.pvs_researches,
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

    let order = context.ordered_columns(preferred, depth, 0);

    for (column, child) in ordered_children(board, depth, order) {
        let score = context.child_score(&child, depth - 1, 1, alpha, beta, best.is_none())?;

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
    options: SearchOptions,
    history: [[u32; WIDTH]; 2],
    killers: [[usize; 2]; 11],
    pvs_researches: u64,
}

impl SearchContext {
    fn new(capacity: usize, limit: Option<u64>, options: SearchOptions) -> Self {
        Self {
            table: Table::new(capacity),
            nodes: 0,
            limit,
            options,
            history: [[0; WIDTH]; 2],
            killers: [[WIDTH; 2]; 11],
            pvs_researches: 0,
        }
    }

    fn ordered_columns(&self, preferred: Option<usize>, depth: u8, ply: usize) -> [usize; WIDTH] {
        let mut order = ORDER;
        if depth >= 2 && (self.options.history_heuristic || self.options.killer_moves) {
            let killers = self.killers[ply];
            order.sort_by_key(|&column| {
                let killer_rank = if self.options.killer_moves {
                    if column == killers[0] {
                        2
                    } else if column == killers[1] {
                        1
                    } else {
                        0
                    }
                } else {
                    0
                };
                let history = if self.options.history_heuristic {
                    self.history[ply % 2][column]
                } else {
                    0
                };
                Reverse((Some(column) == preferred, killer_rank, history))
            });
        } else if let Some(index) = preferred.and_then(|c| order.iter().position(|&x| x == c)) {
            order[..=index].rotate_right(1);
        }

        order
    }

    fn record_cutoff(&mut self, column: usize, depth: u8, ply: usize) {
        if depth < 2 {
            return;
        }

        if self.options.killer_moves && self.killers[ply][0] != column {
            self.killers[ply] = [column, self.killers[ply][0]];
        }

        if self.options.history_heuristic {
            let entry = &mut self.history[ply % 2][column];
            *entry = entry.saturating_add(u32::from(depth).pow(2)).min(1_000_000);
        }
    }

    fn child_score(
        &mut self,
        child: &Board,
        depth: u8,
        ply: i32,
        alpha: i32,
        beta: i32,
        first: bool,
    ) -> Option<i32> {
        if self.options.principal_variation && !first && alpha + 1 < beta {
            let score = -self.negamax(child, depth, ply, -alpha - 1, -alpha)?;
            if score <= alpha || score >= beta {
                return Some(score);
            }

            self.pvs_researches += 1;
        }

        Some(-self.negamax(child, depth, ply, -beta, -alpha)?)
    }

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

        let (key, reflected) = board.canonical_position_key();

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
        let preferred = if self.limit.is_some() {
            self.table
                .move_hint(key, depth)
                .map(|column| orient_column(column, reflected))
        } else {
            None
        };

        let order = self.ordered_columns(preferred, depth, ply as usize);

        for (column, child) in ordered_children(board, depth, order) {
            let score = self.child_score(
                &child,
                depth - 1,
                ply + 1,
                alpha,
                beta,
                best_column.is_none(),
            )?;
            if score > best {
                best = score;
                best_column = Some(column);
            }
            alpha = alpha.max(score);

            if alpha >= beta {
                self.record_cutoff(column, depth, ply as usize);
                break;
            }

            if best == WIN - ply - 1 {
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

        let canonical_column = best_column.map(|column| orient_column(column, reflected));
        self.table.store(key, depth, best, bound, canonical_column);
        Some(best)
    }
}

/// Reflection is its own inverse: convert to or from the canonical orientation.
const fn orient_column(column: usize, reflected: bool) -> usize {
    if reflected {
        WIDTH - 1 - column
    } else {
        column
    }
}

/// Generate only tactically relevant moves when the search can see the reply.
/// At depth one, preserve the original static evaluation behavior.
fn ordered_children(
    board: &Board,
    depth: u8,
    order: [usize; WIDTH],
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
    fn reflected_positions_share_cached_score_and_move() {
        let mut board = Board::new();
        for column in [0, 1, 0, 1, 0, 2] {
            board.play(column).unwrap();
        }
        let mirror = board.mirrored();
        let (key, reflected) = board.canonical_position_key();
        let (mirror_key, mirror_reflected) = mirror.canonical_position_key();
        assert_eq!(key, mirror_key);
        assert_ne!(reflected, mirror_reflected);

        let mut context =
            SearchContext::new(DEFAULT_CACHE, Some(10_000), SearchOptions::default());
        let score = context.negamax(&board, 4, 0, -INF, INF).unwrap();
        let cached = context.table.move_hint(key, 4).unwrap();
        assert_eq!(orient_column(cached, reflected), 0);
        assert_eq!(orient_column(cached, mirror_reflected), 6);

        let nodes = context.nodes;
        let hits = context.table.hits;
        assert_eq!(context.negamax(&mirror, 4, 0, -INF, INF), Some(score));
        assert_eq!(context.nodes, nodes + 1);
        assert_eq!(context.table.hits, hits + 1);
    }

    #[test]
    fn cutoff_heuristics_prioritize_moves_without_overriding_pv() {
        let options = SearchOptions {
            principal_variation: false,
            history_heuristic: true,
            killer_moves: true,
        };
        let mut context = SearchContext::new(0, Some(100), options);
        context.record_cutoff(0, 4, 1);
        context.record_cutoff(6, 2, 1);
        assert_eq!(context.ordered_columns(Some(3), 4, 1)[..3], [3, 6, 0]);
        assert_eq!(context.ordered_columns(None, 4, 3)[0], 0);
        assert_eq!(context.ordered_columns(None, 1, 1), ORDER);
    }

    #[test]
    fn narrow_window_failures_can_be_researched_exactly() {
        let board = Board::new();
        let expected = best_move(&board, 4).unwrap();
        let mut context =
            SearchContext::new(DEFAULT_CACHE, Some(1_000_000), SearchOptions::default());

        let score = expected.score;
        let low = search_depth(&board, 4, &mut context, None, score + 1, score + 2).unwrap();
        assert!(low.score <= score + 1);
        let high = search_depth(&board, 4, &mut context, None, score - 2, score - 1).unwrap();
        assert!(high.score >= score - 1);

        let exact = search_depth(&board, 4, &mut context, Some(high.column), -INF, INF).unwrap();
        assert_eq!(exact.score, expected.score);
    }
}
