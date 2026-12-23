//! The world outside: folders, files and git.
//!
//! Nothing from a project is ever run, and nothing from a remote repository is written to disk
//! as a file: git fetches into a bare repository in a temporary folder, and the files are read
//! from its object store.

use paternity::excerpt::clean;
use paternity::session::{Host, Opened};
use paternity::source::{Remote, Source};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, BufReader, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What git may use. A user can tell git to replace https with ssh, so that is fine too.
const PROTOCOLS: &[&str] = &["https", "ssh"];
/// Folders that are never a project's own code, and can be huge.
const SKIPPED: [&str; 8] = [".git", ".hg", ".svn", "node_modules", ".venv", "venv", "__pycache__", ".tox"];
const MAX_DEPTH: usize = 100;
const MAX_FILES: usize = 1_000_000;

#[derive(Default)]
pub struct Native {
    last: Last,
}

#[derive(Default)]
enum Last {
    #[default]
    None,
    Folder(Vec<PathBuf>, u64),
    Repository(Repository),
}

impl Host for Native {
    fn open(&mut self, source: &Source, most: u64) -> Result<Opened, String> {
        let path = Path::new(&source.text);
        if path.exists() {
            let (opened, files) = folder(path).map_err(|e| format!("{} can't be read: {e}.", clean(&source.text)))?;
            self.last = Last::Folder(files, most);
            return Ok(opened);
        }
        let Some(remote) = &source.remote else {
            return Err(format!("There is no folder {}.", clean(&source.text)));
        };
        if std::io::stderr().is_terminal() {
            eprintln!("Fetching {}", clean(&remote.name));
        }
        let repository = Repository::fetch(remote, PROTOCOLS, most)?;
        let opened = repository.opened.clone();
        self.last = Last::Repository(repository);
        Ok(opened)
    }

    fn read(&mut self, files: &[usize]) -> Result<Vec<Option<Vec<u8>>>, String> {
        match &mut self.last {
            Last::None => Err("No project is open.".into()),
            Last::Folder(paths, most) => Ok(files.iter().map(|i| read_file(paths.get(*i)?, *most)).collect()),
            Last::Repository(r) => r.read(files),
        }
    }

    fn tags(&mut self, source: &Source) -> Result<Vec<String>, String> {
        source.remote.as_ref().map_or_else(|| Err("Only a repository on the web has tags.".into()), |remote| tags(remote, PROTOCOLS))
    }

    fn write(&mut self, file: &str, bytes: &[u8]) -> Result<(), String> {
        // Better than to replace somebody's README.md.
        if fs::metadata(file).is_ok_and(|m| m.is_file()) && !is_report(file) {
            return Err(format!("{} exists and is not a report of paternity. Choose another name.", clean(file)));
        }
        fs::write(file, bytes).map_err(|e| format!("{} can't be written: {e}.", clean(file)))
    }
}

fn is_report(file: &str) -> bool {
    let start = read_file(Path::new(file), u64::MAX).unwrap_or_default();
    let start = String::from_utf8_lossy(&start[..start.len().min(2000)]).into_owned();
    start.trim().is_empty() || paternity::session::MARKS.iter().any(|m| start.contains(m))
}

/// At most `most` bytes, in case the file grew. Larger ones are left out.
fn read_file(path: &Path, most: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path).ok()?.take(most.saturating_add(1)).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= most).then_some(bytes)
}

/// Lists a folder, or a single file. Links in it are not followed.
fn folder(root: &Path) -> std::io::Result<(Opened, Vec<PathBuf>)> {
    let name = name_of(root)?;
    let metadata = fs::metadata(root)?;
    if !metadata.is_dir() {
        let file = root.file_name().unwrap_or(OsStr::new("file")).to_string_lossy().into_owned();
        return Ok((Opened { name, commit: None, files: vec![(file, metadata.len())] }, vec![root.to_path_buf()]));
    }
    let mut found: Vec<(String, u64, PathBuf)> = Vec::new();
    let mut open: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];
    while let Some((dir, prefix, depth)) = open.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            // Only the folder that was asked for has to be readable.
            Err(e) if depth == 0 => return Err(e),
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            let file = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            if kind.is_dir() {
                // Tools that build things mark the folders of their results.
                if depth < MAX_DEPTH && !SKIPPED.contains(&file.as_str()) && !path.join("CACHEDIR.TAG").exists() {
                    open.push((path, format!("{prefix}{file}/"), depth + 1));
                }
            } else if kind.is_file()
                && let Ok(m) = entry.metadata()
            {
                found.push((format!("{prefix}{file}"), m.len(), path));
            }
        }
        if found.len() > MAX_FILES {
            return Err(std::io::Error::other("it holds more than a million files"));
        }
    }
    found.sort();
    let files = found.iter().map(|f| (f.0.clone(), f.1)).collect();
    Ok((Opened { name, commit: None, files }, found.into_iter().map(|f| f.2).collect()))
}

