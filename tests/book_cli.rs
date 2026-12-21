use renzy_connect_four::OpeningBook;
use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn cli_uses_book_then_resumes_search_and_rejects_wrong_depth() {
    let path = std::env::temp_dir().join(format!("renzy-book-{}.bin", std::process::id()));
    let (book, _) = OpeningBook::generate(1, 2).unwrap();
    std::fs::write(&path, book.to_bytes()).unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_renzy-connect-four"))
        .arg("easy")
        .arg("--book")
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"4\n4\nq\n").unwrap();
    let output = child.wait_with_output().unwrap();
    let wrong = Command::new(env!("CARGO_BIN_EXE_renzy-connect-four"))
        .arg("hard")
        .arg("--book")
        .arg(&path)
        .output()
        .unwrap();
    std::fs::remove_file(path).unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.matches("opening book").count(), 1);
    assert_eq!(stdout.matches("Engine: column").count(), 2);
    assert!(stdout.contains("0 nodes"));
    assert!(!wrong.status.success());
}
