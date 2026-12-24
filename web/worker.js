// Runs the engine away from the page, so that the page stays quick.

import { run } from "./engine.js";
import { Host } from "./host.js";

let engine;

onmessage = async ({ data: { original, rewrite, folders } }) => {
  const host = new Host({ folders, progress: (name, done, all) => postMessage({ name, done, all }) });
  try {
    engine ??= await WebAssembly.compile(await (await fetch(new URL("paternity.wasm", import.meta.url))).arrayBuffer());
    const { code, err } = await run(engine, ["-o", "report.html", "-o", "picture.svg", "--", original, rewrite], host);
    postMessage(code === 0 ? { report: host.written.get("report.html"), picture: host.written.get("picture.svg") } : { error: err.trim() });
  } catch (error) {
    postMessage({ error: error.message });
  }
};
