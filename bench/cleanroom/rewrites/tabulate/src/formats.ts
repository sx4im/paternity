export type Align = "left" | "right" | "center" | "decimal" | null;

export interface Layout {
  widths: number[];
  aligns: Align[];
  hasHeader: boolean;
}

type Rule = (layout: Layout) => string;
type Row = (cells: string[], layout: Layout) => string;

export interface TableFormat {
  padding: number;
  top?: Rule;
  underHeader?: Rule;
  between?: Rule;
  bottom?: Rule;
  header: Row;
  row: Row;
  /** top and bottom rules are dropped when a header is shown */
  bareWithHeader?: boolean;
  escape?: (text: string) => string;
}

const frame = (begin: string, fill: string, sep: string, end: string): Rule => (l) =>
  begin + l.widths.map((w) => fill.repeat(w)).join(sep) + end;

const joined = (begin: string, sep: string, end: string): Row => (cells) => begin + cells.join(sep) + end;

const literal = (text: string): Rule => () => text;

function colonRule(fill: string, sep: string): Rule {
  return (l) =>
    "|".concat(
      l.widths
        .map((w, i) => {
          const a = l.aligns[i];
          const left = a === "left" || a === "center" ? ":" : "";
          const right = a === "right" || a === "decimal" || a === "center" ? ":" : "";
          return left + fill.repeat(Math.max(0, w - left.length - right.length)) + right;
        })
        .join(sep),
      "|",
    );
}

/** corners: top, middle and bottom rules as "left,cross,right" */
function boxed(top: string, head: string, mid: string, bottom: string, fills: string[], wall: string, ruled: boolean): TableFormat {
  const rule = (c: string, fill: string) => frame(c[0], fill, c[1], c[2]);
  const row = joined(wall, wall, wall);
  return {
    padding: 1,
    top: rule(top, fills[0]),
    underHeader: rule(head, fills[1]),
    between: ruled ? rule(mid, fills[2]) : undefined,
    bottom: rule(bottom, fills[3]),
    header: row,
    row,
  };
}

const HTML_ENTITIES: Record<string, string> = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#x27;" };

const LATEX_ESCAPES: Record<string, string> = {
  "&": "\\&", "%": "\\%", $: "\\$", "#": "\\#", _: "\\_", "{": "\\{", "}": "\\}",
  "~": "\\textasciitilde{}", "^": "\\^{}", "\\": "\\textbackslash{}",
  "<": "\\ensuremath{<}", ">": "\\ensuremath{>}",
};

const cssAlign = (a: Align) => (a === "decimal" ? "right" : a ?? "left");

function htmlRow(tag: string): Row {
  return (cells, l) =>
    "<tr>" + cells.map((c, i) => `<${tag} style="text-align: ${cssAlign(l.aligns[i])};">${c}</${tag}>`).join("") + "</tr>";
}

