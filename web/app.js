const $ = (id) => document.getElementById(id);
const form = $("test");
const status = $("status");
const film = $("film");
const frame = $("frame");
/** @type {Map<string, File[]>} Chosen folders, by the text in the field. */
const folders = new Map();
const PLACES = ["The original", "The rewrite"];

let worker;
// Started like this, the engine is bound by the policy of this page. With a file of its own, it would be bound by none.
const ENGINE = URL.createObjectURL(new Blob([`import "${new URL("worker.js", import.meta.url)}";`], { type: "text/javascript" }));
let page = "";
let png = "";

function say(text, kind = "") {
  status.textContent = text;
  status.className = kind;
}

/** Where the bands of the two projects are, in the film of a report and here, where they are taller. */
const HEIGHTS = { 42: 24, 58: 40, 120: 172, 140: 216, 202: 348, 229: 388 };

/**
 * Draws the film of a report. A report quotes strangers, so nothing of it becomes part of this page as
 * markup: this reads numbers and texts, and draws them anew.
 */
function drawFilm(report) {
  const old = new DOMParser().parseFromString(report, "text/html").querySelector("svg.gel");
  if (!old) return film.replaceChildren();
  const make = (name, from, attributes) => {
    const made = document.createElementNS("http://www.w3.org/2000/svg", name);
    made.setAttribute("class", [...from.classList].join(" "));
    for (const [key, value] of Object.entries(attributes)) made.setAttribute(key, value);
    return made;
  };
  const number = (from, name) => Number.parseFloat(from.getAttribute(name)) || 0;
  const text = (from) => {
    const y = number(from, "y");
    const made = make("text", from, { x: number(from, "x"), y: HEIGHTS[y] ?? y });
    made.textContent = from.textContent;
    return made;
  };
  const rect = (from) => {
    const y = number(from, "y");
    const end = y + number(from, "height");
    const [top, bottom] = [HEIGHTS[y] ?? y, HEIGHTS[end] ?? end];
    return make("rect", from, { x: number(from, "x"), y: top, width: number(from, "width"), height: bottom - top });
  };
  // Without the names of the projects, which stand at the left already.
  const svg = make("svg", old, { viewBox: "184 0 906 396", role: "img", "aria-label": old.getAttribute("aria-label") ?? "" });
  svg.append(...[...old.querySelectorAll(":scope > text.kind, :scope > text.none")].map(text));
  for (const from of old.querySelectorAll(":scope > g.band")) {
    const band = make("g", from, {});
    band.append(...[...from.children].map((part) => (part.localName === "rect" ? rect(part) : text(part))));
    svg.append(band);
  }
  film.classList.add("new");
  film.replaceChildren(svg);
}

function fit() {
  const inside = frame.contentDocument?.documentElement;
  // A part of a pixel too little, and the report gets a scrollbar of its own.
  if (inside) frame.style.height = `${Math.ceil(inside.getBoundingClientRect().height)}px`;
}
frame.addEventListener("load", () => {
  const inside = frame.contentDocument;
  // The page shows the film already.
  for (const twice of inside.querySelectorAll("figure:has(> svg.gel)")) twice.hidden = true;
  // The page scrolls, not the report in it, even while the height is on its way.
  inside.documentElement.style.overflowY = "hidden";
  inside.body.style.margin = 0;
  new ResizeObserver(fit).observe(inside.documentElement);
  fit();
});

/** Turns the picture into a PNG, because hardly any place to share one takes an SVG. */
async function draw(picture) {
  $("picture").hidden = true;
  const image = new Image();
  image.src = URL.createObjectURL(new Blob([picture], { type: "image/svg+xml" }));
  await image.decode();
  const canvas = Object.assign(document.createElement("canvas"), { width: 2400, height: 1260 });
  canvas.getContext("2d").drawImage(image, 0, 0, canvas.width, canvas.height);
  URL.revokeObjectURL(image.src);
  URL.revokeObjectURL(png);
  png = URL.createObjectURL(await new Promise((done) => canvas.toBlob(done)));
  $("picture").href = png;
  $("picture").hidden = false;
}

function show(report, picture) {
  drawFilm(report);
  draw(picture);
  URL.revokeObjectURL(page);
  page = URL.createObjectURL(new Blob([report], { type: "text/html" }));
  $("save").href = page;
  frame.srcdoc = report;
  $("report").hidden = false;
  $("about").hidden = true;
  const verdict = [...new DOMParser().parseFromString(report, "text/html").querySelectorAll(".verdict > h2, .verdict > h2 + .lead")];
  say(`${verdict.map((v) => v.textContent).join(". ") || "There is too little code to tell."} The report is below.`, "result");
}

