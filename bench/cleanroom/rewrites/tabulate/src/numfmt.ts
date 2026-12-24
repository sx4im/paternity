// A subset of the Python format-specification mini-language for numbers.
const SPEC = /^(?:(.)?([<>=^]))?([+\- ])?(#)?(0)?(\d+)?([,_])?(?:\.(\d+))?([bdeEfFgGnoxX%])?$/;

function fixed(x: number, places: number): string {
  if (x < 1e21) return x.toFixed(Math.min(places, 100));
  return BigInt(x).toString() + (places > 0 ? "." + "0".repeat(places) : "");
}

function padExponent(s: string): string {
  return s.replace(/e([+-])(\d)$/, "e$10$2");
}

function general(x: number, precision: number, keepZeros: boolean): string {
  const p = precision === 0 ? 1 : Math.min(precision, 100);
  const sci = x.toExponential(p - 1);
  const exp = Number(sci.slice(sci.indexOf("e") + 1));
  let out = exp >= -4 && exp < p ? fixed(x, p - 1 - exp) : sci;
  if (!keepZeros) out = out.replace(/(\.\d*?)0+(?=e|$)/, "$1").replace(/\.(?=e|$)/, "");
  return padExponent(out);
}

function group(digits: string, mark: string, size: number): string {
  let out = digits;
  for (let i = digits.length - size; i > 0; i -= size) out = out.slice(0, i) + mark + out.slice(i);
  return out;
}

export function formatNumber(value: number | bigint, spec: string): string {
  const m = SPEC.exec(spec);
  if (!m) throw new Error(`unsupported number format "${spec}"`);
  const [, fill, align, sign, alt, zero, width, mark, prec, type = ""] = m;
  const negative = typeof value === "bigint" ? value < BigInt(0) : value < 0 || Object.is(value, -0);
  const precision = prec === undefined ? undefined : Number(prec);
  const radix = ({ b: 2, o: 8, x: 16, X: 16 } as Record<string, number>)[type];
  const integral = radix !== undefined || type === "d" || (type === "" && typeof value === "bigint");

  let body: string;
  if (integral) {
    const big = typeof value === "bigint" ? value : BigInt(Math.trunc(value));
    body = (big < BigInt(0) ? -big : big).toString(radix ?? 10);
  } else {
    const x = Math.abs(Number(value));
    if (!Number.isFinite(x)) body = Number.isNaN(x) ? "nan" : "inf";
    else if (type === "f" || type === "F") body = fixed(x, precision ?? 6);
    else if (type === "e" || type === "E") body = padExponent(x.toExponential(precision ?? 6));
    else if (type === "%") body = fixed(x * 100, precision ?? 6) + "%";
    else if (type === "" && precision === undefined) body = String(x);
    else body = general(x, precision ?? 6, alt !== undefined);
  }
  if (type === "X" || type === "E" || type === "F" || type === "G") body = body.toUpperCase();
  if (mark) {
    const head = /^[0-9a-fA-F]*/.exec(body)![0];
    body = group(head, mark, radix ? 4 : 3) + body.slice(head.length);
  }
  if (alt && radix) body = "0" + type + body;

  const prefix = negative ? "-" : sign === "+" || sign === " " ? sign : "";
  const gap = Math.max(0, Number(width ?? 0) - prefix.length - body.length);
  const filler = fill ?? (zero ? "0" : " ");
  const where = align ?? (zero ? "=" : ">");
  const pad = filler.repeat(gap);
  if (where === "<") return prefix + body + pad;
  if (where === "=") return prefix + pad + body;
  if (where === "^") {
    const left = Math.floor(gap / 2);
    return filler.repeat(left) + prefix + body + filler.repeat(gap - left);
  }
  return pad + prefix + body;
}
