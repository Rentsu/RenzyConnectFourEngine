use crate::{EngineLimits, SearchLimits};

/// Deterministic search presets; these are not calibrated ratings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Easy,
    Normal,
    Hard,
    Expert,
    Master,
}

impl Difficulty {
    pub const ALL: [Self; 5] = [
        Self::Easy,
        Self::Normal,
        Self::Hard,
        Self::Expert,
        Self::Master,
    ];

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|level| level.name().eq_ignore_ascii_case(name))
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Easy => "Easy",
            Self::Normal => "Normal",
            Self::Hard => "Hard",
            Self::Expert => "Expert",
            Self::Master => "Master",
        }
    }

    /// The same persistent-session settings used by the terminal game.
    pub const fn engine_limits(self) -> EngineLimits {
        let limits = self.limits();
        EngineLimits {
            max_depth: limits.max_depth,
            node_budget: limits.node_budget,
            time_limit: None,
            endgame_empty_cells: match self {
                Self::Expert | Self::Master => 14,
                _ => 0,
            },
        }
    }

    pub const fn limits(self) -> SearchLimits {
        let (max_depth, node_budget, cache_entries) = match self {
            Self::Easy => (2, 128, 0),
            Self::Normal => (4, 2_048, 4_096),
            Self::Hard => (6, 12_000, 16_384),
            Self::Expert => (8, 40_000, 65_536),
            Self::Master => (10, 200_000, 65_536),
        };

        SearchLimits {
            max_depth,
            node_budget,
            cache_entries,
        }
    }
}