/// What to call a folder in the report. Of an absolute path only the end, because the rest says
/// more about the user than about the project.
fn name_of(root: &Path) -> std::io::Result<String> {
    use std::path::Component::{CurDir, Normal, ParentDir};
    let whole = fs::canonicalize(root)?;
    let last = whole.file_name().map_or("project".into(), |n| n.to_string_lossy().into_owned());
    let typed: Vec<_> = root.components().skip_while(|c| matches!(c, CurDir | ParentDir)).collect();
    if root.is_absolute() || typed.is_empty() || !typed.iter().all(|c| matches!(c, Normal(_))) {
        return Ok(last);
    }
    Ok(typed.iter().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"))
}

/// All tags of a repository.
fn tags(remote: &Remote, protocols: &[&str]) -> Result<Vec<String>, String> {
    let dir = Temporary::new().map_err(|e| format!("There is no place for a temporary folder: {e}."))?;
    git(&dir.0, protocols, &["init", "--quiet", "--bare", "--template="])?;
    let list = git(&dir.0, protocols, &["ls-remote", "--quiet", "--tags", "--refs", "--", &remote.url]).map_err(|e| explain(remote, &e))?;
    let list = String::from_utf8_lossy(&list).into_owned();
    Ok(list.lines().filter_map(|l| l.split_once("\trefs/tags/")).map(|(_, tag)| tag.to_string()).collect())
}

/// A folder that is removed when it is no longer needed.
struct Temporary(PathBuf);

impl Temporary {
    fn new() -> std::io::Result<Temporary> {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        for n in 0..100 {
            let path = std::env::temp_dir().join(format!("paternity-{}-{:x}", std::process::id(), time + n));
            // Fails if anything has this name already, so nobody can put a trap there.
            match builder.create(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                result => return result.map(|()| Temporary(path)),
            }
        }
        Err(std::io::Error::other("no free name for a temporary folder"))
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// One commit of a repository, in a bare repository of our own.
struct Repository {
    dir: Temporary,
    opened: Opened,
    hashes: Vec<String>,
}

impl Repository {
    fn fetch(remote: &Remote, protocols: &[&str], most: u64) -> Result<Repository, String> {
        let dir = Temporary::new().map_err(|e| format!("There is no place for a temporary folder: {e}."))?;
        let git = |args: &[&str]| git(&dir.0, protocols, args);
        git(&["init", "--quiet", "--bare", "--template="])?;
        // Files of this size or more stay on the server.
        let filter = format!("--filter=blob:limit={}", most.saturating_add(1));
        let reference = remote.reference.as_deref().unwrap_or("HEAD");
        let options = ["fetch", "--quiet", "--depth=1", "--no-tags", "--no-recurse-submodules", &filter, "--"];
        git(&[&options[..], &[&remote.url, reference]].concat()).map_err(|e| explain(remote, &e))?;
        let commit = text(git(&["rev-parse", "--verify", "FETCH_HEAD^{commit}"])?);

        // Asking for a file that stayed on the server is an error, so this lists what is here.
        let here = git(&["cat-file", "--batch-all-objects", "--unordered", "--batch-check=%(objecttype) %(objectname) %(objectsize)"])?;
        let here = String::from_utf8_lossy(&here).into_owned();
        let sizes: HashMap<&str, u64> = here
            .lines()
            .filter_map(|l| l.strip_prefix("blob ")?.split_once(' '))
            .filter_map(|(hash, size)| Some((hash, size.parse().ok()?)))
            .collect();
        let list = git(&["ls-tree", "-r", "-z", "--full-tree", "FETCH_HEAD"])?;
        let mut all: Vec<(String, String)> = Vec::new();
        for entry in list.split(|b| *b == 0) {
            let entry = String::from_utf8_lossy(entry);
            let Some((about, path)) = entry.split_once('\t') else { continue };
            // Plain files. Links and submodules lead elsewhere.
            if let ["100644" | "100755" | "100664", "blob", hash] = about.split(' ').collect::<Vec<_>>()[..] {
                all.push((path.to_string(), hash.to_string()));
            }
        }
        if let Some(folder) = &remote.folder {
            all = inside(all, folder);
            if all.iter().all(|(path, _)| path.starts_with("../")) {
                return Err(format!("There is no folder {folder} in {}.", remote.url));
            }
        }
        all.sort();
        let size = |hash: &String| sizes.get(hash.as_str()).copied().unwrap_or(u64::MAX);
        let files = all.iter().map(|(path, hash)| (path.clone(), size(hash))).collect();
        let opened = Opened { name: remote.name.clone(), commit: Some(commit), files };
        Ok(Repository { dir, opened, hashes: all.into_iter().map(|f| f.1).collect() })
    }

    fn read(&mut self, files: &[usize]) -> Result<Vec<Option<Vec<u8>>>, String> {
        let here = |i: &usize| self.opened.files.get(*i).is_some_and(|f| f.1 != u64::MAX);
        let mut child = command(&self.dir.0, &[], &["cat-file", "--batch", "--buffer"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| missing(&e))?;
        let ask: String = files.iter().filter(|i| here(i)).map(|i| format!("{}\n", self.hashes[*i])).collect();
        let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
        let result = std::thread::scope(|s| {
            // Written on the side, because git answers before it has read all questions.
            s.spawn(move || stdin.map(|mut i| i.write_all(ask.as_bytes())));
            let mut answers = BufReader::new(stdout?);
            files.iter().map(|i| if here(i) { answer(&mut answers).map(Some) } else { Some(None) }).collect::<Option<Vec<_>>>()
        });
        let _ = child.wait();
        result.ok_or_else(|| "git stopped while reading the files.".into())
    }

    #[cfg(test)]
    fn folder(&self) -> &Path {
        &self.dir.0
    }
}

/// One file as `cat-file` writes it: a line with the hash, the type and the size, and then the bytes.
fn answer(from: &mut impl BufRead) -> Option<Vec<u8>> {
    let mut line = String::new();
    from.read_line(&mut line).ok()?;
    let size: u64 = line.trim_end().rsplit(' ').next()?.parse().ok()?;
    let mut bytes = Vec::new();
    from.take(size + 1).read_to_end(&mut bytes).ok()?;
    (bytes.pop()? == b'\n' && bytes.len() as u64 == size).then_some(bytes)
}

/// The files of one folder, and what the repository says about itself at the top.
fn inside(all: Vec<(String, String)>, folder: &str) -> Vec<(String, String)> {
    let (mut mine, mut top) = (Vec::new(), Vec::new());
    for (path, hash) in all {
        match path.strip_prefix(folder).map(|rest| rest.strip_prefix('/')) {
            Some(Some(rest)) => mine.push((rest.to_string(), hash)),
            // The "folder" is a file.
            Some(None) if path == folder => mine.push((path.rsplit('/').next().unwrap_or(&path).to_string(), hash)),
            _ if !path.contains('/') => top.push((path, hash)),
            _ => {}
        }
    }
    let starts = |path: &str, with: &[&str]| with.iter().any(|w| path.to_lowercase().starts_with(w));
    const LICENCES: [&str; 5] = ["license", "licence", "copying", "copyright", "notice"];
    let licensed = mine.iter().any(|f| starts(&f.0, &LICENCES));
    top.retain(|f| starts(&f.0, &["readme"]) || (!licensed && starts(&f.0, &LICENCES)));
    mine.extend(top.into_iter().map(|(path, hash)| (format!("../{path}"), hash)));
    mine
}

/// Git with nothing of the surroundings that could change what it does, and nothing that runs
/// code or asks questions.
fn command(dir: &Path, protocols: &[&str], args: &[&str]) -> Command {
    let mut c = Command::new("git");
    c.arg("--git-dir").arg(dir);
    for setting in [
        "protocol.allow=never",
        "core.hooksPath=/dev/null",
        "core.fsmonitor=false",
        "core.askPass=",
        "credential.interactive=false",
        "gc.auto=0",
        "maintenance.auto=false",
        "http.lowSpeedLimit=1000",
        "http.lowSpeedTime=60",
    ] {
        c.args(["-c", setting]);
    }
    for p in protocols {
        c.arg("-c").arg(format!("protocol.{p}.allow=always"));
    }
    for name in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_NAMESPACE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_ALLOW_PROTOCOL",
        "GIT_PROTOCOL_FROM_USER",
        "GIT_TRACE",
    ] {
        c.env_remove(name);
    }
    c.envs([("GIT_TERMINAL_PROMPT", "0"), ("GIT_ASKPASS", ""), ("SSH_ASKPASS", ""), ("GIT_NO_LAZY_FETCH", "1"), ("LC_ALL", "C")]);
    c.args(args);
    c
}

fn git(dir: &Path, protocols: &[&str], args: &[&str]) -> Result<Vec<u8>, String> {
    let out = command(dir, protocols, args).stdin(Stdio::null()).output().map_err(|e| missing(&e))?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    let last = said.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("it gave no reason");
    // The first line often says more than the last.
    let first = said.lines().map(str::trim).find(|l| l.starts_with("fatal:") || l.starts_with("error:")).unwrap_or(last);
    Err(clean(first))
}

fn missing(e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::NotFound {
        return "Git is needed to fetch a repository. Install it, or give folders instead.".into();
    }
    format!("Git can't be started: {e}.")
}

/// Git's messages say what failed inside git. This says what to do about it.
fn explain(remote: &Remote, message: &str) -> String {
    let says = |s: &str| message.to_lowercase().contains(s);
    let url = &remote.url;
    if says("remote ref") || says("not our ref") || says("unadvertised object") {
        let reference = remote.reference.as_deref().unwrap_or("HEAD");
        format!("{url} has no branch, tag or full commit hash {reference}.")
    } else if says("username") || says("authentication") || says("not found") || says("prompts disabled") {
        format!("{url} does not exist, or it is private. Clone a private repository and give the folder instead.")
    } else if says("git is needed") || says("can't be started") {
        message.to_string()
    } else {
        format!("{url} can't be fetched. Git says: {message}")
    }
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8_lossy(&bytes).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A folder that goes away with the test.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let dir = std::env::temp_dir().join(format!("paternity-test-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }
        fn put(&self, path: &str, text: &str) -> &Self {
            let file = self.0.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
            self
        }
        fn path(&self) -> &str {
            self.0.to_str().unwrap()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn open(host: &mut Native, path: &str) -> Result<Vec<(String, String)>, String> {
        let opened = host.open(&Source::parse(path).unwrap(), 1_500_000)?;
        let all: Vec<usize> = (0..opened.files.len()).collect();
        let bytes = host.read(&all)?;
        let text = |b: Option<Vec<u8>>| b.map_or("unreadable".into(), |b| String::from_utf8_lossy(&b).into_owned());
        Ok(opened.files.into_iter().map(|f| f.0).zip(bytes.into_iter().map(text)).collect())
    }

    #[test]
    fn lists_a_folder_in_a_stable_order() {
        let dir = Scratch::new("list");
        dir.put("b.c", "2")
            .put("a/z.c", "1")
            .put("a-b.c", "3")
            .put(".git/config", "x")
            .put("a/node_modules/m/i.js", "y")
            .put(".hidden.py", "4");
        let files = open(&mut Native::default(), dir.path()).unwrap();
        let expected = [(".hidden.py", "4"), ("a-b.c", "3"), ("a/z.c", "1"), ("b.c", "2")];
        assert_eq!(files, expected.map(|(a, b)| (a.to_string(), b.to_string())));
    }

    #[test]
    fn one_file_is_a_project_too() {
        let dir = Scratch::new("file");
        dir.put("only.c", "int x;");
        let path = dir.0.join("only.c");
        assert_eq!(open(&mut Native::default(), path.to_str().unwrap()).unwrap(), [("only.c".to_string(), "int x;".to_string())]);
    }

    #[test]
    fn a_name_says_nothing_about_the_user() {
        let dir = Scratch::new("name");
        dir.put("code/a.c", "x");
        let name = |p: &Path| folder(p).unwrap().0.name;
        assert_eq!(name(&dir.0.join("code")), "code");
        assert_eq!(name(&dir.0.join("code/../code")), "code");
        assert_eq!(name(Path::new("src")), "src");
        assert_eq!(name(Path::new("./src/")), "src");
        assert_eq!(name(Path::new("bench/../src")), "src");
        assert_eq!(name(Path::new(".")), std::env::current_dir().unwrap().file_name().unwrap().to_str().unwrap());
    }

    #[test]
    fn a_folder_that_is_not_there() {
        let e = open(&mut Native::default(), "./not/here").unwrap_err();
        assert!(e.contains("./not/here"), "{e}");
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_links_out_of_the_folder() {
        let dir = Scratch::new("links");
        let secret = Scratch::new("secret");
        secret.put("key.py", "secret");
        dir.put("a.py", "fine");
        std::os::unix::fs::symlink(secret.0.join("key.py"), dir.0.join("link.py")).unwrap();
        std::os::unix::fs::symlink(&secret.0, dir.0.join("folder")).unwrap();
        std::os::unix::fs::symlink(&dir.0, dir.0.join("loop")).unwrap();
        assert_eq!(open(&mut Native::default(), dir.path()).unwrap(), [("a.py".to_string(), "fine".to_string())]);
        // The user may name a link: it is their own.
        assert_eq!(open(&mut Native::default(), dir.0.join("folder").to_str().unwrap()).unwrap().len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn pipes_and_unreadable_files_do_not_stop_it() {
        let dir = Scratch::new("pipe");
        dir.put("a.py", "fine");
        assert!(std::process::Command::new("mkfifo").arg(dir.0.join("pipe.py")).status().unwrap().success());
        assert_eq!(open(&mut Native::default(), dir.path()).unwrap().len(), 1);
    }

    #[test]
    fn writes_and_explains() {
        let dir = Scratch::new("write");
        let file = dir.0.join("r.txt");
        Native::default().write(file.to_str().unwrap(), b"x").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"x");
        let e = Native::default().write(dir.0.join("no/r.txt").to_str().unwrap(), b"x").unwrap_err();
        assert!(e.contains("r.txt"), "{e}");
        // Somebody's own file stays. A report may be replaced.
        dir.put("README.md", "# My project\n").put("old.json", "{\n  \"paternity\": \"0.1.0\",");
        assert!(Native::default().write(dir.0.join("README.md").to_str().unwrap(), b"x").unwrap_err().contains("not a report"));
        assert_eq!(fs::read(dir.0.join("README.md")).unwrap(), b"# My project\n");
        Native::default().write(dir.0.join("old.json").to_str().unwrap(), b"new").unwrap();
        assert_eq!(fs::read(dir.0.join("old.json")).unwrap(), b"new");
    }

    /// Runs git to prepare a repository for a test.
    fn git(dir: &Path, args: &[&str]) -> String {
        let out = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "init.defaultBranch=main"])
            .args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    /// A repository on this disk, which only tests may fetch.
    fn repository(dir: &Scratch) -> Remote {
        dir.put("src/a.c", "int a;").put("README.md", "about").put("big.bin", &"x".repeat(2_000_000)).put("pkg/core/k.c", "int k;");
        dir.put("pkg/core/LICENSE.txt", "inner");
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/passwd", dir.0.join("src/passwd.c")).unwrap();
        git(&dir.0, &["init", "-q"]);
        git(&dir.0, &["config", "uploadpack.allowFilter", "true"]);
        git(&dir.0, &["add", "-A"]);
        git(&dir.0, &["commit", "-qm", "one"]);
        Remote { url: format!("file://{}", dir.path()), reference: None, folder: None, name: "t/t".into() }
    }

    fn fetched(remote: &Remote) -> Result<(Opened, Vec<String>), String> {
        let mut r = Repository::fetch(remote, &["file"], 1_500_000)?;
        let all: Vec<usize> = (0..r.opened.files.len()).collect();
        let text = |b: Option<Vec<u8>>| b.map_or("stayed on the server".into(), |b| String::from_utf8(b).unwrap());
        Ok((r.opened.clone(), r.read(&all)?.into_iter().map(text).collect()))
    }

    #[test]
    fn reads_a_repository_without_a_checkout() {
        let dir = Scratch::new("repo");
        let remote = repository(&dir);
        let (opened, texts) = fetched(&remote).unwrap();
        let paths: Vec<&str> = opened.files.iter().map(|f| f.0.as_str()).collect();
        // The link is not in the list.
        assert_eq!(paths, ["README.md", "big.bin", "pkg/core/LICENSE.txt", "pkg/core/k.c", "src/a.c"]);
        assert_eq!(texts, ["about", "stayed on the server", "inner", "int k;", "int a;"]);
        assert_eq!((opened.files[0].1, opened.files[1].1), (5, u64::MAX));
        assert_eq!(opened.commit.unwrap(), git(&dir.0, &["rev-parse", "HEAD"]));
        assert_eq!(opened.name, "t/t");
    }

    #[test]
    fn reads_a_branch_a_tag_a_commit_and_a_folder() {
        let dir = Scratch::new("refs");
        let mut remote = repository(&dir);
        let first = git(&dir.0, &["rev-parse", "HEAD"]);
        git(&dir.0, &["tag", "-am", "x", "v1"]);
        git(&dir.0, &["checkout", "-qb", "feature/x"]);
        dir.put("src/a.c", "int changed;");
        git(&dir.0, &["commit", "-qam", "two"]);
        git(&dir.0, &["checkout", "-q", "main"]);
        let text_of = |remote: &Remote| fetched(remote).unwrap().1.pop().unwrap();
        for (reference, expected) in [("feature/x", "int changed;"), ("v1", "int a;"), (first.as_str(), "int a;")] {
            remote.reference = Some(reference.into());
            assert_eq!(text_of(&remote), expected, "{reference}");
        }
        remote.reference = Some("nope".into());
        assert!(fetched(&remote).unwrap_err().contains("nope"));
        remote.reference = None;
        remote.folder = Some("pkg/core".into());
        let paths: Vec<String> = fetched(&remote).unwrap().0.files.into_iter().map(|f| f.0).collect();
        // The readme of the whole repository still says something about the folder. Its own licence comes first.
        assert_eq!(paths, ["../README.md", "LICENSE.txt", "k.c"]);
        remote.folder = Some("pkg/nope".into());
        assert!(fetched(&remote).unwrap_err().contains("pkg/nope"));
    }

    #[test]
    fn lists_tags() {
        let dir = Scratch::new("tags");
        let remote = repository(&dir);
        assert_eq!(tags(&remote, &["file"]).unwrap(), [""; 0]);
        git(&dir.0, &["tag", "-am", "x", "v1.0"]);
        git(&dir.0, &["tag", "pkg/v2"]);
        assert_eq!(tags(&remote, &["file"]).unwrap(), ["pkg/v2", "v1.0"]);
        assert!(tags(&remote, PROTOCOLS).is_err());
    }

    #[test]
    fn nothing_is_left_behind() {
        let dir = Scratch::new("clean");
        let remote = repository(&dir);
        let r = Repository::fetch(&remote, &["file"], 100).unwrap();
        let place = r.folder().to_path_buf();
        assert!(place.exists());
        drop(r);
        assert!(!place.exists());
        let missing = Remote { url: format!("file://{}/gone", dir.path()), ..remote };
        assert!(Repository::fetch(&missing, &["file"], 100).is_err());
    }

    #[test]
    fn only_https_is_fetched() {
        let dir = Scratch::new("schemes");
        let remote = repository(&dir);
        assert!(Repository::fetch(&remote, PROTOCOLS, 100).is_err());
        let helper = Remote { url: "ext::sh -c touch%20/tmp/owned".into(), ..remote };
        assert!(Repository::fetch(&helper, PROTOCOLS, 100).is_err());
    }
}
