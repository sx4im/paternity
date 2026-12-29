// Drives the page in a real browser, with a GitHub made of folders: `node --test web/test/page.test.mjs`.
// Build the page first. Needs Playwright with Chromium.

import assert from "node:assert/strict";
import { createServer } from "node:http";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, extname, join } from "node:path";
import { after, before, beforeEach, test } from "node:test";
import { fileURLToPath } from "node:url";
import { paternity } from "../../npm/lib/index.js";

const { chromium } = createRequire(import.meta.url)("playwright");
const here = dirname(fileURLToPath(import.meta.url));
const dist = join(here, "../dist");
const fixture = (path) => readFileSync(join(here, "../../tests/fixtures", path), "utf8");
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".json": "application/json", ".woff2": "font/woff2" };
const COMMIT = "0123456789abcdef0123456789abcdef01234567";

/** Repositories of the GitHub in this test: files by path. */
const repositories = {
  "holes/ring": { "src/ring.c": fixture("original/ring.c"), "README.md": "Rings", "node_modules/x.js": "function never_read() {}" },
  "holes/hole": { "hole.py": fixture("rewrite/hole.py"), "a b/ü#?.py": "def with_a_name_that_needs_care(): pass" },
};
let server, browser, page, address, asked, trouble, limit;

before(async () => {
  assert.ok(existsSync(join(dist, "index.html")), "Build the page first: node web/build.mjs");
  server = createServer((request, response) => {
    // In a folder, as on GitHub.
    const [, path] = /^\/paternity\/(.*)$/.exec(decodeURIComponent(new URL(request.url, "http://x").pathname)) ?? [];
    const file = join(dist, path || "index.html");
    const found = path !== undefined && existsSync(file);
    response.writeHead(found ? 200 : 404, { "content-type": TYPES[extname(file)] ?? "text/plain" });
    response.end(found ? readFileSync(file) : "");
  });
  await new Promise((go) => server.listen(0, "127.0.0.1", go));
  address = `http://127.0.0.1:${server.address().port}/paternity/`;
  browser = await chromium.launch({ ignoreDefaultArgs: ["--hide-scrollbars"] });
});
after(async () => {
  await browser?.close();
  server?.close();
});

beforeEach(async (t) => {
  await page?.context().close();
  const context = await browser.newContext();
  page = await context.newPage();
  [asked, trouble, limit] = [[], [], false];
  page.on("console", (m) => m.type() === "error" && trouble.push(m.text()));
  page.on("pageerror", (e) => trouble.push(String(e)));
  page.on("dialog", (d) => trouble.push(`dialog: ${d.message()}`));
  const cors = { "access-control-allow-origin": "*", "access-control-expose-headers": "x-ratelimit-remaining, x-ratelimit-reset" };
  await context.route((url) => url.origin !== new URL(address).origin && url.protocol.startsWith("http"), (route) => {
    const url = new URL(route.request().url());
    asked.push(url.href);
    const answer = (status, body, headers = {}) => route.fulfill({ status, body, headers: { ...cors, ...headers } });
    const parts = url.pathname.split("/").slice(1);
    if (parts.includes("silent")) return undefined;
    if (url.host === "api.github.com") {
      if (limit) return answer(403, "{}", { "x-ratelimit-remaining": "0", "x-ratelimit-reset": "1700000000" });
      const files = repositories[parts.slice(1, 3).join("/")];
      if (!files) return answer(404, "{}");
      if (parts[3] === "commits") return answer(200, COMMIT);
      const tree = Object.entries(files).map(([path, text]) => ({ path, type: "blob", mode: "100644", size: Buffer.byteLength(text) }));
      tree.push({ path: "link", type: "blob", mode: "120000", size: 9 }, { path: "module", type: "commit", mode: "160000" });
      return answer(200, JSON.stringify({ tree, truncated: files.truncated === "" }));
    }
    const text = repositories[parts.slice(0, 2).join("/")]?.[decodeURIComponent(parts.slice(3).join("/"))];
    return text === undefined ? answer(404, "") : answer(200, text);
  });
});

async function compare(original, rewrite) {
  await page.fill("#original", original);
  await page.fill("#rewrite", rewrite);
  await page.click("#go");
  await page.waitForFunction(() => document.getElementById("go").textContent === "Compare", undefined, { timeout: 20_000 });
  return page.textContent("#status");
}
const report = () => page.evaluate(() => document.getElementById("frame").srcdoc);

