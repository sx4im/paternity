// Git that runs no code and asks no questions. Nothing from a remote repository is written to disk
// as a file: git fetches into a bare repository in a temporary folder, and the files are read from
// its object store.

import { spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { GitError } from "./engine.js";

// A user can tell git to replace https with ssh, so that is fine too.
const PROTOCOLS = ["https", "ssh"];

const SETTINGS = [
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
];

// What git may say about a project, in bytes.
const MAX_LIST = 150_000_000;
const TOO_MANY = "it lists far too many files";

// Variables of git that stay: the user's own configuration, certificates and ssh. The others can
// change what it reads, writes and trusts. Windows doesn't mind lowercase.
const DROPPED = /^GIT_(?!CONFIG_|EXEC_PATH|PROXY_SSL_|SSH|SSL_CA|SSL_CERT|SSL_KEY)/i;

const temporary = new Set();
const remove = (dir) => {
  temporary.delete(dir);
  rmSync(dir, { recursive: true, force: true, maxRetries: 3 });
};
process.on("exit", () => temporary.forEach(remove));

function newFolder() {
  const dir = mkdtempSync(join(tmpdir(), "paternity-"));
  temporary.add(dir);
  return dir;
}

/** Works in a folder of our own. What lies in the current folder can be the work of somebody else, even a program with the name `git`. */
function git(dir, args, { protocols = [], input = "", most = MAX_LIST } = {}) {
  const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => !DROPPED.test(name)));
  Object.assign(env, { GIT_TERMINAL_PROMPT: "0", GIT_ASKPASS: "", SSH_ASKPASS: "", GIT_NO_LAZY_FETCH: "1", LC_ALL: "C" });
  // For one piece of memory. A server can send some hundred bytes that stand for gigabytes.
  env.GIT_ALLOC_LIMIT = "128m";
  const settings = [...SETTINGS, ...protocols.map((p) => `protocol.${p}.allow=always`)].flatMap((s) => ["-c", s]);
  return new Promise((done, fail) => {
    const child = spawn("git", ["--git-dir", ".", ...settings, ...args], { cwd: dir, env, shell: false, windowsHide: true });
    const out = [];
    const err = [];
    let size = 0;
    child.stdout.on("data", (d) => {
      size += d.length;
      if (size <= most) return out.push(d);
      child.kill("SIGKILL");
    });
    let said = 0;
    child.stderr.on("data", (d) => (said += d.length) < 100_000 && err.push(d));
    child.on("error", (e) => {
      const missing = "Git is needed to fetch a repository. Install it, or give folders instead.";
      fail(new Error(e.code === "ENOENT" ? missing : `Git can't be started: ${e.message}.`));
    });
    child.on("close", (code) => {
      if (size > most) return fail(new GitError(TOO_MANY));
      if (code === 0) return done(Buffer.concat(out));
      const lines = Buffer.concat(err).toString().split("\n").map((l) => l.trim()).filter(Boolean);
      // The first line often says more than the last.
      const said = lines.find((l) => l.startsWith("fatal:") || l.startsWith("error:")) ?? lines.at(-1);
      fail(new GitError(said ?? "it gave no reason"));
    });
    // Git may stop before it has read everything.
    child.stdin.on("error", () => {});
    child.stdin.end(input);
  });
}

/** All tags of a repository. */
export async function tags(url, protocols = PROTOCOLS) {
  const dir = newFolder();
  try {
    await git(dir, ["init", "--quiet", "--bare", "--template="]);
    const list = await git(dir, ["ls-remote", "--quiet", "--tags", "--refs", "--", url], { protocols });
    return list.toString().split("\n").flatMap((line) => line.split("\trefs/tags/").slice(1, 2));
  } finally {
    remove(dir);
  }
}

/** One commit of a repository, in a bare repository of our own. */
export class Repository {
  static async fetch({ url, reference, most }, protocols = PROTOCOLS) {
    const r = new Repository();
    r.dir = newFolder();
    try {
      await r.#fetch(url, reference || "HEAD", most, protocols);
      return r;
    } catch (error) {
      r.close();
      throw error;
    }
  }

