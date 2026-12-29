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
        self.0.join(name).to_str().unwrap().replace('\\', "/")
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
    // These belong to the user, but the way goes on through one of the project.
    symlink("checkout/own", folder.0.join("deep")).unwrap();
    symlink("checkout/reports", folder.0.join("latest")).unwrap();
    symlink("round", folder.0.join("round")).unwrap();
    let write = |file: &str| run_in(&folder.file("checkout"), &[ORIGINAL, REWRITE, "--md", "-o", file]);
    let whole = folder.file("checkout/reports/new.txt");
    let ways = [
        "reports/new.txt",
        "./reports/new.txt",
        "reports//new.txt",
        "reports/./new.txt",
        "own/../reports/new.txt",
        &whole,
        "inside/new.txt",
        "../deep/../reports/new.txt",
        "../latest/new.txt",
        "../round/new.txt",
    ];
    for file in ["dangling.txt", "report.txt"].iter().chain(&ways) {
        let (code, _, err) = write(file);
        assert_eq!(code, 2, "{file}: {err}");
    }
    let home = || std::fs::read_dir(folder.0.join("home")).unwrap().map(|e| e.unwrap().file_name()).collect::<Vec<_>>();
    assert_eq!(home(), ["real.txt"]);
    assert_eq!(std::fs::read(&report).unwrap(), before);
    symlink("checkout", folder.0.join("shortcut")).unwrap();
    symlink(folder.0.join("home"), folder.0.join("far")).unwrap();
    let fine = [
        "new.txt",
        "own/new.txt",
        "own/../next.txt",
        "../home/real.txt",
        "../shortcut/own/other.txt",
        "../far/new.txt",
        "../deep/../last.txt",
    ];
    for file in fine {
        let (code, _, err) = write(file);
        assert_eq!(code, 0, "{file}: {err}");
    }
    assert_eq!(home().len(), 2);
    assert!(folder.0.join("checkout/last.txt").exists());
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
    #[cfg(unix)]
    folder.put("https:/127.0.0.1:9/some/project/a.c", "int x;");
    let (code, _, err) = run_in(&here, &["https://127.0.0.1:9/some/project", REWRITE]);
    assert!(code == 2 && err.contains("127.0.0.1:9"), "{code} {err}");
}

/// A repository with one release that git finds under the name `me/mine`, and the settings to do so.
fn repository(folder: &Folder) -> String {
    let ring = std::fs::read_to_string(format!("{ORIGINAL}/ring.c")).unwrap();
    let dir = folder.put("origin/ring.c", &ring).replace("/ring.c", "");
    let git = |args: &[&str]| {
        let who = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
        assert!(Command::new("git").args(who).args(args).current_dir(&dir).status().unwrap().success(), "{args:?}");
    };
    git(&["init", "-q"]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "one"]);
    git(&["tag", "v1.0.0"]);
    let link = format!("[url \"file://{dir}\"]\n\tinsteadOf = https://github.com/me/mine\n");
    folder.put("gitconfig", &(link + "[protocol \"file\"]\n\tallow = always\n"))
}

#[test]
fn git_takes_orders_from_the_user_alone() {
    let folder = Folder::new("git");
    let config = repository(&folder);
    let trace = folder.file("trace");
    let mut command = program(&["me/mine", REWRITE]);
    command.env("GIT_CONFIG_GLOBAL", &config);
    for name in
        ["GIT_TRACE", "GIT_TRACE2_EVENT", "GIT_TRACE_SETUP", "GIT_DIR", "GIT_OBJECT_DIRECTORY", "GIT_SHALLOW_FILE", "GIT_REDIRECT_STDERR"]
    {
        command.env(name, &trace);
    }
    let Output { status, stdout, stderr } = command.output().unwrap();
    assert_eq!(status.code(), Some(0), "{}", String::from_utf8_lossy(&stderr));
    assert!(String::from_utf8(stdout).unwrap().contains("MATCH   score 99 of 99"));
    assert!(!std::path::Path::new(&trace).exists());
}

/// People have `.` or `node_modules/.bin` in their PATH.
#[test]
#[cfg(unix)]
fn no_program_of_the_project_is_started() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new("path");
    let config = repository(&folder);
    let planted = folder.put("project/git", "#!/bin/sh\ntouch started\nexit 1\n");
    std::fs::set_permissions(&planted, PermissionsExt::from_mode(0o755)).unwrap();
    let path = format!(".:{}", std::env::var("PATH").unwrap());
    let run =
        program(&["me/mine", REWRITE]).current_dir(folder.0.join("project")).env("PATH", path).env("GIT_CONFIG_GLOBAL", &config).output();
    assert_eq!(run.unwrap().status.code(), Some(0));
    assert!(!folder.0.join("project/started").exists());
}