test("opens with an example on the film", async () => {
  await page.goto(address);
  await page.waitForSelector(".film .band.both");
  assert.ok((await page.locator(".film .band").count()) > 30);
  assert.match(await page.textContent("#status"), /^Score 9\d of 99 Blue lines are in both/);
  assert.deepEqual([trouble, asked], [[], []]);
});

test("compares two repositories, and says the same as the command line", async (t) => {
  await page.goto(address);
  const status = await compare("holes/ring", "holes/hole");
  assert.match(status, /^Score 9\d of 99\. .+ The report is below\.$/);
  assert.ok(await page.isVisible("#frame"));
  assert.ok(!(await page.isVisible("#about")));
  assert.ok(!asked.some((url) => url.includes("node_modules")), "asks only for what it reads");
  assert.ok(asked.includes(`https://raw.githubusercontent.com/holes/hole/${COMMIT}/a%20b/%C3%BC%23%3F.py`));
  assert.deepEqual(trouble, []);

  // The same folders through Node.
  const place = mkdtempSync(join(tmpdir(), "paternity-test-"));
  t.after(() => rmSync(place, { recursive: true, force: true }));
  for (const [repo, files] of Object.entries(repositories)) {
    for (const [path, text] of Object.entries(files)) {
      mkdirSync(dirname(join(place, repo, path)), { recursive: true });
      writeFileSync(join(place, repo, path), text);
    }
  }
  const file = join(place, "r.html");
  await paternity([join(place, "holes/ring"), join(place, "holes/hole"), "-o", file]);
  const plain = (html) => html.replaceAll("holes/ring", "ring").replaceAll("holes/hole", "hole").replaceAll(` Commit ${COMMIT.slice(0, 12)}.`, "");
  // A folder has no submodules.
  const [first, second] = [", 1 submodule (<code>module</code>)", " Not compared: 1 submodule (<code>module</code>)."];
  assert.ok((await report()).includes(first) && (await report()).includes(second));
  assert.equal(plain(await report()).replace(first, "").replace(second, ""), plain(readFileSync(file, "utf8")));
});

test("saves a picture to share, in a format that every site takes", async () => {
  for (const show of [() => compare("holes/ring", "holes/hole"), () => page.click("[data-example=port]")]) {
    await page.goto(address);
    await show();
    const saved = page.waitForEvent("download");
    await page.click("#picture");
    const png = readFileSync(await (await saved).path());
    assert.deepEqual([png.toString("latin1", 1, 4), png.readUInt32BE(16), png.readUInt32BE(20)], ["PNG", 2400, 1260]);
    assert.ok(png.length > 50_000, "it is not empty");
  }
  assert.deepEqual(trouble, []);
});

test("the engine reaches GitHub and nobody else", async () => {
  await page.goto(address);
  const started = page.waitForEvent("worker");
  await page.fill("#original", "holes/silent");
  await page.fill("#rewrite", "holes/hole");
  await page.click("#go");
  const engine = await started;
  const get = (url) => engine.evaluate((url) => fetch(url).then((answer) => answer.status, (error) => error.name), url);
  assert.equal(await get("https://api.github.com/repos/holes/nothing"), 404);
  assert.equal(await get("https://elsewhere.example/"), "TypeError");
  assert.ok(!asked.includes("https://elsewhere.example/"));
});

