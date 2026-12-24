//! The engine of paternity for Node and for browsers.
//!
//! The module imports nothing. It has no way to open a file or a connection, to read the clock or
//! the environment, or to run anything. All it can do is ask: [`resume`] works until it needs
//! something from outside and leaves a request. JavaScript puts the answer where [`input`] says and
//! calls [`resume`] again. [`output`] says where the request is.
//!
//! Requests and answers are lists of fields. Each field is its length as 32 bits, little endian,
//! and its bytes. The first field of a request is a verb:
//!
//! | Request | Answer |
//! |---|---|
//! | `open`, text, url, reference, name, most | `1` if it was fetched, name, commit, and path and size of each file |
//! | `read`, index of each file | for each file `1` and its bytes, or an empty field and an empty field |
//! | `write`, file, bytes | nothing |
//! | `tags`, text, url | each tag |
//! | `done`, code, standard output, standard error | |
//!
//! An answer starts with `ok`, with `err` and a message, or with `git` and what git said. The first input is the start: `1` for
//! colors, the width of the terminal, and the arguments.

use paternity::session::{Host, Opened, Outcome, Terminal, run};
use paternity::source::{Remote, Source};
use std::cell::RefCell;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

type Session = Pin<Box<dyn Future<Output = Outcome>>>;

thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

/// Makes room for the next input and says where.
#[allow(unsafe_code, reason = "JavaScript has to find it by its name")]
#[unsafe(no_mangle)]
pub extern "C" fn input(length: usize) -> *mut u8 {
    INPUT.with_borrow_mut(|i| {
        i.clear();
        i.resize(length, 0);
        i.as_mut_ptr()
    })
}

/// Takes the input and works until the next request.
#[allow(unsafe_code, reason = "JavaScript has to find it by its name")]
#[unsafe(no_mangle)]
pub extern "C" fn resume() {
    let mut session = SESSION.take().unwrap_or_else(start);
    match session.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Pending => SESSION.set(Some(session)),
        Poll::Ready(o) => OUTPUT.set(pack(["done".as_bytes(), o.code.to_string().as_bytes(), o.out.as_bytes(), o.err.as_bytes()])),
    }
}

/// Where the request is.
#[allow(unsafe_code, reason = "JavaScript has to find it by its name")]
#[unsafe(no_mangle)]
pub extern "C" fn output() -> *const u8 {
    OUTPUT.with_borrow(|o| o.as_ptr())
}

/// How long the request is.
#[allow(unsafe_code, reason = "JavaScript has to find it by its name")]
#[unsafe(no_mangle)]
pub extern "C" fn output_length() -> usize {
    OUTPUT.with_borrow(Vec::len)
}

fn start() -> Session {
    // Whoever catches the trap finds the reason in the output.
    std::panic::set_hook(Box::new(|info| OUTPUT.set(pack(["panic".as_bytes(), info.to_string().as_bytes()]))));
    let mut fields = unpack(&INPUT.take()).into_iter().map(text);
    let color = fields.next().is_some_and(|c| c == "1");
    let width = fields.next().and_then(|w| w.parse().ok()).unwrap_or(100);
    let args: Vec<String> = fields.collect();
    Box::pin(async move { run(&args, Terminal { color, width }, &mut Outside).await })
}

fn pack<'a>(fields: impl IntoIterator<Item = &'a [u8]>) -> Vec<u8> {
    let mut out = Vec::new();
    for field in fields {
        out.extend((field.len() as u32).to_le_bytes());
        out.extend(field);
    }
    out
}

fn unpack(mut bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut fields = Vec::new();
    while let Some((length, rest)) = bytes.split_first_chunk() {
        let (field, rest) = rest.split_at((u32::from_le_bytes(*length) as usize).min(rest.len()));
        fields.push(field.to_vec());
        bytes = rest;
    }
    fields
}

