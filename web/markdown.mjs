/** The name of a heading in a link, as on GitHub. */
const slug = (text) => text.toLowerCase().replace(/[^\p{L}\p{N}\s_-]/gu, "").replace(/\s/g, "-");
const escape = (text) => text.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt()};`);

/**
 * Turns our own documents into HTML. It knows the parts of Markdown that they use, and refuses a line that could be another one.
 * @param {string} text
 * @param {(target: string) => string} link Where a link of the document leads to.
 */
export function html(text, link) {
  const inline = (s) =>
    s.replace(/`([^`]+)`|\[([^\]]+)\]\(([^)\s]+)\)|[&<>"]/g, (all, code, label, target) =>
      code ? `<code>${escape(code)}</code>` : label ? `<a href="${escape(link(target))}">${inline(label)}</a>` : escape(all));
  const lines = text.trimEnd().split("\n");
  /** The lines from here on that go on like this. */
  const take = (more) => {
    const end = lines.findIndex((line) => !more(line));
    return lines.splice(0, end < 0 ? lines.length : end);
  };
  const row = (line, cell) => `<tr>${line.slice(1, -1).split("|").map((c) => `<${cell}>${inline(c.trim())}</${cell}>`).join("")}</tr>`;

  let out = "";
  while (lines.length > 0) {
    const line = lines[0];
    const heading = /^(#{1,3}) (.+)$/.exec(line);
    if (line === "") {
      lines.shift();
    } else if (heading) {
      const [, { length }, words] = heading;
      out += `<h${length} id="${slug(words)}">${inline(words)}</h${length}>\n`;
      lines.shift();
    } else if (line.startsWith("```")) {
      lines.shift();
      out += `<pre><code>${take((l) => l !== "```").map((l) => `${escape(l)}\n`).join("")}</code></pre>\n`;
      if (lines.shift() === undefined) throw new Error("A block of code has no end.");
    } else if (line.startsWith("|")) {
      const [head, , ...rows] = take((l) => l.startsWith("|"));
      out += `<div class="scroll"><table>${/[^|\s]/.test(head) ? `<thead>${row(head, "th")}</thead>` : ""}<tbody>${rows.map((r) => row(r, "td")).join("\n")}</tbody></table></div>\n`;
    } else if (line.startsWith("- ")) {
      const items = take((l) => l.startsWith("- ") || l.startsWith("  ")).join("\n").slice(2).split("\n- ");
      out += `<ul>${items.map((item) => `<li>${inline(item)}</li>`).join("\n")}</ul>\n`;
    } else if (line.startsWith("> ")) {
      out += `<blockquote>${html(take((l) => l.startsWith(">")).map((l) => l.slice(2)).join("\n"), link)}</blockquote>\n`;
    } else if (/^(\s|[<*+!=#]|-|\d+[.)] )/.test(line)) {
      throw new Error(`This is no Markdown that the site knows: ${line}`);
    } else {
      out += `<p>${inline(take((l) => l !== "" && !/^(- |\||```|#|>)/.test(l)).join("\n"))}</p>\n`;
    }
  }
  return out;
}
