//! The command line, as data. The native program, the npm package and the tests share it.

use crate::excerpt::clean;
use crate::source::Source;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Text,
    Json,
    Markdown,
    Html,
    Svg,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Compares two projects.
    Compare {
        original: Source,
        rewrite: Source,
    },
    /// Finds out which of several projects a rewrite comes from.
    Who {
        rewrite: Source,
        candidates: Vec<Source>,
    },
    /// Finds out which version of a project a rewrite was made from.
    When {
        rewrite: Source,
        original: Source,
    },
    Help,
    Version,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub command: Command,
    /// Independent projects that do the same job.
    pub controls: Vec<Source>,
    /// Specifications that both projects follow.
    pub specs: Vec<Source>,
    /// What to print.
    pub print: Format,
    /// What to write to files.
    pub files: Vec<(Format, String)>,
    /// Exit with 1 from this score on.
    pub fail_at: Option<u8>,
    /// Show every exhibit in full.
    pub full: bool,
    pub color: Option<bool>,
    pub width: Option<usize>,
}

pub const HELP: &str = "\
A paternity test for code. It finds out whether one project was derived from another,
even if it was rewritten in a different programming language.

  paternity <original> <rewrite>            compare two projects
  paternity who <rewrite> <candidate>...    find the project that a rewrite comes from
  paternity when <rewrite> <original>       find the version that it was made from

A project is a folder, owner/repo on GitHub, or an https link to a git repository.
Add @ref for a branch, tag or commit, and :folder for a part of the project.

  paternity mapbox/earcut mapbox/earcut.hpp
  paternity ./original ./rewrite -o report.html
  paternity owner/repo@v2.1:packages/core ../rewrite --json
  paternity when executablebooks/markdown-it-py markdown-it/markdown-it

Options
  -o, --out FILE       write a report, as .html, .md, .json, .svg or .txt
                       (can be repeated)
      --json           print JSON
      --md             print Markdown
      --full           show every exhibit in full
      --control REPO   an independent project that does the same job. What it has
                       too does not count (can be repeated)
      --spec FILE      a specification that both follow: a file, folder or repository.
                       Names and wording from it do not count (can be repeated)
      --fail-at N      exit with 1 if the score is N or more, for use in CI
      --width N        columns of the text report
      --color          use colors, even if the output is not a terminal
      --no-color       use no colors
  -h, --help
  -V, --version

The code of the projects is only read, never run, and nothing is uploaded.
The result measures similarity. It can't tell who read what, and it isn't legal advice.
";

const HINT: &str = "Run paternity --help for examples.";

