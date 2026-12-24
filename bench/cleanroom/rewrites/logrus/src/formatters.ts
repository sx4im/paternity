import type { Entry } from "./logger";
import { DebugLevel, ErrorLevel, InfoLevel, Level, LevelName, TraceLevel, WarnLevel, AllLevels } from "./levels";
import { show } from "./sprintf";

export interface Formatter {
  Format(entry: Entry): string | Uint8Array;
}

const started = Date.now();
const RESERVED = ["time", "level", "msg", "method"];

/** RFC 3339 in local time. */
function timestamp(date: Date): string {
  const two = (n: number) => String(n).padStart(2, "0");
  const offset = -date.getTimezoneOffset();
  const zone = offset === 0 ? "Z" : (offset > 0 ? "+" : "-") + two(Math.floor(Math.abs(offset) / 60)) + ":" + two(Math.abs(offset) % 60);
  return (
    `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}` +
    `T${two(date.getHours())}:${two(date.getMinutes())}:${two(date.getSeconds())}${zone}`
  );
}

/** User fields that collide with built-in keys are renamed rather than lost. */
function userFields(entry: Entry): Array<[string, unknown]> {
  return Object.keys(entry.Data)
    .sort()
    .map((k) => [RESERVED.includes(k) ? `field_${k}` : k, entry.Data[k]]);
}

export class JSONFormatter implements Formatter {
  DisableTimestamp = false;
  PrettyPrint = false;

  constructor(options: Partial<JSONFormatter> = {}) {
    Object.assign(this, options);
  }

  Format(entry: Entry): string {
    const record: Record<string, unknown> = Object.create(null);
    for (const [key, value] of userFields(entry)) record[key] = value instanceof Error ? value.message : value;
    record.level = LevelName(entry.Level);
    record.msg = entry.Message;
    if (!this.DisableTimestamp) record.time = timestamp(entry.Time);
    if (entry.Caller) record.method = entry.Caller;
    const sorted: Record<string, unknown> = Object.create(null);
    for (const key of Object.keys(record).sort()) sorted[key] = record[key];
    const replacer = (_: string, v: unknown) => (typeof v === "bigint" ? v.toString() : v);
    return JSON.stringify(sorted, replacer, this.PrettyPrint ? 2 : undefined) + "\n";
  }
}

const COLOURS: Record<Level, number> = { [TraceLevel]: 37, [DebugLevel]: 37, [InfoLevel]: 36, [WarnLevel]: 33 };
const LONGEST = Math.max(...AllLevels.map((l) => LevelName(l).length));

const bare = (text: string) => /^[A-Za-z0-9\-._\/@^+]+$/.test(text);
const quoted = (value: unknown) => {
  const text = show(value);
  return bare(text) ? text : JSON.stringify(text);
};

export class TextFormatter implements Formatter {
  ForceColors = false;
  DisableColors = false;
  FullTimestamp = false;
  DisableTimestamp = false;
  DisableLevelTruncation = false;
  PadLevelText = false;

  constructor(options: Partial<TextFormatter> = {}) {
    Object.assign(this, options);
  }

  Format(entry: Entry): string {
    const forced = this.ForceColors || (process.env.CLICOLOR_FORCE ?? "0") !== "0";
    const colored = !this.DisableColors && (forced || Boolean((entry.Logger.Out as any)?.isTTY));
    return colored ? this.colored(entry) : this.plain(entry);
  }

  private plain(entry: Entry): string {
    const pairs: Array<[string, unknown]> = [];
    if (!this.DisableTimestamp) pairs.push(["time", timestamp(entry.Time)]);
    pairs.push(["level", LevelName(entry.Level)]);
    if (entry.Caller) pairs.push(["method", entry.Caller]);
    if (entry.Message !== "") pairs.push(["msg", entry.Message]);
    pairs.push(...userFields(entry));
    return pairs.map(([k, v]) => `${k}=${quoted(v)}`).join(" ") + "\n";
  }

  private colored(entry: Entry): string {
    const colour = COLOURS[entry.Level] ?? (entry.Level <= ErrorLevel ? 31 : 36);
    const paint = (text: string) => `\x1b[${colour}m${text}\x1b[0m`;
    let label = LevelName(entry.Level).toUpperCase();
    const full = this.DisableLevelTruncation || this.PadLevelText;
    if (!full) label = label.slice(0, 4);
    if (this.PadLevelText) label = label.padEnd(LONGEST);
    let stamp = "";
    if (!this.DisableTimestamp) {
      const elapsed = String(Math.floor((entry.Time.getTime() - started) / 1000)).padStart(4, "0");
      stamp = `[${this.FullTimestamp ? timestamp(entry.Time) : elapsed}]`;
    }
    const caller = entry.Caller ? ` ${entry.Caller}:` : "";
    const fields = userFields(entry).map(([k, v]) => ` ${paint(k)}=${quoted(v)}`);
    const message = fields.length ? entry.Message.padEnd(44) : entry.Message;
    return `${paint(label)}${stamp}${caller} ${message}${fields.join("")}\n`;
  }
}
