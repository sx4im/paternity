//! Where a project comes from: a folder, or a git repository on the web.

use crate::excerpt::{clean, visible};

/// A project on the command line. Only the program that reads it can tell whether a folder exists,
/// so a text that could be both keeps both readings. If both are true, nobody may guess.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// As typed.
    pub text: String,
    /// Whether it could be the name of a folder. A link never is.
    pub folder: bool,
    /// What it means on the web.
    pub remote: Option<Remote>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    /// Always starts with `https://`, and holds no user name or password.
    pub url: String,
    /// Branch, tag or full commit hash.
    pub reference: Option<String>,
    /// Only this folder of the repository.
    pub folder: Option<String>,
    /// For the report, as in `owner/repo@v2:src`.
    pub name: String,
}

impl Source {
    pub fn parse(text: &str) -> Result<Source, String> {
        if text.is_empty() {
            return Err("A project is a folder, owner/repo on GitHub, or an https link to a git repository.".into());
        }
        if text.chars().any(|c| visible(c) != c) {
            return Err(format!("There are control characters in {:?}.", clean(text)));
        }
        let remote = match text.split_once("://") {
            Some(("https" | "http", rest)) => Some(link(rest)?),
            Some(_) => return Err(ONLY_HTTPS.into()),
            None if is_path(text) => None,
            None if HOSTS.iter().any(|h| text.starts_with(&format!("{h}/"))) => Some(link(text)?),
            None => short(text)?,
        };
        Ok(Source { text: text.to_string(), folder: !text.contains("://"), remote })
    }
}

impl Remote {
    /// What to do about an error of git. Its own messages say what failed inside git, or what the server wants to say.
    pub fn explain(&self, message: &str) -> String {
        let message = clean(message);
        let says = |s: &str| message.to_lowercase().contains(s);
        let url = &self.url;
        if says("remote ref") || says("not our ref") || says("unadvertised object") {
            let reference = self.reference.as_deref().unwrap_or("HEAD");
            format!("{url} has no branch, tag or full commit hash {reference}.")
        } else if says("username") || says("get password") || says("authentication") || says("not found") || says("prompts disabled") {
            format!("{url} does not exist, or it is private. Clone a private repository and give the folder instead.")
        } else if says("far too many files") {
            format!("{url} lists far too many files.")
        } else if says("far too long") {
            format!("{url} takes far too long. Clone it and give the folder instead.")
        } else if says("git is needed") || says("can't be started") || says("git stopped") {
            message
        } else {
            format!("{url} can't be fetched. Git says: {message}")
        }
    }

    /// The same project at a tag that its server told us about.
    pub fn at(&self, tag: &str) -> Option<Source> {
        let repo = &self.name[..self.name.find(['@', ':']).unwrap_or(self.name.len())];
        let remote = remote(self.url.clone(), repo, Some(tag), self.folder.as_deref()).ok()?;
        Some(Source { text: remote.name.clone(), folder: false, remote: Some(remote) })
    }
}

/// Doesn't repeat the link, because it can hold a password.
const ONLY_HTTPS: &str = "Only https links are fetched. Clone it and give the folder instead.";

const HOSTS: [&str; 5] = ["github.com", "www.github.com", "gitlab.com", "codeberg.org", "bitbucket.org"];

/// Whether a text can only be a path.
fn is_path(text: &str) -> bool {
    text.starts_with(['.', '/', '~', '-']) || text.contains('\\')
}

/// `owner/repo`, `owner/repo@ref`, `owner/repo:folder` or `owner/repo@ref:folder`.
fn short(text: &str) -> Result<Option<Remote>, String> {
    let (repo, reference, folder) = suffix(text);
    let Some((owner, name)) = repo.split_once('/') else {
        // `git@host:path` and `helper::address` mean something to git, and nothing good here.
        if text.contains("::") || (reference.is_some() && folder.is_some()) {
            return Err(ONLY_HTTPS.into());
        }
        return Ok(None);
    };
    if name.contains('/') || !segment(owner) || !segment(name) {
        return Ok(None);
    }
    remote(format!("https://github.com/{repo}"), repo, reference, folder).map(Some)
}