function working(name, done, all) {
  let wait = film.querySelector(".wait");
  if (!wait) {
    wait = document.createElement("div");
    wait.className = "wait";
    wait.append(document.createElement("div"), document.createElement("div"));
    film.classList.remove("new");
    film.replaceChildren(wait);
  }
  const lane = name === working.first || !working.first ? 0 : 1;
  working.first ??= name;
  wait.children[lane].style.setProperty("--done", all ? `${(100 * done) / all}%` : "0%");
  say(done < all ? `Reading ${name}: ${done} of ${all} files` : all ? "Comparing" : `Looking for ${name}`);
}

function stop() {
  worker?.terminate();
  worker = undefined;
  $("go").textContent = "Compare";
}

function start() {
  const [original, rewrite] = [$("original").value.trim(), $("rewrite").value.trim()];
  $("report").hidden = true;
  working.first = undefined;
  working("", 0, 0);
  say("Starting");
  $("go").textContent = "Stop";
  $("save").download = "paternity.html";
  const remote = !folders.has(original) && !folders.has(rewrite);
  $("share").hidden = !remote;
  if (remote) {
    const address = `#${new URLSearchParams({ original, rewrite })}`;
    history.replaceState(null, "", address);
    $("share").href = address;
  }
  worker = new Worker(ENGINE, { type: "module" });
  worker.onmessage = ({ data }) => {
    if (data.name) return working(data.name, data.done, data.all);
    stop();
    if (data.report) return show(data.report, data.picture);
    film.replaceChildren();
    say(data.error, "wrong");
  };
  worker.onerror = () => {
    stop();
    film.replaceChildren();
    say("The engine did not load. Reload the page.", "wrong");
  };
  worker.postMessage({ original, rewrite, folders });
}

form.addEventListener("submit", (event) => {
  event.preventDefault();
  if (worker) {
    stop();
    film.replaceChildren();
    return say("Stopped.");
  }
  start();
});

for (const button of document.querySelectorAll("[data-folder]")) {
  // On the page, because browsers may drop an input that isn't, and then the click does nothing.
  const picker = Object.assign(document.createElement("input"), { type: "file", webkitdirectory: true, multiple: true, hidden: true });
  document.body.append(picker);
  picker.addEventListener("change", () => {
    const files = [...picker.files];
    if (files.length === 0) return;
    const text = `./${files[0].webkitRelativePath.split("/")[0]}`;
    const other = button.dataset.folder === "original" ? "rewrite" : "original";
    // Two folders can have the same name.
    const mine = $(other).value === text ? `${text}/` : text;
    folders.set(mine, files);
    $(button.dataset.folder).value = mine;
    say(`${PLACES[Number(button.dataset.folder === "rewrite")]} is the folder ${text.slice(2)}, with ${files.length} files.`);
  });
  button.addEventListener("click", () => {
    // Otherwise the same folder can't be chosen again after its files have changed.
    picker.value = "";
    picker.click();
  });
}

for (const button of document.querySelectorAll("[data-example]")) {
  button.addEventListener("click", async () => {
    stop();
    const name = button.dataset.example;
    const [report, picture] = await Promise.all(["html", "svg"].map((kind) => fetch(`examples/${name}.${kind}`).catch(() => undefined)));
    if (!report?.ok || !picture?.ok) return say("This example did not load. Are you online?", "wrong");
    const { original, rewrite } = (await (await fetch("examples/names.json")).json())[name];
    [$("original").value, $("rewrite").value] = [original, rewrite];
    history.replaceState(null, "", location.pathname);
    $("share").hidden = true;
    show(await report.text(), await picture.text());
  });
}

// Another link to a comparison, opened in the same tab, changes only what stands behind the `#`.
addEventListener("hashchange", () => location.reload());

const linked = new URLSearchParams(location.hash.slice(1));
if (linked.get("original") && linked.get("rewrite")) {
  [$("original").value, $("rewrite").value] = [linked.get("original"), linked.get("rewrite")];
  start();
} else {
  // The fields hold this example already.
  const example = await fetch("examples/port.html").catch(() => undefined);
  if (example?.ok && !worker) drawFilm(await example.text());
}
