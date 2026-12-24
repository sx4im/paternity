//! The program as people start it: streams, exit codes, colours and files.

use std::path::PathBuf;
use std::process::{Command, Output};

const ORIGINAL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/original");
const REWRITE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/rewrite");

fn program(args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_paternity"));
    command.args(args);
    for name in ["NO_COLOR", "FORCE_COLOR", "CLICOLOR_FORCE", "COLUMNS"] {
        command.env_remove(name);
    }
    command
}

fn run(args: &[&str]) -> (i32, String, String) {
    let Output { status, stdout, stderr } = program(args).output().expect("the program starts");
    (status.code().expect("no signal"), String::from_utf8(stdout).unwrap(), String::from_utf8(stderr).unwrap())
}

/// An empty folder that is removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("paternity-cli-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }
    fn file(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().to_string()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_exit_code_is_for_workflows() {
    let (code, out, err) = run(&[ORIGINAL, REWRITE]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains("MATCH   score 99 of 99"), "{out}");

    let (code, out, err) = run(&[ORIGINAL, REWRITE, "--fail-at", "80"]);
    assert_eq!((code, err.as_str()), (1, ""), "the report is still printed");
    assert!(out.contains("MATCH"), "{out}");
}

#[test]
fn mistakes_go_to_the_other_stream() {
    for args in [&["--frobnicate"][..], &[ORIGINAL], &[ORIGINAL, "/no/such/folder"], &[ORIGINAL, REWRITE, "--fail-at", "0"]] {
        let (code, out, err) = run(args);
        assert_eq!((code, out.as_str()), (2, ""), "{args:?}");
        assert!(!err.is_empty() && !err.contains("panicked"), "{args:?}: {err}");
    }
}

#[test]
fn a_file_of_somebody_else_is_not_replaced() {
    let folder = Folder::new("files");
    let (report, notes) = (folder.file("report.html"), folder.file("notes.md"));
    std::fs::write(&notes, "Buy milk.").unwrap();

    let (code, _, err) = run(&[ORIGINAL, REWRITE, "-o", &report, "-o", &notes]);
    assert_eq!(code, 2, "{err}");
    assert_eq!(std::fs::read_to_string(&notes).unwrap(), "Buy milk.");

    // An older report is.
    for _ in 0..2 {
        let (code, _, err) = run(&[ORIGINAL, REWRITE, "-o", &report]);
        assert_eq!(code, 0, "{err}");
    }
    assert!(std::fs::read_to_string(&report).unwrap().starts_with("<!doctype html>"));
}

#[test]
fn colours_are_for_terminals() {
    let colored = |name: &str, value: &str, more: &[&str]| {
        let args = [&[ORIGINAL, REWRITE], more].concat();
        program(&args).env(name, value).output().unwrap().stdout.contains(&0x1b)
    };
    assert!(!colored("X", "", &[]), "a pipe gets none");
    assert!(colored("FORCE_COLOR", "1", &[]));
    assert!(colored("X", "", &["--color"]));
    assert!(!colored("FORCE_COLOR", "1", &["--no-color"]));
}

#[test]
#[cfg(unix)]
fn nobody_has_to_read_to_the_end() {
    use std::process::Stdio;
    let mut child = program(&[ORIGINAL, REWRITE, "--full"]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    drop(child.stdout.take());
    let Output { status, stderr, .. } = child.wait_with_output().unwrap();
    assert_eq!((status.code(), stderr.len()), (Some(0), 0), "{}", String::from_utf8_lossy(&stderr));
}
