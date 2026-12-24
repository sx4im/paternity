// Puts the web page together in web/dist: `node web/build.mjs`.
//
// Needs npm/paternity.wasm (see CONTRIBUTING.md) and the network, for the examples.

import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { paternity } from "../npm/lib/index.js";

const web = dirname(fileURLToPath(import.meta.url));
const root = dirname(web);
const dist = join(web, "dist");

// What the examples compare, and what stands in the fields then.
const EXAMPLES = {
  port: { original: "mapbox/earcut", rewrite: "mapbox/earcut.hpp" },
  independent: { original: "markdown-it/markdown-it", rewrite: "yuin/goldmark" },
  memory: { original: "robfig/cron", rewrite: "OWNER/paternity:bench/cleanroom/rewrites/cron", from: join(root, "bench/cleanroom/rewrites/cron") },
};

rmSync(dist, { recursive: true, force: true });
mkdirSync(join(dist, "examples"), { recursive: true });
for (const file of ["style.css", "icon.svg", "card.png", "app.js", "worker.js", "host.js"]) cpSync(join(web, file), join(dist, file));
cpSync(join(root, "npm/lib/engine.js"), join(dist, "engine.js"));
cpSync(join(root, "npm/paternity.wasm"), join(dist, "paternity.wasm"));
for (const font of ["body.woff2", "head.woff2", "OFL.txt"]) cpSync(join(root, "assets", font), join(dist, font));

const reports = {};
for (const [name, { original, rewrite, from }] of Object.entries(EXAMPLES)) {
  const file = join(dist, "examples", `${name}.html`);
  const { code, err } = await paternity([original, from ?? rewrite, "-o", file, "-o", file.replace(/html$/, "svg")]);
  if (code !== 0) throw new Error(err);
  reports[name] = readFileSync(file, "utf8");
}
const names = Object.fromEntries(Object.entries(EXAMPLES).map(([name, { original, rewrite }]) => [name, { original, rewrite }]));
writeFileSync(join(dist, "examples/names.json"), JSON.stringify(names));

/** The first element of a report that starts with this, up to its end. */
function cut(report, start, end) {
  const from = report.indexOf(start);
  if (from < 0) throw new Error(`The report has no ${start}.`);
  return report.slice(from, report.indexOf(end, from) + end.length);
}
// The marker of the pair says nothing here.
const scores = cut(reports.port, '<svg class="scores"', "</svg>").replace(/<(rect|text) class="(here|this)".*?(\/>|<\/text>)/gs, "").replace(/ This pair scores \d+\./, "");

const page = readFileSync(join(web, "index.html"), "utf8").replace("<!-- scores -->", () => scores);
writeFileSync(join(dist, "index.html"), page);
console.log(`Wrote ${dist}`);
