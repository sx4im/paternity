/** Turns numbers, dates, durations and sizes into readable English. */

/** A duration, in the manner of Python's timedelta. */
export interface TimeDelta {
  weeks?: number;
  days?: number;
  hours?: number;
  minutes?: number;
  seconds?: number;
  milliseconds?: number;
  microseconds?: number;
}

/** A duration: a number of seconds or a TimeDelta. */
export type Duration = number | TimeDelta;

export type Unit =
  | "microseconds" | "milliseconds" | "seconds" | "minutes"
  | "hours" | "days" | "months" | "years";

export type SmallUnit = "seconds" | "milliseconds" | "microseconds";

type Numeric = number | bigint | string;

const SECOND = 1e6;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** Units from largest to smallest, sized in microseconds. */
const UNITS: ReadonlyArray<[Unit, number]> = [
  ["years", 365 * DAY], ["months", 30.5 * DAY], ["days", DAY], ["hours", HOUR],
  ["minutes", MINUTE], ["seconds", SECOND], ["milliseconds", 1000], ["microseconds", 1],
];

function toMicros(value: Duration): number {
  if (typeof value === "number") return Math.round(value * SECOND);
  return Math.round(
    (value.weeks ?? 0) * 7 * DAY + (value.days ?? 0) * DAY + (value.hours ?? 0) * HOUR +
    (value.minutes ?? 0) * MINUTE + (value.seconds ?? 0) * SECOND +
    (value.milliseconds ?? 0) * 1000 + (value.microseconds ?? 0),
  );
}

/** Supports the printf conversions %d, %i, %f and %s with an optional zero flag, width and precision. */
function sprintf(format: string, value: number): string {
  return format.replace(/%(%|(0?)(\d*)(?:\.(\d+))?([dfis]))/g, (_m, all, zero, width, precision, type) => {
    if (all === "%") return "%";
    let out =
      type === "f" ? value.toFixed(precision === undefined ? 6 : Number(precision))
      : type === "s" ? String(value)
      : String(Math.trunc(value));
    const size = Number(width || 0);
    if (out.length < size) {
      if (zero) {
        const sign = out.startsWith("-") ? "-" : "";
        out = sign + out.slice(sign.length).padStart(size - sign.length, "0");
      } else {
        out = out.padStart(size);
      }
    }
    return out;
  });
}

/** Returns a number for numeric input, or null. Commas in strings are ignored. */
function parseNumber(value: Numeric): number | null {
  if (typeof value !== "string") return Number(value);
  const text = value.replace(/,/g, "").trim();
  if (text === "") return null;
  const n = Number(text);
  return Number.isNaN(n) ? null : n;
}

function nonFinite(n: number): string {
  return Number.isNaN(n) ? "NaN" : n > 0 ? "+Inf" : "-Inf";
}

function group(digits: string): string {
  return digits.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
}

/** 12345 -> "12,345". */
export function intcomma(value: Numeric, ndigits?: number): string {
  let text: string;
  if (typeof value === "bigint") {
    text = value.toString();
  } else {
    const n = parseNumber(value);
    if (n === null) return String(value);
    if (!Number.isFinite(n)) return nonFinite(n);
    if (ndigits !== undefined) text = n.toFixed(ndigits);
    else if (typeof value === "string") text = value.replace(/,/g, "").trim();
    else text = String(n);
  }
  return text.replace(/^([+-]?)(\d+)/, (_m, sign, digits) => sign + group(digits));
}

const POWERS: ReadonlyArray<[number, string]> = [
  [1e3, "thousand"], [1e6, "million"], [1e9, "billion"], [1e12, "trillion"],
  [1e15, "quadrillion"], [1e18, "quintillion"], [1e21, "sextillion"], [1e24, "septillion"],
  [1e27, "octillion"], [1e30, "nonillion"], [1e33, "decillion"], [1e100, "googol"],
];