/// The terminal is asked for its width, and `script` makes a terminal.
#[test]
#[cfg(target_os = "linux")]
fn no_program_of_the_project_measures_the_terminal() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new("stty");
    folder.put("project/ring.c", include_str!("fixtures/original/ring.c"));
    let planted = folder.put("project/stty", "#!/bin/sh\ntouch started\n");
    std::fs::set_permissions(&planted, PermissionsExt::from_mode(0o755)).unwrap();
    let path = std::env::var("PATH").unwrap();
    for path in [format!(".:{path}"), format!(":{path}")] {
        let mut script = Command::new("script");
        script.args(["-qec", &format!("'{}' . '{REWRITE}'", env!("CARGO_BIN_EXE_paternity")), "/dev/null"]);
        script.current_dir(folder.0.join("project")).env("PATH", path).env("SHELL", "/bin/sh").env_remove("COLUMNS");
        let Ok(run) = script.stdin(std::process::Stdio::null()).output() else { return eprintln!("There is no `script` here.") };
        assert!(String::from_utf8_lossy(&run.stdout).contains("99 of 99"), "{run:?}");
        assert!(!folder.0.join("project/started").exists());
    }
}

#[test]
#[cfg(target_os = "linux")]
fn a_full_disk_is_no_success() {
    let full = std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
    let run = program(&[ORIGINAL, REWRITE, "--json"]).stdout(full).output().unwrap();
    assert_eq!(run.status.code(), Some(2));
    assert!(String::from_utf8(run.stderr).unwrap().starts_with("The result can't be written: "));
}

#[test]
#[cfg(unix)]
fn a_folder_can_not_hide_its_name() {
    let folder = Folder::new("names");
    let config = repository(&folder);
    let hole = std::fs::read_to_string(format!("{REWRITE}/hole.py")).unwrap();
    let odd = folder.put("x\u{1b}[31mred\u{202e}/hole.py", &hole).replace("/hole.py", "");
    for args in [&[ORIGINAL, "."][..], &["who", ".", ORIGINAL], &["who", REWRITE, "."], &["when", ".", "me/mine"]] {
        for form in ["--color", "--md", "--json"] {
            let Output { status, stdout, stderr } =
                program(&[args, &[form]].concat()).current_dir(&odd).env("GIT_CONFIG_GLOBAL", &config).output().unwrap();
            assert_eq!(status.code(), Some(0), "{args:?}: {}", String::from_utf8_lossy(&stderr));
            let out = String::from_utf8(stdout).unwrap();
            assert!(
                out.contains("\u{FFFD}[31mred\u{FFFD}") && !out.contains("\u{1b}[31mred") && !out.contains('\u{202e}'),
                "{args:?}: {out}"
            );
        }
    }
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
    assert!(colored("CLICOLOR_FORCE", "1", &[]) && !colored("FORCE_COLOR", "0", &[]) && !colored("FORCE_COLOR", "", &[]));
    let both = program(&[ORIGINAL, REWRITE]).env("FORCE_COLOR", "1").env("NO_COLOR", "1").output().unwrap();
    assert!(!both.stdout.contains(&0x1b));
}

/// The length of the longest line, without colors.
fn width(out: &[u8]) -> usize {
    let text = String::from_utf8_lossy(out);
    let plain = |line: &str| {
        line.split('\x1b').enumerate().map(|(n, part)| if n == 0 { part } else { part.split_once('m').unwrap().1 }).collect::<String>()
    };
    text.lines().map(|line| plain(line).trim_end().chars().count()).max().unwrap()
}

#[test]
fn a_report_fits_into_the_terminal() {
    let of = |columns: &str| width(&program(&[ORIGINAL, REWRITE]).env("COLUMNS", columns).output().unwrap().stdout);
    let usual = of("");
    assert!((90..=100).contains(&usual), "{usual}");
    assert!((60..=70).contains(&of("70")), "{}", of("70"));
    assert!((101..=120).contains(&of("5000")), "{}", of("5000"));
    assert_eq!((of("0"), of("wide")), (usual, usual));
}

/// `script` of Linux runs a program in a terminal of its own.
#[test]
#[cfg(target_os = "linux")]
fn a_real_terminal_gets_colors_and_its_width() {
    let run = |term: &str| {
        let command = format!("stty cols 70 rows 24; '{}' '{ORIGINAL}' '{REWRITE}'", env!("CARGO_BIN_EXE_paternity"));
        let mut script = Command::new("script");
        script.args(["-qec", &command, "/dev/null"]).env("TERM", term).env("SHELL", "/bin/sh").stdin(std::process::Stdio::null());
        for name in ["NO_COLOR", "FORCE_COLOR", "CLICOLOR_FORCE", "COLUMNS"] {
            script.env_remove(name);
        }
        script.output().ok().map(|o| o.stdout)
    };
    let Some(out) = run("xterm") else { return eprintln!("script is not installed") };
    assert!(out.contains(&0x1b), "{}", String::from_utf8_lossy(&out));
    assert!((60..=70).contains(&width(&out)), "{}: {}", width(&out), String::from_utf8_lossy(&out));
    assert!(!run("dumb").unwrap().contains(&0x1b));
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
