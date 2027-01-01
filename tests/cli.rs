//! The command as a shell sees it: streams, exit codes, and layout.

use std::io::Write;
use std::process::{Command, Stdio};

/// Returns the exit code, stdout, and stderr.
fn run(args: &[&str], input: &[u8]) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_unspiral"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (out.status.code().expect("no crash"), text(out.stdout), text(out.stderr))
}

#[test]
fn draws_each_step_under_its_source() {
    let (code, out, _) = run(&["typedef const char  *names[2];"], b"");
    assert_eq!(code, 0);
    assert_eq!(
        out,
        "
  typedef const char  *names[2];
  ───────              ─────       names is an alias for
                            ───    an array of 2
                      ─            pointers to
          ──────────               const char

  Rust  type names = [*const c_char; 2];

"
    );
}

#[test]
fn reads_lines_and_keeps_going_after_an_error() {
    let (code, out, err) = run(&["-s"], b"int *x\n\nint f(int)[3]\ny is an array of 2 ints\n");
    assert_eq!(code, 1);
    assert_eq!(out, "x is a pointer to int\nint y[2];\n");
    assert_eq!(
        err,
        "error: a function cannot return an array
  int f(int)[3]
            ^^^
help: return a pointer to the array, or wrap the array in a struct
"
    );
}

#[test]
fn exit_codes_tell_bad_input_from_bad_usage() {
    assert_eq!(run(&["--rust", "int *x"], b""), (0, "x: *mut c_int\n".into(), String::new()));
    assert_eq!(run(&["--rust", "long double x"], b"").0, 1);
    assert_eq!(run(&["--nope"], b"").0, 2);
    assert_eq!(run(&["--help"], b"").0, 0);
}

#[test]
fn quiz_ends_cleanly_and_reports_unreadable_input() {
    let (code, out, _) = run(&["quiz"], b"q\n");
    assert_eq!((code, out.contains("Final streak: 0")), (0, true));
    let (code, _, err) = run(&["quiz"], b"\xff\n");
    assert_eq!((code, err.starts_with("error: ")), (1, true));
}
