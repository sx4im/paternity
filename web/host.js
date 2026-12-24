// The world outside of the engine, for a web page: GitHub, and folders that the reader chose.

// Folders that hold no files of a project.
const SKIPPED = new Set([".git", ".hg", ".svn"]);
// More than that is a job for the command line.
const MOST_FILES = 6000;
const MOST_BYTES = 80_000_000;
const AT_ONCE = 24;
const GITHUB = "https://github.com/";

const bytes = new TextEncoder();
/** In the order of the bytes, as the native program sorts them. */
function byPath(a, b) {
  const [x, y] = [bytes.encode(a.path), bytes.encode(b.path)];
  for (let i = 0; i < Math.min(x.length, y.length); i++) {
    if (x[i] !== y[i]) return x[i] - y[i];
  }
  return x.length - y.length;
}

export class Host {
  /**
   * @param {object} options
   * @param {Map<string, File[]>} options.folders What the reader chose, by the text that stands for it.
   * @param {(name: string, done: number, all: number) => void} options.progress
   */
  constructor({ folders = new Map(), progress = () => {}, fetch = (...a) => globalThis.fetch(...a) }) {
    Object.assign(this, { folders, progress, fetch, files: [], name: "" });
    this.written = new Map();
  }

  async open({ text, url, reference, name, most }) {
    this.most = most;
    this.asked = { files: 0, bytes: 0 };
    const folder = this.folders.get(text);
    if (folder) {
      this.files = folder
        .map((file) => ({ file, size: file.size, path: file.webkitRelativePath.split("/").slice(1) }))
        .filter((f) => !f.path.slice(0, -1).some((part) => SKIPPED.has(part)))
        .map((f) => ({ ...f, path: f.path.join("/") }))
        .sort(byPath);
      this.name = folder[0]?.webkitRelativePath.split("/")[0] ?? "folder";
      return { fetched: false, name: this.name, files: this.files.map((f) => [f.path, f.size]) };
    }
    if (!url) throw new Error(`“${text}” is not a repository. Write it as owner/repo, or choose a folder.`);
    if (!url.startsWith(GITHUB)) {
      throw new Error(`This page reads only GitHub. The program on the command line reads ${new URL(url).host} too.`);
    }
    this.name = name;
    this.progress(name, 0, 0);
    const repo = url.slice(GITHUB.length).replace(/\.git$/, "");
    const at = encodeURIComponent(reference || "HEAD");
    const commit = (await this.#ask(`repos/${repo}/commits/${at}`, name, "application/vnd.github.sha")).trim();
    if (!/^[0-9a-f]{40,64}$/.test(commit)) throw new Error(`GitHub gave no commit for ${name}.`);
    const { tree, truncated } = JSON.parse(await this.#ask(`repos/${repo}/git/trees/${commit}?recursive=1`, name));
    if (truncated) throw new Error(`${name} is too large for this page. Use the program on the command line.`);
    const plain = tree.filter((f) => f.type === "blob" && ["100644", "100755", "100664"].includes(f.mode));
    // There is nothing to read in them, but the reports name them. Links lead elsewhere.
    const submodules = tree.filter((f) => f.type === "commit").map((f) => ({ path: `${f.path}/` }));
    this.files = plain
      .map((f) => ({ path: f.path, size: f.size, url: `https://raw.githubusercontent.com/${repo}/${commit}/${f.path.split("/").map(encodeURIComponent).join("/")}` }))
      .concat(submodules)
      .sort(byPath);
    return { fetched: true, name, commit, files: this.files.map((f) => [f.path, f.size]) };
  }

  async #ask(path, name, accept = "application/vnd.github+json") {
    const answer = await this.#get(`https://api.github.com/${path}`, { headers: { accept } });
    if (answer.ok) return answer.text();
    if (answer.status === 404 || answer.status === 422) {
      throw new Error(`There is no public repository, branch or tag ${name} on GitHub.`);
    }
    if (answer.headers.get("x-ratelimit-remaining") === "0") {
      const free = new Date(1000 * Number(answer.headers.get("x-ratelimit-reset")));
      const time = Number.isNaN(free.getTime()) ? "later" : `after ${free.toLocaleTimeString([], { timeStyle: "short" })}`;
      throw new Error(`GitHub answers only 60 questions an hour from this page. Try again ${time}, or use the command line.`);
    }
    throw new Error(`GitHub answered with an error (${answer.status}). Try again later.`);
  }

  async #get(url, options) {
    for (let tries = 1; ; tries++) {
      try {
        const answer = await this.fetch(url, { ...options, credentials: "omit", referrerPolicy: "no-referrer" });
        if (tries >= 3 || ![429, 500, 502, 503, 504].includes(answer.status)) return answer;
      } catch (error) {
        if (tries >= 3) throw new Error("GitHub can't be reached. Are you online?", { cause: error });
      }
      await new Promise((go) => setTimeout(go, 400 * 2 ** tries));
    }
  }

  async read(indexes) {
    const wanted = indexes.map((i) => this.files[i]);
    // The engine asks for a project in pieces.
    this.asked.files += wanted.length;
    this.asked.bytes += wanted.reduce((sum, f) => sum + (f?.size ?? 0), 0);
    if (this.asked.files > MOST_FILES || this.asked.bytes > MOST_BYTES) {
      throw new Error(`${this.name} is too large for this page. Use the program on the command line.`);
    }
    const out = new Array(wanted.length).fill(null);
    let next = 0;
    let done = 0;
    const work = async () => {
      while (next < wanted.length) {
        const i = next++;
        const f = wanted[i];
        if (f?.file) {
          out[i] = new Uint8Array(await f.file.arrayBuffer());
        } else if (f) {
          const answer = await this.#get(f.url);
          if (answer.ok) out[i] = new Uint8Array(await answer.arrayBuffer());
          else if (answer.status !== 404) throw new Error(`GitHub stopped sending files (${answer.status}). Try again later.`);
        }
        if (out[i]?.length > this.most) out[i] = null;
        this.progress(this.name, ++done, wanted.length);
      }
    };
    await Promise.all(Array.from({ length: AT_ONCE }, work));
    return out;
  }

  /** Reports stay in the page. */
  async write(file, text) {
    this.written.set(file, text);
  }

  async tags() {
    throw new Error("This page compares two projects. For more, use the program on the command line.");
  }
}
