//! Bounded transposition table with direct and set-associative policies.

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

/// Replacement and indexing strategy for a reusable engine session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CachePolicy {
    /// Original one-entry bucket with depth-preferred replacement.
    DirectMapped,
    /// Two entries per bucket, with depth/exactness and generation-aware replacement.
    TwoWay,
}

#[derive(Clone, Copy)]
struct Entry {
    key: u64,
    score: i32,
    depth: u8,
    bound: Bound,
    best_column: u8,
    generation: u8,
}

impl Entry {
    const EMPTY: Self = Self {
        key: 0,
        score: 0,
        depth: 0,
        bound: Bound::Empty,
        best_column: 7,
        generation: 0,
    };
}

pub(crate) struct Table {
    entries: Vec<Entry>,
    ways: usize,
    bucket_mask: usize,
    generation: u8,
    pub hits: u64,
    pub cutoffs: u64,
}

impl Table {
    #[cfg(test)]
    pub fn new(capacity: usize) -> Self {
        Self::with_policy(capacity, CachePolicy::DirectMapped)
    }

    pub fn with_policy(capacity: usize, policy: CachePolicy) -> Self {
        let size = if capacity == 0 {
            0
        } else {
            capacity.min(1 << 20).next_power_of_two()
        };

        let ways = if size >= 2 && policy == CachePolicy::TwoWay {
            2
        } else {
            1
        };
        Self {
            entries: vec![Entry::EMPTY; size],
            ways,
            bucket_mask: (size / ways).saturating_sub(1),
            generation: 0,
            hits: 0,
            cutoffs: 0,
        }
    }

    pub fn reset_stats(&mut self) {
        self.hits = 0;
        self.cutoffs = 0;
    }

    /// Advance one generation per root search, not per iterative depth.
    pub fn begin_search(&mut self) {
        self.reset_stats();
        if self.ways == 2 {
            self.generation = self.generation.wrapping_add(1);
            // Avoid incorrectly treating a 256-search-old entry as fresh.
            if self.generation == 0 {
                self.entries.fill(Entry::EMPTY);
            }
        }
    }

    pub fn clear(&mut self) {
        self.entries.fill(Entry::EMPTY);
        self.generation = 0;
        self.reset_stats();
    }

    fn index(&self, key: u64) -> usize {
        let mut hash = key ^ (key >> 33);
        hash = hash.wrapping_mul(0xff51_afd7_ed55_8ccd);
        hash ^= hash >> 33;
        ((hash as usize) & self.bucket_mask) * self.ways
    }

