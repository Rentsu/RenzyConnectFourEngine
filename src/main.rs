use renzy_connect_four::{
    best_move, solve_endgame, Board, Difficulty, Engine, EngineLimits, Outcome, Player, HEIGHT,
    WIDTH,
};
use std::io::{self, Write};
use std::process::ExitCode;

#[derive(Clone, Copy)]
enum Mode {
    Fixed(u8),
    Preset(Difficulty),
}

const USAGE: &str = concat!(
    "Usage: renzy-connect-four [depth: 1-10 | easy | normal | hard | expert | master]\n",
    "       renzy-connect-four solve <moves 1-7> [node-budget]"
);

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let first = args.next();
    if first.as_deref() == Some("solve") {
        return solve_command(args);
    }

    let mode = match first {
        Some(arg) => match arg.parse::<u8>() {
            Ok(value @ 1..=10) => Mode::Fixed(value),
            _ => match Difficulty::parse(&arg) {
                Some(level) => Mode::Preset(level),
                None => {
                    eprintln!("{USAGE}");
                    return ExitCode::FAILURE;
                }
            },
        },
        None => Mode::Preset(Difficulty::Hard),
    };

    if args.next().is_some() {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    }

    match play(mode) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("I/O error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn solve_command(mut args: impl Iterator<Item = String>) -> ExitCode {
    let Some(moves) = args.next() else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };

    let budget = match args.next() {
        Some(value) => match value.parse::<u64>() {
            Ok(budget) => budget,
            Err(_) => {
                eprintln!("Invalid node budget.");
                return ExitCode::FAILURE;
            }
        },
        None => 1_000_000,
    };

    if args.next().is_some() {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    }

    let mut board = Board::new();
    for digit in moves.bytes() {
        if !(b'1'..=b'7').contains(&digit) || board.play(usize::from(digit - b'1')).is_err() {
            eprintln!("Invalid move sequence.");
            return ExitCode::FAILURE;
        }
    }

    match solve_endgame(&board, budget, 65_536) {
        Some(report) => {
            if let Some(outcome) = report.outcome {
                println!("Solved: {outcome:?}");
            } else {
                println!("Unsolved: node budget exhausted");
            }
            println!(
                "Column: {} | {} nodes | {} cache hits",
                report.column + 1,
                report.nodes,
                report.cache_hits
            );
        }
        None => println!("Terminal position: {:?}", board.outcome()),
    }

    ExitCode::SUCCESS
}

fn play(mode: Mode) -> io::Result<()> {
    let mut board = Board::new();
    let mut input = String::new();
    let mut engine = Engine::new(match mode {
        Mode::Fixed(_) => 0,
        Mode::Preset(level) => level.limits().cache_entries,
    });

    println!("Renzy Connect Four — Build 010");
    match mode {
        Mode::Fixed(depth) => println!("You: X | Engine: O | Depth: {depth}"),
        Mode::Preset(level) => {
            let limits = level.limits();
            println!(
                "You: X | Engine: O | Difficulty: {} | Max depth: {} | Node budget: {}",
                level.name(),
                limits.max_depth,
                limits.node_budget
            );
        }
    }

    loop {
        print_board(&board);

        match board.outcome() {
            Outcome::Win(Player::Red) => {
                println!("You win!");
                break;
            }
            Outcome::Win(Player::Yellow) => {
                println!("Engine wins!");
                break;
            }
            Outcome::Draw => {
                println!("Draw!");
                break;
            }
            Outcome::Ongoing => {}
        }

        if board.turn() == Player::Red {
            print!("Column (1-7, q to quit): ");
            io::stdout().flush()?;
            input.clear();

            if io::stdin().read_line(&mut input)? == 0 {
                break;
            }

            let command = input.trim();

            if command.eq_ignore_ascii_case("q") || command.eq_ignore_ascii_case("quit") {
                break;
            }

            let column = match command.parse::<usize>() {
                Ok(value @ 1..=WIDTH) => value - 1,
                _ => {
                    println!("Invalid column. Enter 1 through 7.");
                    continue;
                }
            };

            if board.play(column).is_err() {
                println!("Column is full. Try another.");
            }
        } else {
            let search = match mode {
                Mode::Fixed(depth) => {
                    best_move(&board, depth).map(|result| (result, depth, result.nodes))
                }
                Mode::Preset(level) => {
                    let limits = level.limits();
                    let endgame_empty_cells =
                        if matches!(level, Difficulty::Expert | Difficulty::Master) {
                            14
                        } else {
                            0
                        };
                    engine
                        .search(
                            &board,
                            EngineLimits {
                                max_depth: limits.max_depth,
                                node_budget: limits.node_budget,
                                time_limit: None,
                                endgame_empty_cells,
                            },
                        )
                        .map(|report| (report.result, report.completed_depth, report.total_nodes))
                }
            };

            if let Some((result, depth, nodes)) = search {
                board
                    .play(result.column)
                    .expect("engine returned a legal move");
                println!(
                    "Engine: column {} | score {} | {} nodes | depth {}",
                    result.column + 1,
                    result.score,
                    nodes,
                    depth
                );
            }
        }
    }

    Ok(())
}

fn print_board(board: &Board) {
    println!();

    for row in (0..HEIGHT).rev() {
        for column in 0..WIDTH {
            let symbol = match board.cell(column, row) {
                Some(Player::Red) => 'X',
                Some(Player::Yellow) => 'O',
                None => '.',
            };

            print!("{symbol} ");
        }

        println!();
    }

    println!("1 2 3 4 5 6 7\n");
}