  async #fetch(url, reference, most, protocols) {
    await git(this.dir, ["init", "--quiet", "--bare", "--template="]);
    // Files of this size or more stay on the server.
    const filter = `--filter=blob:limit=${most + 1}`;
    const options = ["fetch", "--quiet", "--depth=1", "--no-tags", "--no-recurse-submodules", filter, "--"];
    await git(this.dir, [...options, url, reference], { protocols });
    this.commit = (await git(this.dir, ["rev-parse", "--verify", "FETCH_HEAD^{commit}"])).toString().trim();
    const root = (await git(this.dir, ["rev-parse", "--verify", "FETCH_HEAD^{tree}"])).toString().trim();

    // Asking for a file that stayed on the server is an error, so this lists what is here.
    const check = "--batch-check=%(objecttype) %(objectname) %(objectsize)";
    const here = await git(this.dir, ["cat-file", "--batch-all-objects", "--unordered", check]);
    const objects = here.toString().split("\n").map((line) => line.split(" "));
    const of = (kind) => objects.filter(([type]) => type === kind).map(([, hash, size]) => ({ hash, size: Number(size) }));
    const trees = of("tree");
    if (trees.reduce((sum, t) => sum + t.size, 0) > MAX_LIST) throw new GitError(TOO_MANY);
    const folders = new Map((await this.#contents(trees)).map((folder, i) => [trees[i].hash, folder]));
    const sizes = new Map(of("blob").map((f) => [f.hash, f.size]));
    this.files = sort(list(root, folders).map((f) => ({ ...f, size: sizes.get(f.hash) })));
  }

  async read(indexes) {
    const wanted = indexes.map((i) => this.files[i]);
    const here = (f) => f?.size !== undefined;
    const texts = (await this.#contents(wanted.filter(here))).values();
    return wanted.map((f) => (here(f) ? texts.next().value : null));
  }

  /** What git has under the hashes of these objects. */
  async #contents(objects) {
    if (objects.length === 0) return [];
    const input = objects.map((o) => `${o.hash}\n`).join("");
    const most = objects.reduce((sum, o) => sum + o.size + 200, 0);
    const out = await git(this.dir, ["cat-file", "--batch", "--buffer"], { input, most });
    let at = 0;
    // Each one is a line with the hash, the type and the size, and then the bytes.
    return objects.map((f) => {
      const start = out.indexOf(10, at) + 1;
      const size = Number(out.toString("latin1", at, start - 1).split(" ").at(-1));
      if (start === 0 || size !== f.size) throw new Error("git stopped while reading the files.");
      at = start + size + 1;
      return out.subarray(start, start + size);
    });
  }

  close() {
    remove(this.dir);
  }
}

/**
 * All plain files below a folder, with their hashes. A few folders that hold each other many times can stand for billions of
 * files. `git ls-tree -r` would list them all, and on Windows it can't be stopped: there `git` often is a small program that
 * starts the real one.
 */
export function list(root, folders) {
  const files = [];
  const open = [["", root]];
  let size = 0;
  while (open.length > 0) {
    const [above, hash] = open.pop();
    const folder = folders.get(hash);
    if (!folder) throw new GitError("a folder in it is missing");
    for (let at = 0; at < folder.length; ) {
      // The mode, a space, the name, a zero, and the hash in bytes.
      const zero = folder.indexOf(0, at);
      const end = zero + 1 + root.length / 2;
      const [, mode, name] = /^([0-7]+) (.*)$/s.exec(folder.toString("utf8", at, Math.max(at, zero))) ?? [];
      if (!mode || end > folder.length) throw new GitError("a folder in it is broken");
      const path = above + name;
      size += Buffer.byteLength(path) + 100;
      if (size > MAX_LIST) throw new GitError(TOO_MANY);
      const hash = folder.toString("hex", zero + 1, end);
      const kind = Number.parseInt(mode, 8) & 0o170000;
      if (kind === 0o040000) open.push([`${path}/`, hash]);
      // Links and submodules lead elsewhere.
      if (kind === 0o100000) files.push({ path, hash });
      at = end;
    }
  }
  return files;
}

/** By path, in the order of the bytes, as the native program does it. */
export function sort(files) {
  const keys = new Map(files.map((f) => [f, Buffer.from(f.path)]));
  return files.sort((a, b) => Buffer.compare(keys.get(a), keys.get(b)));
}
