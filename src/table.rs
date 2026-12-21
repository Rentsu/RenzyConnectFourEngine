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

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bound {
    Empty,
    Exact,
    Lower,
    Upper,
    Dual,
}

/// Replacement and indexing strategy for a reusable engine session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CachePolicy {
    /// Original one-entry bucket with depth-preferred replacement.
    DirectMapped,
    /// Two entries per bucket, with depth/exactness and generation-aware replacement.
    TwoWay,
}

/// Controls whether compatible bounds for the same position and depth are fused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundPolicy {
    /// Keep the existing cache replacement behavior.
    Original,
    /// Retain tighter bounds and promote equal opposite bounds to exact scores.
    Merge,
    /// Merge bounds and narrow the search window with usable non-cutting bounds.
    Tighten,
    /// Retain both bounds in one 16-byte entry and tighten both window edges.
    Dual,
}

/// A same-depth cache probe distinguishes cutoffs from useful partial bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Probe {
    Miss,
    Cutoff(i32),
    Lower(i32, Option<usize>),
    Upper(i32),
    Both(i32, i32, Option<usize>),
}

impl Probe {
    /// Restrict a still-open window. Partial bounds are strictly inside it.
    pub fn tighten(self, alpha: &mut i32, beta: &mut i32) {
        match self {
            Self::Lower(score, _) => *alpha = score,
            Self::Upper(score) => *beta = score,
            Self::Both(lower, upper, _) => {
                *alpha = lower;
                *beta = upper;
            }
            _ => {}
        }
    }

    /// Combine the saved proof with the result of the narrowed search. The
    /// old entry may have been evicted by recursion, so use the snapshot.
    pub fn resolve(
        self,
        score: i32,
        bound: Bound,
        column: Option<usize>,
    ) -> (i32, Bound, Option<usize>) {
        match self {
            Self::Lower(lower, hint) | Self::Both(lower, _, hint)
                if bound == Bound::Upper && score == lower =>
            {
                (lower, Bound::Exact, hint)
            }
            Self::Upper(upper) | Self::Both(_, upper, _)
                if bound == Bound::Lower && score == upper =>
            {
                (upper, Bound::Exact, column)
            }
            _ => (score, bound, column),
        }
    }
}

/// A bucket address for a particular key, valid across recursive searches.
#[derive(Clone, Copy)]
pub(crate) struct Slot {
    key: u64,
    index: usize,
}

#[derive(Clone, Copy)]
struct Entry {
    key: u64,
    score: i32,
    depth: u8,
    tag: u8,
    best_column: u8,
    generation: u8,
}

impl Entry {
    const EMPTY: Self = Self {
        key: 0,
        score: 0,
        depth: 0,
        tag: Bound::Empty as u8,
        best_column: 7,
        generation: 0,
    };

    fn bound(self) -> Bound {
        match self.tag & 7 {
            0 => Bound::Empty,
            1 => Bound::Exact,
            2 => Bound::Lower,
            3 => Bound::Upper,
            4 => Bound::Dual,
            _ => unreachable!("invalid bound tag"),
        }
    }

    fn hint(self) -> Option<usize> {
        (self.best_column < 7).then_some(usize::from(self.best_column))
    }

    // Position-relative scores fit in 18 bits with a WIN offset.
    // Store 18 lower bits and 14 upper bits in score; the other four upper
    // bits fit in the unused high bits of the bound tag.
    const MASK: u32 = (1 << 18) - 1;

    fn interval(self) -> (Option<i32>, Option<i32>) {
        match self.bound() {
            Bound::Empty => (None, None),
            Bound::Exact => (Some(self.score), Some(self.score)),
            Bound::Lower => (Some(self.score), None),
            Bound::Upper => (None, Some(self.score)),
            Bound::Dual => {
                let packed = self.score as u32;
                let lower = packed & Self::MASK;
                let upper = (packed >> 18) | (u32::from(self.tag >> 3) << 14);
                (Some(lower as i32 - WIN), Some(upper as i32 - WIN))
            }
        }
    }

    fn with_interval(mut self, lower: i32, upper: i32) -> Self {
        debug_assert!((-WIN..=WIN).contains(&lower));
        debug_assert!((-WIN..=WIN).contains(&upper));
        debug_assert!(lower <= upper);
        if lower == upper {
            self.score = lower;
            self.tag = Bound::Exact as u8;
        } else {
            let lower = (lower + WIN) as u32;
            let upper = (upper + WIN) as u32;
            self.score = (lower | (upper << 18)) as i32;
            self.tag = Bound::Dual as u8 | ((upper >> 14) as u8) << 3;
        }
        self
    }
}