pub fn parse(args: &[String]) -> Result<Request, String> {
    let mut request = Request {
        command: Command::Help,
        controls: Vec::new(),
        specs: Vec::new(),
        print: Format::Text,
        files: Vec::new(),
        fail_at: None,
        full: false,
        color: None,
        width: None,
    };
    let mut projects: Vec<Source> = Vec::new();
    let (mut who, mut when) = (false, false);
    let mut version = false;
    let mut help = args.is_empty();
    let mut args = args.iter();
    let mut only_projects = false;
    while let Some(arg) = args.next() {
        let is_option = arg.starts_with('-') && arg.len() > 1 && !only_projects;
        if !is_option {
            let command = projects.is_empty() && !who && !when && !only_projects;
            match arg.as_str() {
                "who" if command => who = true,
                "when" if command => when = true,
                "help" if command => help = true,
                "version" if command => version = true,
                _ => projects.push(Source::parse(arg)?),
            }
            continue;
        }
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value)),
            _ => (arg.as_str(), None),
        };
        let mut value = || match inline {
            Some(v) if !v.is_empty() => Ok(v),
            Some(_) => Err(format!("{name} needs a value. {HINT}")),
            None => args.next().map(String::as_str).ok_or(format!("{name} needs a value. {HINT}")),
        };
        match name {
            "-o" | "--out" => {
                let file = value()?;
                request.files.push((format_of(file)?, file.to_string()));
                continue;
            }
            "--control" => {
                request.controls.push(Source::parse(value()?)?);
                continue;
            }
            "--spec" => {
                request.specs.push(Source::parse(value()?)?);
                continue;
            }
            "--fail-at" => {
                let n = value()?.parse().ok().filter(|n| (1..=99).contains(n));
                request.fail_at = Some(n.ok_or("--fail-at takes a score from 1 to 99.")?);
                continue;
            }
            "--width" => {
                let n = value()?.parse().ok().filter(|n| (40..=400).contains(n));
                request.width = Some(n.ok_or("--width takes a number from 40 to 400.")?);
                continue;
            }
            _ => {}
        }
        if inline.is_some() {
            return Err(format!("{} takes no value. {HINT}", clean(name)));
        }
        match name {
            "--" => only_projects = true,
            "--json" => request.print = Format::Json,
            "--md" | "--markdown" => request.print = Format::Markdown,
            "--full" => request.full = true,
            "--color" => request.color = Some(true),
            "--no-color" => request.color = Some(false),
            "-h" | "--help" => help = true,
            "-V" | "--version" => version = true,
            _ => return Err(format!("There is no option {}. {HINT}", clean(name))),
        }
    }
    let count = projects.len();
    let mut projects = projects.into_iter();
    request.command = match (projects.next(), projects.next()) {
        _ if help => Command::Help,
        _ if version => Command::Version,
        (Some(rewrite), Some(first)) if who => Command::Who { rewrite, candidates: std::iter::once(first).chain(projects).collect() },
        _ if who => return Err(format!("Give the rewrite and at least one candidate. {HINT}")),
        (Some(rewrite), Some(original)) if when && count == 2 => {
            if request.fail_at.is_some() {
                return Err(format!("--fail-at works with two projects and with who. {HINT}"));
            }
            if original.remote.as_ref().is_some_and(|r| r.reference.is_some()) {
                return Err(format!("Leave out the version of {}. This command tries its releases.", original.text));
            }
            Command::When { rewrite, original }
        }
        _ if when => return Err(format!("Give the rewrite and the original. {HINT}")),
        (Some(original), Some(rewrite)) if count == 2 => Command::Compare { original, rewrite },
        _ => return Err(format!("paternity compares two projects, the original first. You gave {count}. {HINT}")),
    };
    Ok(request)
}

