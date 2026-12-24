//! Decides which files are evidence.
//!
//! Tests and fixtures are often copied from a shared specification, documentation is
//! public knowledge, and vendored or generated files were not written by the project.

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Role {
    Code,
    /// Tests, benchmarks, examples.
    Test,
    /// What anybody may read without seeing the source.
    Docs,
    Vendored,
    Generated,
    Minified,
    /// Not text we understand.
    Other,
}

/// Folders for the code of others.
const VENDORED: &[&str] = &[
    "vendor",
    "vendors",
    "vendored",
    "_vendor",
    "third_party",
    "third-party",
    "thirdparty",
    "3rdparty",
    "3rd_party",
    "external",
    "externals",
    "extern",
    "deps",
];

/// Folders that a tool fills with the code of others. Nothing in them is read, not even a licence.
const INSTALLED: &[&str] = &[
    ".build",
    ".eggs",
    ".git",
    ".hg",
    ".next",
    ".nuxt",
    ".output",
    ".svelte-kit",
    ".svn",
    ".tox",
    ".venv",
    ".yarn",
    "__pycache__",
    "__pypackages__",
    "_deps",
    "_opam",
    "bower_components",
    "carthage",
    "elm-stuff",
    "jspm_packages",
    "lua_modules",
    "node_modules",
    "packagecache",
    "pods",
    "site-packages",
    "vcpkg_installed",
    "venv",
];

/// Files that a tool puts into a folder that it fills: with results or a cache, or with an environment of Python or conda.
const TAGS: [&str; 3] = ["CACHEDIR.TAG", "pyvenv.cfg", "conda-meta/history"];

const TEST_DIRS: &[&str] = &[
    "test",
    "tests",
    "testing",
    "__tests__",
    "spec",
    "specs",
    "testdata",
    "test-data",
    "test_data",
    "fixture",
    "fixtures",
    "__fixtures__",
    "mocks",
    "__mocks__",
    "e2e",
    "bench",
    "benches",
    "benchmark",
    "benchmarks",
    "example",
    "examples",
    "demo",
    "demos",
    "sample",
    "samples",
    "playground",
    "fuzz",
    "fuzzing",
    "fuzzers",
    "testsuite",
    "test-suite",
    "conformance",
    "perf",
];

const DOC_DIRS: &[&str] = &["doc", "docs", "documentation", "website", "man", "wiki"];

const DOC_NAMES: &[&str] = &[
    "readme",
    "license",
    "licence",
    "copying",
    "copyright",
    "notice",
    "authors",
    "contributors",
    "changes",
    "changelog",
    "history",
    "news",
    "install",
    "contributing",
    "todo",
    "releases",
    "unlicense",
    "patents",
    "credits",
    "thanks",
];

const DOC_EXTS: &[&str] = &["md", "markdown", "mdx", "rst", "txt", "adoc", "asciidoc", "org", "tex", "texi", "html", "htm", "pod"];

/// Classifies a file by its path, relative to the project root.
pub fn by_path(path: &str) -> Role {
    let lower = path.replace('\\', "/").to_lowercase();
    let file = lower.rsplit('/').next().unwrap_or_default();
    let (stem, ext) = file.rsplit_once('.').unwrap_or((file, ""));
    let within = |role| folder(path, role).is_some();
    if within(Role::Vendored) {
        // The licence says whether the author of the library is named.
        let kept = matches!(stem, "license" | "licence" | "copying" | "copyright" | "notice") && matches!(ext, "" | "md" | "txt");
        return if kept && !is_installed(path) { Role::Docs } else { Role::Vendored };
    }
    if is_declaration(file) {
        return Role::Docs;
    }
    // Tools for documentation make pages like `parser.js.html` and `parser_8h_source.html`, which show the code itself.
    let listing =
        matches!(ext, "html" | "htm") && ((stem.contains("_8") && stem.ends_with("_source")) || crate::lang::detect(stem, "").is_some());
    if listing || within(Role::Generated) {
        return Role::Generated;
    }
    if stem.is_empty() {
        return Role::Other;
    }
    if ext.is_empty() && DOC_NAMES.iter().any(|n| stem.split(['-', '_']).next() == Some(n)) {
        return Role::Docs;
    }
    let known = crate::lang::detect(file, "").is_some();
    let manual = ext.len() == 1 && ext.as_bytes()[0].is_ascii_digit();
    if DOC_EXTS.contains(&ext) || manual || (known && folders(path).any(|folder| one_of(name(folder), DOC_DIRS))) {
        return Role::Docs;
    }
    if !known {
        // A script without an extension is recognised later, by its first line.
        return if ext.is_empty() { Role::Code } else { Role::Other };
    }
    let last = |s: &str| stem.ends_with(s);
    if last(".min") || last("-min") || last(".bundle") || last(".pack") {
        return Role::Minified;
    }
    if [".pb", "_pb2", "_pb2_grpc", ".g", ".gen", ".freezed", ".designer", ".generated", "_generated"].iter().any(|s| last(s))
        || stem.starts_with("zz_generated")
    {
        return Role::Generated;
    }
    let test_name = matches!(stem, "test" | "tests" | "conftest" | "bench")
        || stem.starts_with("test_")
        || ["_test", "_tests", "_spec", "_bench", ".test", ".tests", ".spec", ".bench", ".stories", "-test", "-spec"]
            .iter()
            .any(|s| last(s));
    if within(Role::Test) || test_name || camel_test(path, ext) {
        return Role::Test;
    }
    Role::Code
}

