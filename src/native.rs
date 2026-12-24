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
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// What git may use. A user can tell git to replace https with ssh, so that is fine too.
const PROTOCOLS: &[&str] = &["https", "ssh"];
/// Folders that hold no files of a project. All others are listed, so that the reports can say what was left out.
const SKIPPED: [&str; 3] = [".git", ".hg", ".svn"];
const MAX_FILES: usize = 1_000_000;
/// What git may say about a project, in bytes.
const MAX_LIST: u64 = 150_000_000;
const TOO_MANY: &str = "it lists far too many files";
/// How long git may work, alone and with a server. A repository of 6 MB can keep it busy for longer.
const ALONE: Duration = Duration::from_secs(5 * 60);
const WITH_SERVER: Duration = Duration::from_secs(30 * 60);
const TOO_SLOW: &str = "git takes far too long";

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
    async fn open(&mut self, source: &Source, most: u64) -> Result<Opened, String> {
        let path = Path::new(&source.text);
        if source.folder && path.exists() {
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

    async fn read(&mut self, files: &[usize]) -> Result<Vec<Option<Vec<u8>>>, String> {
        match &mut self.last {
            Last::None => Err("No project is open.".into()),
            Last::Folder(paths, most) => Ok(files.iter().map(|i| read_file(paths.get(*i)?, *most)).collect()),
            Last::Repository(r) => r.read(files),
        }
    }

    async fn tags(&mut self, source: &Source) -> Result<Vec<String>, String> {
        source.remote.as_ref().map_or_else(|| Err("Only a repository on the web has tags.".into()), |remote| tags(remote, PROTOCOLS))
    }

    async fn write(&mut self, file: &str, bytes: &[u8]) -> Result<(), String> {
        let path = Path::new(file);
        let failed = |e: std::io::Error| format!("{} can't be written: {e}.", clean(file));
        if through_a_link(path) {
            return Err(format!("{} goes through a link. Name the folder that it leads to.", clean(file)));
        }
        if let Ok(there) = fs::symlink_metadata(path) {
            if !there.is_file() || !is_report(path) {
                return Err(format!("{} exists and is not a report of paternity. Choose another name.", clean(file)));
            }
            fs::remove_file(path).map_err(failed)?;
        }
        // Fails if there is anything with this name, even a link to nothing.
        fs::File::create_new(path).and_then(|mut f| f.write_all(bytes)).map_err(failed)
    }
}

/// Whether a link in the current folder is on the way to a file. A project under test can bring one along, with the name `reports`.
fn through_a_link(file: &Path) -> bool {
    // On Windows this takes `..` by its text, as the system does. Elsewhere `a/..` goes to `a` first, which can be a link.
    let (Ok(here), Ok(file)) = (fs::canonicalize("."), std::path::absolute(file)) else { return false };
    let (mut at, mut rest, mut links) = (PathBuf::new(), file.parent().unwrap_or(&file).to_path_buf(), 0);
    // One step at a time, because a link of the user can lead to one of the project.
    while let Some(part) = rest.components().next() {
        let (next, after) = (at.join(part), rest.components().skip(1).collect::<PathBuf>());
        if let Ok(target) = fs::read_link(&next) {
            links += 1;
            if links > 40 || fs::canonicalize(&at).is_ok_and(|folder| folder.starts_with(&here)) {
                return true;
            }
            rest = target.join(after);
        } else {
            (at, rest) = (next, after);
        }
    }
    false
}

fn is_report(file: &Path) -> bool {
    let mut start = Vec::new();
    let read = fs::File::open(file).and_then(|f| f.take(200).read_to_end(&mut start));
    read.is_ok() && (start.is_empty() || paternity::session::STARTS.iter().any(|s| start.starts_with(s.as_bytes())))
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
        return Ok((Opened { fetched: false, name, commit: None, files: vec![(file, metadata.len())] }, vec![root.to_path_buf()]));
    }
    let mut found: Vec<(String, u64, PathBuf)> = Vec::new();
    let mut open = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = open.pop() {
        let entries: Vec<fs::DirEntry> = match fs::read_dir(&dir).and_then(Iterator::collect) {
            Ok(entries) => entries,
            Err(e) if prefix.is_empty() => return Err(e),
            // The slash at its end says that nobody could look into it.
            Err(_) => {
                found.push((prefix, 0, dir));
                continue;
            }
        };
        for entry in entries {
            let kind = entry.file_type().ok();
            let file = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            if kind.is_some_and(|k| k.is_dir()) {
                if !SKIPPED.contains(&file.as_str()) {
                    open.push((path, format!("{prefix}{file}/")));
                }
            } else if kind.is_none_or(|k| k.is_file()) {
                // Some folders tell only the names of their files. Reading those fails later, and the reports say so.
                found.push((format!("{prefix}{file}"), entry.metadata().map_or(0, |m| m.len()), path));
            }
        }
        if found.len() > MAX_FILES {
            return Err(std::io::Error::other("it holds more than a million files"));
        }
    }
    found.sort();
    let files = found.iter().map(|f| (f.0.clone(), f.1)).collect();
    Ok((Opened { fetched: false, name, commit: None, files }, found.into_iter().map(|f| f.2).collect()))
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
    let list = git(&dir.0, protocols, &["ls-remote", "--quiet", "--tags", "--refs", "--", &remote.url]).map_err(|e| remote.explain(&e))?;
    let list = String::from_utf8_lossy(&list).into_owned();
    Ok(list.lines().filter_map(|l| l.split_once("\trefs/tags/")).map(|(_, tag)| tag.to_string()).collect())
}