fn text(field: Vec<u8>) -> String {
    String::from_utf8(field).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

/// A request that waits for its answer.
struct Asked(Option<Vec<u8>>);

impl Future for Asked {
    type Output = Vec<Vec<u8>>;

    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Self::Output> {
        match self.0.take() {
            Some(request) => {
                OUTPUT.set(request);
                Poll::Pending
            }
            None => Poll::Ready(unpack(&INPUT.take())),
        }
    }
}

async fn ask(request: &[&str], remote: Option<&Remote>) -> Result<std::vec::IntoIter<Vec<u8>>, String> {
    let mut answer = Asked(Some(pack(request.iter().map(|f| f.as_bytes())))).await.into_iter();
    let status = answer.next();
    if status.as_deref() == Some(b"ok") {
        return Ok(answer);
    }
    let message = answer.next().map_or("There was no answer.".into(), text);
    Err(match remote {
        Some(remote) if status.as_deref() == Some(b"git") => remote.explain(&message),
        _ => message,
    })
}

/// JavaScript is the world outside.
struct Outside;

impl Host for Outside {
    async fn open(&mut self, source: &Source, most: u64) -> Result<Opened, String> {
        let remote = source.remote.as_ref();
        let url = remote.map_or("", |r| &r.url);
        let reference = remote.and_then(|r| r.reference.as_deref()).unwrap_or("");
        let name = remote.map_or("", |r| &r.name);
        let folder = if source.folder { source.text.as_str() } else { "" };
        let mut answer = ask(&["open", folder, url, reference, name, &most.to_string()], remote).await?.map(text);
        let fetched = answer.next().is_some_and(|f| f == "1");
        let name = answer.next().unwrap_or_default();
        let commit = answer.next().filter(|c| !c.is_empty());
        let mut files = Vec::new();
        while let (Some(path), Some(size)) = (answer.next(), answer.next()) {
            files.push((path, size.parse().unwrap_or(u64::MAX)));
        }
        Ok(Opened { fetched, name, commit, files })
    }

    async fn read(&mut self, files: &[usize]) -> Result<Vec<Option<Vec<u8>>>, String> {
        let indexes: Vec<String> = files.iter().map(usize::to_string).collect();
        let request: Vec<&str> = std::iter::once("read").chain(indexes.iter().map(String::as_str)).collect();
        let mut answer = ask(&request, None).await?;
        let mut out = Vec::new();
        while let (Some(there), Some(bytes)) = (answer.next(), answer.next()) {
            out.push((there == b"1").then_some(bytes));
        }
        if out.len() == files.len() { Ok(out) } else { Err("Some files were not read.".into()) }
    }

    async fn write(&mut self, file: &str, bytes: &[u8]) -> Result<(), String> {
        ask(&["write", file, &String::from_utf8_lossy(bytes)], None).await.map(drop)
    }

    async fn tags(&mut self, source: &Source) -> Result<Vec<String>, String> {
        let remote = source.remote.as_ref();
        Ok(ask(&["tags", &source.text, remote.map_or("", |r| &r.url)], remote).await?.map(text).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_leaves_its_reason() {
        INPUT.set(pack(["".as_bytes(), b"80", b"--version"]));
        resume();
        assert_eq!(OUTPUT.with_borrow(|o| unpack(o))[..2], [b"done".to_vec(), b"0".to_vec()]);
        // The hook is in place from the start.
        assert!(std::panic::catch_unwind(|| panic!("ran out of ideas")).is_err());
        let output = OUTPUT.with_borrow(|o| unpack(o));
        assert_eq!(output[0], b"panic");
        assert!(text(output[1].clone()).contains("ran out of ideas"));
    }

    #[test]
    fn fields_survive_the_trip() {
        let fields: [&[u8]; 4] = [b"open", b"", "é\0".as_bytes(), &[255; 300]];
        assert_eq!(unpack(&pack(fields)), fields);
        assert!(unpack(&[]).is_empty());
        // A broken message ends early. It does not reach beyond its end.
        assert_eq!(unpack(&[255, 255, 255, 255, 1, 2]), [[1, 2]]);
        assert!(unpack(&[1, 0]).is_empty());
    }
}
