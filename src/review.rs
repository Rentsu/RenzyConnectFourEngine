//! Whole-history review using one shared budget and one reusable cache.

use crate::{
    Board, Engine, EngineLimits, MoveAssessment, MoveError, MoveQuality, Outcome, Player,
    StopReason, WIDTH,
};
use std::fmt;
use std::time::Instant;

/// An invalid history is rejected before any search. Ply is one-based.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReviewError {
    pub ply: usize,
    pub error: MoveError,
}

impl fmt::Display for ReviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid move at ply {}: {:?}", self.ply, self.error)
    }
}

impl std::error::Error for ReviewError {}

/// A review row is retained even when its budget could not finish depth one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReviewedMove {
    pub ply: usize,
    pub player: Player,
    pub column: usize,
    pub assessment: Option<MoveAssessment>,
    pub total_nodes: u64,
    pub stop_reason: StopReason,
}

/// Accuracy is the rounded mean of the label weights for rated moves only.
/// The order of quality_counts is Best, Excellent, Good, Inaccuracy,
/// Mistake, Blunder. Unrated moves never enter the accuracy denominator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerReview {
    pub total_moves: u8,
    pub rated_moves: u8,
    pub quality_counts: [u8; 6],
    pub accuracy: Option<u8>,
}

impl PlayerReview {
    pub fn unrated_moves(&self) -> u8 {
        self.total_moves - self.rated_moves
    }

    pub fn count(&self, quality: MoveQuality) -> u8 {
        self.quality_counts[quality as usize - 1]
    }

    fn record(&mut self, assessment: Option<MoveAssessment>) {
        self.total_moves += 1;
        if let Some(assessment) = assessment {
            self.rated_moves += 1;
            self.quality_counts[assessment.quality as usize - 1] += 1;
        }
    }

    fn finish(&mut self) {
        const WEIGHTS: [u32; 6] = [100, 95, 85, 65, 35, 0];
        if self.rated_moves != 0 {
            let weighted: u32 = self
                .quality_counts
                .iter()
                .zip(WEIGHTS)
                .map(|(&count, weight)| u32::from(count) * weight)
                .sum();
            let count = u32::from(self.rated_moves);
            self.accuracy = Some(((weighted + count / 2) / count) as u8);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameReview {
    pub moves: Vec<ReviewedMove>,
    pub red: PlayerReview,
    pub yellow: PlayerReview,
    pub outcome: Outcome,
    pub total_nodes: u64,
    /// Completed if every per-move search finished; otherwise reports a
    /// time interruption (priority) or a node-budget interruption.
    pub stop_reason: StopReason,
}

impl Engine {
    /// Review a legal history, complete or unfinished. The input contains
    /// zero-based columns starting from the empty board. Validate the entire
    /// history before touching the search cache.
    ///
    /// EngineLimits applies to the whole review: node_budget and time_limit
    /// are divided among remaining moves, redistributing any unused share.
    /// max_depth and endgame_empty_cells apply to each position independently.
    /// Each rating compares root alternatives from the same completed depth.
    pub fn review_game(
        &mut self,
        history: &[usize],
        limits: EngineLimits,
    ) -> Result<GameReview, ReviewError> {
        let mut board = Board::new();
        for (index, &column) in history.iter().enumerate() {
            board.play(column).map_err(|error| ReviewError {
                ply: index + 1,
                error,
            })?;
        }

        let mut review = GameReview {
            moves: Vec::with_capacity(history.len()),
            red: PlayerReview::default(),
            yellow: PlayerReview::default(),
            outcome: board.outcome(),
            total_nodes: 0,
            stop_reason: StopReason::Completed,
        };
        let start = Instant::now();
        board = Board::new();

        for (index, &column) in history.iter().enumerate() {
            let remaining_moves = (history.len() - index) as u32;
            let remaining_nodes = limits.node_budget - review.total_nodes;
            let per_move = EngineLimits {
                node_budget: remaining_nodes / u64::from(remaining_moves),
                time_limit: limits
                    .time_limit
                    .map(|limit| limit.saturating_sub(start.elapsed()) / remaining_moves),
                ..limits
            };
            // Validation guarantees an ongoing board and a legal played move.
            let report = self
                .analyze_scores(&board, per_move, WIDTH)
                .expect("valid prefix");
            let assessment = report.assess_move(column);
            let player = board.turn();
            let summary = match player {
                Player::Red => &mut review.red,
                Player::Yellow => &mut review.yellow,
            };
            summary.record(assessment);
            review.total_nodes += report.total_nodes;
            review.stop_reason = match (review.stop_reason, report.stop_reason) {
                (StopReason::TimeLimit, _) | (_, StopReason::TimeLimit) => StopReason::TimeLimit,
                (StopReason::NodeBudget, _) | (_, StopReason::NodeBudget) => StopReason::NodeBudget,
                _ => StopReason::Completed,
            };
            review.moves.push(ReviewedMove {
                ply: index + 1,
                player,
                column,
                assessment,
                total_nodes: report.total_nodes,
                stop_reason: report.stop_reason,
            });
            board.play(column).expect("validated move");
        }

        review.red.finish();
        review.yellow.finish();
        Ok(review)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_accuracy_is_rounded_and_excludes_unrated_moves() {
        let mut summary = PlayerReview {
            total_moves: 8,
            rated_moves: 6,
            quality_counts: [1; 6],
            accuracy: None,
        };
        summary.finish();
        assert_eq!(summary.accuracy, Some(63));
        assert_eq!(summary.unrated_moves(), 2);
        assert_eq!(summary.count(MoveQuality::Blunder), 1);

        let mut unrated = PlayerReview {
            total_moves: 1,
            ..PlayerReview::default()
        };
        unrated.finish();
        assert_eq!(unrated.accuracy, None);
    }
}