/** 123455913 -> "123.5 million". */
export function intword(value: Numeric, format = "%.1f"): string {
  const n = parseNumber(value);
  if (n === null) return String(value);
  if (!Number.isFinite(n)) return nonFinite(n);
  const whole = Math.trunc(n);
  const size = Math.abs(whole);
  const sign = whole < 0 ? "-" : "";
  if (size < 1000) return String(whole);
  let i = 0;
  while (i + 1 < POWERS.length && size >= POWERS[i + 1][0]) i++;
  let text = sprintf(format, size / POWERS[i][0]);
  // Rounding may reach the next word: 999999 is "1.0 million".
  if (i + 1 < POWERS.length && Number(text) * POWERS[i][0] >= POWERS[i + 1][0]) {
    i++;
    text = sprintf(format, size / POWERS[i][0]);
  }
  return `${sign}${text} ${POWERS[i][1]}`;
}

const AP = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];

/** Spells out 0 to 9 in Associated Press style: 4 -> "four", 41 -> "41". */
export function apnumber(value: Numeric): string {
  const n = parseNumber(value);
  if (n === null) return String(value);
  if (!Number.isFinite(n)) return nonFinite(n);
  const whole = Math.trunc(n);
  return AP[whole] ?? String(whole);
}

/** 1.5 -> "1 1/2", with a denominator of at most 1000. */
export function fractional(value: Numeric): string {
  const n = parseNumber(value);
  if (n === null) return String(value);
  if (!Number.isFinite(n)) return nonFinite(n);
  const size = Math.abs(n);
  let whole = Math.floor(size);
  const rest = size - whole;
  let numerator = 0;
  let denominator = 1;
  let best = rest;
  for (let d = 1; d <= 1000 && best > 1e-12; d++) {
    const candidate = Math.round(rest * d);
    const error = Math.abs(rest - candidate / d);
    if (error < best - 1e-12) {
      numerator = candidate;
      denominator = d;
      best = error;
    }
  }
  if (numerator === denominator) {
    whole += 1;
    numerator = 0;
  }
  const sign = n < 0 && (whole || numerator) ? "-" : "";
  if (!numerator) return `${sign}${whole}`;
  const fraction = `${numerator}/${denominator}`;
  return whole ? `${sign}${whole} ${fraction}` : sign + fraction;
}

const SUPERSCRIPT = "⁰¹²³⁴⁵⁶⁷⁸⁹";

/** 500 -> "5.00 x 10²". */
export function scientific(value: Numeric, precision = 2): string {
  const n = parseNumber(value);
  if (n === null) return String(value);
  if (!Number.isFinite(n)) return nonFinite(n);
  const [mantissa, exponent] = n.toExponential(precision).split("e");
  const power = String(Number(exponent)).replace(/./g, (c) => (c === "-" ? "⁻" : SUPERSCRIPT[Number(c)]));
  return `${mantissa} x 10${power}`;
}

export interface SizeOptions {
  /** Powers of 1024 with KiB, MiB suffixes. */
  binary?: boolean;
  /** GNU `ls -h` style: powers of 1024 with one-letter suffixes. */
  gnu?: boolean;
  format?: string;
}

const PREFIXES = "kMGTPEZYRQ";

/** 1000000 -> "1.0 MB". */
export function naturalsize(value: Numeric, options: SizeOptions = {}): string {
  const { binary = false, gnu = false, format = "%.1f" } = options;
  const n = parseNumber(value);
  if (n === null) return String(value);
  if (!Number.isFinite(n)) return nonFinite(n);
  const base = binary || gnu ? 1024 : 1000;
  const size = Math.abs(n);
  const sign = n < 0 ? "-" : "";
  if (size < base) {
    const bytes = Math.trunc(size);
    const s = bytes ? sign : "";
    if (gnu) return `${s}${bytes}B`;
    return `${s}${bytes} ${bytes === 1 ? "Byte" : "Bytes"}`;
  }
  let exp = 1;
  while (exp < PREFIXES.length && size >= base ** (exp + 1)) exp++;
  let text = sprintf(format, size / base ** exp);
  if (exp < PREFIXES.length && Number(text) >= base) {
    exp++;
    text = sprintf(format, size / base ** exp);
  }
  const letter = PREFIXES[exp - 1];
  if (gnu) return `${sign}${text}${letter.toUpperCase()}`;
  const suffix = binary ? `${letter.toUpperCase()}iB` : `${letter}B`;
  return `${sign}${text} ${suffix}`;
}

