use renzy_connect_four::{best_move, Board, Outcome, Player, HEIGHT, WIDTH};
use std::io::{self, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let depth = match args.next() {
        Some(arg) => match arg.parse::<u8>() {
            Ok(value @ 1..=10) => value,
            _ => {
                eprintln!("Usage: renzy-connect-four [depth: 1-10]");
                return ExitCode::FAILURE;
            }
        },
        None => 6,
    };

    if args.next().is_some() {
        eprintln!("Usage: renzy-connect-four [depth: 1-10]");
        return ExitCode::FAILURE;
    }

    match play(depth) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("I/O error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn play(depth: u8) -> io::Result<()> {
    let mut board = Board::new();
    let mut input = String::new();

    println!("Renzy Connect Four — Build 003");
    println!("You: X | Engine: O | Depth: {depth}");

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
        } else if let Some(result) = best_move(&board, depth) {
            board
                .play(result.column)
                .expect("engine returned a legal move");
            println!(
                "Engine: column {} | score {} | {} nodes",
                result.column + 1,
                result.score,
                result.nodes
            );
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