/// A folder that is removed when it is no longer needed.
struct Temporary(PathBuf);

impl Temporary {
    fn new() -> std::io::Result<Temporary> {
        #[cfg_attr(not(unix), allow(unused_mut))]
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
        remove(&self.0);
    }
}

fn remove(dir: &Path) {
    // On Windows, a program that has just ended can hold its folder a little longer, and a virus scanner a file.
    for wait in [0, 10, 100, 500] {
        std::thread::sleep(Duration::from_millis(wait));
        if fs::remove_dir_all(dir).is_ok() {
            break;
        }
        #[cfg(windows)]
        unprotect(dir);
    }
}

/// Git writes its packs read-only, and Windows can refuse to delete such files.
#[cfg(windows)]
#[allow(clippy::permissions_set_readonly_false)]
fn unprotect(dir: &Path) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(about) = entry.metadata() else { continue };
        if about.is_dir() {
            unprotect(&entry.path());
        } else if about.is_file() {
            let mut permissions = about.permissions();
            permissions.set_readonly(false);
            let _ = fs::set_permissions(entry.path(), permissions);
        }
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
        let (opened, hashes) = Repository::fetch_into(&dir.0, remote, protocols, most).map_err(|e| remote.explain(&e))?;
        Ok(Repository { dir, opened, hashes })
    }

    fn fetch_into(dir: &Path, remote: &Remote, protocols: &[&str], most: u64) -> Result<(Opened, Vec<String>), String> {
        let git_here = |args: &[&str]| git(dir, &[], args);
        git_here(&["init", "--quiet", "--bare", "--template="])?;
        // Files of this size or more stay on the server.
        let filter = format!("--filter=blob:limit={}", most.saturating_add(1));
        let reference = remote.reference.as_deref().unwrap_or("HEAD");
        let options = ["fetch", "--quiet", "--depth=1", "--no-tags", "--no-recurse-submodules", &filter, "--"];
        git(dir, protocols, &[&options[..], &[&remote.url, reference]].concat())?;
        let commit = text(git_here(&["rev-parse", "--verify", "FETCH_HEAD^{commit}"])?);
        let root = text(git_here(&["rev-parse", "--verify", "FETCH_HEAD^{tree}"])?);

        // Asking for a file that stayed on the server is an error, so this lists what is here.
        let check = "--batch-check=%(objecttype) %(objectname) %(objectsize)";
        let here = git_here(&["cat-file", "--batch-all-objects", "--unordered", check])?;
        let here = String::from_utf8_lossy(&here).into_owned();
        let sizes = |kind: &str| -> Vec<(&str, u64)> {
            let lines = here.lines().filter_map(|l| l.strip_prefix(kind)?.trim_start().split_once(' '));
            lines.filter_map(|(hash, size)| Some((hash, size.parse().ok()?))).collect()
        };
        let folders = sizes("tree");
        if folders.iter().map(|f| f.1).sum::<u64>() > MAX_LIST {
            return Err(TOO_MANY.into());
        }
        let hashes: Vec<&str> = folders.iter().map(|f| f.0).collect();
        let folders = hashes.iter().copied().zip(contents(dir, &hashes)?).collect();
        let mut all = list(&root, &folders)?;
        all.sort();
        let sizes: HashMap<&str, u64> = sizes("blob").into_iter().collect();
        let size = |hash: &String| sizes.get(hash.as_str()).copied().unwrap_or(u64::MAX);
        let files = all.iter().map(|(path, hash)| (path.clone(), size(hash))).collect();
        let opened = Opened { fetched: true, name: remote.name.clone(), commit: Some(commit), files };
        Ok((opened, all.into_iter().map(|f| f.1).collect()))
    }

    fn read(&mut self, files: &[usize]) -> Result<Vec<Option<Vec<u8>>>, String> {
        let here = |i: &usize| self.opened.files.get(*i).is_some_and(|f| f.1 != u64::MAX);
        let hashes: Vec<&str> = files.iter().filter(|i| here(i)).map(|i| self.hashes[*i].as_str()).collect();
        let mut texts = contents(&self.dir.0, &hashes)?.into_iter();
        Ok(files.iter().map(|i| if here(i) { texts.next() } else { None }).collect())
    }

    #[cfg(test)]
    fn folder(&self) -> &Path {
        &self.dir.0
    }
}