/// The end of a file name says which report to write.
fn format_of(file: &str) -> Result<Format, String> {
    let end = file.rsplit('.').next().unwrap_or("").to_lowercase();
    Ok(match end.as_str() {
        "html" | "htm" => Format::Html,
        "md" | "markdown" => Format::Markdown,
        "json" => Format::Json,
        "svg" => Format::Svg,
        "txt" => Format::Text,
        _ => return Err(format!("A report ends in .html, .md, .json, .svg or .txt, so {} can't be written.", clean(file))),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(line: &str) -> Result<Request, String> {
        parse(&line.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    fn source(text: &str) -> Source {
        Source::parse(text).unwrap()
    }

    #[test]
    fn compares_two_projects() {
        let r = run("mapbox/earcut mapbox/earcut.hpp").unwrap();
        assert_eq!(r.command, Command::Compare { original: source("mapbox/earcut"), rewrite: source("mapbox/earcut.hpp") });
        assert_eq!((r.print, r.fail_at, r.full, r.color), (Format::Text, None, false, None));
        assert!(r.files.is_empty() && r.controls.is_empty());
    }

    #[test]
    fn takes_options_anywhere_and_in_both_forms() {
        let expected = run("--json a/b --fail-at 80 c/d --control e/f --control g/h --spec rfc.txt --full").unwrap();
        assert_eq!(run("a/b c/d --control=e/f --control=g/h --spec=rfc.txt --fail-at=80 --json --full").unwrap(), expected);
        assert_eq!(expected.controls, [source("e/f"), source("g/h")]);
        assert_eq!(expected.specs, [source("rfc.txt")]);
        assert_eq!((expected.print, expected.fail_at, expected.full), (Format::Json, Some(80), true));
    }

    #[test]
    fn a_folder_can_have_any_name() {
        let r = run("who when").unwrap_err();
        assert!(r.contains("candidate"), "{r}");
        for name in ["who", "when", "help", "version", "-"] {
            assert_eq!(run(&format!("a/b {name}")).unwrap().command, Command::Compare { original: source("a/b"), rewrite: source(name) });
            assert_eq!(
                run(&format!("-- {name} a/b")).unwrap().command,
                Command::Compare { original: source(name), rewrite: source("a/b") }
            );
        }
    }

    #[test]
    fn an_option_with_a_mistake_is_no_other_option() {
        assert_eq!(run("a b --md").unwrap().print, Format::Markdown);
        for (line, says) in [("a b --out=", "--out needs a value"), ("a b -o", "-o needs a value"), ("a b -o=x.md", "no option -o=x.md")] {
            let error = run(line).unwrap_err();
            assert!(error.contains(says), "{line}: {error}");
        }
    }

    #[test]
    fn the_name_of_a_file_says_its_format() {
        let r = run("a b -o report.html --out out/Gel.SVG -o x.json -o y.md -o z.txt").unwrap();
        let formats: Vec<_> = r.files.iter().map(|f| f.0).collect();
        assert_eq!(formats, [Format::Html, Format::Svg, Format::Json, Format::Markdown, Format::Text]);
        assert_eq!(r.files[1].1, "out/Gel.SVG");
        let error = run("a b -o report.pdf").unwrap_err();
        assert!(error.contains("report.pdf") && error.contains(".html"), "{error}");
    }

    #[test]
    fn lines_up_candidates() {
        let r = run("who us/rewrite one/x two/x three/x").unwrap();
        let candidates = ["one/x", "two/x", "three/x"].map(source).to_vec();
        assert_eq!(r.command, Command::Who { rewrite: source("us/rewrite"), candidates });
        assert!(run("who us/rewrite").unwrap_err().contains("candidate"));
    }

    #[test]
    fn helps() {
        for line in ["", "--help", "-h", "help", "a b --help"] {
            assert_eq!(run(line).unwrap().command, Command::Help, "{line}");
        }
        for line in ["--version", "-V", "version"] {
            assert_eq!(run(line).unwrap().command, Command::Version, "{line}");
        }
        for word in ["paternity mapbox/earcut mapbox/earcut.hpp", "--control", "--spec", "--json", "--fail-at", "who", "-o", "--full"] {
            assert!(HELP.contains(word), "{word}");
        }
        assert!(HELP.lines().all(|l| l.chars().count() <= 90));
    }

    #[test]
    fn explains_mistakes() {
        for (line, words) in [
            ("a/b", "two projects"),
            ("a/b c/d e/f", "two projects"),
            ("a/b c/d --jsn", "--jsn"),
            ("a/b c/d --fail-at", "--fail-at"),
            ("a/b c/d --fail-at 0", "1 to 99"),
            ("a/b c/d --fail-at 100", "1 to 99"),
            ("a/b c/d --fail-at x", "1 to 99"),
            ("a/b c/d --width 10", "--width"),
            ("a/b c/d --json=yes", "--json"),
            ("a/b ssh://x/y", "Only https"),
        ] {
            let error = run(line).expect_err(line);
            assert!(error.contains(words), "{line}: {error}");
        }
    }

    #[test]
    fn a_double_dash_ends_the_options() {
        let r = run("a -- --odd-folder").unwrap();
        assert_eq!(r.command, Command::Compare { original: source("a"), rewrite: source("--odd-folder") });
    }

    #[test]
    fn colors_and_width() {
        assert_eq!(run("a b --no-color").unwrap().color, Some(false));
        assert_eq!(run("a b --color").unwrap().color, Some(true));
        assert_eq!(run("a b --width 72").unwrap().width, Some(72));
    }

    #[test]
    fn when_takes_a_rewrite_and_an_original() {
        let r = run("when us/port them/lib --json").unwrap();
        assert_eq!(r.command, Command::When { rewrite: source("us/port"), original: source("them/lib") });
        assert!(run("when us/port").unwrap_err().contains("Give the rewrite and the original"));
        assert!(run("when us/port a/b c/d").is_err());
        assert!(run("when us/port them/lib@v2").unwrap_err().contains("Leave out the version"));
        assert!(run("when us/port them/lib --fail-at 80").is_err());
        // The rewrite can have one.
        assert!(run("when us/port@v3 them/lib:src").is_ok());
        // A project can have this name too.
        assert_eq!(run("-- when who").unwrap().command, Command::Compare { original: source("when"), rewrite: source("who") });
    }
}