    pub fn probe(&mut self, key: u64, depth: u8, alpha: i32, beta: i32, ply: i32) -> Option<i32> {
        if self.entries.is_empty() {
            return None;
        }

        let index = self.index(key);
        let matches = |entry: Entry| {
            entry.bound != Bound::Empty && entry.key == key && entry.depth == depth
        };
        let index = if matches(self.entries[index]) {
            index
        } else if self.ways == 2 && matches(self.entries[index + 1]) {
            index + 1
        } else {
            return None;
        };
        let entry = self.entries[index];
        if self.ways == 2 {
            self.entries[index].generation = self.generation;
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

        let index = self.index(key);
        let usable = |entry: &Entry| {
            entry.bound != Bound::Empty
                && entry.key == key
                && entry.depth % 2 == depth % 2
                && entry.best_column < 7
        };
        if self.ways == 1 {
            let entry = &self.entries[index];
            return usable(entry).then_some(usize::from(entry.best_column));
        }
        self.entries[index..index + self.ways]
            .iter()
            .filter(|entry| usable(entry))
            .max_by_key(|entry| {
                (
                    u8::MAX - entry.depth.abs_diff(depth),
                    entry.bound == Bound::Exact,
                    entry.depth,
                )
            })
            .map(|entry| usize::from(entry.best_column))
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
        let incoming = Entry {
            key,
            score,
            depth,
            bound,
            best_column: best_column.map_or(7, |column| column as u8),
            generation: self.generation,
        };
        if self.ways == 1 {
            let old = self.entries[index];
            // Preserve the original policy exactly for comparisons.
            if old.bound != Bound::Empty && old.depth > depth {
                return;
            }
            if old.key == key && old.depth == depth && old.bound == Bound::Exact {
                return;
            }
            self.entries[index] = incoming;
            return;
        }

        let bucket = &mut self.entries[index..index + self.ways];
        if let Some(old) = bucket
            .iter_mut()
            .find(|entry| entry.bound != Bound::Empty && entry.key == key && entry.depth == depth)
        {
            // Exact entries and tighter same-direction bounds are preferable.
            // Scores are already normalized to the position, not the root.
            let keep = old.bound == Bound::Exact
                || (old.bound == Bound::Lower && bound == Bound::Lower && old.score >= score)
                || (old.bound == Bound::Upper && bound == Bound::Upper && old.score <= score);
            if keep {
                old.generation = self.generation;
            } else {
                *old = incoming;
            }
            return;
        }

        if let Some(empty) = bucket.iter_mut().find(|entry| entry.bound == Bound::Empty) {
            *empty = incoming;
            return;
        }

        // Retain deep, recent exact results; old deep entries eventually
        // yield to new positions instead of monopolizing a persistent cache.
        let generation = self.generation;
        let victim = bucket
            .iter_mut()
            .min_by_key(|entry| priority(**entry, generation))
            .expect("nonempty bucket");
        if priority(incoming, generation) >= priority(*victim, generation) {
            *victim = incoming;
        }
    }
}

fn priority(entry: Entry, generation: u8) -> i32 {
    let age = generation.wrapping_sub(entry.generation);
    4 * i32::from(entry.depth) + 2 * i32::from(entry.bound == Bound::Exact) - 6 * i32::from(age)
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
    fn two_way_retains_two_colliding_keys_and_depths() {
        let mut table = Table::with_policy(2, CachePolicy::TwoWay);
        table.store(10, 2, 25, Bound::Exact, Some(3));
        table.store(11, 4, 40, Bound::Exact, Some(4));
        assert_eq!(table.probe(10, 2, -100, 100, 0), Some(25));
        assert_eq!(table.probe(11, 4, -100, 100, 0), Some(40));
        assert_eq!(table.probe(12, 2, -100, 100, 0), None);
        table.clear();
        table.store(10, 2, 25, Bound::Exact, Some(3));
        table.store(10, 4, 40, Bound::Exact, Some(4));
        assert_eq!(table.probe(10, 2, -100, 100, 0), Some(25));
        assert_eq!(table.probe(10, 4, -100, 100, 0), Some(40));
        assert_eq!(table.move_hint(10, 4), Some(4));
        assert_eq!(table.move_hint(10, 3), None);
    }

    #[test]
    fn two_way_preserves_exact_and_tighter_bounds() {
        let mut table = Table::with_policy(2, CachePolicy::TwoWay);
        table.store(10, 4, 20, Bound::Lower, Some(3));
        table.store(10, 4, 10, Bound::Lower, Some(2));
        assert_eq!(table.probe(10, 4, -100, 20, 0), Some(20));
        assert_eq!(table.probe(10, 4, -100, 21, 0), None);
        table.store(10, 4, 25, Bound::Exact, Some(4));
        table.store(10, 4, 20, Bound::Lower, Some(3));
        assert_eq!(table.probe(10, 4, -100, 100, 0), Some(25));
        assert_eq!(table.move_hint(10, 4), Some(4));
    }

    #[test]
    fn two_way_replaces_stale_entries_without_growing_memory() {
        let mut table = Table::with_policy(2, CachePolicy::TwoWay);
        assert_eq!(std::mem::size_of::<Entry>(), 16);
        assert_eq!(table.entries.len(), 2);
        table.store(10, 10, 20, Bound::Exact, Some(3));
        table.store(11, 10, 30, Bound::Exact, Some(4));
        table.store(12, 1, 40, Bound::Exact, Some(2));
        assert_eq!(table.probe(12, 1, -100, 100, 0), None);
        for _ in 0..8 {
            table.begin_search();
        }
        table.store(12, 1, 40, Bound::Exact, Some(2));
        assert_eq!(table.probe(12, 1, -100, 100, 0), Some(40));
        for _ in 0..248 {
            table.begin_search();
        }
        assert_eq!(table.probe(12, 1, -100, 100, 0), None);
    }

    #[test]
    fn disabled_table_has_no_move_hint() {
        let mut table = Table::new(0);
        table.store(10, 2, 25, Bound::Exact, Some(3));
        assert_eq!(table.move_hint(10, 2), None);
    }
}