/// All plain files below a folder, with their hashes. A few folders that hold each other many times can stand for billions of
/// files, so this counts along.
fn list(root: &str, folders: &HashMap<&str, Vec<u8>>) -> Result<Vec<(String, String)>, String> {
    let (mut files, mut open, mut size) = (Vec::new(), vec![(String::new(), root.to_string())], 0);
    while let Some((above, hash)) = open.pop() {
        let mut rest = folders.get(hash.as_str()).ok_or("a folder in it is missing")?.as_slice();
        while !rest.is_empty() {
            let (mode, name, hash);
            (mode, name, hash, rest) = entry(rest, root.len() / 2).ok_or("a folder in it is broken")?;
            let path = above.clone() + &name;
            size += path.len() as u64 + 100;
            if size > MAX_LIST {
                return Err(TOO_MANY.into());
            }
            match mode & 0o170000 {
                0o040000 => open.push((path + "/", hash)),
                0o100000 => files.push((path, hash)),
                // A submodule. There is nothing to read here, but the reports name it.
                0o160000 => files.push((path + "/", hash)),
                // A link leads elsewhere.
                _ => {}
            }
        }
    }
    Ok(files)
}

/// The first entry of a folder, and what comes after it.
fn entry(folder: &[u8], length: usize) -> Option<(u32, String, String, &[u8])> {
    // The mode, a space, the name, a zero, and the hash in bytes.
    let zero = folder.iter().position(|b| *b == 0)?;
    let about = String::from_utf8_lossy(&folder[..zero]);
    let (mode, name) = about.split_once(' ').filter(|(mode, _)| mode.len() <= 6 && mode.bytes().all(|b| b.is_ascii_digit()))?;
    let (hash, rest) = folder[zero + 1..].split_at_checked(length)?;
    let digits = hash.iter().flat_map(|b| [b >> 4, b & 15]).filter_map(|n| char::from_digit(n.into(), 16));
    Some((u32::from_str_radix(mode, 8).ok()?, name.into(), digits.collect(), rest))
}

