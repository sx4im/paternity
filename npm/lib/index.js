// The programming interface: `const { code, out, err } = await paternity(["a/b", "c/d", "--json"])`.

import { readFileSync } from "node:fs";
import { run } from "./engine.js";
import { Host } from "./host.js";

let engine;

/**
 * Runs paternity as on the command line.
 *
 * @param {string[]} args
 * @param {{ color?: boolean, width?: number, fetching?: (name: string) => void, temporary?: () => void, protocols?: string[] }} options
 * @returns {Promise<{ code: number, out: string, err: string }>}
 */
export async function paternity(args, options = {}) {
  engine ??= await WebAssembly.compile(readFileSync(new URL("../paternity.wasm", import.meta.url)));
  const host = new Host(options);
  try {
    return await run(engine, args, host, options);
  } finally {
    host.close();
  }
}