/// Splits off `@ref` and `:folder`.
fn suffix(text: &str) -> (&str, Option<&str>, Option<&str>) {
    let end = text.find(['@', ':']).unwrap_or(text.len());
    let (repo, rest) = text.split_at(end);
    let (reference, folder) = match rest.split_once(':') {
        Some((before, folder)) => (before, Some(folder)),
        None => (rest, None),
    };
    (repo, reference.strip_prefix('@'), folder)
}

/// A link without its scheme.
fn link(text: &str) -> Result<Remote, String> {
    let text = text.split(['?', '#']).next().unwrap_or("");
    let (host, path) = text.split_once('/').unwrap_or((text, ""));
    if host.contains('@') {
        return Err("Links with a user name or a password in them are not accepted. Clone it and give the folder instead.".into());
    }
    let (domain, port) = host.split_once(':').unwrap_or((host, "443"));
    if !segment(domain) || port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("{host:?} is not the name of a server."));
    }
    let host = host.strip_prefix("www.").unwrap_or(host);
    let (path, reference, folder) = suffix(path);
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    if let Some(odd) = parts.iter().find(|p| !segment(p) && **p != "-") {
        return Err(format!("{odd:?} can't be a part of a link to a repository."));
    }
    // How many parts name the repository, and what follows it.
    let forge = HOSTS.contains(&host) && host != "gitlab.com";
    let length = if forge { 2 } else { parts.iter().position(|p| *p == "-").unwrap_or(parts.len()) };
    if parts.len() < length.max(1) || (HOSTS.contains(&host) && length < 2) {
        return Err(format!("https://{host}/{path} is not a link to a repository."));
    }
    let repo = parts[..length].join("/");
    let rest = match &parts[length..] {
        ["-", rest @ ..] => rest,
        rest => rest,
    };
    let (branch, inside) = match rest {
        ["tree" | "blob", branch, inside @ ..] => (Some(*branch), inside),
        ["commit", at] | ["releases", "tag", at] => (Some(*at), &[][..]),
        ["src", "branch" | "tag" | "commit", branch, inside @ ..] => (Some(*branch), inside),
        ["src", branch, inside @ ..] if host == "bitbucket.org" => (Some(*branch), inside),
        _ => (None, &[][..]),
    };
    let inside = inside.join("/");
    let folder = folder.or(Some(inside.as_str()).filter(|f| !f.is_empty()));
    remote(format!("https://{host}/{repo}"), &repo, reference.or(branch), folder)
}

fn remote(url: String, repo: &str, reference: Option<&str>, folder: Option<&str>) -> Result<Remote, String> {
    let mut name = repo.strip_suffix(".git").unwrap_or(repo).to_string();
    if let Some(r) = reference {
        if !is_reference(r) {
            return Err(format!("{r:?} can't be a branch, a tag or a commit."));
        }
        name = format!("{name}@{r}");
    }
    let folder = folder.map(|f| f.trim_end_matches('/'));
    if let Some(f) = folder {
        if f.is_empty() || f.split('/').any(|p| matches!(p, "" | "." | "..")) {
            return Err(format!("{f:?} is not a folder inside the repository."));
        }
        name = format!("{name}:{f}");
    }
    Ok(Remote { url, reference: reference.map(String::from), folder: folder.map(String::from), name })
}

/// Part of a link. It can't be mistaken for an option or lead out of a folder.
fn segment(text: &str) -> bool {
    let fine = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'~' | b'+');
    !text.is_empty() && !text.starts_with('-') && !matches!(text, "." | "..") && text.bytes().all(fine)
}