function count(n: number, unit: string, article = "a"): string {
  return n === 1 ? `${article} ${unit}` : `${intcomma(n)} ${unit}s`;
}

export interface DeltaOptions {
  /** Count long spans in months. Default true. */
  months?: boolean;
  /** Smallest unit to report. Default "seconds". */
  minimumUnit?: SmallUnit;
}

/** A fuzzy description of a duration, without direction: "17 minutes". */
export function naturaldelta(value: Duration, options: DeltaOptions = {}): string {
  const { months = true, minimumUnit = "seconds" } = options;
  if (typeof value === "number" && !Number.isFinite(value)) return nonFinite(value);
  const micros = Math.abs(toMicros(value));

  if (micros < SECOND) {
    if (minimumUnit === "microseconds" && micros < 1000) {
      return `${micros} ${micros === 1 ? "microsecond" : "microseconds"}`;
    }
    if (minimumUnit !== "seconds") {
      const ms = Math.floor(micros / 1000);
      return `${ms} ${ms === 1 ? "millisecond" : "milliseconds"}`;
    }
    return "a moment";
  }

  const seconds = Math.round(micros / SECOND);
  if (seconds < 60) return count(seconds, "second");
  const minutes = Math.round(micros / MINUTE);
  if (minutes < 60) return count(minutes, "minute");
  const hours = Math.round(micros / HOUR);
  if (hours < 24) return count(hours, "hour", "an");

  const days = Math.max(1, Math.floor(micros / DAY));
  if (days < 365) {
    if (!months || days < 31) return count(days, "day");
    const m = Math.round(days / 30.5);
    return m >= 12 ? "a year" : count(m, "month");
  }
  const years = Math.floor(days / 365);
  const rest = days % 365;
  if (years > 1) return count(years, "year");
  if (rest === 0) return "a year";
  const m = months ? Math.min(11, Math.floor(rest / 30.5)) : 0;
  if (m) return `1 year, ${m} ${m === 1 ? "month" : "months"}`;
  return `1 year, ${rest} ${rest === 1 ? "day" : "days"}`;
}

export interface TimeOptions extends DeltaOptions {
  /** For durations only: treat them as lying in the future. */
  future?: boolean;
  /** The reference time for dates. Default: now. */
  when?: Date;
}

/**
 * "3 minutes ago" or "3 minutes from now". A Date is compared with the current
 * time; a positive duration lies in the past unless `future` is set.
 */
export function naturaltime(value: Date | Duration, options: TimeOptions = {}): string {
  let micros: number;
  let future: boolean;
  if (value instanceof Date) {
    micros = ((options.when ?? new Date()).getTime() - value.getTime()) * 1000;
    future = micros < 0;
  } else {
    if (typeof value === "number" && !Number.isFinite(value)) return nonFinite(value);
    micros = toMicros(value);
    future = options.future ?? micros < 0;
  }
  if (Number.isNaN(micros)) return "NaN";
  const text = naturaldelta({ microseconds: Math.abs(micros) }, options);
  if (text === "a moment") return "now";
  return `${text} ${future ? "from now" : "ago"}`;
}

const DAY_NAMES = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTH_NAMES = [
  "January", "February", "March", "April", "May", "June", "July",
  "August", "September", "October", "November", "December",
];

/** Days since the epoch of a date's local calendar day. */
function dayNumber(date: Date): number {
  const utc = new Date(0);
  utc.setUTCFullYear(date.getFullYear(), date.getMonth(), date.getDate());
  return Math.floor(utc.getTime() / 86400000);
}

