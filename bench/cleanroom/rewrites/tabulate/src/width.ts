export const settings = { WIDE_CHARS_MODE: true, PRESERVE_WHITESPACE: false };

const ESCAPES = /\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b\[[0-?]*[ -\/]*[@-~]/g;

const DOUBLE: Array<[number, number]> = [
  [0x1100, 0x115f], [0x2e80, 0x303e], [0x3041, 0x33ff], [0x3400, 0x4dbf], [0x4e00, 0x9fff],
  [0xa000, 0xa4cf], [0xac00, 0xd7a3], [0xf900, 0xfaff], [0xfe30, 0xfe4f], [0xff00, 0xff60],
  [0xffe0, 0xffe6], [0x1f300, 0x1f64f], [0x1f900, 0x1f9ff], [0x20000, 0x3fffd],
];
const ZERO = /[\u0300-\u036f\u200b-\u200f\u20d0-\u20ff\ufe00-\ufe0f\ufe20-\ufe2f]/;

export function visibleWidth(text: string): number {
  let total = 0;
  for (const ch of text.replace(ESCAPES, "")) {
    if (!settings.WIDE_CHARS_MODE) {
      total += 1;
      continue;
    }
    if (ZERO.test(ch)) continue;
    const code = ch.codePointAt(0) as number;
    total += DOUBLE.some(([lo, hi]) => code >= lo && code <= hi) ? 2 : 1;
  }
  return total;
}
