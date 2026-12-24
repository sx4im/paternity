import { Align, FORMATS, Layout, TableFormat } from "./formats";
import { formatNumber } from "./numfmt";
import { settings, visibleWidth } from "./width";
import { wrapText } from "./wrap";

export { settings, FORMATS };
export type { Align, TableFormat };

export const SEPARATING_LINE: unique symbol = Symbol("SEPARATING_LINE");
export const tabulate_formats = Object.keys(FORMATS).sort();

type ColAlign = Align | "global";

export interface Options {
  headers?: "firstrow" | "keys" | Iterable<unknown> | Record<string, unknown> | Map<unknown, unknown>;
  tablefmt?: string | TableFormat;
  floatfmt?: string | string[];
  intfmt?: string | string[];
  numalign?: Align | "default";
  stralign?: Align | "default";
  missingval?: string | string[];
  showindex?: boolean | "always" | "never" | "default" | Iterable<unknown>;
  disable_numparse?: boolean | number[];
  preserve_whitespace?: boolean;
  colalign?: ColAlign[];
  colglobalalign?: Align;
  headersalign?: Array<ColAlign | "same">;
  headersglobalalign?: Align;
  maxcolwidths?: number | null | Array<number | null>;
  break_long_words?: boolean;
  break_on_hyphens?: boolean;
}

type DataRow = unknown[] | typeof SEPARATING_LINE;

interface Table {
  keys: unknown[];
  rows: DataRow[];
}

const isIterable = (v: unknown): v is Iterable<unknown> =>
  v !== null && typeof v === "object" && typeof (v as any)[Symbol.iterator] === "function" && !(v instanceof Uint8Array);

function isRecord(v: unknown): v is object {
  if (v === null || typeof v !== "object" || v instanceof Uint8Array || v instanceof Date) return false;
  if (v instanceof Map) return true;
  return !isIterable(v) && (v as any).valueOf() === v;
}

const entriesOf = (v: object): Array<[unknown, unknown]> =>
  v instanceof Map ? Array.from(v.entries()) : Object.entries(v);

function normalize(data: unknown): Table {
  if (data === null || data === undefined) return { keys: [], rows: [] };
  if (isRecord(data)) {
    const entries = entriesOf(data);
    const columns = entries.map(([, v]) => (isIterable(v) ? Array.from(v) : [v]));
    const height = columns.reduce((n, c) => Math.max(n, c.length), 0);
    const rows = Array.from({ length: height }, (_, r) => columns.map((c) => c[r]));
    return { keys: entries.map(([k]) => k), rows };
  }
  if (!isIterable(data)) throw new TypeError("tabulate expects tabular data");
  const items = Array.from(data);
  if (items.some((i) => isRecord(i))) {
    const keys: unknown[] = [];
    const seen = new Set<unknown>();
    const maps = items.map((item) => {
      if (item === SEPARATING_LINE) return null;
      const map = new Map(entriesOf(item as object));
      for (const k of map.keys()) {
        if (!seen.has(k)) {
          seen.add(k);
          keys.push(k);
        }
      }
      return map;
    });
    return { keys, rows: maps.map((m) => (m ? keys.map((k) => m.get(k)) : SEPARATING_LINE)) };
  }
  const rows: DataRow[] = items.map((i) => (i === SEPARATING_LINE ? SEPARATING_LINE : isIterable(i) ? Array.from(i) : [i]));
  const width = rows.reduce((n, r) => (r === SEPARATING_LINE ? n : Math.max(n, (r as unknown[]).length)), 0);
  return { keys: Array.from({ length: width }, (_, i) => i), rows };
}

// Column types, ordered from weakest to strongest.
enum Kind { Empty, Bool, Int, Float, Text }

const INT_TEXT = /^[+-]?(\d+|\d{1,3}(,\d{3})+)$/;
const FLOAT_TEXT = /^[+-]?((\d+(\.\d*)?|\.\d+)([eE][+-]?\d+)?|\d{1,3}(,\d{3})+(\.\d*)?|inf(inity)?|nan)$/i;

