// Drives the engine, in Node and in browsers.
//
// The engine is a WebAssembly module that imports nothing: it has no way to open a file or a
// connection. It works until it needs something, and then it leaves a request. This file answers
// it with the help of a host. `wasm/src/lib.rs` describes the requests.

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** A list of texts and bytes as one block: each with its length in front. */
function pack(fields) {
  const parts = fields.map((f) => (typeof f === "string" ? encoder.encode(f) : f));
  const block = new Uint8Array(parts.reduce((sum, p) => sum + 4 + p.length, 0));
  const view = new DataView(block.buffer);
  let at = 0;
  for (const part of parts) {
    view.setUint32(at, part.length, true);
    block.set(part, at + 4);
    at += 4 + part.length;
  }
  return block;
}

function unpack(block) {
  const view = new DataView(block.buffer, block.byteOffset, block.byteLength);
  const fields = [];
  for (let at = 0; at < block.length; ) {
    const length = view.getUint32(at, true);
    fields.push(decoder.decode(block.subarray(at + 4, at + 4 + length)));
    at += 4 + length;
  }
  return fields;
}

/** What git said about a repository. The engine turns it into advice. */
export class GitError extends Error {}

/**
 * How the requests of the engine reach a host:
 *
 * - `open({ text, url, reference, name, most })` returns `{ fetched, name, commit, files }`, where `files`
 *   is a sorted list of `[path, size]`. A file larger than `most` will not be read. A path with a slash at its end is a
 *   folder that nobody could look into.
 * - `read(indexes)` returns the bytes of these files, or null for a file that can't be read.
 * - `write(file, text)` writes a report.
 * - `tags({ text, url })` returns the names of all tags.
 */
const answers = {
  async open(host, [text, url, reference, name, most]) {
    const o = await host.open({ text, url, reference, name, most: Number(most) });
    return [o.fetched ? "1" : "", o.name, o.commit ?? "", ...o.files.flatMap(([path, size]) => [path, String(size)])];
  },
  async read(host, indexes) {
    const files = await host.read(indexes.map(Number));
    return files.flatMap((bytes) => (bytes ? ["1", bytes] : ["", ""]));
  },
  async write(host, [file, text]) {
    await host.write(file, text);
    return [];
  },
  tags: (host, [text, url]) => host.tags({ text, url }),
};

/**
 * Runs the engine with the arguments of the command line.
 *
 * @param {WebAssembly.Module} module
 * @param {string[]} args
 * @param {object} host See `answers`.
 * @param {{ color?: boolean, width?: number }} terminal
 * @returns {Promise<{ code: number, out: string, err: string }>}
 */
export async function run(module, args, host, { color = false, width = 100 } = {}) {
  if (WebAssembly.Module.imports(module).length > 0) {
    throw new Error("This is not the engine of paternity: it wants access to the outside.");
  }
  const { memory, input, resume, output, output_length } = (await WebAssembly.instantiate(module, {})).exports;
  let answer = [color ? "1" : "", String(width), ...args];
  for (;;) {
    const block = pack(answer);
    // Making room can move the memory, so this comes first.
    const place = input(block.length) >>> 0;
    new Uint8Array(memory.buffer).set(block, place);
    let crash;
    try {
      resume();
    } catch (error) {
      crash = error;
    }
    const [verb, ...fields] = unpack(new Uint8Array(memory.buffer, output() >>> 0, output_length() >>> 0));
    // Four gigabytes are all that WebAssembly can have.
    if (crash && memory.buffer.byteLength > 3_500_000_000) {
      throw new Error("The two need more memory than there is. Name a folder in each, or use the native program.", { cause: crash });
    }
    if (crash) {
      const reason = verb === "panic" ? fields[0] : crash.message;
      throw new Error(`This is a bug in paternity. Please report it with the two projects. ${reason}`, { cause: crash });
    }
    if (verb === "done") {
      const [code, out, err] = fields;
      return { code: Number(code), out, err };
    }
    if (!Object.hasOwn(answers, verb)) {
      throw new Error(`The engine asked for something unknown: ${verb}`);
    }
    try {
      answer = ["ok", ...(await answers[verb](host, fields))];
    } catch (error) {
      answer = [error instanceof GitError ? "git" : "err", String(error?.message ?? error)];
    }
  }
}
