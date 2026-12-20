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
}

impl Entry {
    const EMPTY: Self = Self {
        key: 0,
        score: 0,
        depth: 0,
        bound: Bound::Empty,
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

    pub fn store(&mut self, key: u64, depth: u8, score: i32, bound: Bound) {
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
        };
    }
}
