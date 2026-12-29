import assert from "node:assert/strict";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, dirname, join, resolve } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { run } from "../lib/engine.js";
import { paternity } from "../lib/index.js";

const here = dirname(fileURLToPath(import.meta.url));
const program = join(here, "../bin/paternity.js");
const engine = new WebAssembly.Module(readFileSync(join(here, "../paternity.wasm")));

const fixture = (path) => readFileSync(join(here, "../../tests/fixtures", path), "utf8");
const RING = fixture("original/ring.c");
const HOLE = fixture("rewrite/hole.py");

const place = mkdtempSync(join(tmpdir(), "paternity-test-"));
after(() => rmSync(place, { recursive: true, force: true }));
const put = (path, text) => {
  mkdirSync(dirname(join(place, path)), { recursive: true });
  writeFileSync(join(place, path), text);
  return join(place, path);
};
put("old/ring.c", RING);
put("old/LICENSE", "MIT License\n\nCopyright (c) 2020 Ringers\n\nPermission is hereby granted, free of charge, to any person obtaining a copy of this software");
put("old/node_modules/x/index.js", "function never_read() { return 1; }");
put("new/hole.py", HOLE);
const both = [join(place, "old"), join(place, "new")];
const git = (dir, ...args) =>
  execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "init.defaultBranch=main", ...args], {
    cwd: dir,
    env: { ...process.env, GIT_CONFIG_GLOBAL: "/dev/null" },
    encoding: "utf8",
  }).trim();

test("every file names the same version", () => {
  const files = ["Cargo.toml", "wasm/Cargo.toml", "npm/package.json", ".claude-plugin/plugin.json", "action.yml", "skills/paternity/SKILL.md", "README.md", "docs/USAGE.md", "CITATION.cff"];
  const named = files.map((path) => {
    const text = readFileSync(join(here, "../..", path), "utf8");
    return [path, ...new Set([...text.matchAll(/(?:(?<!cff-)version\W+|paternity@v?)(\d+\.\d+\.\d+)/g)].map((m) => m[1]))].join(" ");
  });
  const { version } = JSON.parse(readFileSync(join(here, "../package.json"), "utf8"));
  assert.deepEqual(named, files.map((path) => `${path} ${version}`));
});

test("the package brings the licence of its typeface", () => {
  // The engine holds the fonts, because they are part of the reports.
  const { files } = JSON.parse(readFileSync(join(here, "../package.json"), "utf8"));
  assert.ok(files.includes("OFL.txt"));
  assert.equal(readFileSync(join(here, "../OFL.txt"), "utf8"), readFileSync(join(here, "../../assets/OFL.txt"), "utf8"));
});

test("a signal ends a comparison of folders at once", async () => {
  // Enough for some seconds. While the engine works, no listener in JavaScript gets a turn.
  for (const side of ["long/a", "long/b"]) for (let i = 0; i < 60; i++) put(`${side}/f${i}.c`, RING.replaceAll("ring", `ring${i}`).repeat(120));
  const child = spawn(process.execPath, [program, join(place, "long/a"), join(place, "long/b")], { stdio: "ignore" });
  const ended = new Promise((done) => child.on("exit", (code, signal) => done({ code, signal })));
  await new Promise((go) => setTimeout(go, 500));
  child.kill("SIGINT");
  assert.deepEqual(await ended, { code: null, signal: "SIGINT" });
});

test("the engine can't reach anything", () => {
  assert.deepEqual(WebAssembly.Module.imports(engine), []);
});

test("refuses an engine that wants more", async () => {
  // A module that imports a function `a.b`.
  const bytes = [0, 97, 115, 109, 1, 0, 0, 0, 1, 4, 1, 96, 0, 0, 2, 7, 1, 1, 97, 1, 98, 0, 0];
  const other = new WebAssembly.Module(new Uint8Array(bytes));
  await assert.rejects(run(other, [], {}), /wants access to the outside/);
});

