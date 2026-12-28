//! Decides which files are evidence.
//!
//! Tests and fixtures are often copied from a shared specification, documentation is
//! public knowledge, and vendored or generated files were not written by the project.

use crate::left_out::Why;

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
    /// Code in a file or folder whose name starts with a dot.
    Hidden,
    /// Not text we understand.
    Other,
}

/// Folders for the code of others.
const VENDORED: &[&str] = &[
    "cmsis",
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
    "godeps",
    "jspm_packages",
    "lua_modules",
    "node_modules",
    "packagecache",
    "pods",
    "site-packages",
    "vcpkg_installed",
    "venv",
];

/// Libraries that pages load from a copy of their own, and the folders for it.
const FOR_PAGES: &[&str] = &[
    "angular",
    "backbone",
    "bootstrap",
    "d3",
    "handlebars",
    "jquery",
    "jquery-ui",
    "knockout",
    "lodash",
    "modernizr",
    "moment",
    "mootools",
    "p5",
    "p5.dom",
    "p5.sound",
    "popper",
    "prototype",
    "react",
    "react-dom",
    "require",
    "three",
    "underscore",
    "vue",
];
const PAGES: &[&str] = &["assets", "javascript", "javascripts", "js", "libraries", "public", "static", "www", "wwwroot"];