/// What git has under these hashes.
fn contents(dir: &Path, hashes: &[&str]) -> Result<Vec<Vec<u8>>, String> {
    let mut child = command(dir, &[], &["cat-file", "--batch", "--buffer"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| missing(&e))?;
    let (count, ask) = (hashes.len(), hashes.iter().flat_map(|h| [*h, "\n"]).collect::<String>());
    let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
    let result = in_time(&mut child, ALONE, move || {
        // Written on the side, because git answers before it has read all questions.
        std::thread::spawn(move || stdin.map(|mut i| i.write_all(ask.as_bytes())));
        let mut answers = BufReader::new(stdout?);
        (0..count).map(|_| answer(&mut answers)).collect::<Option<Vec<_>>>()
    })?;
    let _ = child.wait();
    result.ok_or_else(|| "git stopped while reading the files.".into())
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

/// Variables of git that stay: the user's own configuration, certificates and ssh. The others can
/// change what it reads, writes and trusts.
const KEPT: [&str; 7] = ["GIT_CONFIG_", "GIT_EXEC_PATH", "GIT_PROXY_SSL_", "GIT_SSH", "GIT_SSL_CA", "GIT_SSL_CERT", "GIT_SSL_KEY"];

/// Git that runs no code, asks no questions, and does its work in a folder of our own. What lies in
/// the current folder can be the work of somebody else, even a program with the name `git`.
fn command(dir: &Path, protocols: &[&str], args: &[&str]) -> Command {
    let mut c = Command::new("git");
    c.current_dir(dir).args(["--git-dir", "."]);
    for setting in [
        "protocol.allow=never",
        "core.hooksPath=/dev/null",
        "core.fsmonitor=false",
        "core.askPass=",
        "credential.interactive=false",
        "gc.auto=0",
        "maintenance.auto=false",
        "core.bigFileThreshold=32m",
        "http.lowSpeedLimit=1000",
        "http.lowSpeedTime=60",
    ] {
        c.args(["-c", setting]);
    }
    for p in protocols {
        c.arg("-c").arg(format!("protocol.{p}.allow=always"));
    }
    for (name, _) in std::env::vars_os() {
        // Windows doesn't mind lowercase.
        let upper = name.to_string_lossy().to_uppercase();
        if upper.starts_with("GIT_") && !KEPT.iter().any(|k| upper.starts_with(k)) {
            c.env_remove(name);
        }
    }
    c.envs([("GIT_TERMINAL_PROMPT", "0"), ("GIT_ASKPASS", ""), ("SSH_ASKPASS", ""), ("GIT_NO_LAZY_FETCH", "1"), ("LC_ALL", "C")]);
    // For one piece of memory. A server can send some hundred bytes that stand for gigabytes.
    c.env("GIT_ALLOC_LIMIT", "128m");
    c.args(args);
    c
}

fn git(dir: &Path, protocols: &[&str], args: &[&str]) -> Result<Vec<u8>, String> {
    let mut child = command(dir, protocols, args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| missing(&e))?;
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let limit = if protocols.is_empty() { ALONE } else { WITH_SERVER };
    let (list, whole, said) = in_time(&mut child, limit, move || {
        // Whoever writes to a pipe waits until somebody reads it.
        let said = std::thread::spawn(move || {
            let mut said = Vec::new();
            if let Some(mut err) = err {
                let _ = err.by_ref().take(100_000).read_to_end(&mut said);
                let _ = std::io::copy(&mut err, &mut std::io::sink());
            }
            said
        });
        let mut list = Vec::new();
        // This closes the pipe, so a git that has more to say stops.
        let whole = out.is_some_and(|out| out.take(MAX_LIST + 1).read_to_end(&mut list).is_ok());
        (list, whole, said.join().unwrap_or_default())
    })?;
    let status = child.wait().map_err(|e| format!("git stopped: {e}"))?;
    if list.len() as u64 > MAX_LIST {
        return Err(TOO_MANY.into());
    }
    if status.success() && whole {
        return Ok(list);
    }
    let said = String::from_utf8_lossy(&said).into_owned();
    let last = said.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("it gave no reason");
    // The first line often says more than the last.
    let first = said.lines().map(str::trim).find(|l| l.starts_with("fatal:") || l.starts_with("error:")).unwrap_or(last);
    Err(first.into())
}

/// Does work that waits for git. When the time is up, it stops git and waits no longer.
fn in_time<T: Send + 'static>(git: &mut Child, limit: Duration, work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    let (done, result) = mpsc::channel();
    std::thread::spawn(move || done.send(work()));
    result.recv_timeout(limit).map_err(|_| {
        stop(git);
        TOO_SLOW.into()
    })
}

/// Stops git with everything that it has started, which would go on without it. On Windows that can be the real git.
fn stop(git: &mut Child) {
    #[cfg(windows)]
    let _ = Command::new("taskkill").args(["/t", "/f", "/pid", &git.id().to_string()]).output();
    #[cfg(unix)]
    {
        let (all, mut below, mut seen) = (processes(), vec![git.id()], 0);
        while let Some(&parent) = below.get(seen) {
            let started = all.iter().filter(|(id, by)| *by == parent && !below.contains(id)).map(|p| p.0);
            below.extend(started.collect::<Vec<_>>());
            seen += 1;
        }
        // The standard library stops only what this program has started itself.
        let mut kill = Command::new("/bin/sh");
        let _ = kill.args(["-c", "kill -KILL \"$@\"", "sh"]).args(below.iter().map(u32::to_string)).stderr(Stdio::null()).status();
    }
    let _ = git.kill();
    let _ = git.wait();
}

/// Every process, with the one that has started it.
#[cfg(unix)]
fn processes() -> Vec<(u32, u32)> {
    // Linux says it in files, and a small installation of it has no `ps`.
    let files = fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|entry| {
        let about = fs::read_to_string(entry.path().join("status")).ok()?;
        let field = |name| about.lines().find_map(|line| line.strip_prefix(name))?.trim().parse().ok();
        Some((field("Pid:")?, field("PPid:")?))
    });
    let found: Vec<_> = files.collect();
    if found.is_empty() { listed() } else { found }
}