test("compares two folders", async () => {
  const { code, out, err } = await paternity([...both, "--json"]);
  assert.equal(err, "");
  assert.equal(code, 0);
  const report = JSON.parse(out);
  assert.equal(report.verdict, "match");
  assert.equal(report.original.licence, "MIT");
  assert.ok(report.names.examples.some((e) => e.original === "prune_chain" && /^ring\.c:\d+$/.test(e.original_at)));
  assert.ok(!out.includes("never_read"));
});

test("tells the script how it went", async () => {
  assert.equal((await paternity([...both, "--fail-at", "80"])).code, 1);
  const { code, out, err } = await paternity(["no/such/folder/here", both[1]]);
  assert.deepEqual([code, out], [2, ""]);
  assert.equal(err, "There is no folder no/such/folder/here.\n");
});

test("replaces its own reports and nothing else", async () => {
  const older = put("empty.html", "");
  for (const [args, endings] of [[both, ["html", "md", "json", "svg", "txt"]], [["who", both[1], both[0]], ["md", "json", "txt"]]]) {
    for (const file of [...endings.map((ending) => join(place, `${args.length}.${ending}`)), ...(args === both ? [older] : [])]) {
      for (let i = 0; i < 2; i++) assert.deepEqual(await paternity([...args, "-o", file]).then((r) => [r.code, r.err]), [0, `Wrote ${file}\n`]);
    }
  }
  const page = `${" ".repeat(3000)}my notes`;
  for (const [name, text] of Object.entries({
    "README.md": "# Lab\n\nPaternity test, 9 am. Made with paternity 0.1.0\n",
    "package.json": '{\n  "dependencies": { "paternity": "^0.1.0" }\n}\n',
    "blank.txt": page,
  })) {
    const mine = put(`mine/${name}`, text);
    const { code, err } = await paternity([...both, "-o", mine]);
    assert.equal(code, 2, name);
    assert.match(err, /exists and is not a report/);
    assert.equal(readFileSync(mine, "utf8"), text);
  }
});

const inside = async (dir, args) => {
  const cwd = process.cwd();
  process.chdir(dir);
  try {
    return await paternity(args);
  } finally {
    process.chdir(cwd);
  }
};

test("writes nothing through a link that the project brought along", { skip: process.platform === "win32" }, async () => {
  mkdirSync(join(place, "home"));
  mkdirSync(join(place, "checkout/own"), { recursive: true });
  await paternity([...both, "-o", join(place, "home/real.txt")]);
  const before = readFileSync(join(place, "home/real.txt"), "utf8");
  symlinkSync("../home/new.txt", join(place, "checkout/dangling.txt"));
  symlinkSync("../home/real.txt", join(place, "checkout/report.txt"));
  symlinkSync("../home", join(place, "checkout/reports"));
  symlinkSync("own", join(place, "checkout/inside"));
  // These belong to the user, but the way goes on through one of the project.
  symlinkSync("checkout/own", join(place, "deep"));
  symlinkSync("checkout/reports", join(place, "latest"));
  symlinkSync("round", join(place, "round"));
  const write = (file) => inside(join(place, "checkout"), [...both, "--md", "-o", file]);
  const ways = ["reports/new.txt", "./reports/new.txt", "reports//new.txt", "reports/./new.txt", "own/../reports/new.txt", join(place, "checkout/reports/new.txt"), "inside/new.txt"];
  ways.push("../deep/../reports/new.txt", "../latest/new.txt", "../round/new.txt");
  for (const file of ["dangling.txt", "report.txt", ...ways]) assert.equal((await write(file)).code, 2, file);
  assert.deepEqual(readdirSync(join(place, "home")), ["real.txt"]);
  assert.equal(readFileSync(join(place, "home/real.txt"), "utf8"), before);
  symlinkSync("checkout", join(place, "shortcut"));
  symlinkSync(join(place, "home"), join(place, "far"));
  const fine = ["new.txt", "own/new.txt", "own/../next.txt", "../home/real.txt", "../shortcut/own/other.txt", "../far/new.txt", "../deep/../last.txt"];
  for (const file of fine) assert.equal((await write(file)).code, 0, file);
  assert.deepEqual(readdirSync(join(place, "home")).sort(), ["new.txt", "real.txt"]);
  assert.ok(existsSync(join(place, "checkout/last.txt")));
});

