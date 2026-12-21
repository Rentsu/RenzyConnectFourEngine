//! Depth-limited negamax search with alpha-beta pruning.

use crate::table::{Bound, BoundPolicy, CachePolicy, Probe, Table};
use crate::{Board, Outcome, HEIGHT, WIDTH};
use std::cmp::Reverse;
use std::time::{Duration, Instant};

const ORDER: [usize; WIDTH] = [3, 2, 4, 1, 5, 0, 6];
pub(crate) const WIN: i32 = 100_000;
const INF: i32 = WIN + 1;
const ASPIRATION: i32 = 256;
const WINDOW_STARTS: [(u32, u64); 4] = window_starts();
#[cfg(test)]
const WINDOWS: [u64; 69] = windows();
const BOTTOM: u64 = 0x40810204081;
const PLAYABLE: u64 = BOTTOM * ((1u64 << HEIGHT) - 1);
const MAX_PLIES: usize = WIDTH * HEIGHT;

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

/// Exact outcome relative to the player to move. Distances count individual
/// moves (plies), not pairs of turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolvedOutcome {
    WinIn(u8),
    Draw,
    LossIn(u8),
}

/// An interrupted proof supplies a legal fallback, but never an exact outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndgameReport {
    pub column: usize,
    pub outcome: Option<SolvedOutcome>,
    pub nodes: u64,
    pub cache_hits: u64,
    pub cache_cutoffs: u64,
    pub budget_exhausted: bool,
}

/// Limits for a reusable engine session. A zero endgame threshold disables
/// automatic exact solving. Time limits are cooperative, not hard deadlines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EngineLimits {
    pub max_depth: u8,
    pub node_budget: u64,
    pub time_limit: Option<Duration>,
    pub endgame_empty_cells: u8,
}

impl Default for EngineLimits {
    fn default() -> Self {
        Self {
            max_depth: 10,
            node_budget: 200_000,
            time_limit: None,
            endgame_empty_cells: 14,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    Completed,
    NodeBudget,
    TimeLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EngineReport {
    pub result: SearchResult,
    pub completed_depth: u8,
    pub solved: Option<SolvedOutcome>,
    pub total_nodes: u64,
    pub cache_hits: u64,
    pub cache_cutoffs: u64,
    pub stop_reason: StopReason,
}

/// A ranked root move and an optimal continuation at the completed depth.
/// Scores are from the original side-to-move's perspective.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnalysisLine {
    pub column: usize,
    pub score: i32,
    pub solved: Option<SolvedOutcome>,
    /// Zero-based columns, including the root move. Ends early at game over.
    pub pv: Vec<usize>,
}

/// All lines come from one fully completed iteration, sorted by descending
/// score, with center-first ties. An empty list means no depth was completed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnalysisReport {
    pub lines: Vec<AnalysisLine>,
    pub fallback_column: usize,
    pub completed_depth: u8,
    pub total_nodes: u64,
    pub cache_hits: u64,
    pub cache_cutoffs: u64,
    pub stop_reason: StopReason,
}

/// A ranked root move without a principal variation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RootScore {
    pub column: usize,
    pub score: i32,
    pub solved: Option<SolvedOutcome>,
}

/// Score-only analysis. Every returned move has a full-window score from
/// the same completed depth. No continuation reconstruction is performed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScoreReport {
    pub lines: Vec<RootScore>,
    pub fallback_column: usize,
    pub completed_depth: u8,
    pub total_nodes: u64,
    pub cache_hits: u64,
    pub cache_cutoffs: u64,
    pub stop_reason: StopReason,
}

struct RankedReport<T> {
    lines: Vec<T>,
    fallback_column: usize,
    completed_depth: u8,
    total_nodes: u64,
    cache_hits: u64,
    cache_cutoffs: u64,
    stop_reason: StopReason,
}

type DepthSearch<T> = fn(&Board, u8, u8, usize, &mut SearchContext) -> Option<Vec<T>>;

/// Leaf evaluation used by a reusable search session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evaluation {
    /// Build 013 scoring, retained for comparisons and compatibility.
    Classic,
    /// Scores distinct winning squares by their distance from playability.
    ThreatAware,
}

/// Select the search strategy independently of evaluation and cache capacity.
/// Advanced uses safe mirror and mate-range pruning with experimental ordering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchProfile {
    Baseline,
    Advanced,
}

/// Reusable, single-owner search session. Its bounded cache survives calls,
/// including searches after either player moves. Mate scores are stored
/// relative to the cached position, not the current search root.
pub struct Engine {
    context: SearchContext,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new(DEFAULT_CACHE)
    }
}

impl Engine {
    pub fn new(cache_entries: usize) -> Self {
        Self::with_evaluation(cache_entries, Evaluation::Classic)
    }

    /// Select a leaf evaluator for the lifetime of this session. Its cache
    /// never mixes scores from different evaluators.
    pub fn with_evaluation(cache_entries: usize, evaluation: Evaluation) -> Self {
        Self::with_cache_policy(cache_entries, evaluation, CachePolicy::DirectMapped)
    }

    /// Select both evaluation and cache replacement for this session.
    /// The capacity remains the total number of entries, not bucket count.
    pub fn with_cache_policy(
        cache_entries: usize,
        evaluation: Evaluation,
        policy: CachePolicy,
    ) -> Self {
        Self::with_search_profile(cache_entries, evaluation, policy, SearchProfile::Baseline)
    }

    /// Select an experimental search profile without changing the evaluator
    /// or memory capacity. Existing constructors retain the baseline profile.
    pub fn with_search_profile(
        cache_entries: usize,
        evaluation: Evaluation,
        policy: CachePolicy,
        profile: SearchProfile,
    ) -> Self {
        Self::with_bound_policy(
            cache_entries,
            evaluation,
            policy,
            profile,
            BoundPolicy::Original,
        )
    }

