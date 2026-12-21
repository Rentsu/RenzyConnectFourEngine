//! Compact board representation and game rules.

pub const WIDTH: usize = 7;
pub const HEIGHT: usize = 6;
const STRIDE: usize = HEIGHT + 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Player {
    Red,
    Yellow,
}

impl Player {
    pub const fn opponent(self) -> Self {
        match self {
            Self::Red => Self::Yellow,
            Self::Yellow => Self::Red,
        }
    }

    const fn index(self) -> usize {
        match self {
            Self::Red => 0,
            Self::Yellow => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ongoing,
    Draw,
    Win(Player),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveError {
    InvalidColumn,
    FullColumn,
    GameOver,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Board {
    pieces: [u64; 2],
    count: u8,
    turn: Player,
    outcome: Outcome,
}

impl Default for Board {
    fn default() -> Self {
        Self::new()
    }
}

impl Board {
    pub const fn new() -> Self {
        Self {
            pieces: [0; 2],
            count: 0,
            turn: Player::Red,
            outcome: Outcome::Ongoing,
        }
    }

    pub const fn turn(&self) -> Player {
        self.turn
    }

    pub const fn outcome(&self) -> Outcome {
        self.outcome
    }

    pub const fn move_count(&self) -> u8 {
        self.count
    }

    pub fn cell(&self, column: usize, row: usize) -> Option<Player> {
        if column >= WIDTH || row >= HEIGHT {
            return None;
        }

        let bit = 1u64 << (column * STRIDE + row);

        if self.pieces[0] & bit != 0 {
            Some(Player::Red)
        } else if self.pieces[1] & bit != 0 {
            Some(Player::Yellow)
        } else {
            None
        }
    }

    pub fn can_play(&self, column: usize) -> bool {
        self.outcome == Outcome::Ongoing
            && column < WIDTH
            && self.occupied() & (1u64 << (column * STRIDE + HEIGHT - 1)) == 0
    }

    pub fn legal_moves(&self) -> Vec<usize> {
        (0..WIDTH).filter(|&column| self.can_play(column)).collect()
    }

    pub fn play(&mut self, column: usize) -> Result<(), MoveError> {
        if column >= WIDTH {
            return Err(MoveError::InvalidColumn);
        }

        if self.outcome != Outcome::Ongoing {
            return Err(MoveError::GameOver);
        }

        if !self.can_play(column) {
            return Err(MoveError::FullColumn);
        }

        let bottom = 1u64 << (column * STRIDE);
        let column_mask = ((1u64 << HEIGHT) - 1) << (column * STRIDE);
        let bit = (self.occupied() + bottom) & column_mask;
        let player = self.turn;
        self.pieces[player.index()] |= bit;
        self.count += 1;

        self.outcome = if has_four(self.pieces[player.index()]) {
            Outcome::Win(player)
        } else if usize::from(self.count) == WIDTH * HEIGHT {
            Outcome::Draw
        } else {
            Outcome::Ongoing
        };

        self.turn = player.opponent();
        Ok(())
    }

    /// Exact gravity-board encoding relative to the side to move.
    /// Per-column sums occupy disjoint ranges for each possible height.
    pub const fn position_key(&self) -> u64 {
        self.occupied() + self.bits(self.turn)
    }

    /// Reflect the board horizontally while preserving turn and outcome.
    pub const fn mirrored(&self) -> Self {
        Self {
            pieces: [
                mirror_columns(self.pieces[0]),
                mirror_columns(self.pieces[1]),
            ],
            count: self.count,
            turn: self.turn,
            outcome: self.outcome,
        }
    }

    /// True only when both players' pieces are horizontally symmetric.
    pub fn is_symmetric(&self) -> bool {
        let key = self.position_key();
        key == mirror_columns(key)
    }

    /// Return the smaller of the direct and reflected keys, and whether the
    /// key uses the reflected orientation. Cached columns must be reflected
    /// back when the second value is true.
    pub const fn canonical_position_key(&self) -> (u64, bool) {
        let direct = self.position_key();
        let reflected = mirror_columns(direct);

        if reflected < direct {
            (reflected, true)
        } else {
            (direct, false)
        }
    }

    pub(crate) const fn bits(&self, player: Player) -> u64 {
        self.pieces[player.index()]
    }

    const fn occupied(&self) -> u64 {
        self.pieces[0] | self.pieces[1]
    }
}

/// Reverse the seven column lanes, including their sentinel bits. Position
/// keys can use all seven bits per lane, even though a piece occupies six.
const fn mirror_columns(bits: u64) -> u64 {
    let mask = (1u64 << STRIDE) - 1;
    let mut reflected = 0;
    let mut column = 0;

    while column < WIDTH {
        let lane = (bits >> (column * STRIDE)) & mask;
        reflected |= lane << ((WIDTH - 1 - column) * STRIDE);
        column += 1;
    }

    reflected
}

fn has_four(bits: u64) -> bool {
    [1, STRIDE, STRIDE - 1, STRIDE + 1]
        .into_iter()
        .any(|shift| {
            let pairs = bits & (bits >> shift);
            pairs & (pairs >> (2 * shift)) != 0
        })
}

/// Count leaves at the given depth, ending a branch early on a terminal board.
pub fn perft(board: &Board, depth: u8) -> u64 {
    if depth == 0 || board.outcome() != Outcome::Ongoing {
        return 1;
    }

    board
        .legal_moves()
        .into_iter()
        .map(|column| {
            let mut child = *board;
            child.play(column).expect("legal move");
            perft(&child, depth - 1)
        })
        .sum()
}