pub(crate) struct Table {
    entries: Vec<Entry>,
    ways: usize,
    bucket_mask: usize,
    generation: u8,
    bound_policy: BoundPolicy,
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
            bound_policy: BoundPolicy::Original,
            hits: 0,
            cutoffs: 0,
        }
    }

    pub fn set_bound_policy(&mut self, policy: BoundPolicy) {
        self.bound_policy = policy;
    }

    fn combine(&self, old: Entry, incoming: Entry) -> Entry {
        if self.bound_policy == BoundPolicy::Dual {
            merge_intervals(old, incoming)
        } else {
            merge_bounds(old, incoming)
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

    /// Compute the bucket once; recursive calls may replace entries but never
    /// resize the table, so the address remains valid when storing the result.
    pub fn slot(&self, key: u64) -> Slot {
        Slot {
            key,
            index: self.index(key),
        }
    }

    #[cfg(test)]
    pub fn probe(&mut self, key: u64, depth: u8, alpha: i32, beta: i32, ply: i32) -> Option<i32> {
        match self.probe_at(self.slot(key), depth, alpha, beta, ply) {
            Probe::Cutoff(score) => Some(score),
            _ => None,
        }
    }

    pub fn probe_at(&mut self, slot: Slot, depth: u8, alpha: i32, beta: i32, ply: i32) -> Probe {
        if self.entries.is_empty() {
            return Probe::Miss;
        }

        let Slot { key, index } = slot;
        let matches = |entry: Entry| {
            entry.bound() != Bound::Empty && entry.key == key && entry.depth == depth
        };
        let index = if matches(self.entries[index]) {
            index
        } else if self.ways == 2 && matches(self.entries[index + 1]) {
            index + 1
        } else {
            return Probe::Miss;
        };
        let entry = self.entries[index];
        if self.ways == 2 {
            self.entries[index].generation = self.generation;
        }
        self.hits += 1;

        if entry.bound() == Bound::Dual {
            return self.probe_interval(entry, alpha, beta, ply);
        }
        let score = decode_score(entry.score, ply);
        let usable = match entry.bound() {
            Bound::Exact => true,
            Bound::Lower => score >= beta,
            Bound::Upper => score <= alpha,
            Bound::Empty | Bound::Dual => false,
        };

        if usable {
            self.cutoffs += 1;
            return Probe::Cutoff(score);
        }
        if matches!(self.bound_policy, BoundPolicy::Tighten | BoundPolicy::Dual) {
            match entry.bound() {
                Bound::Lower if score > alpha => {
                    return Probe::Lower(
                        score,
                        (entry.best_column < 7).then_some(usize::from(entry.best_column)),
                    );
                }
                Bound::Upper if score < beta => return Probe::Upper(score),
                _ => {}
            }
        }
        Probe::Miss
    }

    fn probe_interval(&mut self, entry: Entry, alpha: i32, beta: i32, ply: i32) -> Probe {
        let (lower, upper) = entry.interval();
        let lower = decode_score(lower.expect("dual lower"), ply);
        let upper = decode_score(upper.expect("dual upper"), ply);
        if lower >= beta {
            self.cutoffs += 1;
            return Probe::Cutoff(lower);
        }
        if upper <= alpha {
            self.cutoffs += 1;
            return Probe::Cutoff(upper);
        }
        match (lower > alpha, upper < beta) {
            (true, true) => Probe::Both(lower, upper, entry.hint()),
            (true, false) => Probe::Lower(lower, entry.hint()),
            (false, true) => Probe::Upper(upper),
            (false, false) => Probe::Miss,
        }
    }

    /// Reuse hints from the same depth parity to reduce horizon oscillation.
    /// A shallower entry can suggest a move, but cannot supply a score.
    pub fn move_hint(&self, key: u64, depth: u8) -> Option<usize> {
        self.move_hint_at(self.slot(key), depth)
    }

    pub fn move_hint_at(&self, slot: Slot, depth: u8) -> Option<usize> {
        if self.entries.is_empty() {
            return None;
        }

        let Slot { key, index } = slot;
        let usable = |entry: &Entry| {
            entry.bound() != Bound::Empty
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
                    entry.bound() == Bound::Exact,
                    entry.depth,
                )
            })
            .map(|entry| usize::from(entry.best_column))
    }

    #[cfg(test)]
    pub fn store(
        &mut self,
        key: u64,
        depth: u8,
        score: i32,
        bound: Bound,
        best_column: Option<usize>,
    ) {
        self.store_at(self.slot(key), depth, score, bound, best_column);
    }

    pub fn store_at(
        &mut self,
        slot: Slot,
        depth: u8,
        score: i32,
        bound: Bound,
        best_column: Option<usize>,
    ) {
        if self.entries.is_empty() {
            return;
        }

        let Slot { key, index } = slot;
        let incoming = Entry {
            key,
            score,
            depth,
            tag: bound as u8,
            best_column: best_column.map_or(7, |column| column as u8),
            generation: self.generation,
        };
        if self.ways == 1 {
            let old = self.entries[index];
            // Preserve the original policy exactly for comparisons.
            if old.bound() != Bound::Empty && old.depth > depth {
                return;
            }
            if old.key == key && old.depth == depth && old.bound() == Bound::Exact {
                return;
            }
            self.entries[index] = if self.bound_policy != BoundPolicy::Original
                && old.bound() != Bound::Empty
                && old.key == key
                && old.depth == depth
            {
                self.combine(old, incoming)
            } else {
                incoming
            };
            return;
        }

        let bound_policy = self.bound_policy;
        let bucket = &mut self.entries[index..index + self.ways];
        if let Some(old) = bucket
            .iter_mut()
            .find(|entry| entry.bound() != Bound::Empty && entry.key == key && entry.depth == depth)
        {
            if self.bound_policy != BoundPolicy::Original {
                *old = if bound_policy == BoundPolicy::Dual {
                    merge_intervals(*old, incoming)
                } else {
                    merge_bounds(*old, incoming)
                };
                return;
            }
            // Exact entries and tighter same-direction bounds are preferable.
            // Scores are already normalized to the position, not the root.
            let keep = old.bound() == Bound::Exact
                || (old.bound() == Bound::Lower && bound == Bound::Lower && old.score >= score)
                || (old.bound() == Bound::Upper && bound == Bound::Upper && old.score <= score);
            if keep {
                old.generation = self.generation;
            } else {
                *old = incoming;
            }
            return;
        }

        if let Some(empty) = bucket
            .iter_mut()
            .find(|entry| entry.bound() == Bound::Empty)
        {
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

/// Keep the intersection of two same-position, same-depth proofs.
fn merge_intervals(old: Entry, incoming: Entry) -> Entry {
    if old.bound() == Bound::Exact {
        return Entry {
            generation: incoming.generation,
            ..old
        };
    }
    if incoming.bound() == Bound::Exact {
        return incoming;
    }

    let (old_lower, old_upper) = old.interval();
    let (new_lower, new_upper) = incoming.interval();
    // The strongest lower bound supplies the witnessed move.
    let lower = old_lower.max(new_lower);
    let upper = match (old_upper, new_upper) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    let lower_entry = if new_lower > old_lower { incoming } else { old };
    match (lower, upper) {
        (Some(lo), Some(hi)) if lo <= hi => Entry {
            generation: incoming.generation,
            ..lower_entry
        }
        .with_interval(lo, hi),
        // Do not fuse contradictory results; retain only the incoming proof.
        (Some(_), Some(_)) => incoming,
        (Some(_), None) => Entry {
            generation: incoming.generation,
            ..lower_entry
        },
        (None, Some(hi)) if old_upper == Some(hi) => Entry {
            generation: incoming.generation,
            ..old
        },
        _ => incoming,
    }
}

/// Called only for equal keys and depths. Compare position-normalized scores.
fn merge_bounds(old: Entry, incoming: Entry) -> Entry {
    if old.bound() == Bound::Exact
        || (old.bound() == Bound::Lower
            && incoming.bound() == Bound::Lower
            && old.score >= incoming.score)
        || (old.bound() == Bound::Upper
            && incoming.bound() == Bound::Upper
            && old.score <= incoming.score)
    {
        return Entry {
            generation: incoming.generation,
            ..old
        };
    }

    if old.score == incoming.score
        && matches!(
            (old.bound(), incoming.bound()),
            (Bound::Lower, Bound::Upper) | (Bound::Upper, Bound::Lower)
        )
    {
        // Only the lower-bound move witnesses the achieved score.
        let lower = if old.bound() == Bound::Lower {
            old
        } else {
            incoming
        };
        return Entry {
            tag: Bound::Exact as u8,
            generation: incoming.generation,
            ..lower
        };
    }

    incoming
}

fn priority(entry: Entry, generation: u8) -> i32 {
    let age = generation.wrapping_sub(entry.generation);
    4 * i32::from(entry.depth) + 2 * i32::from(entry.bound() == Bound::Exact) - 6 * i32::from(age)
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
    fn slot_survives_recursive_collision_without_reusing_stale_entry() {
        let mut table = Table::new(1);
        let slot = table.slot(10);
        table.store_at(slot, 4, 20, Bound::Lower, Some(3));
        table.store(11, 4, 25, Bound::Exact, Some(2));
        assert_eq!(table.probe_at(slot, 4, -100, 100, 0), Probe::Miss);
        assert_eq!(table.move_hint_at(slot, 4), None);
        table.store_at(slot, 4, 30, Bound::Exact, Some(4));
        assert_eq!(table.probe(10, 4, -100, 100, 0), Some(30));
    }

    #[test]
    fn merged_bounds_promote_equal_opposites_and_keep_lower_move() {
        for policy in [CachePolicy::DirectMapped, CachePolicy::TwoWay] {
            for reverse in [false, true] {
                let mut table = Table::with_policy(2, policy);
                table.set_bound_policy(BoundPolicy::Merge);
                let lower = encode_score(WIN - 7, 4);
                let upper = encode_score(WIN - 5, 2);
                assert_eq!(lower, upper);
                let bounds = [(lower, Bound::Lower, 3), (upper, Bound::Upper, 5)];
                for (score, bound, column) in if reverse {
                    [bounds[1], bounds[0]]
                } else {
                    bounds
                } {
                    table.store(10, 6, score, bound, Some(column));
                }
                assert_eq!(table.probe(10, 6, -WIN, WIN, 1), Some(WIN - 4));
                assert_eq!(table.move_hint(10, 6), Some(3));
                assert_eq!(table.probe(10, 4, -WIN, WIN, 1), None);
                assert_eq!(table.probe(11, 6, -WIN, WIN, 1), None);
            }
        }
    }

    #[test]
    fn merged_bounds_keep_tighter_scores_without_inventing_exact_results() {
        for policy in [CachePolicy::DirectMapped, CachePolicy::TwoWay] {
            let mut table = Table::with_policy(2, policy);
            table.set_bound_policy(BoundPolicy::Merge);
            table.store(10, 4, 20, Bound::Lower, Some(3));
            table.store(10, 4, 10, Bound::Lower, Some(2));
            assert_eq!(table.probe(10, 4, -100, 20, 0), Some(20));
            table.store(10, 4, 30, Bound::Upper, Some(4));
            assert_eq!(table.probe(10, 4, -100, 100, 0), None);
            table.store(10, 4, 40, Bound::Upper, Some(5));
            assert_eq!(table.probe(10, 4, 30, 100, 0), Some(30));
            table.store(10, 4, 40, Bound::Lower, Some(3));
            assert_eq!(table.probe(10, 4, -100, 100, 0), None);
            assert_eq!(std::mem::size_of::<Entry>(), 16);
        }
    }

    #[test]
    fn tightening_only_uses_strictly_internal_same_depth_bounds() {
        for policy in [CachePolicy::DirectMapped, CachePolicy::TwoWay] {
            let mut table = Table::with_policy(2, policy);
            table.set_bound_policy(BoundPolicy::Tighten);
            let slot = table.slot(10);
            table.store_at(slot, 4, 20, Bound::Lower, Some(3));
            assert_eq!(table.probe_at(slot, 4, 20, 40, 0), Probe::Miss);
            assert_eq!(table.probe_at(slot, 4, 0, 20, 0), Probe::Cutoff(20));
            let probe = table.probe_at(slot, 4, 0, 40, 0);
            assert_eq!(probe, Probe::Lower(20, Some(3)));
            let (mut alpha, mut beta) = (0, 40);
            probe.tighten(&mut alpha, &mut beta);
            assert_eq!((alpha, beta), (20, 40));
            assert_eq!(table.probe_at(slot, 2, 0, 40, 0), Probe::Miss);
            assert_eq!(table.probe(11, 4, 0, 40, 0), None);
            assert_eq!(table.cutoffs, 1);

            table.store_at(slot, 4, 30, Bound::Upper, Some(4));
            let probe = table.probe_at(slot, 4, 0, 40, 0);
            assert_eq!(probe, Probe::Upper(30));
            probe.tighten(&mut alpha, &mut beta);
            assert_eq!((alpha, beta), (20, 30));
        }
    }

    #[test]
    fn saved_proof_restores_exact_score_only_when_bounds_meet() {
        let lower = Probe::Lower(20, Some(3));
        assert_eq!(
            lower.resolve(20, Bound::Upper, Some(5)),
            (20, Bound::Exact, Some(3))
        );
        assert_eq!(
            lower.resolve(25, Bound::Exact, Some(5)),
            (25, Bound::Exact, Some(5))
        );
        let upper = Probe::Upper(30);
        assert_eq!(
            upper.resolve(30, Bound::Lower, Some(5)),
            (30, Bound::Exact, Some(5))
        );
        assert_eq!(
            upper.resolve(25, Bound::Upper, Some(5)),
            (25, Bound::Upper, Some(5))
        );
        assert_eq!(
            Probe::Lower(20, None).resolve(20, Bound::Upper, Some(5)),
            (20, Bound::Exact, None)
        );
    }

    #[test]
    fn packed_intervals_round_trip_full_score_range() {
        for lower in [-WIN, -99_999, -17, 0, 16_383, 99_999, WIN] {
            for upper in [lower, WIN] {
                let entry = Entry::EMPTY.with_interval(lower, upper);
                assert_eq!(entry.interval(), (Some(lower), Some(upper)));
                assert_eq!(
                    entry.bound(),
                    if lower == upper {
                        Bound::Exact
                    } else {
                        Bound::Dual
                    }
                );
            }
        }
        assert_eq!(std::mem::size_of::<Entry>(), 16);
    }

    #[test]
    fn dual_bounds_narrow_both_edges_and_keep_strongest_witness() {
        for policy in [CachePolicy::DirectMapped, CachePolicy::TwoWay] {
            let mut table = Table::with_policy(2, policy);
            table.set_bound_policy(BoundPolicy::Dual);
            let slot = table.slot(10);
            table.store_at(slot, 4, -10, Bound::Lower, Some(3));
            table.store_at(slot, 4, 40, Bound::Upper, Some(4));
            table.store_at(slot, 4, 10, Bound::Lower, Some(2));
            table.store_at(slot, 4, 30, Bound::Upper, Some(5));
            table.store_at(slot, 4, 0, Bound::Lower, Some(6));
            table.store_at(slot, 4, 50, Bound::Upper, None);
            assert_eq!(
                table.probe_at(slot, 4, 0, 40, 0),
                Probe::Both(10, 30, Some(2))
            );
            assert_eq!(table.probe_at(slot, 4, 0, 10, 0), Probe::Cutoff(10));
            assert_eq!(table.probe_at(slot, 4, 30, 50, 0), Probe::Cutoff(30));
            assert_eq!(table.probe_at(slot, 4, 11, 29, 0), Probe::Miss);
            assert_eq!(table.probe_at(slot, 2, 0, 40, 0), Probe::Miss);
            assert_eq!(table.probe(11, 4, 0, 40, 0), None);
            assert_eq!(table.move_hint(10, 4), Some(2));
            table.store_at(slot, 4, 30, Bound::Lower, Some(1));
            assert_eq!(table.probe(10, 4, -WIN, WIN, 0), Some(30));
            assert_eq!(table.move_hint(10, 4), Some(1));
            assert_eq!(table.entries.len(), 2);
        }
    }

    #[test]
    fn dual_bounds_rebase_mates_and_reject_contradictions() {
        let mut table = Table::new(1);
        table.set_bound_policy(BoundPolicy::Dual);
        let slot = table.slot(10);
        table.store_at(slot, 6, encode_score(WIN - 9, 4), Bound::Lower, Some(3));
        table.store_at(slot, 6, encode_score(WIN - 6, 2), Bound::Upper, Some(4));
        assert_eq!(
            table.probe_at(slot, 6, -WIN, WIN, 1),
            Probe::Both(WIN - 6, WIN - 5, Some(3))
        );
        table.store_at(slot, 6, WIN - 3, Bound::Lower, Some(2));
        assert_eq!(
            table.probe_at(slot, 6, -WIN, WIN, 0),
            Probe::Lower(WIN - 3, Some(2))
        );
    }

    #[test]
    fn dual_probe_restores_exact_score_at_either_edge() {
        let probe = Probe::Both(10, 30, Some(2));
        let (mut alpha, mut beta) = (-100, 100);
        probe.tighten(&mut alpha, &mut beta);
        assert_eq!((alpha, beta), (10, 30));
        assert_eq!(
            probe.resolve(10, Bound::Upper, Some(1)),
            (10, Bound::Exact, Some(2))
        );
        assert_eq!(
            probe.resolve(30, Bound::Lower, Some(5)),
            (30, Bound::Exact, Some(5))
        );
    }

    #[test]
    fn disabled_table_has_no_move_hint() {
        let mut table = Table::new(0);
        table.store(10, 2, 25, Bound::Exact, Some(3));
        assert_eq!(table.move_hint(10, 2), None);
    }
}
