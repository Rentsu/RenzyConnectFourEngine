//! Deterministic, paired self-play and independent small-endgame oracle.
//! Wall-clock limits are intentionally disabled for reproducibility.

use renzy_connect_four::{Board, Difficulty, Engine, EngineLimits, Evaluation, Outcome, Player};
use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;

const SEED: u64 = 0x4c21_8f63_ba35_790d;
const ENDGAMES: usize = 24;

#[derive(Clone, Copy)]
struct Profile {
    name: &'static str,
    cache: usize,
    limits: EngineLimits,
    evaluation: Evaluation,
}

fn profiles(compare: bool) -> Vec<Profile> {
    let mut result: Vec<_> = Difficulty::ALL
        .into_iter()
        .map(|level| Profile {
            name: level.name(),
            cache: level.limits().cache_entries,
            limits: level.engine_limits(),
            evaluation: Evaluation::Classic,
        })
        .collect();
    // These mirror the app's Build 012 depth/node/endgame settings.
    // Its real-time limits are deliberately omitted in this tournament.
    for (name, max_depth, node_budget, endgame_empty_cells) in [
        ("ArcadeEasy", 2, 128, 0),
        ("ArcadeNormal", 8, 60_000, 0),
        ("ArcadeHard", 10, 1_500_000, 14),
    ] {
        result.push(Profile {
            name,
            cache: 65_536,
            evaluation: Evaluation::Classic,
            limits: EngineLimits {
                max_depth,
                node_budget,
                time_limit: None,
                endgame_empty_cells,
            },
        });
    }
    if compare {
        let mut paired = Vec::new();
        for (profile, (classic, threat)) in result[5..].iter().zip([
            ("ClassicEasy", "ThreatEasy"),
            ("ClassicNormal", "ThreatNormal"),
            ("ClassicHard", "ThreatHard"),
        ]) {
            paired.push(Profile {
                name: classic,
                ..*profile
            });
            paired.push(Profile {
                name: threat,
                evaluation: Evaluation::ThreatAware,
                ..*profile
            });
        }
        paired
    } else {
        result
    }
}

fn random_index(seed: &mut u64, count: usize) -> usize {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed % count as u64) as usize
}

// Generate a legal ongoing board with exactly the requested ply count.
fn sample(seed: &mut u64, plies: u8) -> Option<(Board, String)> {
    let mut board = Board::new();
    let mut history = String::new();
    for _ in 0..plies {
        let options: Vec<_> = board
            .legal_moves()
            .into_iter()
            .filter(|&column| {
                let mut next = board;
                next.play(column).unwrap();
                next.outcome() == Outcome::Ongoing
            })
            .collect();
        if options.is_empty() {
            return None;
        }
        let column = options[random_index(seed, options.len())];
        board.play(column).unwrap();
        history.push(char::from(b'1' + column as u8));
    }
    Some((board, history))
}

fn openings(count: usize, mut seed: u64) -> Vec<(Board, String)> {
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for attempt in 0..count * 100 {
        let plies = 4 + (attempt % 5) as u8;
        if let Some((board, history)) = sample(&mut seed, plies) {
            if seen.insert(board.canonical_position_key().0) {
                result.push((board, history));
            }
        }
        if result.len() == count {
            break;
        }
    }
    assert_eq!(result.len(), count, "insufficient unique openings");
    result
}

// Exhaustive W/D/L minimax, independent of engine evaluation and pruning.
// A separate exact memo avoids recomputing identical small endgames.
fn oracle(board: Board, memo: &mut HashMap<u64, i8>) -> i8 {
    match board.outcome() {
        Outcome::Draw => return 0,
        Outcome::Win(winner) => return if winner == board.turn() { 1 } else { -1 },
        Outcome::Ongoing => {}
    }
    let key = board.position_key();
    if let Some(&value) = memo.get(&key) {
        return value;
    }
    let mut best = -1;
    for column in board.legal_moves() {
        let mut next = board;
        next.play(column).unwrap();
        best = best.max(-oracle(next, memo));
        if best == 1 {
            break;
        }
    }
    memo.insert(key, best);
    best
}

