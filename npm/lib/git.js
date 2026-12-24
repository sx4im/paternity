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

// What git may say about a project, in bytes. A few folders that hold each other many times can
// stand for billions of files.
const MAX_LIST = 150_000_000;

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
      if (size > most) return fail(new GitError("it lists far too many files"));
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

    // Asking for a file that stayed on the server is an error, so this lists what is here.
    const check = "--batch-check=%(objecttype) %(objectname) %(objectsize)";
    const here = await git(this.dir, ["cat-file", "--batch-all-objects", "--unordered", check]);
    const sizes = new Map();
    for (const line of here.toString().split("\n")) {
      const [type, hash, size] = line.split(" ");
      if (type === "blob") sizes.set(hash, Number(size));
    }
    const list = await git(this.dir, ["ls-tree", "-r", "-z", "--full-tree", "FETCH_HEAD"]);
    this.files = [];
    for (const entry of list.toString().split("\0")) {
      const tab = entry.indexOf("\t");
      const [mode, type, hash] = entry.slice(0, tab).split(" ");
      // Plain files. Links and submodules lead elsewhere.
      if (tab > 0 && type === "blob" && ["100644", "100755", "100664"].includes(mode)) {
        this.files.push({ path: entry.slice(tab + 1), size: sizes.get(hash), hash });
      }
    }
    sort(this.files);
  }

  async read(indexes) {
    const wanted = indexes.map((i) => this.files[i]);
    const here = wanted.filter((f) => f?.size !== undefined);
    const input = here.map((f) => `${f.hash}\n`).join("");
    const most = here.reduce((sum, f) => sum + f.size + 200, 0);
    const out = here.length > 0 ? await git(this.dir, ["cat-file", "--batch", "--buffer"], { input, most }) : Buffer.alloc(0);
    let at = 0;
    // Each file is a line with the hash, the type and the size, and then the bytes.
    return wanted.map((f) => {
      if (f?.size === undefined) return null;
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

/** By path, in the order of the bytes, as the native program does it. */
export function sort(files) {
  const keys = new Map(files.map((f) => [f, Buffer.from(f.path)]));
  return files.sort((a, b) => Buffer.compare(keys.get(a), keys.get(b)));
}
