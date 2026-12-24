#!/usr/bin/env node
import { tabulate, tabulate_formats, Options } from "./index";

declare const require: (name: string) => any;
declare const process: any;

const fs = require("fs");

const USAGE = `Usage: tabulate [options] [FILE ...]

Pretty-print tabular data.

FILE                      a file with tabular data; "-" or missing reads stdin

-h, --help                show this message
-r, --read FILEFORMAT     rsv (REGEXP-separated, default), csv, jsonl
-s, --sep REGEXP          column separator for rsv data (default: whitespace)
--headers HEADERS         "firstrow", "keys", "H1,H2,..." or "KEY1:H1,KEY2:H2,..."
-1                        same as --headers firstrow
-F, --float FPFMT         floating point number format (default: g)
-I, --int INTFMT          integer number format (default: "")
-f, --format FMT          output table format (default: simple)
-o, --output FILE         write the table to FILE (default: stdout)

Formats: ${tabulate_formats.join(", ")}`;

function parseCsv(text: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let field = "";
  let quoted = false;
  let started = false;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (quoted) {
      if (ch !== '"') field += ch;
      else if (text[i + 1] === '"') field += text[++i];
      else quoted = false;
    } else if (ch === '"' && field === "") {
      quoted = started = true;
    } else if (ch === ",") {
      row.push(field);
      field = "";
      started = true;
    } else if (ch === "\n" || ch === "\r") {
      if (ch === "\r" && text[i + 1] === "\n") i++;
      if (started || field !== "") row.push(field);
      rows.push(row);
      row = [];
      field = "";
      started = false;
    } else {
      field += ch;
      started = true;
    }
  }
  if (started || field !== "") rows.push([...row, field]);
  return rows;
}

function fail(message: string): never {
  process.stderr.write(`tabulate: ${message}\n\n${USAGE}\n`);
  process.exit(2);
  throw new Error(message);
}

function main(argv: string[]): void {
  const files: string[] = [];
  const opts: Options = {};
  let read = "rsv";
  let sep = /\s+/;
  let headers = "";
  let output = "";
  for (let i = 0; i < argv.length; i++) {
    let arg = argv[i];
    let inline: string | undefined;
    const eq = /^(--[a-z]+)=(.*)$/.exec(arg);
    if (eq) [, arg, inline] = eq;
    const value = () => inline ?? argv[++i] ?? fail(`${arg} needs a value`);
    if (arg === "-h" || arg === "--help") return void process.stdout.write(USAGE + "\n");
    else if (arg === "-r" || arg === "--read") read = value();
    else if (arg === "-s" || arg === "--sep") sep = new RegExp(value());
    else if (arg === "--headers") headers = value();
    else if (arg === "-1") headers = "firstrow";
    else if (arg === "-F" || arg === "--float") opts.floatfmt = value();
    else if (arg === "-I" || arg === "--int") opts.intfmt = value();
    else if (arg === "-f" || arg === "--format") opts.tablefmt = value();
    else if (arg === "-o" || arg === "--output") output = value();
    else if (arg !== "-" && arg.startsWith("-")) fail(`unknown option ${arg}`);
    else files.push(arg);
  }
  if (!["rsv", "csv", "jsonl"].includes(read)) fail(`unknown input format ${read}`);
  if (typeof opts.tablefmt === "string" && !tabulate_formats.includes(opts.tablefmt)) fail(`unknown table format ${opts.tablefmt}`);

  if (headers === "firstrow" || headers === "keys") opts.headers = headers;
  else if (headers !== "") {
    const parts = headers.split(",");
    opts.headers =
      read === "jsonl"
        ? new Map(parts.map((p) => {
            const at = p.indexOf(":");
            return at < 0 ? [p, p] : [p.slice(0, at), p.slice(at + 1)];
          }))
        : parts;
  }

  const results = (files.length ? files : ["-"]).map((file) => {
    const text: string = fs.readFileSync(file === "-" ? 0 : file, "utf8");
    const lines = () => text.split(/\r?\n/).filter((l) => l.trim() !== "");
    let data: unknown[];
    if (read === "csv") data = parseCsv(text);
    else if (read === "jsonl") data = lines().map((l) => JSON.parse(l));
    else data = lines().map((l) => l.trim().split(sep));
    return tabulate(data, opts);
  });
  const printed = results.join("\n") + "\n";
  if (output) fs.writeFileSync(output, printed);
  else process.stdout.write(printed);
}

main(process.argv.slice(2));
