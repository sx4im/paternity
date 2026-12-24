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
    run_in(".", args)
}

fn run_in(folder: &str, args: &[&str]) -> (i32, String, String) {
    let Output { status, stdout, stderr } = program(args).current_dir(folder).output().expect("the program starts");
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
    fn put(&self, name: &str, text: &str) -> String {
        std::fs::create_dir_all(self.0.join(name).parent().unwrap()).unwrap();
        std::fs::write(self.0.join(name), text).unwrap();
        self.file(name)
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
    let page = " ".repeat(3000) + "my notes";
    for (name, text) in [
        ("notes.md", "Buy milk."),
        ("package.json", "{\n  \"dependencies\": { \"paternity\": \"^0.1.0\" }\n}\n"),
        ("README.md", "# Lab\n\nPaternity test, 9 am. Made with paternity 0.1.0\n"),
        ("page.html", "<!doctype html>\n<title>Paternity test</title>\n"),
        ("blank.txt", &page),
        ("logo.svg", "<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
    ] {
        let file = folder.put(name, text);
        let (code, _, err) = run(&[ORIGINAL, REWRITE, "-o", &file]);
        assert!(code == 2 && err.contains("is not a report"), "{name}: {code} {err}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text, "{name}");
    }
}

#[test]
fn an_older_report_is_replaced() {
    let folder = Folder::new("reports");
    let empty = folder.put("empty.html", "");
    assert_eq!(run(&[ORIGINAL, REWRITE, "-o", &empty]).0, 0);
    for (command, endings) in
        [(&[ORIGINAL, REWRITE][..], &["html", "md", "json", "svg", "txt"][..]), (&["who", REWRITE, ORIGINAL], &["md", "json", "txt"])]
    {
        for ending in endings {
            let file = folder.file(&format!("{}.{ending}", command.len()));
            for _ in 0..2 {
                let (code, _, err) = run(&[command, &["-o", &file]].concat());
                assert_eq!(code, 0, "{file}: {err}");
            }
        }
    }
}

/// A project under test can bring links along, with names that a report could have.
#[test]
#[cfg(unix)]
fn no_report_goes_through_a_link() {
    use std::os::unix::fs::symlink;
    let folder = Folder::new("links");
    let report = folder.file("home/real.txt");
    std::fs::create_dir_all(folder.0.join("home")).unwrap();
    std::fs::create_dir_all(folder.0.join("checkout/own")).unwrap();
    assert_eq!(run(&[ORIGINAL, REWRITE, "-o", &report]).0, 0);
    let before = std::fs::read(&report).unwrap();
    symlink("../home/new.txt", folder.0.join("checkout/dangling.txt")).unwrap();
    symlink("../home/real.txt", folder.0.join("checkout/report.txt")).unwrap();
    symlink("../home", folder.0.join("checkout/reports")).unwrap();
    symlink("own", folder.0.join("checkout/inside")).unwrap();
    let write = |file: &str| run_in(&folder.file("checkout"), &[ORIGINAL, REWRITE, "--md", "-o", file]);
    for file in ["dangling.txt", "report.txt", "reports/new.txt", "./reports/new.txt"] {
        let (code, _, err) = write(file);
        assert_eq!(code, 2, "{file}: {err}");
    }
    let names: Vec<_> = std::fs::read_dir(folder.0.join("home")).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names, ["real.txt"]);
    assert_eq!(std::fs::read(&report).unwrap(), before);
    // These stay where they were asked to be.
    for file in ["new.txt", "own/new.txt", "inside/new.txt", "../home/real.txt"] {
        let (code, _, err) = write(file);
        assert_eq!(code, 0, "{file}: {err}");
    }
}

/// Otherwise a project under test could bring a folder along that takes the place of the original.
#[test]
fn a_name_that_could_be_both_is_not_guessed() {
    let folder = Folder::new("both");
    let here = folder.put("some/project/a.c", "int x;").replace("/some/project/a.c", "");
    let (code, out, err) = run_in(&here, &["some/project", REWRITE]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.contains("./some/project") && err.contains("https://github.com/some/project"), "{err}");
    for path in ["./some/project", "some/project/"] {
        let (code, _, err) = run_in(&here, &[path, REWRITE]);
        assert_eq!(code, 0, "{path}: {err}");
    }
    // A link is a link, whatever lies here. Nothing listens at this port.
    folder.put("https:/127.0.0.1:9/some/project/a.c", "int x;");
    let (code, _, err) = run_in(&here, &["https://127.0.0.1:9/some/project", REWRITE]);
    assert!(code == 2 && err.contains("127.0.0.1:9"), "{code} {err}");
}

#[test]
fn passwords_are_not_repeated() {
    for link in ["ssh://alice:s3cr3t@host/o/r", "git+https://alice:s3cr3t@host/o/r", "https://alice:s3cr3t@host/o/r", "alice@s3cr3t:o/r"] {
        let (code, _, err) = run(&[link, REWRITE]);
        assert!(code == 2 && !err.contains("s3cr3t"), "{link}: {err}");
    }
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
