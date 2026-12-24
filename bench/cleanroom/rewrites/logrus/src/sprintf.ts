export function show(value: unknown): string {
  if (value instanceof Error) return value.message;
  if (value === null || value === undefined) return "<nil>";
  if (typeof value === "object") {
    try {
      return JSON.stringify(value);
    } catch {
      return String(value);
    }
  }
  return String(value);
}

const VERB = /%([-+# 0]*)(\d+)?(?:\.(\d+))?([a-zA-Z%])/g;

/** printf-style formatting with the common Go verbs. */
export function sprintf(format: string, args: unknown[]): string {
  let next = 0;
  const text = format.replace(VERB, (whole, flags: string, width: string, precision: string, verb: string) => {
    if (verb === "%") return "%";
    if (next >= args.length) return `${whole}(missing)`;
    const arg = args[next++];
    const places = precision === undefined ? undefined : Number(precision);
    let out: string;
    switch (verb) {
      case "d": out = String(typeof arg === "bigint" ? arg : Math.trunc(Number(arg))); break;
      case "f": out = Number(arg).toFixed(places ?? 6); break;
      case "e": out = Number(arg).toExponential(places ?? 6); break;
      case "x": case "X": {
        out = typeof arg === "string"
          ? Array.from(new TextEncoder().encode(arg), (b) => b.toString(16).padStart(2, "0")).join("")
          : Number(arg).toString(16);
        if (verb === "X") out = out.toUpperCase();
        break;
      }
      case "q": out = JSON.stringify(show(arg)); break;
      case "T": out = arg === null ? "nil" : (arg as any)?.constructor?.name ?? typeof arg; break;
      default:
        out = show(arg);
        if (places !== undefined && typeof arg === "string") out = out.slice(0, places);
    }
    if (flags.includes("+") && "dfe".includes(verb) && Number(arg) >= 0) out = "+" + out;
    const size = Number(width ?? 0);
    if (flags.includes("-")) return out.padEnd(size);
    return out.padStart(size, flags.includes("0") ? "0" : " ");
  });
  return next < args.length ? text + " (extra: " + args.slice(next).map(show).join(", ") + ")" : text;
}

/** Go's Sprint: a space only between two operands that are both non-strings. */
export function sprint(args: unknown[]): string {
  return args
    .map((a, i) => (i > 0 && typeof a !== "string" && typeof args[i - 1] !== "string" ? " " : "") + show(a))
    .join("");
}

export const sprintln = (args: unknown[]): string => args.map(show).join(" ");
