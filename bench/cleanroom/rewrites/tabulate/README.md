# tabulate (TypeScript)

```ts
import { tabulate, SEPARATING_LINE } from "tabulate";
console.log(tabulate([["spam", 42], ["eggs", 451]], ["item", "qty"], "github"));
console.log(tabulate(rows, { headers: "keys", tablefmt: "grid", floatfmt: ".2f" }));
```

Options keep their documented names: `headers`, `tablefmt`, `floatfmt`, `intfmt`, `numalign`,
`stralign`, `missingval`, `showindex`, `disable_numparse`, `preserve_whitespace`, `colalign`,
`colglobalalign`, `headersalign`, `headersglobalalign`, `maxcolwidths`, `break_long_words`,
`break_on_hyphens`. The global flags are `settings.WIDE_CHARS_MODE` and
`settings.PRESERVE_WHITESPACE`.

Data may be an iterable of iterables, an iterable of records (objects or Maps), or an object or
Map of columns. JavaScript has one number type, so a whole number such as `1.0` counts as an
integer. `html` output is returned as a plain string.

Command line: `tabulate [options] [FILE ...]` (see `tabulate --help`).
