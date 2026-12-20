use std::io::Write;
use std::process::{Command, Output, Stdio};

fn run(args: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renzy-connect-four"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn invalid_input_retries_then_quits() {
    let output = run(&["1"], b"invalid\nq\n");
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Invalid column"));
}

#[test]
fn eof_exits_cleanly() {
    assert!(run(&["1"], b"").status.success());
}

#[test]
fn invalid_depth_is_rejected() {
    assert!(!run(&["0"], b"").status.success());
    assert!(!run(&["11"], b"").status.success());
    assert!(!run(&["abc"], b"").status.success());
}

#[test]
fn named_difficulties_are_accepted() {
    for level in ["easy", "normal", "hard", "expert", "MASTER"] {
        let output = run(&[level], b"4\nq\n");
        assert!(output.status.success());
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("Difficulty:"));
        assert!(stdout.contains("Engine: column"));
    }
}

#[test]
fn exact_solver_command_reports_a_proof_or_budget_exhaustion() {
    let output = run(&["solve", "121213", "1000"], b"");
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Solved: WinIn(1)"));

    let output = run(&["solve", "", "0"], b"");
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Unsolved"));

    assert!(!run(&["solve", "8"], b"").status.success());
}
