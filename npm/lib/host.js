// The world outside of the engine, for Node: folders, files and git.

import fs from "node:fs";
import path from "node:path";
import { Repository, sort, tags } from "./git.js";

// Folders that are never a project's own code, and can be huge.
const SKIPPED = new Set([".git", ".hg", ".svn", "node_modules", ".venv", "venv", "__pycache__", ".tox"]);
const MAX_DEPTH = 100;
const MAX_FILES = 1_000_000;
// How reports begin, as in src/session.rs. A file that begins in another way belongs to somebody else.
const STARTS = [
  "<!doctype html>\n<!-- Made with paternity ",
  "<!-- Made with paternity ",
  '<svg xmlns="http://www.w3.org/2000/svg" class="paternity"',
  '{\n  "paternity": "',
  "\n  Paternity test",
];

/** What to call a folder in the report. Of an absolute path only the end, because the rest says more about the user. */
function nameOf(text) {
  const last = path.basename(fs.realpathSync(text)) || "project";
  const parts = text.split(process.platform === "win32" ? /[\\/]/ : "/").filter((p) => p !== "" && p !== ".");
  while (parts[0] === "..") parts.shift();
  return path.isAbsolute(text) || parts.length === 0 || parts.includes("..") ? last : parts.join("/");
}

/** Lists a folder, or a single file. Links in it are not followed. */
function folder(root) {
  const name = nameOf(root);
  const about = fs.statSync(root);
  if (!about.isDirectory()) {
    return { name, files: [{ path: path.basename(root), size: about.size, place: root }] };
  }
  const files = [];
  const open = [{ dir: root, prefix: "", depth: 0 }];
  while (open.length > 0) {
    const { dir, prefix, depth } = open.pop();
    let entries;
    try {
      entries = fs.readdirSync(dir, { withFileTypes: true });
    } catch (error) {
      // Only the folder that was asked for has to be readable.
      if (depth === 0) throw error;
      continue;
    }
    for (const entry of entries) {
      const place = path.join(dir, entry.name);
      if (entry.isDirectory()) {
        // Tools that build things mark the folders of their results.
        if (depth < MAX_DEPTH && !SKIPPED.has(entry.name) && !fs.existsSync(path.join(place, "CACHEDIR.TAG"))) {
          open.push({ dir: place, prefix: `${prefix}${entry.name}/`, depth: depth + 1 });
        }
      } else if (entry.isFile()) {
        const size = fs.lstatSync(place, { throwIfNoEntry: false })?.size;
        if (size !== undefined) files.push({ path: prefix + entry.name, size, place });
      }
    }
    if (files.length > MAX_FILES) throw new Error("it holds more than a million files");
  }
  return { name, files: sort(files) };
}

/** At most `most` bytes, in case the file grew. Larger ones are left out. */
function readFile(place, most) {
  let file;
  try {
    file = fs.openSync(place, "r");
    const size = Math.min(fs.fstatSync(file).size, most) + 1;
    const bytes = Buffer.alloc(size);
    let read = 0;
    for (let n; read < size && (n = fs.readSync(file, bytes, read, size - read, null)) > 0; ) read += n;
    return read < size ? bytes.subarray(0, read) : null;
  } catch {
    return null;
  } finally {
    if (file !== undefined) fs.closeSync(file);
  }
}

function isReport(file) {
  const start = Buffer.alloc(200);
  const open = fs.openSync(file, "r");
  const text = start.toString("utf8", 0, fs.readSync(open, start));
  fs.closeSync(open);
  return text === "" || STARTS.some((s) => text.startsWith(s));
}

/** `reports/x.html` belongs into this folder. A project under test can bring a link along that has the name `reports`. */
function leadsAway(file) {
  const parts = file.split(/[\\/]/);
  if (path.isAbsolute(file) || parts.includes("..") || !fs.existsSync(path.dirname(file))) return false;
  const way = path.relative(fs.realpathSync("."), fs.realpathSync(path.dirname(file)));
  return path.isAbsolute(way) || way.split(path.sep)[0] === "..";
}

const reason = (error) => String(error.message).replace(/^[A-Z]+: /, "").replace(/,? '.*$/s, "");

export class Host {
  /** @param {{ fetching?: (name: string) => void, protocols?: string[] }} options */
  constructor({ fetching = () => {}, protocols } = {}) {
    this.fetching = fetching;
    this.protocols = protocols;
  }

  async open({ text, url, reference, name, most }) {
    this.close();
    // A link comes without a text, because it is never a folder.
    if (text && fs.existsSync(text)) {
      let found;
      try {
        found = folder(text);
      } catch (error) {
        throw new Error(`${text} can't be read: ${reason(error)}.`);
      }
      this.read = async (indexes) => indexes.map((i) => (found.files[i] ? readFile(found.files[i].place, most) : null));
      return { fetched: false, name: found.name, files: found.files.map((f) => [f.path, f.size]) };
    }
    if (!url) throw new Error(`There is no folder ${text}.`);
    this.fetching(name);
    const repository = await Repository.fetch({ url, reference, most }, this.protocols);
    this.last = repository;
    this.read = (indexes) => repository.read(indexes);
    // A file that stayed on the server is larger than anything that will be read.
    const files = repository.files.map((f) => [f.path, f.size ?? most + 1]);
    return { fetched: true, name, commit: repository.commit, files };
  }

  async read() {
    throw new Error("No project is open.");
  }

  async write(file, text) {
    if (leadsAway(file)) throw new Error(`${file} goes through a link that leads out of this folder.`);
    const there = fs.lstatSync(file, { throwIfNoEntry: false });
    if (there && !(there.isFile() && isReport(file))) {
      throw new Error(`${file} exists and is not a report of paternity. Choose another name.`);
    }
    try {
      if (there) fs.unlinkSync(file);
      // Fails if there is anything with this name, even a link to nothing.
      fs.writeFileSync(file, text, { flag: "wx" });
    } catch (error) {
      throw new Error(`${file} can't be written: ${reason(error)}.`);
    }
  }

  async tags({ url }) {
    return tags(url, this.protocols);
  }

  close() {
    this.last?.close();
    this.last = undefined;
  }
}
