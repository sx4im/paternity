//! The command line program. Everything it does is in [`paternity::session`]. This file and
//! `native.rs` connect it to the terminal, the disk and git.

mod native;

use paternity::session::{Terminal, run_now};
use std::io::{ErrorKind, IsTerminal, Write};
use std::process::{Command, ExitCode, Stdio};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    // The host goes first, and takes its temporary folders with it.
    let outcome = run_now(&args, terminal(), &mut native::Native::default());
    let mut out = std::io::stdout();
    let printed = out.write_all(outcome.out.as_bytes()).and_then(|()| out.flush());
    let _ = std::io::stderr().write_all(outcome.err.as_bytes());
    // Nobody may be listening any more, as in `paternity a b | head`. Anything else is a result that got lost.
    if let Err(e) = printed
        && e.kind() != ErrorKind::BrokenPipe
    {
        let _ = writeln!(std::io::stderr(), "The result can't be written: {e}");
        return ExitCode::from(2);
    }
    ExitCode::from(outcome.code)
}

fn terminal() -> Terminal {
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty() && v != "0");
    let shown = std::io::stdout().is_terminal();
    let dumb = std::env::var_os("TERM").is_some_and(|t| t == "dumb");
    let color = !set("NO_COLOR") && (set("FORCE_COLOR") || set("CLICOLOR_FORCE") || (shown && !dumb));
    let columns = std::env::var("COLUMNS").ok().and_then(|c| c.parse().ok());
    let width = columns.or_else(|| if shown { columns_of_terminal() } else { None });
    // Longer lines are hard to read.
    Terminal { color, width: width.filter(|w| *w > 0).unwrap_or(100).min(120) }
}

/// The standard library can't ask for this, but every Unix has a program that can.
fn columns_of_terminal() -> Option<usize> {
    if !cfg!(unix) {
        return None;
    }
    // Not from here, because with `.` in the PATH the project could bring along a program with this name.
    let out = Command::new("stty").current_dir("/").arg("size").stdin(Stdio::inherit()).stderr(Stdio::null()).output().ok()?;
    String::from_utf8(out.stdout).ok()?.split_whitespace().nth(1)?.parse().ok()
}