    /// Select optional bound fusion for this session without increasing cache size.
    pub fn with_bound_policy(
        cache_entries: usize,
        evaluation: Evaluation,
        policy: CachePolicy,
        profile: SearchProfile,
        bound_policy: BoundPolicy,
    ) -> Self {
        let options = if profile == SearchProfile::Advanced {
            SearchOptions {
                history_heuristic: true,
                killer_moves: true,
                ..SearchOptions::default()
            }
        } else {
            SearchOptions::default()
        };
        let mut context = SearchContext::with_policy(cache_entries, None, options, policy);
        context.evaluation = evaluation;
        context.profile = profile;
        context.table.set_bound_policy(bound_policy);
        Self { context }
    }

    /// Opt into parity-aware aspiration windows for gameplay search.
    /// Existing sessions default to the fixed window. Ranked analysis is unchanged.
    pub fn set_adaptive_aspiration(&mut self, enabled: bool) {
        self.context.adaptive_aspiration = enabled;
    }

    pub fn clear_cache(&mut self) {
        self.context.table.clear();
    }

    /// Run iterative deepening and, when eligible, attempt an exact proof
    /// using the remaining time and node budget. A failed proof preserves
    /// the last completed regular search.
    pub fn search(&mut self, board: &Board, limits: EngineLimits) -> Option<EngineReport> {
        if board.outcome() != Outcome::Ongoing {
            return None;
        }

        let context = &mut self.context;
        context.begin_session(limits);

        let remaining = MAX_PLIES as u8 - board.move_count();
        let adaptive = adaptive_with_context(board, limits.max_depth.min(remaining), context)?;
        let mut result = adaptive.result;
        let mut completed_depth = adaptive.completed_depth;
        let mut interrupted = adaptive.budget_exhausted;
        let mut solved = proven_outcome(result.score, completed_depth, remaining);

        if !interrupted && solved.is_none() && remaining <= limits.endgame_empty_cells {
            context.exact_mode = true;
            match search_depth(board, remaining, context, Some(result.column), -INF, INF) {
                Some(exact) => {
                    result = exact;
                    completed_depth = remaining;
                    solved = proven_outcome(exact.score, remaining, remaining);
                }
                None => interrupted = true,
            }
        }

        let stop_reason = if context.time_exhausted {
            StopReason::TimeLimit
        } else if interrupted {
            StopReason::NodeBudget
        } else {
            StopReason::Completed
        };

        Some(EngineReport {
            result,
            completed_depth,
            solved,
            total_nodes: context.nodes,
            cache_hits: context.table.hits,
            cache_cutoffs: context.table.cutoffs,
            stop_reason,
        })
    }
    /// Analyze up to `max_lines` legal root moves (clamped to 1..=7).
    /// Unlike normal search, continue analyzing alternatives after finding a
    /// forced win. Root scores and PV reconstruction share one node/time budget.
    /// Terminal boards return None. A depth-zero report has no scored lines.
    pub fn analyze(
        &mut self,
        board: &Board,
        limits: EngineLimits,
        max_lines: usize,
    ) -> Option<AnalysisReport> {
        let report =
            self.analyze_ranked(board, limits, max_lines, analyze_depth, |line| line.column)?;
        Some(AnalysisReport {
            lines: report.lines,
            fallback_column: report.fallback_column,
            completed_depth: report.completed_depth,
            total_nodes: report.total_nodes,
            cache_hits: report.cache_hits,
            cache_cutoffs: report.cache_cutoffs,
            stop_reason: report.stop_reason,
        })
    }

    /// Rank root scores without building PVs. All legal alternatives are
    /// still scored independently before retaining the requested top lines.
    /// A complete score-only iteration may fit within a smaller budget.
    pub fn analyze_scores(
        &mut self,
        board: &Board,
        limits: EngineLimits,
        max_lines: usize,
    ) -> Option<ScoreReport> {
        let report =
            self.analyze_ranked(board, limits, max_lines, score_depth, |line| line.column)?;
        Some(ScoreReport {
            lines: report.lines,
            fallback_column: report.fallback_column,
            completed_depth: report.completed_depth,
            total_nodes: report.total_nodes,
            cache_hits: report.cache_hits,
            cache_cutoffs: report.cache_cutoffs,
            stop_reason: report.stop_reason,
        })
    }

    fn analyze_ranked<T>(
        &mut self,
        board: &Board,
        limits: EngineLimits,
        max_lines: usize,
        depth_search: DepthSearch<T>,
        column: impl Fn(&T) -> usize,
    ) -> Option<RankedReport<T>> {
        if board.outcome() != Outcome::Ongoing {
            return None;
        }

        let context = &mut self.context;
        context.begin_session(limits);
        let remaining = MAX_PLIES as u8 - board.move_count();
        let moves = TacticalMoves::new(board, 2);
        let (fallback_column, _) =
            ordered_children(board, 2, moves, OrderingHints::baseline()).next()?;
        let target = limits.max_depth.clamp(1, 10).min(remaining);
        let max_lines = max_lines.clamp(1, WIDTH);
        let mut lines = Vec::new();
        let mut completed_depth = 0;
        let mut interrupted = false;

        for depth in 1..=target {
            match depth_search(board, depth, remaining, max_lines, context) {
                Some(next) => {
                    lines = next;
                    completed_depth = depth;
                }
                None => {
                    interrupted = true;
                    break;
                }
            }
        }

        // A full-horizon analysis proves each returned move, not just the best.
        if !interrupted && target < remaining && remaining <= limits.endgame_empty_cells {
            context.exact_mode = true;
            match depth_search(board, remaining, remaining, max_lines, context) {
                Some(next) => {
                    lines = next;
                    completed_depth = remaining;
                }
                None => interrupted = true,
            }
        }

        Some(RankedReport {
            fallback_column: lines.first().map_or(fallback_column, column),
            lines,
            completed_depth,
            total_nodes: context.nodes,
            cache_hits: context.table.hits,
            cache_cutoffs: context.table.cutoffs,
            stop_reason: if context.time_exhausted {
                StopReason::TimeLimit
            } else if interrupted {
                StopReason::NodeBudget
            } else {
                StopReason::Completed
            },
        })
    }
}

