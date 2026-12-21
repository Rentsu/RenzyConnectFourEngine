use renzy_connect_four::{
    best_move, solve_endgame, Board, Difficulty, Engine, EngineLimits, OpeningBook, Outcome, Player,
    PlayerReview, HEIGHT, WIDTH,
};
use std::io::{self, Write};
use std::process::ExitCode;

#[derive(Clone, Copy)]
enum Mode {
    Fixed(u8),
    Preset(Difficulty),
}

const USAGE: &str = concat!(
    "Usage: renzy-connect-four [depth: 1-10 | easy | normal | hard | expert | master] [--book PATH]\n",
    "       renzy-connect-four solve <moves 1-7> [node-budget]\n",
    "       renzy-connect-four analyze <moves 1-7 or -> [depth] [lines] [node-budget]\n",
    "       renzy-connect-four review <moves 1-7 or -> [depth] [total-node-budget]"
);

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let first = args.next();
    if first.as_deref() == Some("solve") {
        return solve_command(args);
    }
    if first.as_deref() == Some("analyze") {
        return analyze_command(args);
    }
    if first.as_deref() == Some("review") {
        return review_command(args);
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

    let book = match args.next().as_deref() {
        None => None,
        Some("--book") => {
            let Some(path) = args.next() else {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            };
            if args.next().is_some() {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            }
            let depth = match mode {
                Mode::Fixed(depth) => depth,
                Mode::Preset(level) => level.limits().max_depth,
            };
            match load_book(&path, depth) {
                Ok(book) => Some(book),
                Err(error) => {
                    eprintln!("Opening book: {error}");
                    return ExitCode::FAILURE;
                }
            }
        }
        Some(_) => {
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        }
    };

    match play(mode, book.as_ref()) {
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

fn analyze_command(args: impl Iterator<Item = String>) -> ExitCode {
    let args: Vec<_> = args.collect();
    if args.is_empty() || args.len() > 4 {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    }

    let parse = |index: usize, default: u64| match args.get(index) {
        Some(value) => value.parse::<u64>().ok(),
        None => Some(default),
    };
    let (Some(depth @ 1..=10), Some(lines @ 1..=7), Some(budget)) =
        (parse(1, 8), parse(2, 3), parse(3, 1_000_000))
    else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };

    let mut board = Board::new();
    if args[0] != "-" {
        for digit in args[0].bytes() {
            if !(b'1'..=b'7').contains(&digit) || board.play(usize::from(digit - b'1')).is_err() {
                eprintln!("Invalid move sequence.");
                return ExitCode::FAILURE;
            }
        }
    }

    let limits = EngineLimits {
        max_depth: depth as u8,
        node_budget: budget,
        endgame_empty_cells: 0,
        ..EngineLimits::default()
    };

    let Some(report) = Engine::default().analyze(&board, limits, lines as usize) else {
        println!("Terminal position: {:?}", board.outcome());
        return ExitCode::SUCCESS;
    };
    println!(
        "Depth {} | {} nodes | {:?}",
        report.completed_depth, report.total_nodes, report.stop_reason
    );
    if report.lines.is_empty() {
        println!("Unscored fallback: {}", report.fallback_column + 1);
    }
    for (index, line) in report.lines.iter().enumerate() {
        let pv: String = line
            .pv
            .iter()
            .map(|&column| char::from(b'1' + column as u8))
            .collect();
        let assessment = report.assess_move(line.column).expect("ranked move");
        println!(
            "{}. Column {} | score {} | PV {} | {:?} | {:?} (loss {})",
            index + 1,
            line.column + 1,
            line.score,
            pv,
            line.solved,
            assessment.quality,
            assessment.score_loss
        );
    }
    ExitCode::SUCCESS
}

fn print_review_summary(label: &str, summary: &PlayerReview) {
    let accuracy = summary
        .accuracy
        .map_or_else(|| "n/a".to_string(), |value| format!("{value}%"));
    println!(
        "{label}: accuracy {accuracy} | rated {}/{} | Best/Excellent/Good/Inaccuracy/Mistake/Blunder {:?}",
        summary.rated_moves, summary.total_moves, summary.quality_counts
    );
}

fn review_command(args: impl Iterator<Item = String>) -> ExitCode {
    let args: Vec<_> = args.collect();
    if args.is_empty() || args.len() > 3 {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    }
    let parse = |index: usize, default: u64| match args.get(index) {
        Some(value) => value.parse::<u64>().ok(),
        None => Some(default),
    };
    let (Some(depth @ 1..=10), Some(budget)) = (parse(1, 8), parse(2, 2_000_000)) else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    let mut history = Vec::new();
    if args[0] != "-" {
        for digit in args[0].bytes() {
            if !(b'1'..=b'7').contains(&digit) {
                eprintln!("Invalid move sequence.");
                return ExitCode::FAILURE;
            }
            history.push(usize::from(digit - b'1'));
        }
    }
    let limits = EngineLimits {
        max_depth: depth as u8,
        node_budget: budget,
        endgame_empty_cells: 0,
        ..EngineLimits::default()
    };
    let report = match Engine::default().review_game(&history, limits) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    for row in &report.moves {
        if let Some(move_review) = row.assessment {
            println!(
                "{}. {:?} column {} | best {} | {:?} | loss {} | depth {} | {} nodes",
                row.ply,
                row.player,
                row.column + 1,
                move_review.best_column + 1,
                move_review.quality,
                move_review.score_loss,
                move_review.completed_depth,
                row.total_nodes
            );
        } else {
            println!(
                "{}. {:?} column {} | unrated | {:?}",
                row.ply,
                row.player,
                row.column + 1,
                row.stop_reason
            );
        }
    }
    print_review_summary("Red", &report.red);
    print_review_summary("Yellow", &report.yellow);
    println!(
        "{:?} | {} total nodes | {:?}",
        report.outcome, report.total_nodes, report.stop_reason
    );
    ExitCode::SUCCESS
}

fn load_book(path: &str, depth: u8) -> Result<OpeningBook, Box<dyn std::error::Error>> {
    let book = OpeningBook::from_bytes(&std::fs::read(path)?)?;
    book.validate_coverage()?;
    if book.depth() != depth {
        return Err(format!(
            "book depth {} does not match selected depth {depth}",
            book.depth()
        )
        .into());
    }
    Ok(book)
}

fn play(mode: Mode, book: Option<&OpeningBook>) -> io::Result<()> {
    let mut board = Board::new();
    let mut input = String::new();
    let mut engine = Engine::new(match mode {
        Mode::Fixed(_) => 0,
        Mode::Preset(level) => level.limits().cache_entries,
    });

    println!("Renzy Connect Four — Build 021");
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
            if let Some(hit) = book.and_then(|book| book.lookup(&board)) {
                board.play(hit.column).expect("legal book move");
                println!(
                    "Engine: column {} | score {} | 0 nodes | depth {} | opening book",
                    hit.column + 1,
                    hit.score,
                    hit.depth
                );
                continue;
            }
            let search = match mode {
                Mode::Fixed(depth) => {
                    best_move(&board, depth).map(|result| (result, depth, result.nodes))
                }
                Mode::Preset(level) => engine
                    .search(&board, level.engine_limits())
                    .map(|report| (report.result, report.completed_depth, report.total_nodes)),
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