function strftime(date: Date, format: string): string {
  const pad = (n: number, width = 2) => String(n).padStart(width, "0");
  return format.replace(/%([aAbBdejmyYHMS%])/g, (_m, code: string) => {
    switch (code) {
      case "a": return DAY_NAMES[date.getDay()].slice(0, 3);
      case "A": return DAY_NAMES[date.getDay()];
      case "b": return MONTH_NAMES[date.getMonth()].slice(0, 3);
      case "B": return MONTH_NAMES[date.getMonth()];
      case "d": return pad(date.getDate());
      case "e": return String(date.getDate()).padStart(2);
      case "j": return pad(dayNumber(date) - dayNumber(new Date(date.getFullYear(), 0, 1)) + 1, 3);
      case "m": return pad(date.getMonth() + 1);
      case "y": return pad(date.getFullYear() % 100);
      case "Y": return String(date.getFullYear());
      case "H": return pad(date.getHours());
      case "M": return pad(date.getMinutes());
      case "S": return pad(date.getSeconds());
      default: return "%";
    }
  });
}

/** "today", "yesterday", "tomorrow", or the formatted date such as "Jun 05". */
export function naturalday(value: Date, format = "%b %d"): string {
  if (Number.isNaN(value.getTime())) return String(value);
  switch (dayNumber(value) - dayNumber(new Date())) {
    case 0: return "today";
    case 1: return "tomorrow";
    case -1: return "yesterday";
    default: return strftime(value, format);
  }
}

/** Like naturalday, but adds the year for dates five months or more away. */
export function naturaldate(value: Date): string {
  if (Number.isNaN(value.getTime())) return String(value);
  const distance = Math.abs(dayNumber(value) - dayNumber(new Date()));
  return distance >= 152 ? strftime(value, "%b %d %Y") : naturalday(value);
}

export interface PreciseOptions {
  minimumUnit?: Unit;
  suppress?: readonly Unit[];
  /** printf format for a fractional smallest unit. */
  format?: string;
}

/** An exact breakdown: "2 days, 1 hour and 33.12 seconds". */
export function precisedelta(value: Duration, options: PreciseOptions = {}): string {
  const { minimumUnit = "seconds", suppress = [], format = "%0.2f" } = options;
  if (typeof value === "number" && !Number.isFinite(value)) return nonFinite(value);

  const min = UNITS.findIndex(([name]) => name === minimumUnit);
  if (min < 0) throw new Error(`Unknown unit: ${minimumUnit}`);
  const allowed = (entry: [Unit, number]) => !suppress.includes(entry[0]);
  let used = UNITS.slice(0, min + 1).filter(allowed);
  // If the minimum unit and all larger ones are suppressed, fall back to smaller units.
  if (!used.length) used = UNITS.slice(min + 1).filter(allowed).slice(0, 1);
  if (!used.length) throw new Error("All units are suppressed");

  const [smallestName, smallest] = used[used.length - 1];
  let total = Math.abs(toMicros(value));
  // Round first, so that 59.999 seconds carries into a minute.
  total = Math.round(Number(sprintf(format, total / smallest)) * smallest);

  const parts: string[] = [];
  for (const [name, size] of used) {
    const last = name === smallestName;
    const amount = last ? total / size : Math.floor(total / size);
    if (!last) total -= amount * size;
    if (amount === 0 && !(last && parts.length === 0)) continue;
    const text = Number.isInteger(amount) ? intcomma(amount) : sprintf(format, amount);
    if (Number(text.replace(/,/g, "")) === 0 && parts.length) continue;
    parts.push(`${text} ${amount === 1 ? name.slice(0, -1) : name}`);
  }
  if (parts.length === 1) return parts[0];
  return `${parts.slice(0, -1).join(", ")} and ${parts[parts.length - 1]}`;
}
