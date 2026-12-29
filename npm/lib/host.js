// The world outside of the engine, for Node: folders, files and git.

import fs from "node:fs";
import path from "node:path";
import { Repository, sort, tags } from "./git.js";

// Folders that hold no files of a project. All others are listed, so that the reports can say what was left out.
const SKIPPED = new Set([".git", ".hg", ".svn"]);
const MAX_FILES = 1_000_000;
// Linux takes any bytes for a name. Windows opens a long path only if it comes as a text.
const NAMES = process.platform === "win32" ? "utf8" : "buffer";
const below = (dir, name) => (NAMES === "utf8" ? path.join(dir, name) : Buffer.concat([dir, Buffer.from("/"), name]));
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
  const open = [{ dir: NAMES === "utf8" ? root : Buffer.from(root), prefix: "" }];
  while (open.length > 0) {
    const { dir, prefix } = open.pop();
    let entries;
    try {
      entries = fs.readdirSync(dir, { withFileTypes: true, encoding: NAMES });
    } catch (error) {
      if (prefix === "") throw error;
      // The slash at its end says that nobody could look into it.
      files.push({ path: prefix, size: 0, place: dir });
      continue;
    }
    for (const entry of entries) {
      const name = entry.name.toString();
      const place = below(dir, entry.name);
      if (entry.isDirectory()) {
        if (!SKIPPED.has(name)) open.push({ dir: place, prefix: `${prefix}${name}/` });
      } else if (entry.isFile()) {
        // Some folders tell only the names of their files. Reading those fails later, and the reports say so.
        files.push({ path: prefix + name, size: lookAt(place)?.size ?? 0, place });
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

function lookAt(place) {
  try {
    return fs.lstatSync(place);
  } catch {
    return undefined;
  }
}

/** Whether a link in the current folder is on the way to a file. A project under test can bring one along, with the name `reports`. */
function throughALink(file) {
  const windows = process.platform === "win32";
  const split = (way) => way.split(windows ? /[\\/]+/ : /\/+/).filter(Boolean);
  // The other `realpathSync` takes `..` by its text. So does Windows, but elsewhere `a/..` goes to `a` first, which can be a link.
  const real = fs.realpathSync.native;
  const here = real(".");
  const whole = windows ? path.resolve(file) : path.isAbsolute(file) ? file : `${here}/${file}`;
  let at = path.parse(whole).root;
  let rest = split(whole.slice(at.length)).slice(0, -1);
  // One step at a time, because a link of the user can lead to one of the project.
  for (let links = 0; rest.length > 0; ) {
    const next = at.endsWith(path.sep) ? at + rest[0] : at + path.sep + rest[0];
    rest = rest.slice(1);
    if (!lookAt(next)?.isSymbolicLink()) {
      at = next;
      continue;
    }
    const way = path.relative(here, real(at));
    if (++links > 40 || (!path.isAbsolute(way) && way.split(path.sep)[0] !== "..")) return true;
    const target = fs.readlinkSync(next);
    const { root } = path.parse(target);
    if (root) at = root;
    rest = [...split(target.slice(root.length)), ...rest];
  }
  return false;
}

const reason = (error) => String(error.message).replace(/^[A-Z]+: /, "").replace(/,? '.*$/s, "");

export class Host {
  /** @param {{ fetching?: (name: string) => void, temporary?: () => void, protocols?: string[] }} options */
  constructor({ fetching = () => {}, temporary = () => {}, protocols } = {}) {
    this.fetching = fetching;
    // Called before there is a temporary folder.
    this.temporary = temporary;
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
    this.temporary();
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
    if (throughALink(file)) throw new Error(`${file} goes through a link. Name the folder that it leads to.`);
    const there = lookAt(file);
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
    this.temporary();
    return tags(url, this.protocols);
  }

  close() {
    this.last?.close();
    this.last = undefined;
  }
}
