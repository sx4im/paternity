#!/usr/bin/env node
import { paternity } from "../lib/index.js";

const on = (name) => Boolean(process.env[name]) && process.env[name] !== "0";
const { stdout, stderr } = process;
const color = !on("NO_COLOR") && (on("FORCE_COLOR") || on("CLICOLOR_FORCE") || (Boolean(stdout.isTTY) && process.env.TERM !== "dumb"));
// Longer lines are hard to read.
const width = Math.min(Number(process.env.COLUMNS) || stdout.columns || 100, 120);
const fetching = stderr.isTTY ? (name) => stderr.write(`Fetching ${name}\n`) : undefined;

// Leaves through the front door, so that temporary folders are removed.
const signals = { SIGINT: 130, SIGTERM: 143 };
// The window was closed. After `nohup` nothing is a terminal, and then this shall not end with the window.
if (stdout.isTTY || stderr.isTTY) signals.SIGHUP = 129;
for (const [signal, code] of Object.entries(signals)) process.on(signal, () => process.exit(code));
// Nobody may be listening any more, as in `paternity a b | head`.
stdout.on("error", () => process.exit());

try {
  const { code, out, err } = await paternity(process.argv.slice(2), { color, width, fetching });
  stdout.write(out);
  stderr.write(err);
  process.exitCode = code;
} catch (error) {
  stderr.write(`${error.message}\n`);
  process.exitCode = 2;
}