fn oracle_moves(board: Board) -> Vec<(usize, i8)> {
    let mut memo = HashMap::new();
    board
        .legal_moves()
        .into_iter()
        .map(|column| {
            let mut next = board;
            next.play(column).unwrap();
            (column, -oracle(next, &mut memo))
        })
        .collect()
}

// Exclude immediate wins and obvious forced blocks. Require at least two
// moves that do not concede an immediate reply win, with different exact W/D/L.
fn wins_next(board: Board) -> bool {
    board.legal_moves().into_iter().any(|column| {
        let mut child = board;
        child.play(column).unwrap();
        matches!(child.outcome(), Outcome::Win(_))
    })
}

fn safe_moves(board: Board) -> Vec<usize> {
    board
        .legal_moves()
        .into_iter()
        .filter(|&column| {
            let mut child = board;
            child.play(column).unwrap();
            !wins_next(child)
        })
        .collect()
}

type EndgameCase = (Board, String, Vec<(usize, i8)>);

fn endgames() -> Vec<EndgameCase> {
    let mut seed = SEED ^ 0xfeed_cafe;
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for attempt in 0..10_000 {
        let plies = 28 + (attempt % 5) as u8;
        if let Some((board, history)) = sample(&mut seed, plies) {
            if !seen.insert(board.canonical_position_key().0) {
                continue;
            }
            if wins_next(board) {
                continue;
            }
            let safe = safe_moves(board);
            if safe.len() < 2 {
                continue;
            }
            let moves = oracle_moves(board);
            let safe_values: Vec<_> = moves
                .iter()
                .filter(|entry| safe.contains(&entry.0))
                .map(|entry| entry.1)
                .collect();
            if safe_values.iter().min() != safe_values.iter().max() {
                result.push((board, history, moves));
            }
        }
        if result.len() == ENDGAMES {
            break;
        }
    }
    assert_eq!(
        result.len(),
        ENDGAMES,
        "insufficient discriminating endgames"
    );
    result
}

#[derive(Default)]
struct Work {
    turns: u64,
    nodes: u64,
    depth: u64,
    interrupted: u64,
}

impl Work {
    fn record(&mut self, report: renzy_connect_four::EngineReport) {
        self.turns += 1;
        self.nodes += report.total_nodes;
        self.depth += u64::from(report.completed_depth);
        if report.stop_reason != renzy_connect_four::StopReason::Completed {
            self.interrupted += 1;
        }
    }
}

fn play(
    mut board: Board,
    red: Profile,
    yellow: Profile,
    red_work: &mut Work,
    yellow_work: &mut Work,
) -> Outcome {
    let mut red_engine = Engine::with_evaluation(red.cache, red.evaluation);
    let mut yellow_engine = Engine::with_evaluation(yellow.cache, yellow.evaluation);
    while board.outcome() == Outcome::Ongoing {
        let (engine, profile, work) = if board.turn() == Player::Red {
            (&mut red_engine, red, &mut *red_work)
        } else {
            (&mut yellow_engine, yellow, &mut *yellow_work)
        };
        let report = engine.search(&board, profile.limits).unwrap();
        assert!(report.total_nodes <= profile.limits.node_budget);
        work.record(report);
        board.play(report.result.column).expect("legal engine move");
    }
    board.outcome()
}

fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1);
    let output = PathBuf::from(args.next().unwrap_or_else(|| "target/strength".into()));
    let count: usize = args
        .next()
        .unwrap_or_else(|| "12".into())
        .parse()
        .expect("opening count must be a positive integer");
    let compare = match args.next().as_deref() {
        None => false,
        Some("evaluation") => true,
        Some(_) => panic!("optional mode must be evaluation"),
    };
    assert!((1..=100).contains(&count) && args.next().is_none());
    fs::create_dir_all(&output)?;

    let profiles = profiles(compare);
    let seed = if compare { SEED ^ 0x14ab_98cd } else { SEED };
    let openings = openings(count, seed);
    let mut games = BufWriter::new(File::create(output.join("games.csv"))?);
    let mut matches = BufWriter::new(File::create(output.join("matches.csv"))?);
    writeln!(games, "lower,higher,opening,higher_side,result")?;
    writeln!(
        matches,
        "lower,higher,wins,draws,losses,score_pct,lower_nodes,higher_nodes,lower_turns,higher_turns,lower_depth_sum,higher_depth_sum,lower_interrupted,higher_interrupted"
    )?;

    let pairs: &[(usize, usize)] = if compare {
        &[(0, 1), (2, 3), (4, 5)]
    } else {
        &[(0, 1), (1, 2), (2, 3), (3, 4), (5, 6), (6, 7)]
    };
    for &(lower, higher) in pairs {
        let a = profiles[lower];
        let b = profiles[higher];
        let mut a_work = Work::default();
        let mut b_work = Work::default();
        let (mut wins, mut draws, mut losses) = (0, 0, 0);
        for (board, history) in &openings {
            for higher_side in [Player::Red, Player::Yellow] {
                let outcome = if higher_side == Player::Red {
                    play(*board, b, a, &mut b_work, &mut a_work)
                } else {
                    play(*board, a, b, &mut a_work, &mut b_work)
                };
                let result = match outcome {
                    Outcome::Draw => {
                        draws += 1;
                        "draw"
                    }
                    Outcome::Win(winner) if winner == higher_side => {
                        wins += 1;
                        "win"
                    }
                    Outcome::Win(_) => {
                        losses += 1;
                        "loss"
                    }
                    Outcome::Ongoing => unreachable!(),
                };
                writeln!(
                    games,
                    "{},{},{history},{higher_side:?},{result}",
                    a.name, b.name
                )?;
            }
        }
        assert_eq!(wins + draws + losses, count * 2);
        let score = 100.0 * (wins as f64 + draws as f64 / 2.0) / (count * 2) as f64;
        writeln!(
            matches,
            "{},{},{wins},{draws},{losses},{score:.2},{},{},{},{},{},{},{},{}",
            a.name,
            b.name,
            a_work.nodes,
            b_work.nodes,
            a_work.turns,
            b_work.turns,
            a_work.depth,
            b_work.depth,
            a_work.interrupted,
            b_work.interrupted
        )?;
        println!(
            "{} vs {}: {wins}W {draws}D {losses}L, {score:.2}% for higher",
            b.name, a.name
        );
    }

    let endgames = endgames();
    let mut positions = BufWriter::new(File::create(output.join("endgames.csv"))?);
    let mut summary = BufWriter::new(File::create(output.join("endgame_summary.csv"))?);
    writeln!(
        positions,
        "profile,history,optimal_wdl,chosen_wdl,column,nodes,depth"
    )?;
    writeln!(summary, "profile,optimal,total,nodes,depth_sum,interrupted")?;
    for profile in profiles {
        let mut optimal = 0;
        let mut work = Work::default();
        for (board, history, moves) in &endgames {
            // Cold cache per position: no information from other oracle cases.
            let mut engine = Engine::with_evaluation(profile.cache, profile.evaluation);
            let report = engine.search(board, profile.limits).unwrap();
            assert!(report.total_nodes <= profile.limits.node_budget);
            work.record(report);
            let best = moves.iter().map(|entry| entry.1).max().unwrap();
            let chosen = moves
                .iter()
                .find(|entry| entry.0 == report.result.column)
                .expect("engine chose a legal oracle move")
                .1;
            optimal += usize::from(best == chosen);
            writeln!(
                positions,
                "{},{history},{best},{chosen},{},{},{}",
                profile.name,
                report.result.column + 1,
                report.total_nodes,
                report.completed_depth
            )?;
        }
        writeln!(
            summary,
            "{},{optimal},{ENDGAMES},{},{},{}",
            profile.name, work.nodes, work.depth, work.interrupted
        )?;
        println!(
            "{}: {optimal}/{ENDGAMES} optimal W/D/L choices",
            profile.name
        );
    }
    games.flush()?;
    matches.flush()?;
    positions.flush()?;
    summary.flush()?;
    Ok(())
}
