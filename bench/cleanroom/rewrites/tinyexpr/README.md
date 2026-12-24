# tinyexpr-ts

Math expression parser and evaluator.

```ts
te_interp("5*5");                       // 25
const x = { value: 3 };
const err = { error: 0 };
const n = te_compile("x^2", [{ name: "x", address: x }], 1, err);
if (n) te_eval(n);                      // 9
```

- `te_interp(expression, error?, options?)`, `te_compile(expression, variables?, var_count?, error?, options?)`,
  `te_eval(expr)`, `te_free(expr)`.
- Variables are `{ value }` objects or zero-argument getters. Custom functions use `type: TE_FUNCTION0..7`;
  they are never constant-folded.
- Options: `powFromRight`, `natLog`, `maxDepth` (default 512).
- Operators, loosest first: `,` `||` `&&` `== !=` `< <= > >=` `+ -` `* / %` `^`, unary `- + !`.