/// What git accepts as the name of a branch or tag, and a little less.
fn is_reference(text: &str) -> bool {
    let fine = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/' | b'+' | b'@');
    text.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
        && text.bytes().all(fine)
        && !["..", "//", "@{", "/."].iter().any(|s| text.contains(s))
        && !text.ends_with(['/', '.'])
        && text.len() <= 250
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remote(text: &str) -> (String, String, String, String) {
        let r = Source::parse(text).unwrap().remote.unwrap_or_else(|| panic!("{text} is not a repository"));
        (r.url, r.reference.unwrap_or_default(), r.folder.unwrap_or_default(), r.name)
    }

    fn parts(url: &str, reference: &str, folder: &str, name: &str) -> (String, String, String, String) {
        (url.into(), reference.into(), folder.into(), name.into())
    }

    #[test]
    fn short_names_are_on_github() {
        let earcut = "https://github.com/mapbox/earcut.hpp";
        assert_eq!(remote("mapbox/earcut.hpp"), parts(earcut, "", "", "mapbox/earcut.hpp"));
        assert_eq!(remote("mapbox/earcut.hpp@v3.0"), parts(earcut, "v3.0", "", "mapbox/earcut.hpp@v3.0"));
        assert_eq!(remote("mapbox/earcut.hpp:include/x"), parts(earcut, "", "include/x", "mapbox/earcut.hpp:include/x"));
        assert_eq!(remote("a/b@feature/x:src/"), parts("https://github.com/a/b", "feature/x", "src", "a/b@feature/x:src"));
    }

    #[test]
    fn links_can_be_pasted() {
        assert_eq!(remote("https://github.com/a/b"), parts("https://github.com/a/b", "", "", "a/b"));
        assert_eq!(remote("https://github.com/a/b.git"), parts("https://github.com/a/b.git", "", "", "a/b"));
        assert_eq!(remote("github.com/a/b/"), parts("https://github.com/a/b", "", "", "a/b"));
        assert_eq!(remote("https://github.com/a/b/tree/v2/src/core"), parts("https://github.com/a/b", "v2", "src/core", "a/b@v2:src/core"));
        for page in ["releases/tag", "commit"] {
            assert_eq!(remote(&format!("https://github.com/a/b/{page}/v2")), parts("https://github.com/a/b", "v2", "", "a/b@v2"));
        }
        assert_eq!(remote("https://gitlab.com/a/b/-/commit/v2"), parts("https://gitlab.com/a/b", "v2", "", "a/b@v2"));
        assert_eq!(remote("https://github.com/a/b/releases"), parts("https://github.com/a/b", "", "", "a/b"));
        assert_eq!(remote("https://github.com/a/b?tab=readme#top"), parts("https://github.com/a/b", "", "", "a/b"));
        assert_eq!(remote("https://github.com/a/b/issues/3"), parts("https://github.com/a/b", "", "", "a/b"));
        assert_eq!(
            remote("https://gitlab.com/g/sub/p/-/tree/main/lib"),
            parts("https://gitlab.com/g/sub/p", "main", "lib", "g/sub/p@main:lib")
        );
        assert_eq!(remote("https://codeberg.org/a/b.git@v1"), parts("https://codeberg.org/a/b.git", "v1", "", "a/b@v1"));
        assert_eq!(remote("http://github.com/a/b").0, "https://github.com/a/b");
        let codeberg = "https://codeberg.org/a/b";
        for kind in ["branch", "tag", "commit"] {
            assert_eq!(remote(&format!("{codeberg}/src/{kind}/v1/x/y")), parts(codeberg, "v1", "x/y", "a/b@v1:x/y"));
        }
        assert_eq!(remote("https://codeberg.org/a/b/src/v1/x"), parts(codeberg, "", "", "a/b"));
        assert_eq!(remote("https://bitbucket.org/a/b/src/v1/x"), parts("https://bitbucket.org/a/b", "v1", "x", "a/b@v1:x"));
        assert_eq!(remote("https://git.example.org:8443/a/b").0, "https://git.example.org:8443/a/b");
    }

    #[test]
    fn paths_are_paths() {
        for text in [
            ".",
            "..",
            "./a/b",
            "../x",
            "/srv/code",
            "~/x",
            "folder",
            "a/b/c",
            "C:\\code\\x",
            "C:/code/x",
            "C:x",
            "a\\b",
            "a/..",
            "a/.",
            "a/-x",
            "a b/c",
            "a/b c",
            "a/",
            "--odd-folder",
            "spec.txt",
        ] {
            let s = Source::parse(text).unwrap();
            assert_eq!((s.text.as_str(), s.remote), (text, None));
        }
    }

    #[test]
    fn refuses_what_could_do_harm() {
        for text in [
            "",
            "ssh://host/x",
            "git@github.com:a/b",
            "file:///etc",
            "ext::sh -c whoami",
            "ftp://x/y",
            "https://",
            "https://github.com",
            "https://github.com/a",
            "https://user:secret@github.com/a/b",
            "a/b@--upload-pack=x",
            "a/b@-x",
            "a/b@x..y",
            "a/b@+x:y",
            "a/b@x y",
            "a/b@",
            "a/b:../../etc",
            "a/b:/etc",
            "https://ex\u{1b}ample.com/a/b",
            "https://github.com/a/b\nc",
            "https://-oProxyCommand=x/a/b",
            "https://ex ample.org/a/b",
            "https://example.org:/a/b",
            "https://example.org:80x/a/b",
            "https://../a/b",
            "https://github.com/a/-b",
            "https://github.com/../b",
            "https://github.com/a/b%20c",
        ] {
            let error = Source::parse(text).expect_err(text);
            assert!(!error.is_empty() && !error.contains('\u{1b}'), "{text:?}: {error}");
            assert!(!error.contains("secret"), "{error}");
        }
    }

    #[test]
    fn a_server_cannot_control_the_terminal() {
        let remote = Source::parse("a/b").unwrap().remote.unwrap();
        for message in ["remote error: \u{9b}2J\u{202e}x\u{1b}[31m", "Git can't be started: \u{9b}2J\u{202e}"] {
            let said = remote.explain(message);
            assert!(!said.contains(|c: char| c.is_control() || c == '\u{202e}'), "{said:?}");
        }
    }

    #[test]
    fn every_error_of_git_has_an_explanation() {
        let mut remote = Source::parse("a/b@v9").unwrap().remote.unwrap();
        for (said, want) in [
            ("fatal: couldn't find remote ref v9", "has no branch, tag or full commit hash v9."),
            ("fatal: remote error: upload-pack: not our ref 123", "has no branch, tag or full commit hash v9."),
            ("error: Server does not allow request for unadvertised object 123", "has no branch, tag or full commit hash v9."),
            ("fatal: could not read Username for 'https://github.com'", "does not exist, or it is private."),
            ("fatal: unable to get password from user", "does not exist, or it is private."),
            ("fatal: Authentication failed for 'https://github.com/a/b/'", "does not exist, or it is private."),
            ("remote: Repository not found.", "does not exist, or it is private."),
            ("fatal: terminal prompts disabled", "does not exist, or it is private."),
            ("The repository lists far too many files", "lists far too many files."),
            ("It takes far too long", "takes far too long."),
            ("fatal: unable to access: Could not resolve host", "can't be fetched. Git says: fatal: unable to access"),
        ] {
            let text = remote.explain(said);
            assert!(text.starts_with(&format!("https://github.com/a/b {want}")), "{said}: {text}");
        }
        for ours in ["Git is needed to fetch a project.", "Git can't be started.", "Git stopped without a message."] {
            assert_eq!(remote.explain(ours), ours);
        }
        remote.reference = None;
        assert!(remote.explain("remote ref").ends_with("hash HEAD."));
    }

    #[test]
    fn only_a_link_is_never_a_folder() {
        for (text, folder) in [("a/b", true), ("./a", true), ("github.com/a/b", true), ("https://github.com/a/b", false)] {
            assert_eq!(Source::parse(text).unwrap().folder, folder, "{text}");
        }
    }

    #[test]
    fn goes_to_a_tag() {
        let r = Source::parse("a/b:src/core").unwrap().remote.unwrap();
        let at = r.at("v1.2").unwrap();
        assert_eq!(at.text, "a/b@v1.2:src/core");
        assert_eq!(at.remote, Source::parse("a/b@v1.2:src/core").unwrap().remote);
        assert!(!at.folder, "whatever lies in this folder");
        // A server can send any name.
        for tag in ["", "-x", "--upload-pack=x", "a:b", "a b", "+x", "^x", "a..b", "x\n", "refs/../x"] {
            assert_eq!(r.at(tag), None, "{tag:?}");
        }
        assert_eq!(Source::parse("https://gitlab.com/a/b/c").unwrap().remote.unwrap().at("v1").unwrap().text, "a/b/c@v1");
    }
}
