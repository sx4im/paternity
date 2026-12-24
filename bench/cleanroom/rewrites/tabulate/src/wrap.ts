import { visibleWidth } from "./width";

function pieces(line: string, onHyphens: boolean): string[] {
  const words = line.split(/(\s+)/).filter((w) => w !== "");
  if (!onHyphens) return words;
  const out: string[] = [];
  for (const word of words) out.push(...(word.match(/-*[^-]+(?:-+(?=[^-])|-*)|-+/g) ?? [word]));
  return out;
}

export function wrapText(text: string, limit: number, breakLong: boolean, onHyphens: boolean): string {
  const lines: string[] = [];
  for (const paragraph of text.split("\n")) {
    const queue = pieces(paragraph, onHyphens);
    let current = "";
    const flush = () => {
      if (current.trim() !== "") lines.push(current.trimEnd());
      current = "";
    };
    while (queue.length > 0) {
      const piece = queue.shift() as string;
      const blank = piece.trim() === "";
      if (blank && current === "") continue;
      if (visibleWidth(current + piece) <= limit) {
        current += piece;
      } else if (blank) {
        flush();
      } else if (breakLong && visibleWidth(piece) > limit) {
        const chars = Array.from(piece);
        let take = 0;
        while (take < chars.length && visibleWidth(current + chars.slice(0, take + 1).join("")) <= limit) take++;
        if (take === 0 && current === "") take = 1;
        current += chars.slice(0, take).join("");
        queue.unshift(chars.slice(take).join(""));
        flush();
      } else if (current !== "") {
        flush();
        queue.unshift(piece);
      } else {
        current = piece;
      }
    }
    flush();
  }
  return lines.join("\n");
}
