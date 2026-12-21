//! Same-depth move review. Labels are heuristic, not Elo or win probabilities.

use crate::{AnalysisLine, AnalysisReport, RootScore, ScoreReport, SolvedOutcome};

/// Stable codes 1..=6 for the additive Java JNI analysis format.
/// Unknown assessments are represented by None, not a guessed label.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveQuality {
    Best = 1,
    Excellent = 2,
    Good = 3,
    Inaccuracy = 4,
    Mistake = 5,
    Blunder = 6,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoveAssessment {
    pub played_column: usize,
    pub best_column: usize,
    pub completed_depth: u8,
    pub played_score: i32,
    pub best_score: i32,
    /// Difference in engine evaluation units (or mate-score units).
    pub score_loss: i32,
    pub played_outcome: Option<SolvedOutcome>,
    pub best_outcome: Option<SolvedOutcome>,
    pub quality: MoveQuality,
}

impl AnalysisReport {
    /// Review a move using its score and the best score from this very report.
    /// Request all seven lines to assess any legal move. A depth-zero report
    /// or a column absent from the ranked lines yields None.
    pub fn assess_move(&self, played_column: usize) -> Option<MoveAssessment> {
        if self.completed_depth == 0 {
            return None;
        }
        let best = self.lines.first()?;
        let played = self
            .lines
            .iter()
            .find(|line| line.column == played_column)?;
        Some(assess(
            self.completed_depth,
            score_from_line(best),
            score_from_line(played),
        ))
    }
}

impl ScoreReport {
    /// Same-depth move assessment, without requiring any principal variation.
    pub fn assess_move(&self, played_column: usize) -> Option<MoveAssessment> {
        if self.completed_depth == 0 {
            return None;
        }
        let best = *self.lines.first()?;
        let played = *self
            .lines
            .iter()
            .find(|line| line.column == played_column)?;
        Some(assess(self.completed_depth, best, played))
    }
}

fn score_from_line(line: &AnalysisLine) -> RootScore {
    RootScore {
        column: line.column,
        score: line.score,
        solved: line.solved,
    }
}

fn assess(depth: u8, best: RootScore, played: RootScore) -> MoveAssessment {
    let score_loss = best.score.saturating_sub(played.score).max(0);
    MoveAssessment {
        played_column: played.column,
        best_column: best.column,
        completed_depth: depth,
        played_score: played.score,
        best_score: best.score,
        score_loss,
        played_outcome: played.solved,
        best_outcome: best.solved,
        quality: classify(score_loss, best.solved, played.solved),
    }
}

fn classify(loss: i32, best: Option<SolvedOutcome>, played: Option<SolvedOutcome>) -> MoveQuality {
    use MoveQuality::*;
    use SolvedOutcome::*;

    if loss == 0 {
        return Best;
    }

    match (best, played) {
        (Some(WinIn(_)), Some(WinIn(_))) | (Some(LossIn(_)), Some(LossIn(_))) => {
            // Still the same proven outcome: distinguish mate distance
            // without equating a slower win with throwing away a win.
            match loss {
                1..=2 => Excellent,
                3..=4 => Good,
                _ => Inaccuracy,
            }
        }
        (_, Some(LossIn(_))) | (Some(WinIn(_)), Some(Draw)) => Blunder,
        // A winning proof disappeared at this horizon, but the alternative
        // is not proven to lose or draw. Do not claim a definitive throw.
        (Some(WinIn(_)), None) => Mistake,
        _ => match loss {
            1..=5 => Excellent,
            6..=15 => Good,
            16..=35 => Inaccuracy,
            36..=75 => Mistake,
            _ => Blunder,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use MoveQuality::*;
    use SolvedOutcome::*;

    #[test]
    fn heuristic_thresholds_are_explicit_and_inclusive() {
        for (loss, expected) in [
            (0, Best),
            (1, Excellent),
            (5, Excellent),
            (6, Good),
            (15, Good),
            (16, Inaccuracy),
            (35, Inaccuracy),
            (36, Mistake),
            (75, Mistake),
            (76, Blunder),
        ] {
            assert_eq!(classify(loss, None, None), expected);
        }
    }

    #[test]
    fn proven_outcomes_override_heuristic_loss_thresholds() {
        assert_eq!(classify(100, Some(WinIn(1)), None), Mistake);
        assert_eq!(classify(99_999, Some(WinIn(1)), Some(Draw)), Blunder);
        assert_eq!(classify(199_997, Some(WinIn(1)), Some(LossIn(2))), Blunder);
        assert_eq!(classify(99_998, Some(Draw), Some(LossIn(2))), Blunder);
        assert_eq!(classify(99_998, None, Some(LossIn(2))), Blunder);
    }

    #[test]
    fn mate_distance_changes_preserve_outcome_quality() {
        assert_eq!(classify(0, Some(WinIn(1)), Some(WinIn(1))), Best);
        assert_eq!(classify(2, Some(WinIn(1)), Some(WinIn(3))), Excellent);
        assert_eq!(classify(4, Some(WinIn(1)), Some(WinIn(5))), Good);
        assert_eq!(classify(8, Some(WinIn(1)), Some(WinIn(9))), Inaccuracy);
        assert_eq!(classify(4, Some(LossIn(8)), Some(LossIn(4))), Good);
        assert_eq!(classify(20, Some(LossIn(24)), Some(LossIn(4))), Inaccuracy);
    }
}