/// Files that a tool puts into a folder that it fills: with packages, a cache or reports, or with pages of documentation.
const TAGS: [(&str, Role); 9] = [
    ("pyvenv.cfg", Role::Vendored),
    ("conda-meta/history", Role::Vendored),
    // cargo vendor
    (".cargo-checksum.json", Role::Vendored),
    ("CACHEDIR.TAG", Role::Generated),
    // Istanbul
    ("sort-arrow-sprite.png", Role::Generated),
    // Sphinx, MkDocs, Doxygen and Javadoc
    (".buildinfo", Role::Docs),
    ("search/search_index.json", Role::Docs),
    ("dynsections.js", Role::Docs),
    ("element-list", Role::Docs),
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
    // Tools for documentation make pages that show the code itself, like `parser.js.html` and `parser_8h_source.html`.
    let listing = matches!(ext, "html" | "htm")
        && ((stem.contains("_8") && stem.ends_with("_source"))
            || crate::lang::detect(stem, "").is_some()
            || folders(path).any(|folder| one_of(name(folder), &["_modules", "src-html"])));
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
    if is_hidden(file) || within(Role::Hidden) {
        return Role::Hidden;
    }
    let last = |s: &str| stem.ends_with(s);
    if last(".min") || last("-min") || last(".bundle") || last(".pack") {
        return Role::Minified;
    }
    if ext == "js" && is_for_pages(path, stem) {
        return Role::Vendored;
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

/// `jquery-3.7.1.js` and `d3.v3.js` anywhere, and `chart.v4.js` and `jquery.js` among the files of a page.
fn is_for_pages(path: &str, stem: &str) -> bool {
    let library = stem.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    let version = &stem[library.len()..];
    let named = library.strip_suffix(".v").filter(|_| !version.is_empty());
    let known = ["", ".slim", "-umd", ".umd", ".common", ".global"]
        .iter()
        .any(|end| stem.strip_suffix(end).is_some_and(|s| FOR_PAGES.contains(&s)));
    (library.len() > 2 && library.ends_with('-') && version.contains('.'))
        || named.is_some_and(|n| FOR_PAGES.contains(&n))
        || ((named.is_some() || known) && folders(path).any(|folder| one_of(name(folder), PAGES)))
}

/// The outermost folder that gives a file this role, if it is a folder that does.
pub fn folder(path: &str, role: Role) -> Option<&str> {
    folders(path).find(|folder| match role {
        // Visual Studio puts the libraries of a page into `wwwroot/lib`, and the tools of ST drivers into `STM32F1xx_HAL_Driver`.
        Role::Vendored => {
            let library = folder.ends_with("wwwroot/lib") || folder.ends_with("xx_HAL_Driver");
            library || one_of(name(folder), VENDORED) || one_of(name(folder), INSTALLED)
        }
        Role::Generated => is_built(folder),
        Role::Hidden => is_hidden(name(folder)),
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

/// Settings and scripts for tools, or what a tool keeps for itself.
fn is_hidden(name: &str) -> bool {
    name.starts_with('.') && name != ".."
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
        "dist" | "_build" | "__generated__" | "htmlcov" | "lcov-report" | "cmakefiles" | "deriveddata" => true,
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
pub struct Filled<'a>(Vec<(&'a str, Role)>);

impl<'a> Filled<'a> {
    pub fn find(files: &'a [(String, u64)]) -> Filled<'a> {
        let tagged = files.iter().filter_map(|(path, _)| {
            // pip and gem note what they have installed, next to it.
            let package = || {
                let note = if path.ends_with(".gemspec") { "/specifications/" } else { ".dist-info/" };
                Some((&path[..path[..=path.find(note)?].rfind('/')? + 1], Role::Vendored))
            };
            TAGS.iter().find_map(|(tag, role)| Some((path.strip_suffix(tag)?, *role))).or_else(package)
        });
        // The project itself is no such folder, whatever lies in it.
        let mut found: Vec<(&str, Role)> = tagged.filter(|(folder, _)| folder.ends_with('/')).collect();
        found.sort_unstable_by_key(|(folder, role)| (*folder, *role as u8));
        found.dedup_by(|inner, outer| inner.0.starts_with(outer.0));
        Filled(found)
    }

    /// The one that holds this file, and why the file is not compared.
    pub fn holding(&self, path: &str) -> Option<(&'a str, Why)> {
        // None of them lies in another one, so it can only be the last one that comes before the file.
        let after = self.0.partition_point(|folder| folder.0 <= path);
        let (inside, role) = *self.0[..after].last().filter(|folder| path.starts_with(folder.0))?;
        // What is documented there is public.
        if role == Role::Docs && by_path(path) == Role::Docs {
            return None;
        }
        // A folder further out can have a name that says as much.
        let named = |role, why| Some((folder(inside, role)?, why));
        let own = (&inside[..inside.len() - 1], Why::of(role).unwrap_or(Why::Generated));
        Some(named(Role::Vendored, Why::Vendored).or_else(|| named(Role::Generated, Why::Generated)).unwrap_or(own))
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

/// Whether a generator has signed the first lines, as in `Generated by re2c 3.0` or `This file was generated from x.y`.
fn is_signed(head: &str) -> bool {
    const BEFORE: &str = "a an auto automatically been by code do edit file following form hand has implementation is it lexical \
                          loader machine modify not opengl parser procedurally scanner the this warning was";
    let word = |c: char| c.is_alphanumeric();
    let known = |w: &str| w.is_empty() || BEFORE.split_whitespace().any(|known| known == w);
    // The name of the file can be in front: `config.h.  Generated by configure.`
    let expected = |w: &str| (w.contains('.') && w.ends_with(['.', ':'])) || w.split(|c| !word(c)).all(known);
    let signed = |line: &str| {
        let Some((before, after)) = line.split_once("generated") else { return false };
        let after = after.trim_start();
        let next = after.split(|c| !word(c)).next().unwrap_or_default();
        let rest = if matches!(next, "code" | "file") { after[next.len()..].trim_start() } else { after };
        // `generated = []` and `generated.push(x)` are code.
        let ends = rest.is_empty() || (rest.starts_with(['.', ',', ';', '!', '>', '-', '/', '*']) && !rest[1..].starts_with(word));
        (ends || matches!(next, "by" | "from" | "with" | "using" | "automatically")) && before.split_whitespace().all(expected)
    };
    let lines: Vec<&str> = head.lines().collect();
    // The rest of a sentence from the line before means something else.
    let goes_on = |line: &str| {
        let text = line.trim();
        text.starts_with(|c| !word(c))
            && text.split(word).next().is_some_and(|sign| sign.ends_with(' '))
            && text.ends_with(|c| word(c) || c == ',')
    };
    let starts = |i: &usize| *i == 0 || !goes_on(lines[i - 1]);
    (0..lines.len()).filter(|i| !lines[*i].trim().is_empty()).take(5).filter(starts).any(|i| signed(lines[i]))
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
        || says("autocomplete information to your ide")
        || says("generated by the protocol buffer compiler")
        || (says("do not edit") && says("generated"))
        || says("code produced by gperf")
        || says("meta object code from reading")
        || says("webpackbootstrap")
        || is_signed(&head)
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
            // A library that a page loads, as its authors publish it. In its own project it is code.
            ("js/jquery-3.7.1.js", Role::Vendored),
            ("static/lib/chart.v4.js", Role::Vendored),
            ("d3.v3.js", Role::Vendored),
            ("routes/engine.v2.js", Role::Code),
            ("static/js/jquery.js", Role::Vendored),
            ("src/main/resources/static/js/Bootstrap.js", Role::Vendored),
            ("public/js/underscore-umd.js", Role::Vendored),
            ("wwwroot/lib/jquery/jquery.slim.js", Role::Vendored),
            // Visual Studio puts them there.
            ("src/Web/wwwroot/lib/jquery-validation/additional-methods.js", Role::Vendored),
            ("wwwroot/js/site.js", Role::Code),
            // The editor of p5.js puts it there, and ST's tools the drivers.
            ("libraries/p5.sound.js", Role::Vendored),
            ("libraries/mixer/mixer.js", Role::Code),
            ("Drivers/STM32F1xx_HAL_Driver/Src/stm32f1xx_hal.c", Role::Vendored),
            ("fw/drivers/cmsis/Include/core_cm3.h", Role::Vendored),
            ("Drivers/BSP/led.c", Role::Code),
            ("underscore.js", Role::Code),
            ("src/kelp.pp", Role::Code),
            ("src/moment.js", Role::Code),
            ("js/jquery.cycle.js", Role::Code),
            ("js/app.js", Role::Code),
            ("js/a-1.2.js", Role::Code),
            ("migrations/1.2.0.js", Role::Code),
            ("src/tls1.2.py", Role::Code),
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
            // Code for the tools of a project, and whatever tools keep for themselves.
            (".github/scripts/label.py", Role::Hidden),
            (".docusaurus/registry.js", Role::Hidden),
            ("web/.cache/api-runner.js", Role::Hidden),
            (".eslintrc.js", Role::Hidden),
            (".github/README.md", Role::Docs),
            ("docs/.vitepress/config.ts", Role::Docs),
            ("html/_modules/demo/core.html", Role::Generated),
            ("salt/_modules/disk.py", Role::Code),
            ("api/src-html/x/Ring.html", Role::Generated),
            ("vendor/x/.ci/a.py", Role::Vendored),
            ("../README.md", Role::Docs),
            ("native/CMakeFiles/3.28.3/CompilerIdC/CMakeCCompilerId.c", Role::Generated),
            ("Godeps/_workspace/src/github.com/x/y.go", Role::Vendored),
            ("ios/DerivedData/x/GeneratedAssetSymbols.swift", Role::Generated),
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
            ("web/.cache/x/.y/a.js", Role::Hidden, Some("web/.cache")),
            (".eslintrc.js", Role::Hidden, None),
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
            "build/x/pyvenv.cfg",
            "conda/conda-meta/history",
            "conda/lib/x.py",
            "my-pyvenv.cfg",
            "node_modules/x/pyvenv.cfg",
            "src/x.py",
        ];
        let files: Vec<(String, u64)> = paths.iter().map(|p| (p.to_string(), 1)).collect();
        let filled = Filled::find(&files);
        let held: Vec<_> = paths.iter().map(|p| filled.holding(p)).collect();
        // Not the project itself, and a folder in such a folder is no folder of its own.
        let (a, conda) = (Some(("a", Why::Vendored)), Some(("conda", Why::Vendored)));
        let (build, modules) = (Some(("build", Why::Generated)), Some(("node_modules", Why::Vendored)));
        assert_eq!(held, [None, None, a, a, a, a, a, a, build, conda, conda, None, modules, None]);
    }

    /// Each of these was seen in a folder that the tool had just made.
    #[test]
    fn knows_the_tags_of_many_tools() {
        let held = |tag: &str, path: &str| {
            let files = [(path.to_string(), 1), (tag.to_string(), 1)];
            Filled::find(&files).holding(path).map(|(folder, why)| (folder.to_string(), why))
        };
        for (tag, why) in [
            ("libs/jinja2-3.1.6.dist-info/METADATA", Why::Vendored),
            ("libs/specifications/rake-13.2.1.gemspec", Why::Vendored),
            ("libs/.cargo-checksum.json", Why::Vendored),
            ("libs/CACHEDIR.TAG", Why::Generated),
            ("libs/sort-arrow-sprite.png", Why::Generated),
        ] {
            for path in ["libs/a.py", "libs/a.html"] {
                assert_eq!(held(tag, path), Some(("libs".into(), why)), "{tag}");
            }
        }
        // Pages of documentation are public. The scripts between them belong to the tool.
        for tag in ["html/.buildinfo", "html/search/search_index.json", "html/dynsections.js", "html/element-list"] {
            assert_eq!(held(tag, "html/search.js"), Some(("html".into(), Why::Generated)), "{tag}");
            assert_eq!(held(tag, "html/classRing.html"), None, "{tag}");
        }
        // A package is installed at the top, and somebody has unpacked a wheel. Both can be the project itself.
        for tag in [
            "demo-1.0.dist-info/METADATA",
            "src/specifications/x.rb",
            "src/demo.gemspec",
            "src/demo.egg-info/PKG-INFO",
            "src/x.buildinfo",
            "src/element-list.md",
        ] {
            assert_eq!(held(tag, "src/a.py"), None, "{tag}");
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
        // Most generators say so in the first lines.
        for made in [
            "/* Generated by Cython 3.0.8 */\n",
            "// Generated from Java.g4 by ANTLR 4.13.1\n",
            "/* parser generated by jison 0.4.18 */\n",
            "/*\n * Generated by PEG.js 0.10.0.\n *\n * http://pegjs.org/\n */\n",
            "/* The following code was generated by JFlex 1.4.1 on 1/2/09 3:04 PM */\n",
            "#line 2 \"lex.yy.c\"\n\n#define  YY_INT_ALIGNED short int\n\n/* A lexical scanner generated by flex */\n",
            "/*\n\n    OpenGL loader generated by glad 0.1.34 on Thu Dec 10 2020.\n",
            "/* ANSI-C code produced by gperf version 3.1 */\n",
            "# -*- coding: utf-8 -*-\n\n# Form implementation generated from reading ui file 'main.ui'\n",
            "/****\n** Meta object code from reading C++ file 'window.h'\n",
            "// <auto-generated />\nusing System;\n",
            "// GENERATED CODE - DO NOT MODIFY BY HAND\n",
            "#! /bin/bash\n# Generated automatically by config.status (x) 1\n",
            "/* src/config.h.  Generated from config.h.in by configure.  */\n",
            "// This file was generated. Do not modify manually!\n",
            "/******/ (() => { // webpackBootstrap\n",
            "\"\"\"\nDjango settings for mysite project.\n\nGenerated by 'django-admin startproject' using Django 4.2.2.\n",
            "/* egcb_data.c: Generated by make_egcb_data.py. */\n",
            "<?php\n// This file is generated by Composer\n",
            "<?php\n// @formatter:off\n\n/**\n * A helper file for Laravel, to provide autocomplete information to your IDE\n * Generated for Laravel 7.21.0 on 2020-07-22.\n",
        ] {
            assert_eq!(by_content(made), Role::Generated, "{made}");
        }
        // Others only write about it.
        for own in [
            "// Decodes the blocks generated by block_builder.cc.\n",
            "\"\"\"AST nodes generated by the parser for the compiler.\"\"\"\n",
            "//! Generated code support for enum descriptors.\n",
            "/** Auto-generated unique identifier. */\n",
            "/// Cached size field used in generated code.\n",
            "# Autogenerated wrapper generator for OSS Valkey.\n",
            "generated = []\ngenerated.append(1)\n",
            "module Linguist\n  class Generated\n    # Is it?\n",
            "// Package cover parses coverage profiles\n// generated by \"go test\".\npackage cover\n",
            "/* A session that is played back as\n * generated. */\n",
            "// table_gen.go is generated by cmd/tablegen, the\n// command next to this file.\n",
            "/**\n * sitemap.xml, generated from the routes in `lib/seo.ts`.\n */\n",
            "const comment = \"// This file was generated. Do not modify manually!\"\n",
            "# Keys\n#\n# Map values are\n# taken in order.\n# One by one.\nx = 1\n# generated by the key function\n",
        ] {
            assert_eq!(by_content(own), Role::Code, "{own}");
        }
        // One long line of data does not make a file minified.
        assert_eq!(by_content(&format!("x = [{}]\n{}", "1,".repeat(3000), "y = 1\n".repeat(400))), Role::Code);
    }
}