fn score_depth(
    board: &Board,
    depth: u8,
    remaining: u8,
    max_lines: usize,
    context: &mut SearchContext,
) -> Option<Vec<RootScore>> {
    // Never prune a legal root alternative: even a losing move needs its
    // own full-window score, not a fail-low bound from another root move.
    // On a reflected-identical board, a mirror sibling has precisely the
    // same score. Retain both columns in the result without duplicate work.
    let mut scores = Vec::with_capacity(WIDTH);
    let symmetric = board.is_symmetric();
    let mut known = [None; WIDTH];
    for column in ORDER {
        if board.can_play(column) {
            let score = if let Some(score) = known[column] {
                score
            } else {
                let mut child = *board;
                child.play(column).expect("legal root column");
                let score = -context.negamax(&child, depth - 1, 1, -INF, INF)?;
                if symmetric {
                    known[WIDTH - 1 - column] = Some(score);
                }
                score
            };
            scores.push(RootScore {
                column,
                score,
                solved: proven_outcome(score, depth, remaining),
            });
        }
    }
    scores.sort_by_key(|line| Reverse(line.score));
    scores.truncate(max_lines);
    Some(scores)
}

fn analyze_depth(
    board: &Board,
    depth: u8,
    remaining: u8,
    max_lines: usize,
    context: &mut SearchContext,
) -> Option<Vec<AnalysisLine>> {
    let scores = score_depth(board, depth, remaining, max_lines, context)?;
    let mut lines = Vec::with_capacity(scores.len());
    for line in scores {
        let mut child = *board;
        child.play(line.column).expect("legal root column");
        let mut pv = vec![line.column];
        extend_pv(child, depth - 1, -line.score, context, &mut pv)?;
        lines.push(AnalysisLine {
            column: line.column,
            score: line.score,
            solved: line.solved,
            pv,
        });
    }
    Some(lines)
}

/// Build a legal, score-consistent PV even when the table is disabled or
/// when an exact entry has no stored move. A cache hint changes only order;
/// every selected continuation is confirmed with a full-window search.
fn extend_pv(
    mut board: Board,
    mut depth: u8,
    mut score: i32,
    context: &mut SearchContext,
    pv: &mut Vec<usize>,
) -> Option<()> {
    while depth > 0 && board.outcome() == Outcome::Ongoing {
        let (key, reflected) = board.canonical_position_key();
        let hint = context
            .table
            .move_hint(key, depth)
            .map(|column| orient_column(column, reflected));
        let ply = pv.len();
        let hints = context.ordering_hints(hint, depth, ply);
        let moves = TacticalMoves::new(&board, depth);
        let mut selected = None;
        for (column, child) in ordered_children(&board, depth, moves, hints) {
            let candidate = -context.negamax(&child, depth - 1, ply as i32 + 1, -INF, INF)?;
            if candidate == score {
                selected = Some((column, child));
                break;
            }
        }
        let (column, child) = selected.expect("a minimax score has an optimal continuation");
        pv.push(column);
        board = child;
        score = -score;
        depth -= 1;
    }
    Some(())
}

fn proven_outcome(score: i32, depth: u8, remaining: u8) -> Option<SolvedOutcome> {
    if depth == 0 {
        return None;
    }
    if score >= WIN - MAX_PLIES as i32 {
        Some(SolvedOutcome::WinIn((WIN - score) as u8))
    } else if score <= MAX_PLIES as i32 - WIN {
        Some(SolvedOutcome::LossIn((WIN + score) as u8))
    } else if depth >= remaining && score == 0 {
        Some(SolvedOutcome::Draw)
    } else {
        None
    }
}

const DEFAULT_CACHE: usize = 65_536;

/// Search all remaining plies under a strict node budget. A completed result is
/// exact; an interrupted search reports no proven outcome. Terminal positions
/// return None. The table is scoped to this proof, with no cross-turn reuse.
pub fn solve_endgame(
    board: &Board,
    node_budget: u64,
    cache_entries: usize,
) -> Option<EndgameReport> {
    if board.outcome() != Outcome::Ongoing {
        return None;
    }

    let depth = MAX_PLIES as u8 - board.move_count();
    let moves = TacticalMoves::new(board, depth);
    let (fallback, _) = ordered_children(board, depth, moves, OrderingHints::baseline()).next()?;
    let mut context =
        SearchContext::new(cache_entries, Some(node_budget), SearchOptions::default());
    context.exact_mode = true;
    let result = search_depth(board, depth, &mut context, None, -INF, INF);
    let outcome = result.map(|result| {
        let score = result.score;
        if score > 0 {
            SolvedOutcome::WinIn((WIN - score) as u8)
        } else if score < 0 {
            SolvedOutcome::LossIn((WIN + score) as u8)
        } else {
            SolvedOutcome::Draw
        }
    });

    Some(EndgameReport {
        column: result.map_or(fallback, |result| result.column),
        outcome,
        nodes: context.nodes,
        cache_hits: context.table.hits,
        cache_cutoffs: context.table.cutoffs,
        budget_exhausted: result.is_none(),
    })
}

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

    let mut context = SearchContext::new(limits.cache_entries, Some(limits.node_budget), options);
    adaptive_with_context(board, limits.max_depth, &mut context)
}

