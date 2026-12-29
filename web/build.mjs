// Puts the web page together in web/dist: `node web/build.mjs`.
//
// Needs npm/paternity.wasm (see CONTRIBUTING.md) and the network, for the examples.

import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { paternity } from "../npm/lib/index.js";
import { html } from "./markdown.mjs";

const web = dirname(fileURLToPath(import.meta.url));
const root = dirname(web);
const dist = join(web, "dist");

// What the examples compare, and what stands in the fields then.
const EXAMPLES = {
  port: { original: "mapbox/earcut", rewrite: "mapbox/earcut.hpp" },
  independent: { original: "markdown-it/markdown-it", rewrite: "yuin/goldmark" },
  memory: { original: "robfig/cron", rewrite: "sx4im/paternity:bench/cleanroom/rewrites/cron", from: join(root, "bench/cleanroom/rewrites/cron") },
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

const verdict = /<h2>(Score .+?)<\/h2>/.exec(reports.port)[1];

const REPOSITORY = "https://github.com/sx4im/paternity";
const SITE = "https://sx4im.github.io/paternity/";
// What a search engine shows, and for all but the first what stands in the bar and the document that it is made from.
const PAGES = {
  "": {
    title: "paternity: find out if code was derived from another project",
    description: "Compare two code projects and see whether one was ported or rewritten from the other, even in another programming language. Free, and nothing is uploaded.",
  },
  "guide.html": {
    name: "Guide",
    from: "docs/USAGE.md",
    title: "How to compare two code repositories with paternity",
    description: "Compare repositories or folders, find the version that a port was made from, write a report, and use it in CI, in GitHub Actions or with a coding agent.",
  },
  "questions.html": {
    name: "Questions",
    from: "docs/FAQ.md",
    title: "Is this code a rewrite of mine? Questions and answers",
    description: "Can code be compared across programming languages? Does a match prove copying? How is this different from a plagiarism checker such as JPlag or Dolos?",
  },
  "clean-room.html": {
    name: "AI experiment",
    from: "bench/cleanroom/README.md",
    title: "Can an AI do a clean-room rewrite? An experiment",
    description: "An AI agent wrote nine libraries again from their documentation. Four of them contain names or messages of the original that it was never given.",
  },
};

// The same for a machine.
const facts = {
  "@context": "https://schema.org",
  "@type": "SoftwareSourceCode",
  name: "paternity",
  description: PAGES[""].description,
  url: SITE,
  codeRepository: REPOSITORY,
  programmingLanguage: "Rust",
  license: "https://www.apache.org/licenses/LICENSE-2.0",
};

const head = (file) => {
  const { title, description } = PAGES[file];
  return `<title>${title}</title>
<meta name="description" content="${description}">
<link rel="canonical" href="${SITE}${file}">
<meta property="og:type" content="website">
<meta property="og:url" content="${SITE}${file}">
<meta property="og:title" content="${file ? title : "A paternity test for code"}">
<meta property="og:description" content="${description}">
<meta property="og:image" content="${SITE}card.png">
<meta name="twitter:card" content="summary_large_image">${file ? "" : `\n<script type="application/ld+json">${JSON.stringify(facts)}</script>`}`;
};
const bar = (file) => `<nav class="bar" aria-label="Site">
<a href="./"${file ? "" : ' aria-current="page"'}>paternity</a>
${Object.entries(PAGES).filter(([, { name }]) => name).map(([to, { name }]) => `<a href="${to}"${to === file ? ' aria-current="page"' : ""}>${name}</a>`).join("\n")}
<a href="${REPOSITORY}">GitHub</a>
</nav>`;

/** Where a link in a document of the repository leads to on the site. */
const link = (document) => (target) => {
  if (target.startsWith(SITE)) return target.replace(SITE, "./");
  if (/^(https:|#)/.test(target)) return target;
  const [path, part] = join(dirname(document), target).replaceAll("\\", "/").split("#");
  if (!existsSync(join(root, path))) throw new Error(`${document} has a link to ${target}, which is not there.`);
  const page = Object.keys(PAGES).find((file) => PAGES[file].from === path);
  return `${page ?? `${REPOSITORY}/blob/main/${path}`}${part ? `#${part}` : ""}`;
};

const fill = (name, parts) =>
  Object.entries(parts).reduce((page, [mark, text]) => {
    if (!page.includes(`<!-- ${mark} -->`)) throw new Error(`${name} has no place for ${mark}.`);
    return page.replace(`<!-- ${mark} -->`, () => text);
  }, readFileSync(join(web, name), "utf8"));

for (const [file, { from }] of Object.entries(PAGES)) {
  const parts = { head: head(file), bar: bar(file) };
  writeFileSync(join(dist, file || "index.html"), from
    ? fill("page.html", { ...parts, text: html(readFileSync(join(root, from), "utf8"), link(from)) })
    : fill("index.html", { ...parts, scores, verdict }));
}
const addresses = Object.keys(PAGES).map((file) => `<url><loc>${SITE}${file}</loc></url>`);
writeFileSync(join(dist, "sitemap.xml"), `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${addresses.join("\n")}
</urlset>
`);
console.log(`Wrote ${dist}`);
