//! Bounded, direct-mapped transposition table scoped to a single search.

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

    fn index(&self, key: u64) -> usize {
        let mut hash = key ^ (key >> 33);
        hash = hash.wrapping_mul(0xff51_afd7_ed55_8ccd);
        hash ^= hash >> 33;
        (hash as usize) & (self.entries.len() - 1)
    }

    pub fn probe(&mut self, key: u64, depth: u8, alpha: i32, beta: i32) -> Option<i32> {
        if self.entries.is_empty() {
            return None;
        }

        let entry = self.entries[self.index(key)];

        if entry.bound == Bound::Empty || entry.key != key || entry.depth != depth {
            return None;
        }

        self.hits += 1;

        let usable = match entry.bound {
            Bound::Exact => true,
            Bound::Lower => entry.score >= beta,
            Bound::Upper => entry.score <= alpha,
            Bound::Empty => false,
        };

        if usable {
            self.cutoffs += 1;
            Some(entry.score)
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
    fn shallow_move_hint_does_not_supply_deeper_score() {
        let mut table = Table::new(1);
        table.store(10, 2, 25, Bound::Exact, Some(3));
        assert_eq!(table.move_hint(10, 4), Some(3));
        assert_eq!(table.move_hint(10, 3), None);
        assert_eq!(table.probe(10, 3, -100, 100), None);
        assert_eq!(table.move_hint(11, 4), None);
    }

    #[test]
    fn disabled_table_has_no_move_hint() {
        let mut table = Table::new(0);
        table.store(10, 2, 25, Bound::Exact, Some(3));
        assert_eq!(table.move_hint(10, 2), None);
    }
}