test("does not guess what a name means", async () => {
  put("shadow/some/project/a.c", RING);
  // Windows has no such names.
  if (process.platform !== "win32") put("shadow/https:/127.0.0.1:9/some/project/a.c", RING);
  const open = (name) => inside(join(place, "shadow"), [name, both[1]]);
  const { code, err } = await open("some/project");
  assert.equal(code, 2);
  assert.match(err, /\.\/some\/project.*whole link/);
  assert.equal((await open("./some/project")).code, 0);
  // Nothing listens at this port.
  assert.match((await open("https://127.0.0.1:9/some/project")).err, /127\.0\.0\.1:9/);
});

test("does not follow links out of a folder", { skip: process.platform === "win32" }, async () => {
  put("secret/key.py", "def the_secret_function(): pass");
  put("links/a.py", HOLE);
  symlinkSync(join(place, "secret"), join(place, "links/dir"));
  symlinkSync(join(place, "secret/key.py"), join(place, "links/key.py"));
  const { out } = await paternity([join(place, "links"), both[1], "--json"]);
  assert.equal(JSON.parse(out).original.files, 1);
});

test("says what it could not read", { skip: (process.platform === "win32" || process.getuid() === 0) && "nothing is locked here" }, async () => {
  const locked = dirname(put("locked/Company.Core/a.py", HOLE));
  // This one shows the names of its files, but not more.
  const names = dirname(put("locked/names/b.py", HOLE));
  put("locked/ring.c", RING);
  chmodSync(locked, 0);
  chmodSync(names, 0o444);
  const { out } = await paternity([join(place, "old"), join(place, "locked")]);
  chmodSync(locked, 0o700);
  chmodSync(names, 0o700);
  assert.match(out, /Not compared in locked: 2 unreadable files or folders \(Company.Core, names\/b.py\)/);
});

test("reads files with a name in an old encoding", { skip: process.platform !== "linux" && "names are always Unicode here" }, async () => {
  put("latin/x.txt", "");
  writeFileSync(Buffer.concat([Buffer.from(join(place, "latin/caf")), Buffer.from([0xe9]), Buffer.from(".py")]), HOLE);
  const { out } = await paternity([join(place, "old"), join(place, "latin")]);
  assert.match(out, /MATCH/);
  assert.match(out, /caf\ufffd\.py/);
});

test("reads a repository without a checkout, and leaves nothing behind", async () => {
  const dir = join(place, "repo");
  put("repo/src/ring.c", RING);
  put("repo/big.bin", "x".repeat(2_000_000));
  git(dir, "init", "-q");
  git(dir, "config", "uploadpack.allowFilter", "true");
  git(dir, "add", "-A");
  git(dir, "commit", "-qm", "one");
  const url = `file://${dir}`;
  const leftovers = () => readdirSync(tmpdir()).filter((f) => f.startsWith("paternity-") && !f.startsWith("paternity-test-"));
  const before = leftovers();
  const { Host } = await import("../lib/host.js");
  const host = new Host({ protocols: ["file"] });
  const opened = await host.open({ text: "t/t", url, reference: "", name: "t/t", most: 1_500_000 });
  assert.deepEqual(opened.files, [["big.bin", 1_500_001], ["src/ring.c", RING.length]]);
  assert.equal(opened.commit, git(dir, "rev-parse", "HEAD"));
  const [big, ring, none] = await host.read([0, 1, 7]);
  assert.deepEqual([big, ring.toString(), none], [null, RING, null]);
  assert.notDeepEqual(leftovers(), before);
  host.close();
  assert.deepEqual(leftovers(), before);

  git(dir, "tag", "v1.0.0");
  assert.deepEqual(await host.tags({ url }), ["v1.0.0"]);
  // Only https is fetched, whatever the address says.
  const strict = new Host();
  await assert.rejects(strict.open({ text: "t/t", url, reference: "", name: "t/t", most: 10 }), /not allowed/);
  const evil = "ext::sh -c touch% owned";
  await assert.rejects(strict.open({ text: "t/t", url: evil, reference: "", name: "t/t", most: 10 }));
  assert.ok(!existsSync("owned"));
  assert.deepEqual(leftovers(), before);
});