/// The outermost folder that gives a file this role, if it is a folder that does.
pub fn folder(path: &str, role: Role) -> Option<&str> {
    folders(path).find(|folder| match role {
        Role::Vendored => one_of(name(folder), VENDORED) || one_of(name(folder), INSTALLED),
        Role::Generated => is_built(folder),
        Role::Test => {
            let name = name(folder).to_lowercase();
            // These belong to the name of a package.
            let package = folder.ends_with("com/example") || (path.ends_with(".hs") && folder.ends_with("src/Test"));
            let end = [".tests", ".test", "-tests", "_tests", ".benchmark", "-benchmarks"].iter().any(|s| name.ends_with(s));
            !package && (end || TEST_DIRS.contains(&name.as_str()))
        }
        _ => false,
    })
}

/// Whether a tool has put this file there.
pub fn is_installed(path: &str) -> bool {
    folders(path).any(|folder| one_of(name(folder), INSTALLED))
}

/// A file that describes the interface of others, which a package publishes.
pub fn is_declaration(path: &str) -> bool {
    let path = path.to_lowercase();
    [".d.ts", ".d.mts", ".d.cts", ".pyi"].iter().any(|end| path.ends_with(end))
}

/// The results of a build. They can include a copy of the project, even as pages of documentation.
fn is_built(folder: &str) -> bool {
    let mut names = folder.rsplit(['/', '\\']).filter(|n| !n.is_empty() && *n != ".").map(str::to_lowercase);
    let [last, above, top] = [0; 3].map(|_| names.next().unwrap_or_default());
    match last.as_str() {
        "dist" | "_build" | "__generated__" | "htmlcov" | "lcov-report" => true,
        // Elsewhere these are ordinary names.
        "build" | "target" | "out" => above.is_empty(),
        "html" => above == "build" && DOC_DIRS.contains(&top.as_str()),
        "doc" | "package" => above == "target",
        "debug" | "release" => above == "target" || top == "target",
        _ => false,
    }
}

/// All folders on the way to a file, from the outermost.
fn folders(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices(['/', '\\']).map(|(at, _)| &path[..at])
}

fn name(folder: &str) -> &str {
    folder.rsplit(['/', '\\']).next().unwrap_or(folder)
}

fn one_of(name: &str, names: &[&str]) -> bool {
    names.iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// Folders that a tool has filled, each with a slash at its end. They can have any name, but there is a tag in them.
pub struct Filled<'a>(Vec<&'a str>);

impl<'a> Filled<'a> {
    pub fn find(files: &'a [(String, u64)]) -> Filled<'a> {
        let tagged = files.iter().filter_map(|f| TAGS.iter().find_map(|tag| f.0.strip_suffix(tag)));
        // The project itself is no such folder, whatever lies in it.
        let mut found: Vec<&str> = tagged.filter(|folder| folder.ends_with('/')).collect();
        found.sort_unstable();
        found.dedup_by(|inner, outer| inner.starts_with(*outer));
        Filled(found)
    }

    /// The one that holds this file.
    pub fn holding(&self, path: &str) -> Option<&'a str> {
        // None of them lies in another one, so it can only be the last one that comes before the file.
        let after = self.0.partition_point(|folder| *folder <= path);
        self.0[..after].last().filter(|folder| path.starts_with(**folder)).map(|folder| &folder[..folder.len() - 1])
    }
}

/// `FooTest.java`, `TestFoo.java`, `BarTests.cs`.
fn camel_test(path: &str, ext: &str) -> bool {
    if !matches!(ext, "java" | "kt" | "cs" | "swift" | "scala" | "groovy" | "php" | "dart" | "m" | "mm") {
        return false;
    }
    let file = name(path);
    let stem = file.rsplit_once('.').map_or(file, |s| s.0);
    ["Test", "Tests", "TestCase", "Spec", "Benchmark", "Benchmarks"].iter().any(|s| stem.ends_with(s))
        || stem.strip_prefix("Test").is_some_and(|r| r.starts_with(|c: char| c.is_ascii_uppercase()))
}