test("every link of the site leads somewhere, and every page can be found", () => {
  const home = "https://sx4im.github.io/paternity/";
  const pages = readdirSync(dist).filter((f) => f.endsWith(".html"));
  assert.deepEqual(pages.sort(), ["clean-room.html", "guide.html", "index.html", "questions.html"]);
  const html = Object.fromEntries(pages.map((f) => [f, readFileSync(join(dist, f), "utf8")]));
  const one = (text, pattern) => {
    const found = [...text.matchAll(pattern)];
    assert.equal(found.length, 1, `${pattern}`);
    return found[0][1];
  };
  const [titles, descriptions, addresses] = [new Set(), new Set(), []];
  for (const [file, text] of Object.entries(html)) {
    for (const [, target] of text.matchAll(/<(?:a|link|script|meta)[^>]* (?:href|src|content)="((?:https:|[\w./#-])[^" ]*)"/g)) {
      const repository = /^https:\/\/github\.com\/sx4im\/paternity(?:\/blob\/main\/([^#]+))?/.exec(target);
      if (repository) assert.ok(existsSync(join(here, "../..", repository[1] ?? "")), `${file}: ${target}`);
      if (!target.startsWith(home) && /^https:/.test(target)) continue;
      const [path, part] = target.replace(home, "").split("#");
      const name = path.replace("./", "") || (target.startsWith("#") ? file : "index.html");
      if (!/\.\w+$/.test(name)) continue;
      assert.ok(existsSync(join(dist, name)), `${file}: ${target}`);
      if (part) assert.ok(html[name].includes(`id="${part}"`), `${file}: ${target}`);
    }
    one(text, /<h1[^>]*>(.+?)<\/h1>/gs);
    const [title, description] = [one(text, /<title>(.+?)<\/title>/g), one(text, /<meta name="description" content="(.+?)">/g)];
    assert.ok(title.length <= 60, title);
    assert.ok(description.length >= 70 && description.length <= 160, `${description.length}: ${description}`);
    titles.add(title);
    descriptions.add(description);
    addresses.push(one(text, /<link rel="canonical" href="(.+?)">/g));
    assert.ok(text.includes('<a href="https://github.com/sx4im/paternity"'), `${file} has no link to the repository`);
  }
  assert.deepEqual([titles.size, descriptions.size], [pages.length, pages.length]);
  assert.deepEqual(addresses, pages.map((f) => home + (f === "index.html" ? "" : f)));
  const facts = JSON.parse(one(html["index.html"], /<script type="application\/ld\+json">(.+?)<\/script>/gs));
  assert.deepEqual([facts.url, facts.codeRepository], [home, "https://github.com/sx4im/paternity"]);
  const listed = [...readFileSync(join(dist, "sitemap.xml"), "utf8").matchAll(/<loc>(.+?)<\/loc>/g)].map((m) => m[1]);
  assert.deepEqual(listed.sort(), addresses.sort());
});

test("the other pages say what the documents say, on any screen", async () => {
  for (const [name, document] of [["guide", "docs/USAGE.md"], ["questions", "docs/FAQ.md"], ["clean-room", "bench/cleanroom/README.md"]]) {
    const text = readFileSync(join(here, "../..", document), "utf8");
    for (const [width, colorScheme] of [[1240, "light"], [390, "dark"]]) {
      await page.setViewportSize({ width, height: 844 });
      await page.emulateMedia({ colorScheme });
      await page.goto(`${address}${name}.html`);
      const shown = await page.evaluate(() => {
        const texts = (what) => [...document.querySelectorAll(what)].map((e) => e.textContent);
        return { headings: texts("main h1, main h2"), rows: texts("main tr").length, blocks: texts("main pre"), wide: document.documentElement.scrollWidth > innerWidth };
      });
      assert.ok(!shown.wide, `${name} at ${width}`);
      const outside = text.replace(/^```.*?^```$/gms, "");
      assert.deepEqual(shown.headings, [...outside.matchAll(/^##? (.+)$/gm)].map((m) => m[1]));
      const rows = [...outside.matchAll(/^\|.*$/gm)].map((m) => m[0]);
      assert.equal(shown.rows, rows.filter((row) => !/^[|\s-]+$/.test(row)).length);
      assert.deepEqual(shown.blocks, [...text.matchAll(/^```\w*\n(.*?)^```$/gms)].map((m) => m[1]));
    }
  }
  assert.deepEqual([trouble, asked], [[], []]);
});

test("compares folders without a word to anybody", async (t) => {
  const place = mkdtempSync(join(tmpdir(), "paternity-test-"));
  t.after(() => rmSync(place, { recursive: true, force: true }));
  for (const [path, text] of Object.entries({ "one/ring.c": fixture("original/ring.c"), "one/.git/config": "secret", "two/hole.py": fixture("rewrite/hole.py") })) {
    mkdirSync(dirname(join(place, path)), { recursive: true });
    writeFileSync(join(place, path), text);
  }
  await page.goto(address);
  for (const [role, folder] of [["original", "one"], ["rewrite", "two"]]) {
    const picker = page.waitForEvent("filechooser");
    await page.click(`[data-folder=${role}]`);
    const chooser = await picker;
    assert.ok(await chooser.element().evaluate((input) => input.isConnected), "the browser may drop an input that is not on the page");
    await chooser.setFiles(join(place, folder));
    await page.waitForFunction(([r, f]) => document.getElementById(r).value === `./${f}`, [role, folder]);
  }
  await page.click("#go");
  await page.waitForFunction(() => document.getElementById("status").className === "result", undefined, { timeout: 20_000 });
  assert.match(await page.textContent("#status"), /^Score 9\d of 99/);
  assert.ok((await page.locator(".film > svg .band.both").count()) > 3, "the film shows this comparison");
  assert.ok(!(await page.isVisible("#share")), "nobody else can open a folder of this computer");
  assert.equal(new URL(page.url()).hash, "");
  assert.deepEqual([trouble, asked], [[], []]);
});

test("nothing in a repository becomes a part of the page", async () => {
  const nasty = `</script><script>alert(1)</script><img src=x onerror=alert(2)><svg onload=alert(3)>`;
  const names = Array.from({ length: 40 }, (_, i) => `evil_${"abcdefgh"[i % 8]}lamp_${"stuvwxyz"[i >> 3]}ocket`);
  const code = names.map((n) => `def ${n}(x):\n    raise ValueError("${nasty} ${n} is lost")\n`).join("\n");
  repositories["evil/one"] = { [`${nasty.replaceAll("/", "")}.py`]: code, LICENSE: nasty };
  repositories["evil/two"] = { "b.rb": names.map((n) => `def ${n}(x)\n  raise '${nasty} ${n} is lost'\nend\n`).join("\n") };
  await page.goto(address);
  assert.match(await compare("evil/one", "evil/two"), /^Score /);
  const frame = page.frameLocator("#frame");
  assert.ok((await frame.locator("body").innerText()).includes("<img src=x onerror=alert(2)>"), "it is shown as text");
  assert.equal(await frame.locator("script, img, [onerror], [onload]").count(), 0);
  assert.equal(await page.locator("main img, main script, main [onerror], main [onload]").count(), 0);
  assert.deepEqual(trouble, []);
  // Whoever opens a link decides nothing but the two names. The page is open already, so it starts again by itself.
  await page.goto(`${address}#original=${encodeURIComponent(nasty)}&rewrite=%2E%2E%2Fsecret`);
  await page.waitForFunction(() => document.getElementById("status").className === "wrong");
  assert.match(await page.textContent("#status"), /is not a repository/);
  assert.deepEqual(trouble, []);
});

test("says what went wrong and what to do", async () => {
  await page.goto(address);
  assert.equal(await compare("holes/ring", "holes/nothing"), "There is no public repository, branch or tag holes/nothing on GitHub.");
  assert.equal(await page.locator(".film > *").count(), 0, "the film is empty again");
  assert.match(await compare("just words", "holes/hole"), /“just words” is not a repository\. Write it as owner\/repo, or choose a folder\./);
  assert.match(await compare("https://gitlab.com/a/b", "holes/hole"), /reads only GitHub.*gitlab\.com too/);
  repositories["holes/huge"] = { truncated: "" };
  assert.match(await compare("holes/huge", "holes/hole"), /holes\/huge is too large for this page/);
  limit = true;
  assert.match(await compare("holes/ring", "holes/hole"), /only 60 questions an hour.* Try again after /);
  assert.ok(!(await page.isVisible("#report")));
});

test("stops before a project fills the browser", async () => {
  const { Host } = await import("../host.js");
  // The engine asks for a project in pieces, so each of these alone is small enough.
  const tree = Array.from({ length: 6 }, (_, i) => ({ path: `${i}.c`, type: "blob", mode: "100644", size: 20_000_000 }));
  const fetch = async (url) => new Response(url.includes("/commits/") ? "a".repeat(40) : url.includes("/trees/") ? JSON.stringify({ tree }) : "int a;");
  const host = new Host({ fetch });
  const open = () => host.open({ url: "https://github.com/big/one", name: "big/one", most: 1_500_000 });
  for (let round = 0; round < 2; round++) {
    await open();
    for (const half of [[0, 1], [2, 3]]) assert.equal((await host.read(half)).length, 2);
    await assert.rejects(host.read([4, 5]), /big\/one is too large for this page/);
  }
});

test("asks again when GitHub stumbles", async (t) => {
  const { Host } = await import("../host.js");
  const waits = [];
  t.mock.method(globalThis, "setTimeout", (go, ms) => (waits.push(ms), go()));
  const commit = "a".repeat(40);
  const open = async (answers) => {
    const asked = [];
    const host = new Host({
      fetch: async (url) => {
        asked.push(url);
        const [status, body, headers] = answers(url, asked.filter((u) => u === url).length);
        if (status === 0) throw new TypeError("Failed to fetch");
        return new Response(body, { status, headers });
      },
    });
    await host.open({ url: "https://github.com/a/b", name: "a/b", most: 1000 });
    return host.read([0]);
  };
  const good = (url) => (url.includes("/commits/") ? commit : url.includes("/trees/") ? JSON.stringify({ tree: [{ path: "a.c", type: "blob", mode: "100644", size: 6 }] }) : "int a;");
  assert.equal(String(new TextDecoder().decode((await open((url, time) => [time < 3 ? [502, 0][time - 1] : 200, time < 3 ? "" : good(url)]))[0])), "int a;");
  assert.deepEqual(waits, [800, 1600, 800, 1600, 800, 1600]);
  await assert.rejects(open(() => [0]), /GitHub can't be reached/);
  await assert.rejects(open((url) => [url.includes("raw") ? 500 : 200, good(url)]), /GitHub stopped sending files \(500\)/);
  await assert.rejects(open(() => [200, "<html>"]), /GitHub gave no commit for a\/b/);
  const time = new Date(1_700_000_000_000).toLocaleTimeString([], { timeStyle: "short" });
  await assert.rejects(open(() => [403, "", { "x-ratelimit-remaining": "0", "x-ratelimit-reset": "1700000000" }]), (e) => e.message.includes(`after ${time},`));
});

test("a link to a comparison starts it", async () => {
  await page.goto(address);
  await compare("holes/ring", "holes/hole");
  const link = await page.getAttribute("#share", "href");
  await page.goto("about:blank");
  await page.goto(address + link);
  await page.waitForFunction(() => document.getElementById("status").className === "result", undefined, { timeout: 20_000 });
  assert.equal(await page.inputValue("#rewrite"), "holes/hole");
  // Another one in the same tab changes only what stands behind the `#`.
  await page.evaluate(() => (location.hash = "original=holes/hole&rewrite=holes/ring"));
  await page.waitForFunction(() => document.getElementById("rewrite").value === "holes/ring", undefined, { timeout: 5_000 });
  await page.waitForFunction(() => document.getElementById("status").className === "result", undefined, { timeout: 20_000 });
});

test("shows every example, on any screen", async () => {
  for (const [width, colorScheme] of [[1240, "light"], [770, "light"], [390, "dark"]]) {
    await page.setViewportSize({ width, height: 844 });
    await page.emulateMedia({ colorScheme });
    await page.goto(address);
    for (const [name, verdict] of [["port", /^Score 9\d/], ["independent", /^Score \d of/], ["memory", /^Score \d+/]]) {
      await page.evaluate(() => (document.getElementById("status").className = ""));
      await page.click(`[data-example=${name}]`);
      await page.waitForFunction(() => document.getElementById("status").className === "result");
      assert.match(await page.textContent("#status"), verdict);
      // Nothing sticks out at the side, and the report is as tall as what it holds.
      await page.waitForFunction(() => {
        const inside = document.getElementById("frame").contentDocument?.documentElement;
        return inside && Math.abs(inside.getBoundingClientRect().height - document.getElementById("frame").clientHeight) < 2;
      });
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), `${name} at ${width}`);
      const bar = await page.evaluate(() => {
        const { innerWidth, document: inside } = document.getElementById("frame").contentWindow;
        return innerWidth - inside.documentElement.clientWidth;
      });
      assert.equal(bar, 0, `the report has a scrollbar of its own: ${name} at ${width}`);
      const [outside, inside] = await page.evaluate(() => {
        const left = (e) => e.getBoundingClientRect().left;
        const frame = document.getElementById("frame");
        return [left(document.getElementById("save")), left(frame) + left(frame.contentDocument.querySelector("h1"))];
      });
      assert.equal(inside, outside, `the report is out of line with the page: ${name} at ${width}`);
    }
  }
  assert.deepEqual([trouble, asked], [[], []]);
});