test("git takes orders from the user alone", () => {
  put("origin/ring.c", RING);
  const dir = join(place, "origin");
  git(dir, "init", "-q");
  git(dir, "add", "-A");
  git(dir, "commit", "-qm", "one");
  const link = `[url "file://${dir.replaceAll("\\", "/")}"]\n\tinsteadOf = https://github.com/me/mine\n`;
  const config = put("gitconfig", `${link}[protocol "file"]\n\tallow = always\n`);
  // A program with the name `git` in the current folder, for people who have `.` in their PATH.
  const planted = put("project/git", "#!/bin/sh\ntouch started\nexit 1\n");
  chmodSync(planted, 0o755);
  const env = { ...process.env, GIT_CONFIG_GLOBAL: config, PATH: `.${delimiter}${process.env.PATH}` };
  const trace = join(place, "trace");
  for (const name of ["GIT_TRACE", "GIT_TRACE2_EVENT", "GIT_DIR", "GIT_OBJECT_DIRECTORY", "GIT_SHALLOW_FILE"]) env[name] = trace;
  const { status, stderr } = spawnSync(process.execPath, [program, "me/mine", both[1]], { encoding: "utf8", cwd: join(place, "project"), env });
  assert.deepEqual([status, stderr], [0, ""]);
  assert.ok(!existsSync(trace));
  assert.ok(!existsSync(join(place, "project/started")));
});