/// Looks at the content of a file that [`by_path`] called code.
pub fn by_content(text: &str) -> Role {
    let head = &text.as_bytes()[..text.len().min(3000)];
    if head.contains(&0) {
        return Role::Other;
    }
    let head = String::from_utf8_lossy(head).to_lowercase();
    let says = |s: &str| head.contains(s);
    if says("@generated")
        || says("code generated by")
        || says("automatically generated by")
        || says("made by gnu bison")
        || says("generated by the protocol buffer compiler")
        || (says("do not edit") && says("generated"))
        || head.lines().any(|l| {
            let says = |s: &str| l.contains(s);
            says("file") && !says("todo") && (says("autogenerated") || says("auto-generated") || says("automatically generated"))
        })
        // Scripts that GNU autotools, Maven and Gradle copy into every project.
        || says("generated by gnu autoconf")
        || says("scriptversion=")
        || says("attempt to guess a canonical system name")
        || says("configuration validation subroutine")
        || says("maven wrapper")
        || says("gradle start up script")
    {
        return Role::Generated;
    }
    let lines = text.bytes().filter(|&c| c == b'\n').count() + 1;
    if text.len() > 5000 && text.len() / lines > 200 {
        return Role::Minified;
    }
    Role::Code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_tell_code_from_the_rest() {
        for (path, want) in [
            ("src/inflate.c", Role::Code),
            ("lib/parser.js", Role::Code),
            ("index.js", Role::Code),
            ("src/testing_tools/latest.py", Role::Code),
            ("src/contest.rs", Role::Code),
            ("test/a.js", Role::Test),
            ("src/__tests__/a.ts", Role::Test),
            ("pkg/parser_test.go", Role::Test),
            ("pkg/test_parser.py", Role::Test),
            ("src/a.test.ts", Role::Test),
            ("src/a.spec.js", Role::Test),
            ("src/main/java/FooTest.java", Role::Test),
            ("src/main/java/com/example/Foo.java", Role::Code),
            ("src/test/java/com/example/Foo.java", Role::Test),
            ("src/Test/QuickCheck/Gen.hs", Role::Code),
            ("test/Main.hs", Role::Test),
            ("Foo.Tests/BarTests.cs", Role::Test),
            ("spec/helper.rb", Role::Test),
            ("examples/demo.c", Role::Test),
            ("example/demo.c", Role::Test),
            ("fuzz/targets/parse.rs", Role::Test),
            ("benches/a.rs", Role::Test),
            ("src/test.rs", Role::Test),
            ("README.md", Role::Docs),
            ("docs/api.html", Role::Docs),
            ("doc/snippet.py", Role::Docs),
            ("types/index.d.ts", Role::Docs),
            ("types/index.d.cts", Role::Docs),
            ("dist/index.d.ts", Role::Docs),
            ("a.pyi", Role::Docs),
            ("man/tool.1", Role::Docs),
            ("LICENSE", Role::Docs),
            ("CHANGES", Role::Docs),
            ("node_modules/x/index.js", Role::Vendored),
            ("third_party/zlib/a.c", Role::Vendored),
            ("vendor/github.com/x/y.go", Role::Vendored),
            (".tox/py/lib/a.py", Role::Vendored),
            (".build/checkouts/x/Sources/A.swift", Role::Vendored),
            ("web/.next/server/chunks/a.js", Role::Vendored),
            // The licence of a library says whether its author is named. A package that a tool installed says nothing.
            ("vendor/x/LICENSE", Role::Docs),
            ("node_modules/x/LICENSE", Role::Vendored),
            ("vendor/x/node_modules/y/LICENSE.md", Role::Vendored),
            ("node_modules/x/package.json", Role::Vendored),
            ("dist/a.js", Role::Generated),
            ("target/x/a.rs", Role::Generated),
            ("rust/target/debug/build/x-1/out/a.rs", Role::Generated),
            ("rust/target/package/x-0.1.0/src/a.rs", Role::Generated),
            ("rust/target/wasm32-unknown-unknown/release/a.rs", Role::Generated),
            // Such pages can hold all of the code, so they are no documentation.
            ("rust/target/doc/x/index.html", Role::Generated),
            ("rust/target/debug/libx.rlib", Role::Generated),
            ("target/site/apidocs/index.html", Role::Generated),
            ("build/docs/javadoc/index.html", Role::Generated),
            ("docs/_build/html/_modules/x.html", Role::Generated),
            ("docs/build/html/_modules/x.html", Role::Generated),
            ("htmlcov/coverage_html.js", Role::Generated),
            ("docs/build/windows.md", Role::Docs),
            ("docs/parser.js.html", Role::Generated),
            ("docs/html/parser_8h_source.html", Role::Generated),
            ("docs/open_source.html", Role::Docs),
            ("docs/makefile.html", Role::Docs),
            ("app/build/x.js", Role::Code),
            ("lib/Target/X86/X86.cpp", Role::Code),
            ("src/target/release.rs", Role::Code),
            ("a.min.js", Role::Minified),
            ("api/x.pb.go", Role::Generated),
            ("x_pb2.py", Role::Generated),
            ("logo.png", Role::Other),
            ("package-lock.json", Role::Other),
            (".github/workflows/ci.yml", Role::Other),
        ] {
            assert_eq!(by_path(path), want, "{path}");
        }
    }

    #[test]
    fn names_the_folder_that_decides() {
        for (path, role, want) in [
            ("lib/extern/a/vendor/b.c", Role::Vendored, Some("lib/extern")),
            ("a\\Vendor\\b.c", Role::Vendored, Some("a\\Vendor")),
            ("rust/target/debug/a.rs", Role::Generated, Some("rust/target/debug")),
            ("x.pb.go", Role::Generated, None),
            ("src/test/java/com/example/Foo.java", Role::Test, Some("src/test")),
            ("src/main/java/com/example/FooTest.java", Role::Test, None),
            ("src/Test/Gen/TestGen.hs", Role::Test, None),
        ] {
            assert_eq!(folder(path, role), want, "{path}");
        }
    }

    #[test]
    fn finds_folders_that_a_tool_has_filled() {
        let paths = [
            "CACHEDIR.TAG",
            "a-b/x.py",
            "a/b/pyvenv.cfg",
            "a/b/x.py",
            "a/bc/x.py",
            "a/c.py",
            "a/pyvenv.cfg",
            "a/z/x.py",
            "conda/conda-meta/history",
            "conda/lib/x.py",
            "my-pyvenv.cfg",
            "src/x.py",
        ];
        let files: Vec<(String, u64)> = paths.iter().map(|p| (p.to_string(), 1)).collect();
        let filled = Filled::find(&files);
        let held: Vec<_> = paths.iter().map(|p| filled.holding(p)).collect();
        // Not the project itself, and a folder in such a folder is no folder of its own.
        let (a, conda) = (Some("a"), Some("conda"));
        assert_eq!(held, [None, None, a, a, a, a, a, a, conda, conda, None, None]);
    }

    #[test]
    fn backslashes_and_case_do_not_matter() {
        assert_eq!(by_path("src\\Tests\\a.cs"), Role::Test);
        assert_eq!(by_path("Vendor\\a.c"), Role::Vendored);
    }

    #[test]
    fn content_reveals_generated_and_minified_files() {
        assert_eq!(by_content("// Code generated by protoc-gen-go. DO NOT EDIT.\npackage x\n"), Role::Generated);
        assert_eq!(by_content("/* A Bison parser, made by GNU Bison 3.8.2.  */\nint x;\n"), Role::Generated);
        assert_eq!(by_content("// Do not edit the queue while iterating.\nint x;\nint y;\n"), Role::Code);
        assert_eq!(by_content(&format!("!function(){{{}}}();", "var a=1;".repeat(2000))), Role::Minified);
        assert_eq!(by_content("int main(void) {\n  return 0;\n}\n"), Role::Code);
        assert_eq!(by_content("// This file was automatically\n// generated. This file is auto-generated.\nint x;\n"), Role::Generated);
        assert_eq!(by_content("class A {\n  File file;\n  void f() {\n    // TODO Auto-generated method stub\n  }\n}\n"), Role::Code);
        assert_eq!(by_content("a\0b"), Role::Other);
        // Tools for building copy the same scripts into every project.
        for script in [
            "#! /bin/sh\n# Guess values for system-dependent variables and create Makefiles.\n# Generated by GNU Autoconf 2.71 for x 1.\n",
            "#!/bin/sh\n# install - install a program, script, or datafile\n\nscriptversion=2020-11-14.01; # UTC\n",
            "#! /bin/sh\n# Attempt to guess a canonical system name.\n#   Copyright 1992-2022 Free Software Foundation, Inc.\n",
            "#! /bin/sh\n# Configuration validation subroutine script.\n",
            "#!/bin/sh\n# Apache Maven Wrapper startup batch script, version 3.2.0\n",
            "#!/bin/sh\n#   Gradle start up script for POSIX generated by Gradle.\n",
        ] {
            assert_eq!(by_content(script), Role::Generated, "{script}");
        }
        // One long line of data does not make a file minified.
        assert_eq!(by_content(&format!("x = [{}]\n{}", "1,".repeat(3000), "y = 1\n".repeat(400))), Role::Code);
    }
}
