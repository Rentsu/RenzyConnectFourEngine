//! Generate an original opening book without external data or dependencies.

use renzy_connect_four::OpeningBook;
use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let path = PathBuf::from(
        args.next()
            .unwrap_or_else(|| "target/opening-book.bin".into()),
    );
    let plies = args.next().unwrap_or_else(|| "5".into()).parse()?;
    let depth = args.next().unwrap_or_else(|| "8".into()).parse()?;
    if args.next().is_some() {
        return Err("usage: generate_opening_book [output] [plies 0-5] [depth 1-10]".into());
    }
    let (book, nodes) = OpeningBook::generate(plies, depth)?;
    let data = book.to_bytes();
    let decoded = OpeningBook::from_bytes(&data)?;
    assert_eq!(book, decoded);
    decoded.validate_coverage()?;
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, &data)?;
    println!(
        "Generated {} entries | {} bytes | depth {} | {} offline nodes",
        book.len(),
        data.len(),
        book.depth(),
        nodes
    );
    Ok(())
}