test("explains why a repository can't be read", () => {
  const config = put("gitconfig-gone", `[url "file://${place}/gone"]\n\tinsteadOf = https://github.com/me/gone\n[protocol "file"]\n\tallow = always\n`);
  const go = (env) => spawnSync(process.execPath, [program, "me/gone", both[1]], { encoding: "utf8", env: { ...process.env, ...env } });
  const gone = go({ GIT_CONFIG_GLOBAL: config });
  assert.equal(gone.status, 2);
  assert.match(gone.stderr, /^https:\/\/github.com\/me\/gone can't be fetched\. Git says: fatal: /);
  const without = go({ PATH: place, Path: place });
  assert.deepEqual([without.status, without.stdout], [2, ""]);
  assert.match(without.stderr, /Git is needed to fetch a repository/);
});

test("defuses a bomb: a few hundred bytes that unfold to ten billion paths", async () => {
  const dir = join(place, "bomb");
  put("bomb/a.c", "int a;");
  git(dir, "init", "-q");
  let entry = `100644 blob ${git(dir, "hash-object", "-w", "a.c")}`;
  for (let level = 0; level < 10; level++) {
    const input = Array.from({ length: 10 }, (_, i) => `${entry}\t${i}.c\n`).join("");
    entry = `040000 tree ${execFileSync("git", ["mktree"], { cwd: dir, input, encoding: "utf8" }).trim()}`;
  }
  git(dir, "update-ref", "refs/heads/main", git(dir, "commit-tree", "-m", "boom", entry.split(" ")[2]));
  const { Host } = await import("../lib/host.js");
  const host = new Host({ protocols: ["file"] });
  await assert.rejects(host.open({ text: "t/t", url: `file://${dir}`, reference: "main", name: "t/t", most: 1_500_000 }), /far too many files/);
});

test("does not unfold a large file in memory", async () => {
  const dir = join(place, "unfold");
  put("unfold/a.c", "int a;");
  writeFileSync(join(dir, "1.bin"), Buffer.alloc(140 << 20));
  writeFileSync(join(dir, "2.bin"), Buffer.concat([Buffer.alloc(140 << 20), Buffer.from("1")]));
  git(dir, "init", "-q");
  git(dir, "add", "-A");
  git(dir, "commit", "-qm", "one");
  const { Host } = await import("../lib/host.js");
  const host = new Host({ protocols: ["file"] });
  const open = () => host.open({ text: "t/t", url: `file://${dir}`, reference: "", name: "t/t", most: 1_500_000 });
  // The server is on this machine and has the same limit, so it gets packs that it can send as they are.
  git(dir, "-c", "core.bigFileThreshold=32m", "repack", "-adq");
  assert.equal((await open()).files.length, 3);
  // As the difference to another file, git can't read it in pieces.
  git(dir, "repack", "-adfq");
  await assert.rejects(open(), /over limit/);
  host.close();
});

// This git starts another one, as it does on Windows.
test("nobody waits for a git that takes too long, or talks too much", async () => {
  const dir = join(place, "slow");
  mkdirSync(dir);
  git(dir, "init", "-q", "--bare");
  const { git: run } = await import("../lib/git.js");
  const start = Date.now();
  const alias = (command) => run(dir, ["-c", `alias.other=!${command}`, "other"], { limit: 1000, most: 1000 });
  await assert.rejects(alias("while echo more; do :; done"), /far too many files/);
  await assert.rejects(alias("while [ -e HEAD ]; do :; done"), /git takes far too long/);
  assert.ok(Date.now() - start < 10_000);
  // A helper that unpacks what it has got needs nobody, so it doesn't notice when git is gone.
  await assert.rejects(alias("(while [ -e HEAD ]; do echo >> lines; done) & wait"), /git takes far too long/);
  const before = statSync(join(dir, "lines")).size;
  await new Promise((go) => setTimeout(go, 300));
  assert.equal(statSync(join(dir, "lines")).size, before);
});

test("finds this process and its parent", { skip: process.platform === "win32" }, async () => {
  const { listed, processes } = await import("../lib/git.js");
  const has = (list) => list.some(([id, parent]) => id === process.pid && parent === process.ppid);
  assert.ok(has(processes()));
  // This is for systems without `/proc`, such as macOS.
  assert.ok(has(listed()) || !existsSync("/bin/ps"));
});

test("a program that is stopped takes git with it", { skip: process.platform === "win32" }, async () => {
  const [started, temporary] = ["started", "temporary"].map((name) => join(place, name));
  mkdirSync(temporary);
  // A server that never says anything, and doesn't notice when git is gone.
  const server = put("server.sh", `while echo >> ${started}; do :; done`);
  const link = `[url "ext::sh ${server}"]\n\tinsteadOf = https://github.com/me/mine\n`;
  const config = put("gitconfig-ext", `${link}[protocol "ext"]\n\tallow = always\n`);
  const env = { ...process.env, GIT_CONFIG_GLOBAL: config, TMPDIR: temporary };
  const child = spawn(process.execPath, [program, "me/mine", both[1]], { env, stdio: "ignore" });
  const wait = (ms) => new Promise((go) => setTimeout(go, ms));
  for (let i = 0; i < 100 && !existsSync(started); i++) await wait(100);
  child.kill("SIGTERM");
  assert.equal(await new Promise((go) => child.on("close", go)), 143);
  const before = statSync(started).size;
  await wait(300);
  assert.equal(statSync(started).size, before);
  assert.deepEqual(readdirSync(temporary), []);
});

test("reads folders of git strictly", async () => {
  const { list } = await import("../lib/git.js");
  const root = "0".repeat(40);
  const files = (mode) => list(root, new Map([[root, Buffer.concat([Buffer.from(`${mode} a.c\0`), Buffer.alloc(20)])]])).map((f) => f.path);
  for (const mode of ["100644", "100755", "100600"]) assert.deepEqual(files(mode), ["a.c"], mode);
  assert.deepEqual(files("160000"), ["a.c/"], "a submodule");
  assert.deepEqual(files("120000"), [], "a link");
  for (const mode of ["644a", "+100644", "40000000000100644", ""]) assert.throws(() => files(mode), /a folder in it is broken/, mode);
});

test("deep nesting does not exhaust the small stack of WebAssembly", async () => {
  const opened = { js: "(function(){\n", ts: "[{a:(\n", py: "f([\n", c: "{(\n", rs: "{ if (\n", rb: "if x then [\n", go: "func(){\n", hs: "(let (\n", lua: "(function()\n", sh: "$( (\n", php: "<?php (function(){\n", swift: '"\\(\n', kt: '"${\n', cs: '$"{\n', html: "<div>\n", ex: "fn -> (\n" };
  for (const [ending, text] of Object.entries(opened)) put(`deep/a.${ending}`, RING + text.repeat(60_000));
  const { code, out, err } = await paternity([join(place, "deep"), both[1], "--json"]);
  assert.deepEqual([code, err], [0, ""]);
  assert.equal(JSON.parse(out).original.files, Object.keys(opened).length - 1); // HTML is no code.
});

test("works as a program", () => {
  const go = (...args) => spawnSync(process.execPath, [program, ...args], { encoding: "utf8", cwd: place });
  const { status, stdout, stderr } = go("old", "new");
  assert.deepEqual([status, stderr], [0, ""]);
  assert.match(stdout, /MATCH/);
  assert.ok(!stdout.includes("\u001b"), "no colors in a pipe");
  assert.match(go("--version").stdout, /^paternity \d+\.\d+\.\d+\n$/);
  assert.match(go().stdout, /paternity <original> <rewrite>/);
  assert.equal(go("old").status, 2);
});

test("colors follow the usual variables", () => {
  const { NO_COLOR, FORCE_COLOR, CLICOLOR_FORCE, ...rest } = process.env;
  for (const [env, want] of [
    [{}, false],
    [{ FORCE_COLOR: "1" }, true],
    [{ FORCE_COLOR: "0" }, false],
    [{ CLICOLOR_FORCE: "1" }, true],
    [{ CLICOLOR_FORCE: "1", NO_COLOR: "1" }, false],
    [{ FORCE_COLOR: "1", NO_COLOR: "0" }, true],
  ]) {
    const { stdout } = spawnSync(process.execPath, [program, "old", "new"], { encoding: "utf8", cwd: place, env: { ...rest, ...env } });
    assert.equal(stdout.includes("\u001b"), want, JSON.stringify(env));
  }
});

test("says the same as the native program", { skip: !process.env.PATERNITY && "set PATERNITY to compare" }, async () => {
  const other = resolve(process.env.PATERNITY);
  const native = (args) => spawnSync(other, args, { encoding: "utf8", cwd: place, env: { ...process.env, COLUMNS: "100" } });
  const cwd = process.cwd();
  process.chdir(place);
  try {
    for (const args of [
      ["old", "new"],
      ["old", "new", "--json", "--full"],
      ["./old/", "../" + place.split("/").at(-1) + "/new", "--md"],
      ["who", "new", "old", "links"],
      [place, "old/ring.c", "--color"],
      ["nope", "old"],
      ["old", "new", "--bogus"],
      ["old/LICENSE", "new"],
      ["--help"],
    ]) {
      const n = native(args);
      const j = await paternity(args);
      assert.deepEqual([j.code, j.out, j.err], [n.status, n.stdout, n.stderr], args.join(" "));
    }
  } finally {
    process.chdir(cwd);
  }
});