function html(escape: boolean): TableFormat {
  return {
    padding: 0,
    top: (l) => (l.hasHeader ? "<table>\n<thead>" : "<table>\n<tbody>"),
    underHeader: literal("</thead>\n<tbody>"),
    bottom: literal("</tbody>\n</table>"),
    header: htmlRow("th"),
    row: htmlRow("td"),
    escape: escape ? (t) => t.replace(/[&<>"']/g, (c) => HTML_ENTITIES[c]) : undefined,
  };
}

function latex(kind: "plain" | "raw" | "booktabs" | "longtable"): TableFormat {
  const env = kind === "longtable" ? "longtable" : "tabular";
  const book = kind === "booktabs";
  const columns = (l: Layout) => l.aligns.map((a) => (a === "center" ? "c" : a === "right" || a === "decimal" ? "r" : "l")).join("");
  const row: Row = (cells) => cells.join("&") + "\\\\";
  return {
    padding: 1,
    top: (l) => `\\begin{${env}}{${columns(l)}}\n${book ? "\\toprule" : "\\hline"}`,
    underHeader: literal(book ? "\\midrule" : kind === "longtable" ? "\\hline\n\\endhead" : "\\hline"),
    bottom: literal(`${book ? "\\bottomrule" : "\\hline"}\n\\end{${env}}`),
    header: row,
    row,
    escape: kind === "raw" ? undefined : (t) => t.replace(/[&%$#_{}~^\\<>]/g, (c) => LATEX_ESCAPES[c]),
  };
}

const wikiAttr = (a: Align) => (a && a !== "left" ? ` style="text-align: ${cssAlign(a)};"|` : "");

const moinAttr = (a: Align) => `<style="text-align: ${cssAlign(a)};">`;

const textileMark = (a: Align) => (a === "center" ? "=" : a === "right" || a === "decimal" ? ">" : "<");

const gapped = joined("", "  ", "");
const piped = joined("|", "|", "|");
const dashes = frame("", "-", "  ", "");
const equals = frame("", "=", "  ", "");
const plusRule = frame("+", "-", "+", "+");

const simple: TableFormat = {
  padding: 0, top: dashes, underHeader: dashes, bottom: dashes, header: gapped, row: gapped, bareWithHeader: true,
};

const pipe: TableFormat = {
  padding: 1, top: colonRule("-", "|"), underHeader: colonRule("-", "|"), header: piped, row: piped, bareWithHeader: true,
};

const asciidocRow = joined("|", "|", "");

const asciidoc: TableFormat = {
  padding: 1,
  top: (l) => {
    const cols = l.widths.map((w, i) => ({ "<": "<", "=": "^", ">": ">" } as Record<string, string>)[textileMark(l.aligns[i])] + w);
    return `[cols="${cols.join(",")}"${l.hasHeader ? ',options="header"' : ""}]\n|====`;
  },
  bottom: literal("|===="),
  header: asciidocRow,
  row: asciidocRow,
};

const BOXES: Record<string, (ruled: boolean) => TableFormat> = {
  simple: (r) => boxed("┌┬┐", "├┼┤", "├┼┤", "└┴┘", ["─", "─", "─", "─"], "│", r),
  rounded: (r) => boxed("╭┬╮", "├┼┤", "├┼┤", "╰┴╯", ["─", "─", "─", "─"], "│", r),
  heavy: (r) => boxed("┏┳┓", "┣╋┫", "┣╋┫", "┗┻┛", ["━", "━", "━", "━"], "┃", r),
  mixed: (r) => boxed("┍┯┑", "┝┿┥", "├┼┤", "┕┷┙", ["━", "━", "─", "━"], "│", r),
  double: (r) => boxed("╔╦╗", "╠╬╣", "╠╬╣", "╚╩╝", ["═", "═", "═", "═"], "║", r),
  fancy: (r) => boxed("╒╤╕", "╞╪╡", "├┼┤", "╘╧╛", ["═", "═", "─", "═"], "│", r),
};

const grid = boxed("+++", "+++", "+++", "+++", ["-", "=", "-", "-"], "|", true);

const colonLine = (fill: string): Rule => (l) =>
  "+" +
  l.widths
    .map((w, i) => {
      const a = l.aligns[i];
      const left = a === "left" || a === "center" ? ":" : "";
      const right = a === "right" || a === "decimal" || a === "center" ? ":" : "";
      return left + fill.repeat(Math.max(0, w - left.length - right.length)) + right;
    })
    .join("+") +
  "+";

export const FORMATS: Record<string, TableFormat> = {
  plain: { padding: 0, header: gapped, row: gapped },
  simple,
  github: pipe,
  pipe,
  grid,
  colon_grid: {
    ...grid,
    top: (l) => (l.hasHeader ? plusRule(l) : colonLine("-")(l)),
    underHeader: colonLine("="),
  },
  outline: { ...grid, between: undefined },
  presto: { padding: 1, underHeader: frame("", "-", "+", ""), header: joined("", "|", ""), row: joined("", "|", "") },
  pretty: { padding: 1, top: plusRule, underHeader: plusRule, bottom: plusRule, header: piped, row: piped },
  psql: { padding: 1, top: plusRule, underHeader: frame("|", "-", "+", "|"), bottom: plusRule, header: piped, row: piped },
  orgtbl: { padding: 1, underHeader: frame("|", "-", "+", "|"), header: piped, row: piped },
  jira: { padding: 1, header: joined("||", "||", "||"), row: piped },
  rst: { padding: 0, top: equals, underHeader: equals, bottom: equals, header: gapped, row: gapped },
  asciidoc,
  mediawiki: {
    padding: 1,
    top: literal('{| class="wikitable" style="text-align: left;"\n|+ <!-- caption -->\n|-'),
    underHeader: literal("|-"),
    between: literal("|-"),
    bottom: literal("|}"),
    header: (cells, l) => "!" + cells.map((c, i) => wikiAttr(l.aligns[i]) + c).join("!!"),
    row: (cells, l) => "|" + cells.map((c, i) => wikiAttr(l.aligns[i]) + c).join("||"),
  },
  moinmoin: {
    padding: 1,
    header: (cells, l) => cells.map((c, i) => `||${moinAttr(l.aligns[i])} '''${c}''' `).join("") + "||",
    row: (cells, l) => cells.map((c, i) => `||${moinAttr(l.aligns[i])} ${c} `).join("") + "||",
  },
  textile: {
    padding: 1,
    header: (cells, l) => "|" + cells.map((c, i) => "_." + (textileMark(l.aligns[i]) === "<" ? " " : "") + c).join("|") + "|",
    row: (cells, l) =>
      "|" +
      cells
        .map((c, i) => {
          const mark = textileMark(l.aligns[i]);
          return mark + "." + c + (mark === "<" ? " " : "");
        })
        .join("|") +
      "|",
  },
  html: html(true),
  unsafehtml: html(false),
  latex: latex("plain"),
  latex_raw: latex("raw"),
  latex_booktabs: latex("booktabs"),
  latex_longtable: latex("longtable"),
  tsv: { padding: 0, header: joined("", "\t", ""), row: joined("", "\t", "") },
};

for (const [name, make] of Object.entries(BOXES)) {
  FORMATS[`${name}_grid`] = make(true);
  FORMATS[`${name}_outline`] = make(false);
}