/// Odd and even horizons often have different evaluations. Predict from the
/// last completed depth of the same parity and expand with observed drift.
fn aspiration_window(depth: u8, scores: &[i32; 11], adaptive: bool) -> (i32, i32) {
    let depth = usize::from(depth);
    if depth <= 2 {
        return (-INF, INF);
    }
    let (center, width) = if adaptive {
        let center = scores[depth - 2];
        let width = if depth >= 5 {
            let drift = (center - scores[depth - 4]).abs();
            (128 + 2 * drift).clamp(128, 1024)
        } else {
            ASPIRATION
        };
        (center, width)
    } else {
        (scores[depth - 1], ASPIRATION)
    };
    ((center - width).max(-INF), (center + width).min(INF))
}

fn adaptive_with_context(
    board: &Board,
    max_depth: u8,
    context: &mut SearchContext,
) -> Option<AdaptiveReport> {
    let moves = TacticalMoves::new(board, 2);
    let (column, _) = ordered_children(board, 2, moves, OrderingHints::baseline()).next()?;
    let mut result = SearchResult {
        column,
        score: 0,
        nodes: 0,
    };
    let mut completed_depth = 0;
    let mut budget_exhausted = false;
    let mut aspiration_researches = 0;
    let mut scores = [0; 11];

    for depth in 1..=max_depth.clamp(1, 10) {
        let start_nodes = context.nodes;
        let preferred = (completed_depth != 0).then_some(result.column);
        let (alpha, beta) = aspiration_window(depth, &scores, context.adaptive_aspiration);
        let mut attempt = search_depth(board, depth, context, preferred, alpha, beta);

        if let Some(narrow) = attempt {
            if narrow.score <= alpha || narrow.score >= beta {
                aspiration_researches += 1;
                attempt = search_depth(board, depth, context, Some(narrow.column), -INF, INF);
            }
        }

        match attempt {
            Some(mut next) => {
                next.nodes = context.nodes - start_nodes;
                result = next;
                completed_depth = depth;
                scores[usize::from(depth)] = result.score;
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

    let hints = context.ordering_hints(preferred, depth, 0);
    let moves = TacticalMoves::new(board, depth);
    for (column, child) in ordered_children(board, depth, moves, hints) {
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
    evaluation: Evaluation,
    profile: SearchProfile,
    adaptive_aspiration: bool,
    history: [[u32; WIDTH]; 2],
    killers: [[usize; 2]; MAX_PLIES + 1],
    exact_mode: bool,
    timer: Option<(Instant, Duration)>,
    time_exhausted: bool,
    pvs_researches: u64,
}

impl SearchContext {
    fn new(capacity: usize, limit: Option<u64>, options: SearchOptions) -> Self {
        Self::with_policy(capacity, limit, options, CachePolicy::DirectMapped)
    }

    fn with_policy(
        capacity: usize,
        limit: Option<u64>,
        options: SearchOptions,
        policy: CachePolicy,
    ) -> Self {
        Self {
            table: Table::with_policy(capacity, policy),
            nodes: 0,
            limit,
            options,
            evaluation: Evaluation::Classic,
            profile: SearchProfile::Baseline,
            adaptive_aspiration: false,
            history: [[0; WIDTH]; 2],
            killers: [[WIDTH; 2]; MAX_PLIES + 1],
            exact_mode: false,
            timer: None,
            time_exhausted: false,
            pvs_researches: 0,
        }
    }

    fn begin_session(&mut self, limits: EngineLimits) {
        self.nodes = 0;
        self.limit = Some(limits.node_budget);
        self.timer = limits.time_limit.map(|limit| (Instant::now(), limit));
        self.time_exhausted = false;
        self.exact_mode = false;
        self.history = [[0; WIDTH]; 2];
        self.killers = [[WIDTH; 2]; MAX_PLIES + 1];
        self.pvs_researches = 0;
        self.table.begin_search();
    }

    fn ordering_hints(&self, preferred: Option<usize>, depth: u8, ply: usize) -> OrderingHints {
        OrderingHints {
            preferred,
            profile: self.profile,
            killers: if depth >= 2 && self.options.killer_moves {
                self.killers[ply]
            } else {
                [WIDTH; 2]
            },
            history: if depth >= 2 && self.options.history_heuristic {
                self.history[ply % 2]
            } else {
                [0; WIDTH]
            },
        }
    }

    #[cfg(test)]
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
        mut beta: i32,
    ) -> Option<i32> {
        if self.limit.is_some_and(|limit| self.nodes >= limit) {
            return None;
        }

        if self
            .timer
            .is_some_and(|(start, limit)| start.elapsed() >= limit)
        {
            self.time_exhausted = true;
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

        if self.exact_mode || self.profile == SearchProfile::Advanced {
            // On an ongoing board, the quickest win is one ply away and
            // the quickest loss is two. Values outside this interval cannot
            // affect the minimax result. Horizon evaluations are far inside
            // this range as well, so the advanced profile can use it in
            // depth-limited searches.
            let lower = ply + 2 - WIN;
            let upper = WIN - ply - 1;
            if alpha >= upper {
                return Some(upper);
            }
            if beta <= lower {
                return Some(lower);
            }
            alpha = alpha.max(lower);
            beta = beta.min(upper);
        }

        let (key, reflected) = board.canonical_position_key();

        let slot = self.table.slot(key);
        let probe = self.table.probe_at(slot, depth, alpha, beta, ply);
        if let Probe::Cutoff(score) = probe {
            return Some(score);
        }

        if depth == 0 {
            let score = evaluate(board, self.evaluation);
            self.table.store_at(slot, depth, score, Bound::Exact, None);
            return Some(score);
        }

        let moves = TacticalMoves::new(board, depth);
        if let Some((column, score)) = moves.forced_score(depth, ply) {
            let canonical_column = orient_column(column, reflected);
            self.table.store_at(
                slot,
                depth,
                crate::table::encode_score(score, ply),
                Bound::Exact,
                Some(canonical_column),
            );
            return Some(score);
        }

        probe.tighten(&mut alpha, &mut beta);
        let original_alpha = alpha;
        let mut best = -INF;
        let mut best_column = None;
        let preferred = if self.limit.is_some() {
            self.table
                .move_hint_at(slot, depth)
                .map(|column| orient_column(column, reflected))
        } else {
            None
        };

        let hints = self.ordering_hints(preferred, depth, ply as usize);

        for (column, child) in ordered_children(board, depth, moves, hints) {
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
        let (best, bound, canonical_column) = probe.resolve(best, bound, canonical_column);
        self.table.store_at(
            slot,
            depth,
            crate::table::encode_score(best, ply),
            bound,
            canonical_column,
        );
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

/// Precompute move masks once per node. Threats are winning squares, not
/// necessarily playable on the current turn.
#[derive(Clone, Copy)]
struct TacticalMoves {
    own: u64,
    occupied: u64,
    immediate: u64,
    safe: u64,
    candidates: u64,
}

impl TacticalMoves {
    fn new(board: &Board, depth: u8) -> Self {
        let own = board.bits(board.turn());
        let opponent = board.bits(board.turn().opponent());
        let occupied = own | opponent;
        let legal = playable_squares(occupied);
        let immediate = winning_squares(own) & legal;

        let mut safe = legal;
        let candidates = if immediate != 0 {
            first_column_bit(immediate)
        } else if depth >= 2 {
            let threats = winning_squares(opponent) & PLAYABLE & !occupied;
            let forced = legal & threats;
            safe = if forced.count_ones() > 1 {
                0
            } else {
                let blocks = if forced != 0 { forced } else { legal };
                // Supporting an opponent's winning square makes it playable.
                blocks & !(threats >> 1)
            };

            if safe != 0 {
                safe
            } else {
                first_column_bit(legal)
            }
        } else {
            legal
        };

        Self {
            own,
            occupied,
            immediate,
            safe,
            candidates,
        }
    }

    /// Return exact mate scores only when the remaining depth can see them.
    /// A safe move creating two playable winning squares cannot be blocked
    /// by a single opponent reply.
    fn forced_score(self, depth: u8, ply: i32) -> Option<(usize, i32)> {
        if depth >= 1 && self.immediate != 0 {
            return Some((first_column(self.immediate), WIN - ply - 1));
        }

        if depth >= 2 && self.safe == 0 {
            return Some((first_column(self.candidates), ply + 2 - WIN));
        }

        if depth >= 3 {
            for column in ORDER {
                let bit = self.safe & column_mask(column);
                if bit == 0 {
                    continue;
                }

                let occupied = self.occupied | bit;
                let wins = winning_squares(self.own | bit) & playable_squares(occupied);
                if wins.count_ones() >= 2 {
                    return Some((column, WIN - ply - 3));
                }
            }
        }

        None
    }

    /// Favor moves creating winning squares, with extra weight for squares
    /// that become immediately playable. Called only for candidate moves.
    fn threat_rank(self, column: usize, profile: SearchProfile) -> u32 {
        let bit = self.candidates & column_mask(column);
        if bit == 0 {
            return 0;
        }

        let occupied = self.occupied | bit;
        let threats = winning_squares(self.own | bit) & PLAYABLE & !occupied;
        let playable = (threats & playable_squares(occupied)).count_ones();
        if profile == SearchProfile::Advanced {
            // Playable threats take priority over any number of floating
            // threats. History and killer ordering break equal ranks.
            64 * playable + threats.count_ones()
        } else {
            threats.count_ones() + playable
        }
    }
}

const fn playable_squares(occupied: u64) -> u64 {
    (occupied + BOTTOM) & PLAYABLE
}

const fn column_mask(column: usize) -> u64 {
    ((1u64 << HEIGHT) - 1) << (column * (HEIGHT + 1))
}

fn first_column(bits: u64) -> usize {
    ORDER
        .into_iter()
        .find(|&column| bits & column_mask(column) != 0)
        .expect("ongoing position has a candidate")
}

#[derive(Clone, Copy)]
struct OrderingHints {
    preferred: Option<usize>,
    profile: SearchProfile,
    killers: [usize; 2],
    history: [u32; WIDTH],
}

impl OrderingHints {
    fn baseline() -> Self {
        Self {
            preferred: None,
            profile: SearchProfile::Baseline,
            killers: [WIDTH; 2],
            history: [0; WIDTH],
        }
    }

    fn rank(&self, moves: TacticalMoves, column: usize, depth: u8) -> u64 {
        let preferred = u64::from(self.preferred == Some(column)) << 63;
        if depth < 2 {
            return preferred;
        }
        let killer = if column == self.killers[0] {
            2u64
        } else if column == self.killers[1] {
            1
        } else {
            0
        };
        // History saturates at 1,000,000 (< 2^20); killer rank uses two
        // bits. Threat rank then PV/cache priority dominate both.
        preferred
            | (u64::from(moves.threat_rank(column, self.profile)) << 22)
            | (killer << 20)
            | u64::from(self.history[column])
    }
}

/// One stable insertion pass over at most seven legal tactical candidates.
/// Each priority key is evaluated once. Equal keys keep center-first order.
/// Forced single moves never compute a threat rank or sort.
fn rank_candidates(
    moves: TacticalMoves,
    depth: u8,
    hints: OrderingHints,
) -> ([usize; WIDTH], usize) {
    let mut columns = [0; WIDTH];
    if moves.candidates.count_ones() == 1 {
        columns[0] = first_column(moves.candidates);
        return (columns, 1);
    }

    let mut keys = [0u64; WIDTH];
    let mut len = 0usize;
    for column in ORDER {
        if moves.candidates & column_mask(column) == 0 {
            continue;
        }
        let key = hints.rank(moves, column, depth);
        let mut index = len;
        while index != 0 && keys[index - 1] < key {
            keys[index] = keys[index - 1];
            columns[index] = columns[index - 1];
            index -= 1;
        }
        keys[index] = key;
        columns[index] = column;
        len += 1;
    }
    (columns, len)
}

/// Generate children lazily, preserving the original ordering and safe
/// mirror pruning. No heap allocation or sorting of non-candidates.
fn ordered_children(
    board: &Board,
    depth: u8,
    moves: TacticalMoves,
    hints: OrderingHints,
) -> impl Iterator<Item = (usize, Board)> + '_ {
    let (columns, len) = rank_candidates(moves, depth, hints);
    let symmetric = hints.profile == SearchProfile::Advanced && board.is_symmetric();
    let mut seen = 0u8;
    columns.into_iter().take(len).filter_map(move |column| {
        if symmetric {
            if seen & (1 << (WIDTH - 1 - column)) != 0 {
                return None;
            }
            seen |= 1 << column;
        }
        let mut child = *board;
        child.play(column).expect("candidate is legal");
        Some((column, child))
    })
}

fn first_column_bit(bits: u64) -> u64 {
    for column in ORDER {
        let bit = bits & column_mask(column);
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

fn evaluate(board: &Board, evaluation: Evaluation) -> i32 {
    let own = board.bits(board.turn());
    let opponent = board.bits(board.turn().opponent());
    match evaluation {
        Evaluation::Classic => evaluate_bits(own, opponent),
        Evaluation::ThreatAware => evaluate_threats(own, opponent),
    }
}

/// Score each winning square once, rather than once per overlapping window.
/// Playable threats are much more urgent than floating threats. This is a
/// heuristic only, and never returns a forced mate score.
fn evaluate_threats(own: u64, opponent: u64) -> i32 {
    let occupied = own | opponent;
    let legal = playable_squares(occupied);
    let next_support = (legal << 1) & PLAYABLE;
    let empty = PLAYABLE & !occupied;
    let positional = |bits: u64| {
        5 * (bits & column_mask(3)).count_ones() as i32
            + 2 * (bits & (column_mask(2) | column_mask(4))).count_ones() as i32
            + (bits & (column_mask(1) | column_mask(5))).count_ones() as i32
    };
    let weights = [0, 1, 9, 0, 0];
    positional(own) - positional(opponent) + threat_score(own, empty, legal, next_support)
        - threat_score(opponent, empty, legal, next_support)
        + window_score(own, opponent, weights)
}

fn evaluate_bits(own: u64, opponent: u64) -> i32 {
    let weights = [0, 1, 8, 48, 0];
    let center = ((1u64 << HEIGHT) - 1) << (3 * (HEIGHT + 1));
    3 * ((own & center).count_ones() as i32 - (opponent & center).count_ones() as i32)
        + window_score(own, opponent, weights)
}

fn threat_score(bits: u64, empty: u64, legal: u64, next_support: u64) -> i32 {
    let wins = winning_squares(bits) & empty;
    18 * wins.count_ones() as i32
        + 24 * (wins & next_support).count_ones() as i32
        + 90 * (wins & legal).count_ones() as i32
}

/// Bit-sliced sum of the four cells in each parallel window. The low and
/// high planes encode counts modulo four; zero and four both weigh zero.
fn window_planes(bits: u64, shift: u32) -> (u64, u64, u64) {
    let a = bits;
    let b = bits >> shift;
    let c = bits >> (2 * shift);
    let d = bits >> (3 * shift);
    let ab = a ^ b;
    let cd = c ^ d;
    let low = ab ^ cd;
    let high = (a & b) ^ (c & d) ^ (ab & cd);
    (low, high, a | b | c | d)
}

fn count_open_windows(low: u64, high: u64, open: u64, weights: [i32; 5]) -> i32 {
    weights[1] * (low & !high & open).count_ones() as i32
        + weights[2] * (!low & high & open).count_ones() as i32
        + weights[3] * (low & high & open).count_ones() as i32
}

fn window_score(own: u64, opponent: u64, weights: [i32; 5]) -> i32 {
    let mut score = 0;
    for (shift, starts) in WINDOW_STARTS {
        let (a_low, a_high, a_any) = window_planes(own, shift);
        let (b_low, b_high, b_any) = window_planes(opponent, shift);
        score += count_open_windows(a_low, a_high, starts & !b_any, weights)
            - count_open_windows(b_low, b_high, starts & !a_any, weights);
    }
    score
}

/// Valid start squares for horizontal, vertical and both diagonal windows.
const fn window_starts() -> [(u32, u64); 4] {
    let directions = [(1, 0), (0, 1), (1, 1), (1, -1)];
    let mut starts = [(7, 0), (1, 0), (8, 0), (6, 0)];
    let mut direction = 0;
    while direction < 4 {
        let (dc, dr) = directions[direction];
        let mut column = 0;
        while column < WIDTH {
            let mut row = 0;
            while row < HEIGHT {
                let end_c = column as i32 + dc * 3;
                let end_r = row as i32 + dr * 3;
                if end_c >= 0 && end_c < WIDTH as i32 && end_r >= 0 && end_r < HEIGHT as i32 {
                    starts[direction].1 |= 1u64 << (column * (HEIGHT + 1) + row);
                }
                row += 1;
            }
            column += 1;
        }
        direction += 1;
    }
    starts
}

#[cfg(test)]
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

    fn unpruned_score(board: &Board, depth: u8, ply: i32, evaluation: Evaluation) -> i32 {
        match board.outcome() {
            Outcome::Win(_) => ply - WIN,
            Outcome::Draw => 0,
            Outcome::Ongoing if depth == 0 => evaluate(board, evaluation),
            Outcome::Ongoing => board
                .legal_moves()
                .into_iter()
                .map(|column| {
                    let mut child = *board;
                    child.play(column).unwrap();
                    -unpruned_score(&child, depth - 1, ply + 1, evaluation)
                })
                .max()
                .unwrap(),
        }
    }

    #[test]
    fn multipv_matches_unpruned_scores_and_optimal_continuations() {
        let limits = EngineLimits {
            max_depth: 4,
            node_budget: 1_000_000,
            endgame_empty_cells: 0,
            ..EngineLimits::default()
        };
        for evaluation in [Evaluation::Classic, Evaluation::ThreatAware] {
            for policy in [CachePolicy::DirectMapped, CachePolicy::TwoWay] {
                let mut engine = Engine::with_cache_policy(32, evaluation, policy);
                let mut board = Board::new();
                for next in [3, 2, 3, 4, 1, 5, 2, 2] {
                    let report = engine.analyze(&board, limits, WIDTH).unwrap();
                    assert_eq!(report.completed_depth, 4);
                    let mut expected = Vec::new();
                    for column in ORDER {
                        if board.can_play(column) {
                            let mut child = board;
                            child.play(column).unwrap();
                            expected.push((column, -unpruned_score(&child, 3, 1, evaluation)));
                        }
                    }
                    expected.sort_by_key(|&(_, score)| Reverse(score));
                    assert_eq!(
                        report
                            .lines
                            .iter()
                            .map(|line| (line.column, line.score))
                            .collect::<Vec<_>>(),
                        expected
                    );
                    for line in report.lines {
                        let mut child = board;
                        child.play(line.column).unwrap();
                        assert_eq!(line.pv[0], line.column);
                        for (index, &column) in line.pv.iter().enumerate().skip(1) {
                            let ply = index as i32;
                            let depth = 4 - index as u8;
                            let expected = unpruned_score(&child, depth, ply, evaluation);
                            child.play(column).unwrap();
                            assert_eq!(
                                -unpruned_score(&child, depth - 1, ply + 1, evaluation),
                                expected
                            );
                        }
                        assert!(line.pv.len() == 4 || child.outcome() != Outcome::Ongoing);
                    }
                    board.play(next).unwrap();
                }
            }
        }
    }

    #[test]
    fn single_pass_order_matches_previous_stable_sorts() {
        let mut seed = 0x2420_26ad_u64;
        for _ in 0..40 {
            let mut board = Board::new();
            for ply in 0..16usize {
                if board.outcome() != Outcome::Ongoing {
                    break;
                }
                for profile in [SearchProfile::Baseline, SearchProfile::Advanced] {
                    for (history_heuristic, killer_moves) in
                        [(false, false), (true, false), (false, true), (true, true)]
                    {
                        let mut context = SearchContext::new(
                            0,
                            None,
                            SearchOptions {
                                history_heuristic,
                                killer_moves,
                                ..SearchOptions::default()
                            },
                        );
                        context.profile = profile;
                        for (column, entry) in context.history[ply % 2].iter_mut().enumerate() {
                            *entry = ((column + ply) % 4) as u32 * 100;
                        }
                        context.killers[ply] = [ply % WIDTH, (ply + 2) % WIDTH];
                        for depth in [1, 2, 5] {
                            let moves = TacticalMoves::new(&board, depth);
                            for preferred in [None, Some(ply % WIDTH), Some((ply + 3) % WIDTH)] {
                                let mut old_order = context.ordered_columns(preferred, depth, ply);
                                if depth >= 2 {
                                    old_order.sort_by_key(|&column| {
                                        Reverse((
                                            Some(column) == preferred,
                                            moves.threat_rank(column, profile),
                                        ))
                                    });
                                }
                                let expected: Vec<_> = old_order
                                    .into_iter()
                                    .filter(|&column| moves.candidates & column_mask(column) != 0)
                                    .collect();
                                let (actual, count) = rank_candidates(
                                    moves,
                                    depth,
                                    context.ordering_hints(preferred, depth, ply),
                                );
                                assert_eq!(actual[..count], expected);
                            }
                        }
                    }
                }
                let legal = board.legal_moves();
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                board
                    .play(legal[(seed % legal.len() as u64) as usize])
                    .unwrap();
            }
        }
    }

    #[test]
    fn parallel_window_counts_match_scalar_reference() {
        let mut seed = 0x15_16_ab_cd_ef_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        assert_eq!(
            WINDOW_STARTS
                .iter()
                .map(|entry| entry.1.count_ones())
                .sum::<u32>(),
            69
        );
        for _ in 0..20_000 {
            // Arbitrary disjoint masks exercise all patterns, including
            // complete fours and non-gravity arrangements.
            let own = next() & PLAYABLE;
            let opponent = next() & PLAYABLE & !own;
            for weights in [[0, 1, 8, 48, 0], [0, 1, 9, 0, 0]] {
                let mut reference = 0;
                for mask in WINDOWS {
                    let a = (own & mask).count_ones() as usize;
                    let b = (opponent & mask).count_ones() as usize;
                    if b == 0 {
                        reference += weights[a];
                    }
                    if a == 0 {
                        reference -= weights[b];
                    }
                }
                assert_eq!(window_score(own, opponent, weights), reference);
            }
        }
    }

    #[test]
    fn threat_evaluation_is_symmetric_and_bounded() {
        let mut board = Board::new();
        for column in [3, 2, 3, 4, 1, 5, 2, 2] {
            board.play(column).unwrap();
            let own = board.bits(board.turn());
            let opponent = board.bits(board.turn().opponent());
            let score = evaluate_threats(own, opponent);
            assert_eq!(score, -evaluate_threats(opponent, own));
            assert_eq!(score, evaluate(&board.mirrored(), Evaluation::ThreatAware));
            assert!(score.abs() < WIN - MAX_PLIES as i32);
        }
    }

    #[test]
    fn playable_threats_outweigh_floating_threats() {
        let bits = (1 << 1) | (1 << 8) | (1 << 15);
        let occupied = bits | (bits >> 1);
        let legal = playable_squares(occupied);
        let next_support = (legal << 1) & PLAYABLE;
        assert_eq!(
            threat_score(bits, PLAYABLE & !occupied, legal, next_support),
            42
        );

        let supported = occupied | (1 << 21);
        let legal = playable_squares(supported);
        let next_support = (legal << 1) & PLAYABLE;
        assert_eq!(
            threat_score(bits, PLAYABLE & !supported, legal, next_support),
            108
        );
    }

    #[test]
    fn tactical_fork_shortcut_is_depth_limited() {
        let mut board = Board::new();
        for column in [2, 0, 2, 6, 4, 4] {
            board.play(column).unwrap();
        }
        let moves = TacticalMoves::new(&board, 3);
        assert_eq!(moves.forced_score(2, 0), None);
        assert_eq!(moves.forced_score(3, 0), Some((3, WIN - 3)));

        let mut context = SearchContext::new(0, Some(1), SearchOptions::default());
        assert_eq!(context.negamax(&board, 3, 0, -INF, INF), Some(WIN - 3));
        assert_eq!(context.nodes, 1);
    }

    #[test]
    fn an_unsafe_fork_is_not_scored_as_a_forced_win() {
        let mut board = Board::new();
        for column in [2, 5, 1, 6, 5, 0, 0, 5, 5, 4, 2, 6, 6, 1, 0, 5, 1, 5] {
            board.play(column).unwrap();
        }
        let moves = TacticalMoves::new(&board, 3);
        assert_eq!(moves.safe & column_mask(0), 0);
        assert_eq!(moves.forced_score(3, 0), None);
    }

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

        let mut context = SearchContext::new(DEFAULT_CACHE, Some(10_000), SearchOptions::default());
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
    fn narrowing_restores_exact_scores_after_a_cached_bound() {
        let board = Board::new();
        let depth = 4;
        let (key, _) = board.canonical_position_key();
        let mut reference = SearchContext::new(0, None, SearchOptions::default());
        let exact = reference.negamax(&board, depth, 0, -INF, INF).unwrap();
        for policy in [CachePolicy::DirectMapped, CachePolicy::TwoWay] {
            for bound in [Bound::Lower, Bound::Upper] {
                let mut context = SearchContext::with_policy(
                    1024,
                    Some(100_000),
                    SearchOptions::default(),
                    policy,
                );
                context.table.set_bound_policy(BoundPolicy::Tighten);
                context.table.store(key, depth, exact, bound, None);
                assert_eq!(context.negamax(&board, depth, 0, -INF, INF), Some(exact));
                assert_eq!(context.table.probe(key, depth, -INF, INF, 0), Some(exact));
                let nodes = context.nodes;
                assert_eq!(context.negamax(&board, depth, 0, -INF, INF), Some(exact));
                assert_eq!(context.nodes, nodes + 1);
            }
        }
    }

    #[test]
    fn aspiration_uses_completed_same_parity_scores_and_bounded_width() {
        let mut scores = [0; 11];
        scores[1] = -80;
        scores[2] = 140;
        scores[3] = -60;
        scores[4] = 200;
        assert_eq!(aspiration_window(2, &scores, true), (-INF, INF));
        assert_eq!(aspiration_window(3, &scores, true), (-336, 176));
        assert_eq!(aspiration_window(3, &scores, false), (-116, 396));
        assert_eq!(aspiration_window(5, &scores, true), (-228, 108));
        scores[3] = 10_000;
        assert_eq!(aspiration_window(5, &scores, true), (8976, 11024));
    }

    #[test]
    fn adaptive_aspiration_preserves_completed_scores_and_shared_budget() {
        let mut board = Board::new();
        for column in [3, 2, 3, 4, 1, 5, 2] {
            board.play(column).unwrap();
        }
        for budget in [0, 1, 100, 10_000, 1_000_000] {
            let mut context = SearchContext::new(1024, Some(budget), SearchOptions::default());
            context.adaptive_aspiration = true;
            let report = adaptive_with_context(&board, 8, &mut context).unwrap();
            assert!(report.total_nodes <= budget);
            assert!(board.can_play(report.result.column));
            assert!(report.aspiration_researches <= 6);
            if report.completed_depth > 0 {
                let reference = search_with_cache(&board, report.completed_depth, 0).unwrap();
                assert_eq!(report.result.score, reference.result.score);
            }
        }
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
