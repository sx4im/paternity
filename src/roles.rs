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

const VENDORED: &[&str] = &[
    "node_modules",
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
    "bower_components",
    "jspm_packages",
    "pods",
    "carthage",
    "site-packages",
    ".git",
    ".svn",
    ".hg",
    ".venv",
    "venv",
    ".tox",
    "__pycache__",
];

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

const DOC_EXTS: &[&str] = &["md", "markdown", "mdx", "rst", "txt", "adoc", "asciidoc", "org", "tex", "texi", "html", "htm", "pyi", "pod"];

/// Classifies a file by its path, relative to the project root.
pub fn by_path(path: &str) -> Role {
    // In the name of a package these are no folders of tests.
    let mut path = path.replace('\\', "/").replace("com/example/", "com/");
    if path.ends_with(".hs") {
        path = path.replace("src/Test/", "src/");
    }
    let lower = path.to_lowercase();
    let (dirs, file) = lower.rsplit_once('/').unwrap_or(("", &lower));
    let dirs: Vec<&str> = dirs.split('/').filter(|d| !d.is_empty() && *d != ".").collect();
    let has = |names: &[&str]| dirs.iter().any(|d| names.contains(d));
    let (stem, ext) = file.rsplit_once('.').unwrap_or((file, ""));
    if vendored_in(&path).is_some() {
        // The licence says whether the author of the library is named.
        let kept = matches!(stem, "license" | "licence" | "copying" | "copyright" | "notice") && matches!(ext, "" | "md" | "txt");
        return if kept { Role::Docs } else { Role::Vendored };
    }
    if stem.is_empty() {
        return Role::Other;
    }
    if ext.is_empty() && DOC_NAMES.iter().any(|n| stem.split(['-', '_']).next() == Some(n)) {
        return Role::Docs;
    }
    let known = crate::lang::detect(file, "").is_some();
    let manual = ext.len() == 1 && ext.as_bytes()[0].is_ascii_digit() && !stem.is_empty();
    if DOC_EXTS.contains(&ext) || file.ends_with(".d.ts") || file.ends_with(".d.mts") || manual || (has(DOC_DIRS) && known) {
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
    // Cargo's results can include a copy of the project.
    let cargo = |d: &[&str]| matches!(d, ["target", "debug" | "release" | "doc" | "package", ..] | ["target", _, "debug" | "release", ..]);
    let built = dirs.contains(&"dist")
        || dirs.contains(&"__generated__")
        || matches!(dirs.first(), Some(&("build" | "target" | "out")))
        || (0..dirs.len()).any(|i| cargo(&dirs[i..]));
    if built
        || [".pb", "_pb2", "_pb2_grpc", ".g", ".gen", ".freezed", ".designer", ".generated", "_generated"].iter().any(|s| last(s))
        || stem.starts_with("zz_generated")
    {
        return Role::Generated;
    }
    let test_dir = |d: &str| {
        TEST_DIRS.contains(&d) || [".tests", ".test", "-tests", "_tests", ".benchmark", "-benchmarks"].iter().any(|s| d.ends_with(s))
    };
    let test_name = matches!(stem, "test" | "tests" | "conftest" | "bench")
        || stem.starts_with("test_")
        || ["_test", "_tests", "_spec", "_bench", ".test", ".tests", ".spec", ".bench", ".stories", "-test", "-spec"]
            .iter()
            .any(|s| last(s));
    if dirs.iter().any(|d| test_dir(d)) || test_name || camel_test(&path, ext) {
        return Role::Test;
    }
    Role::Code
}

/// The folder for the code of others that this is in.
pub fn vendored_in(path: &str) -> Option<&str> {
    let ends = path.match_indices(['/', '\\']).map(|(at, _)| at);
    ends.map(|end| &path[..end]).find(|p| p.rsplit(['/', '\\']).next().is_some_and(|d| VENDORED.contains(&d.to_lowercase().as_str())))
}

/// `FooTest.java`, `TestFoo.java`, `BarTests.cs`.
fn camel_test(path: &str, ext: &str) -> bool {
    if !matches!(ext, "java" | "kt" | "cs" | "swift" | "scala" | "groovy" | "php" | "dart" | "m" | "mm") {
        return false;
    }
    let file = path.rsplit('/').next().unwrap_or("");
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
            ("a.pyi", Role::Docs),
            ("man/tool.1", Role::Docs),
            ("LICENSE", Role::Docs),
            ("CHANGES", Role::Docs),
            ("node_modules/x/index.js", Role::Vendored),
            ("third_party/zlib/a.c", Role::Vendored),
            ("vendor/github.com/x/y.go", Role::Vendored),
            (".tox/py/lib/a.py", Role::Vendored),
            ("dist/a.js", Role::Generated),
            ("target/x/a.rs", Role::Generated),
            ("rust/target/debug/build/x-1/out/a.rs", Role::Generated),
            ("rust/target/package/x-0.1.0/src/a.rs", Role::Generated),
            ("rust/target/wasm32-unknown-unknown/release/a.rs", Role::Generated),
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
