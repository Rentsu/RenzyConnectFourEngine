//! Bounded, direct-mapped transposition table.

use crate::search::WIN;
use crate::{HEIGHT, WIDTH};

const MATE_THRESHOLD: i32 = WIN - (HEIGHT * WIDTH) as i32;

/// Convert a root-relative mate score to a position-relative score.
pub(crate) fn encode_score(score: i32, ply: i32) -> i32 {
    if score >= MATE_THRESHOLD {
        score + ply
    } else if score <= -MATE_THRESHOLD {
        score - ply
    } else {
        score
    }
}

fn decode_score(score: i32, ply: i32) -> i32 {
    if score >= MATE_THRESHOLD {
        score - ply
    } else if score <= -MATE_THRESHOLD {
        score + ply
    } else {
        score
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bound {
    Empty,
    Exact,
    Lower,
    Upper,
}

#[derive(Clone, Copy)]
struct Entry {
    key: u64,
    score: i32,
    depth: u8,
    bound: Bound,
    best_column: u8,
}

impl Entry {
    const EMPTY: Self = Self {
        key: 0,
        score: 0,
        depth: 0,
        bound: Bound::Empty,
        best_column: 7,
    };
}

pub(crate) struct Table {
    entries: Vec<Entry>,
    pub hits: u64,
    pub cutoffs: u64,
}

impl Table {
    pub fn new(capacity: usize) -> Self {
        let size = if capacity == 0 {
            0
        } else {
            capacity.min(1 << 20).next_power_of_two()
        };

        Self {
            entries: vec![Entry::EMPTY; size],
            hits: 0,
            cutoffs: 0,
        }
    }

    pub fn reset_stats(&mut self) {
        self.hits = 0;
        self.cutoffs = 0;
    }

    pub fn clear(&mut self) {
        self.entries.fill(Entry::EMPTY);
        self.reset_stats();
    }

    fn index(&self, key: u64) -> usize {
        let mut hash = key ^ (key >> 33);
        hash = hash.wrapping_mul(0xff51_afd7_ed55_8ccd);
        hash ^= hash >> 33;
        (hash as usize) & (self.entries.len() - 1)
    }

    pub fn probe(&mut self, key: u64, depth: u8, alpha: i32, beta: i32, ply: i32) -> Option<i32> {
        if self.entries.is_empty() {
            return None;
        }

        let entry = self.entries[self.index(key)];

        if entry.bound == Bound::Empty || entry.key != key || entry.depth != depth {
            return None;
        }

        self.hits += 1;

        let score = decode_score(entry.score, ply);
        let usable = match entry.bound {
            Bound::Exact => true,
            Bound::Lower => score >= beta,
            Bound::Upper => score <= alpha,
            Bound::Empty => false,
        };

        if usable {
            self.cutoffs += 1;
            Some(score)
        } else {
            None
        }
    }

    /// Reuse hints from the same depth parity to reduce horizon oscillation.
    /// A shallower entry can suggest a move, but cannot supply a score.
    pub fn move_hint(&self, key: u64, depth: u8) -> Option<usize> {
        if self.entries.is_empty() {
            return None;
        }

        let entry = self.entries[self.index(key)];
        (entry.bound != Bound::Empty
            && entry.key == key
            && entry.depth % 2 == depth % 2
            && entry.best_column < 7)
            .then_some(usize::from(entry.best_column))
    }

    pub fn store(
        &mut self,
        key: u64,
        depth: u8,
        score: i32,
        bound: Bound,
        best_column: Option<usize>,
    ) {
        if self.entries.is_empty() {
            return;
        }

        let index = self.index(key);
        let old = self.entries[index];

        // Retain the deeper entry on a collision, and prefer exact scores.
        if old.bound != Bound::Empty && old.depth > depth {
            return;
        }

        if old.key == key && old.depth == depth && old.bound == Bound::Exact {
            return;
        }

        self.entries[index] = Entry {
            key,
            score,
            depth,
            bound,
            best_column: best_column.map_or(7, |column| column as u8),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mate_scores_are_rebased_and_bounds_use_current_ply() {
        let mut table = Table::new(1);
        table.store(10, 6, encode_score(WIN - 7, 4), Bound::Exact, Some(3));
        assert_eq!(table.probe(10, 6, -WIN, WIN, 2), Some(WIN - 5));
        table.store(11, 6, encode_score(7 - WIN, 4), Bound::Lower, Some(3));
        assert_eq!(table.probe(11, 6, -WIN, 5 - WIN, 2), Some(5 - WIN));
        assert_eq!(table.probe(11, 6, -WIN, 6 - WIN, 2), None);
    }

    #[test]
    fn shallow_move_hint_does_not_supply_deeper_score() {
        let mut table = Table::new(1);
        table.store(10, 2, 25, Bound::Exact, Some(3));
        assert_eq!(table.move_hint(10, 4), Some(3));
        assert_eq!(table.move_hint(10, 3), None);
        assert_eq!(table.probe(10, 3, -100, 100, 0), None);
        assert_eq!(table.move_hint(11, 4), None);
    }

    #[test]
    fn disabled_table_has_no_move_hint() {
        let mut table = Table::new(0);
        table.store(10, 2, 25, Bound::Exact, Some(3));
        assert_eq!(table.move_hint(10, 2), None);
    }
}