#[cfg(unix)]
fn listed() -> Vec<(u32, u32)> {
    let list = Command::new("/bin/ps").args(["-A", "-o", "pid=", "-o", "ppid="]).output().map_or(Vec::new(), |o| o.stdout);
    let pair = |line: &str| line.trim().split_once(' ').and_then(|(id, by)| Some((id.parse().ok()?, by.trim().parse().ok()?)));
    text(list).lines().filter_map(pair).collect()
}

fn missing(e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::NotFound {
        return "Git is needed to fetch a repository. Install it, or give folders instead.".into();
    }
    format!("Git can't be started: {e}.")
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8_lossy(&bytes).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use paternity::session::now;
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
            remove(&self.0);
        }
    }

    fn open(host: &mut Native, path: &str) -> Result<Vec<(String, String)>, String> {
        let opened = now(host.open(&Source::parse(path).unwrap(), 1_500_000))?;
        let all: Vec<usize> = (0..opened.files.len()).collect();
        let bytes = now(host.read(&all))?;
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
        // The engine decides about the libraries, and says so.
        let expected = [(".hidden.py", "4"), ("a-b.c", "3"), ("a/node_modules/m/i.js", "y"), ("a/z.c", "1"), ("b.c", "2")];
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
    fn lists_what_is_locked() {
        use std::os::unix::fs::PermissionsExt;
        let dir = Scratch::new("locked");
        dir.put("a.py", "fine").put("Company.Core/b.py", "secret").put("names/c.py", "secret");
        let lock = |folder, mode| fs::set_permissions(dir.0.join(folder), fs::Permissions::from_mode(mode)).unwrap();
        lock("Company.Core", 0o000);
        // This one shows the names of its files, but not more.
        lock("names", 0o444);
        // Nothing is locked for the administrator.
        let locked = fs::read_dir(dir.0.join("Company.Core")).is_err();
        let files = open(&mut Native::default(), dir.path()).unwrap();
        lock("Company.Core", 0o700);
        lock("names", 0o700);
        let (core, text) = if locked { ("Company.Core/", "unreadable") } else { ("Company.Core/b.py", "secret") };
        assert_eq!(files, [(core, text), ("a.py", "fine"), ("names/c.py", text)].map(|(a, b)| (a.to_string(), b.to_string())));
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
        now(Native::default().write(file.to_str().unwrap(), b"x")).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"x");
        let e = now(Native::default().write(dir.0.join("no/r.txt").to_str().unwrap(), b"x")).unwrap_err();
        assert!(e.contains("r.txt"), "{e}");
        // Somebody's own file stays. A report may be replaced.
        dir.put("README.md", "# My project\n").put("old.json", "{\n  \"paternity\": \"0.1.0\",");
        assert!(now(Native::default().write(dir.0.join("README.md").to_str().unwrap(), b"x")).unwrap_err().contains("not a report"));
        assert_eq!(fs::read(dir.0.join("README.md")).unwrap(), b"# My project\n");
        now(Native::default().write(dir.0.join("old.json").to_str().unwrap(), b"new")).unwrap();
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
        dir.put("src/a.c", "int a;").put("README.md", "about").put("big.bin", &"x".repeat(2_000_000));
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
        assert_eq!(paths, ["README.md", "big.bin", "src/a.c"]);
        assert_eq!(texts, ["about", "stayed on the server", "int a;"]);
        assert_eq!((opened.files[0].1, opened.files[1].1), (5, u64::MAX));
        assert_eq!(opened.commit.unwrap(), git(&dir.0, &["rev-parse", "HEAD"]));
        assert_eq!(opened.name, "t/t");
    }

    #[test]
    fn reads_a_branch_a_tag_and_a_commit() {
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
    fn folders_can_be_broken_or_endless() {
        let hash = |n: u32| format!("{n:040x}");
        let entry = |mode: &str, name: &str, n: u32| [format!("{mode} {name}\0").as_bytes(), &[0; 16], &n.to_be_bytes()].concat();
        let list = |folders: &[Vec<u8>]| {
            let hashes: Vec<String> = (0..).map(hash).take(folders.len()).collect();
            super::list(&hash(0), &hashes.iter().map(String::as_str).zip(folders.iter().cloned()).collect())
        };
        let root =
            [entry("100644", "a b.c", 700), entry("40000", "src", 1), entry("120000", "link", 8), entry("160000", "sub", 9)].concat();
        // Some programs write a zero in front, or other rights.
        let src = [entry("040000", "x", 2), entry("100600", "b.c", 5)].concat();
        let expected =
            [("a b.c".to_string(), hash(700)), ("sub/".into(), hash(9)), ("src/b.c".into(), hash(5)), ("src/x/c.sh".into(), hash(6))];
        assert_eq!(list(&[root.clone(), src, entry("100755", "c.sh", 6)]).unwrap(), expected);

        assert_eq!(list(&[root]).unwrap_err(), "a folder in it is missing");
        let whole = entry("100644", "a.c", 7);
        for cut in 1..whole.len() {
            assert_eq!(list(&[whole[..cut].to_vec()]).unwrap_err(), "a folder in it is broken", "{cut}");
        }
        for wrong in ["644a a.c", "+100644 a.c", "40000000000100644 a.c", "a.c", " a.c", ""] {
            let bytes = [wrong.as_bytes(), &[0; 21]].concat();
            assert_eq!(list(&[bytes]).unwrap_err(), "a folder in it is broken", "{wrong}");
        }
        // Deep instead of wide.
        let chain: Vec<Vec<u8>> = (1..100_000).map(|n| entry("40000", "deeper", n)).collect();
        assert_eq!(list(&chain).unwrap_err(), "it lists far too many files");
    }

    #[cfg(unix)]
    #[test]
    fn a_git_that_never_stops_talking_is_cut_off() {
        let dir = Scratch::new("flood");
        assert_eq!(super::git(&dir.0, &[], &["-c", "alias.flood=!cat /dev/zero", "flood"]).unwrap_err(), TOO_MANY);
    }

    /// This git starts another one, as it does on Windows.
    #[test]
    fn nobody_waits_for_a_git_that_takes_too_long() {
        let dir = Scratch::new("slow");
        git(&dir.0, &["init", "-q", "--bare"]);
        let start = std::time::Instant::now();
        let mut wait = command(&dir.0, &[], &["-c", "alias.wait=!git cat-file --batch", "wait"]);
        let mut child = wait.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        // As long as this is open, the real one waits for a question.
        let (_questions, out) = (child.stdin.take(), child.stdout.take().unwrap());
        let read = in_time(&mut child, Duration::from_millis(300), move || BufReader::new(out).bytes().count());
        assert_eq!(read, Err(TOO_SLOW.into()));
        assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
        let remote = Remote { url: "https://a.b/c".into(), reference: None, folder: None, name: "a/b".into() };
        assert_eq!(remote.explain(TOO_SLOW), "https://a.b/c takes far too long. Clone it and give the folder instead.");
    }

    /// A helper that unpacks what it has got needs nobody, so it doesn't notice when git is gone.
    #[cfg(unix)]
    #[test]
    fn helpers_of_git_end_with_it() {
        let dir = Scratch::new("helper");
        git(&dir.0, &["init", "-q", "--bare"]);
        let helper = "alias.unpack=!(while [ -e HEAD ]; do echo >> lines; done) & wait";
        let mut child = command(&dir.0, &[], &["-c", helper, "unpack"]).spawn().unwrap();
        let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
        assert_eq!(in_time(&mut child, Duration::from_millis(500), move || nap(5000)), Err(TOO_SLOW.into()));
        let lines = || fs::metadata(dir.0.join("lines")).unwrap().len();
        let before = lines();
        nap(300);
        assert_eq!(lines(), before);
    }

    #[cfg(unix)]
    #[test]
    fn finds_this_process_and_its_parent() {
        let this = (std::process::id(), std::os::unix::process::parent_id());
        assert!(processes().contains(&this));
        // This is for systems without `/proc`, such as macOS.
        assert!(listed().contains(&this) || !Path::new("/bin/ps").exists());
    }

    /// A few hundred bytes that unfold to ten billion paths.
    #[test]
    fn a_bomb_is_defused() {
        let dir = Scratch::new("bomb");
        let remote = repository(&dir);
        let mut object = git(&dir.0, &["rev-parse", "HEAD:src/a.c"]);
        let mut entry = "100644 blob";
        for _ in 0..10 {
            let lines: String = (0..10).map(|i| format!("{entry} {object}\t{i}.c\n")).collect();
            let mut mktree = std::process::Command::new("git")
                .arg("mktree")
                .current_dir(&dir.0)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            mktree.stdin.take().unwrap().write_all(lines.as_bytes()).unwrap();
            object = String::from_utf8(mktree.wait_with_output().unwrap().stdout).unwrap().trim().into();
            entry = "040000 tree";
        }
        let commit = git(&dir.0, &["commit-tree", "-m", "boom", &object]);
        git(&dir.0, &["update-ref", "refs/heads/main", &commit]);
        let start = std::time::Instant::now();
        let error = Repository::fetch(&remote, &["file"], 1_500_000).err().unwrap();
        assert_eq!(error, format!("{} lists far too many files.", remote.url));
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    }

    #[test]
    fn a_large_file_is_not_unfolded_in_memory() {
        let dir = Scratch::new("unfold");
        dir.put("a.c", "int a;");
        fs::write(dir.0.join("1.bin"), vec![0; 140 << 20]).unwrap();
        fs::write(dir.0.join("2.bin"), [vec![0; 140 << 20], vec![1]].concat()).unwrap();
        git(&dir.0, &["init", "-q"]);
        git(&dir.0, &["add", "-A"]);
        git(&dir.0, &["commit", "-qm", "one"]);
        let remote = Remote { url: format!("file://{}", dir.path()), reference: None, folder: None, name: "t/t".into() };
        let result = || Repository::fetch(&remote, &["file"], 1_500_000).err().unwrap_or_default();
        // The server is on this machine and has the same limit, so it gets packs that it can send as they are.
        git(&dir.0, &["-c", "core.bigFileThreshold=32m", "repack", "-adq"]);
        assert_eq!(result(), "", "git reads each one in pieces");
        // As the difference to another file, it can't.
        git(&dir.0, &["repack", "-adfq"]);
        assert!(result().contains("over limit"), "{}", result());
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
