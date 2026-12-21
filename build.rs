use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=RENZY_C4_BOOK_PATH");
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"))
        .join("opening-book.bin");
    if let Some(path) = env::var_os("RENZY_C4_BOOK_PATH") {
        let source = PathBuf::from(path);
        println!("cargo:rerun-if-changed={}", source.display());
        fs::copy(source, output).expect("copy generated opening book");
    } else {
        fs::write(output, b"").expect("write empty opening book placeholder");
    }
}
