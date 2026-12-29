# paternity

A paternity test for code. It finds out whether a project was derived from another one, even if it was rewritten in a different
programming language, and shows what gives it away.

```
npx paternity mapbox/earcut mapbox/earcut.hpp
npx paternity ./original ./rewrite -o report.html
npx paternity who ./rewrite one/lib two/lib
npx paternity when executablebooks/markdown-it-py markdown-it/markdown-it
```

It needs no account and no API key. It never runs the code that it reads, and it uploads nothing. To read repositories it needs git.

Start `npx` from a folder of your own. Inside somebody else's project it would run a program of that project if one has the right name.

The engine is a WebAssembly module that imports nothing, so it can't open a file or a connection by itself. The few hundred lines of
JavaScript in `lib/` do that, and there are no other dependencies.

Apache 2.0. The reports contain parts of the typeface Barlow, under the Open Font License (`OFL.txt`).

[The project page](https://github.com/sx4im/paternity#readme) says how it works, how often it is right and what it can't tell.

## In JavaScript

```js
import { paternity } from "paternity";

const { code, out, err } = await paternity(["./original", "./rewrite", "--json"]);
if (code === 0) console.log(JSON.parse(out).score);
```

`code` is 0, or 1 if `--fail-at` was reached, or 2 with an explanation in `err`.