function scalarOf(v: unknown): number | bigint | null {
  if (typeof v === "number" || typeof v === "bigint") return v;
  if (v !== null && typeof v === "object" && !(v instanceof Date)) {
    const inner = (v as any).valueOf();
    if (typeof inner === "number" || typeof inner === "bigint") return inner;
  }
  return null;
}

function textOf(v: unknown): string {
  return v instanceof Uint8Array ? new TextDecoder().decode(v) : String(v);
}

function kindOf(v: unknown, parse: boolean): Kind {
  if (v === null || v === undefined) return Kind.Empty;
  if (typeof v === "boolean") return Kind.Bool;
  if (typeof v === "string" || v instanceof Uint8Array) {
    const raw = textOf(v);
    if (raw === "") return Kind.Empty;
    if (!parse) return Kind.Text;
    const t = raw.replace(/\x1b\[[0-9;]*m/g, "").trim();
    if (t === "True" || t === "False") return Kind.Bool;
    if (INT_TEXT.test(t)) return Kind.Int;
    return FLOAT_TEXT.test(t) ? Kind.Float : Kind.Text;
  }
  const n = scalarOf(v);
  if (n === null || !parse) return Kind.Text;
  if (typeof n === "bigint" || (typeof v === "number" && Number.isInteger(v))) return Kind.Int;
  return Kind.Float;
}

function render(v: unknown, kind: Kind, floatfmt: string, intfmt: string): string {
  if (kind !== Kind.Int && kind !== Kind.Float) return textOf(v);
  const scalar = scalarOf(v);
  if (scalar !== null) {
    if (kind === Kind.Float) return formatNumber(Number(scalar), floatfmt);
    return intfmt ? formatNumber(scalar, intfmt) : String(scalar);
  }
  if (typeof v === "boolean") return String(v);
  const text = textOf(v).trim();
  const bare = text.replace(/,/g, "");
  if (kind === Kind.Int) return intfmt && INT_TEXT.test(text) ? formatNumber(BigInt(bare.replace(/^\+/, "")), intfmt) : text;
  if (!FLOAT_TEXT.test(text) || (bare !== text && floatfmt === "g")) return text;
  const value = /inf/i.test(bare) ? (bare.startsWith("-") ? -Infinity : Infinity) : Number(bare);
  return formatNumber(value, floatfmt);
}

/** Number of characters after the decimal point, or -1 when there is none. */
function fraction(text: string): number {
  const t = text.trim();
  if (!FLOAT_TEXT.test(t)) return -1;
  let at = t.lastIndexOf(".");
  if (at < 0) at = t.search(/[eE][+-]?\d/);
  return at < 0 ? -1 : t.length - at - 1;
}

function place(text: string, width: number, align: Align): string {
  const gap = Math.max(0, width - visibleWidth(text));
  if (align === "right" || align === "decimal") return " ".repeat(gap) + text;
  if (align === "center") {
    const left = Math.floor(gap / 2);
    return " ".repeat(left) + text + " ".repeat(gap - left);
  }
  return text + " ".repeat(gap);
}

const perColumn = (value: string | string[] | undefined, i: number, fallback: string): string =>
  value === undefined ? fallback : Array.isArray(value) ? value[i] ?? fallback : value;

export function tabulate(
  tabular_data: unknown,
  headersOrOptions?: Options["headers"] | Options,
  tablefmt?: string | TableFormat,
  more: Options = {},
): string {
  const isOptions =
    isRecord(headersOrOptions) &&
    !(headersOrOptions instanceof Map) &&
    tablefmt === undefined &&
    Object.keys(headersOrOptions).every((k) => OPTION_NAMES.has(k));
  const opts: Options = isOptions
    ? { ...(headersOrOptions as Options), ...more }
    : { ...more, headers: (headersOrOptions as Options["headers"]) ?? more.headers };
  const chosen = tablefmt ?? opts.tablefmt ?? "simple";
  const name = typeof chosen === "string" ? chosen : "";
  const format = typeof chosen === "string" ? FORMATS[chosen] ?? FORMATS.simple : chosen;
  const pretty = name === "pretty";
  const keepSpace = pretty || (opts.preserve_whitespace ?? settings.PRESERVE_WHITESPACE);

  const table = normalize(tabular_data);
  let rows = table.rows.slice();

  let header: unknown[] = [];
  const h = opts.headers;
  if (h === "firstrow") {
    const at = rows.findIndex((r) => r !== SEPARATING_LINE);
    if (at >= 0) header = rows.splice(at, 1)[0] as unknown[];
  } else if (h === "keys") {
    header = table.keys;
  } else if (isRecord(h)) {
    const labels = new Map(entriesOf(h).map(([k, v]) => [String(k), v]));
    header = table.keys.map((k) => (labels.has(String(k)) ? labels.get(String(k)) : k));
  } else if (isIterable(h)) {
    header = Array.from(h);
  }
  const hasHeader = header.length > 0;

  const dataColumns = rows.reduce((n, r) => (r === SEPARATING_LINE ? n : Math.max(n, (r as unknown[]).length)), header.length);

  const limits = opts.maxcolwidths;
  if (limits !== undefined && limits !== null) {
    rows = rows.map((r) =>
      r === SEPARATING_LINE
        ? r
        : (r as unknown[]).map((cell, i) => {
            const limit = Array.isArray(limits) ? limits[i] : limits;
            if (!limit || typeof cell !== "string" || visibleWidth(cell) <= limit) return cell;
            return wrapText(cell, limit, opts.break_long_words ?? true, opts.break_on_hyphens ?? true);
          }),
    );
  }

  const show = opts.showindex;
  let index: unknown[] | null = null;
  if (show === true || show === "always") {
    let n = 0;
    index = rows.map((r) => (r === SEPARATING_LINE ? null : n++));
  } else if (isIterable(show)) {
    const ids = Array.from(show);
    let n = 0;
    index = rows.map((r) => (r === SEPARATING_LINE ? null : ids[n++]));
  }
  const shift = index ? 1 : 0;
  const count = dataColumns + shift;

  const body: DataRow[] = rows.map((r, i) => {
    if (r === SEPARATING_LINE) return r;
    const cells = Array.from({ length: dataColumns }, (_, c) => (c < (r as unknown[]).length ? (r as unknown[])[c] : ""));
    return index ? [index[i], ...cells] : cells;
  });
  if (hasHeader) {
    while (header.length < dataColumns) header.push("");
    if (index) header = ["", ...header];
  }

  const escape = format.escape ?? ((t: string) => t);
  const defaulted = (a: Align | "default" | undefined, fallback: Align): Align =>
    a === undefined || a === "default" ? fallback : a;
  const numalign = defaulted(opts.numalign, pretty ? "center" : "decimal");
  const stralign = defaulted(opts.stralign, pretty ? "center" : "left");

  const widths: number[] = [];
  const aligns: Align[] = [];
  const columns: string[][] = [];
  const headerCells: string[] = [];
  const headerAligns: Align[] = [];

  for (let c = 0; c < count; c++) {
    const d = c - shift;
    const off = opts.disable_numparse;
    const parse = Array.isArray(off) ? !off.includes(d) : !off;
    const values = body.filter((r) => r !== SEPARATING_LINE).map((r) => (r as unknown[])[c]);
    const kind = values.reduce<Kind>((k, v) => Math.max(k, kindOf(v, parse)), Kind.Empty);
    const numeric = kind === Kind.Int || kind === Kind.Float;

    let align: Align = numeric ? numalign : stralign;
    if (opts.colglobalalign) align = opts.colglobalalign;
    const own = opts.colalign?.[c];
    if (own !== undefined && own !== "global") align = own;

    let texts = values.map((v) => {
      if (v === null || v === undefined) return escape(perColumn(opts.missingval, d, ""));
      let text = render(v, kind, perColumn(opts.floatfmt, d, "g"), perColumn(opts.intfmt, d, ""));
      if (!keepSpace && align !== null) text = text.split("\n").map((l) => l.trim()).join("\n");
      return escape(text);
    });

    // colon_grid states alignment in its rules only; cells stay left-aligned.
    const cellAlign: Align = name === "colon_grid" ? "left" : align;
    if (cellAlign === "decimal") {
      const places = texts.map(fraction);
      const most = places.reduce((a, b) => Math.max(a, b), -1);
      texts = texts.map((t, i) => t + " ".repeat(most - places[i]));
    }

    let headerAlign: Align = name === "colon_grid" ? "left" : align;
    if (opts.headersglobalalign) headerAlign = opts.headersglobalalign;
    const ownHeader = opts.headersalign?.[c];
    if (ownHeader === "same") headerAlign = align;
    else if (ownHeader !== undefined && ownHeader !== "global") headerAlign = ownHeader;
    const title = hasHeader ? escape(header[c] === null || header[c] === undefined ? "" : textOf(header[c])) : "";

    let width = 0;
    for (const text of texts) for (const line of text.split("\n")) width = Math.max(width, visibleWidth(line));
    if (hasHeader) {
      const extra = pretty ? 0 : 2;
      for (const line of title.split("\n")) width = Math.max(width, visibleWidth(line) + extra);
    }

    widths.push(width);
    aligns.push(align);
    columns.push(texts.map((t) => t.split("\n").map((line) => place(line, width, cellAlign)).join("\n")));
    headerCells.push(title);
    headerAligns.push(headerAlign);
  }

  const pad = " ".repeat(format.padding);
  const layout: Layout = { widths: widths.map((w) => w + 2 * format.padding), aligns, hasHeader };
  const out: string[] = [];

  const emit = (cells: string[], how: Array<Align>, draw: TableFormat["row"]) => {
    const split = cells.map((c) => c.split("\n"));
    const height = split.reduce((n, l) => Math.max(n, l.length), 1);
    for (let line = 0; line < height; line++) {
      const parts = split.map((l, c) => pad + place(l[line] ?? "", widths[c], how[c]) + pad);
      out.push(draw(parts, layout).replace(/ +$/, ""));
    }
  };

  const outer = !(format.bareWithHeader && hasHeader);
  if (format.top && outer) out.push(format.top(layout));
  if (hasHeader) {
    emit(headerCells, headerAligns, format.header);
    if (format.underHeader) out.push(format.underHeader(layout));
  }

  const separator = format.between ?? format.underHeader ?? format.bottom ?? format.top;
  let taken = 0;
  let first = true;
  let justSeparated = false;
  for (const r of body) {
    if (r === SEPARATING_LINE) {
      out.push(separator ? separator(layout) : "");
      justSeparated = true;
      continue;
    }
    if (!first && !justSeparated && format.between) out.push(format.between(layout));
    emit(columns.map((col) => col[taken]), aligns.map((a) => (name === "colon_grid" ? "left" : a)), format.row);
    taken++;
    first = false;
    justSeparated = false;
  }
  if (format.bottom && outer) out.push(format.bottom(layout));

  return count === 0 ? "" : out.join("\n");
}

const OPTION_NAMES = new Set([
  "headers", "tablefmt", "floatfmt", "intfmt", "numalign", "stralign", "missingval", "showindex",
  "disable_numparse", "preserve_whitespace", "colalign", "colglobalalign", "headersalign",
  "headersglobalalign", "maxcolwidths", "break_long_words", "break_on_hyphens",
]);
