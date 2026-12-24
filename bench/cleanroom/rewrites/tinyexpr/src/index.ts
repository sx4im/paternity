/** TinyExpr: a small recursive descent parser and evaluator for math expressions. */

export const TE_VARIABLE = 0;
export const TE_FUNCTION0 = 8;
export const TE_FUNCTION1 = 9;
export const TE_FUNCTION2 = 10;
export const TE_FUNCTION3 = 11;
export const TE_FUNCTION4 = 12;
export const TE_FUNCTION5 = 13;
export const TE_FUNCTION6 = 14;
export const TE_FUNCTION7 = 15;

export const TE_MAX_DEPTH = 512;

type Fn = (...args: number[]) => number;

/** Stands in for a C `double *`: change `value` between evaluations. */
export interface TeRef {
  value: number;
}

export interface TeVariable {
  name: string;
  /** A TeRef (or a getter) for variables, the function itself for TE_FUNCTIONn. */
  address: TeRef | Fn;
  type?: number;
}

/** Stands in for `int *error`: 0 on success, else the 1-based error position. */
export interface TeError {
  error: number;
}

export interface TeOptions {
  /** Exponentiation from right to left (TE_POW_FROM_RIGHT). */
  powFromRight?: boolean;
  /** `log` is the natural logarithm (TE_NAT_LOG). */
  natLog?: boolean;
  /** Maximum nesting depth (TE_MAX_DEPTH). */
  maxDepth?: number;
}

export type TeExpr =
  | { readonly kind: "const"; readonly value: number }
  | { readonly kind: "var"; readonly read: () => number }
  | { readonly kind: "call"; readonly fn: Fn; readonly args: readonly TeExpr[] };

interface Builtin {
  fn: Fn;
  arity: number;
}

function fac(a: number): number {
  if (Number.isNaN(a) || a < 0) return NaN;
  const n = Math.floor(a);
  if (n > 170) return Infinity;
  let r = 1;
  for (let i = 2; i <= n; i++) r *= i;
  return r;
}

function ncr(n: number, r: number): number {
  if (Number.isNaN(n) || Number.isNaN(r) || n < 0 || r < 0 || n < r) return NaN;
  if (n === Infinity) return Infinity;
  const total = Math.floor(n);
  let k = Math.floor(r);
  k = Math.min(k, total - k);
  let result = 1;
  for (let i = 1; i <= k; i++) {
    result = (result * (total - k + i)) / i;
    if (result === Infinity) break;
  }
  return Math.round(result);
}

const npr = (n: number, r: number): number => ncr(n, r) * fac(r);

/** C semantics differ from JavaScript for a base of magnitude one. */
function cpow(a: number, b: number): number {
  if (a === 1 || (a === -1 && (b === Infinity || b === -Infinity))) return 1;
  return Math.pow(a, b);
}

const one = (fn: (a: number) => number): Builtin => ({ fn: fn as Fn, arity: 1 });
const two = (fn: (a: number, b: number) => number): Builtin => ({ fn: fn as Fn, arity: 2 });
const zero = (value: number): Builtin => ({ fn: () => value, arity: 0 });

const BUILTINS = new Map<string, Builtin>([
  ["abs", one(Math.abs)], ["acos", one(Math.acos)], ["asin", one(Math.asin)],
  ["atan", one(Math.atan)], ["atan2", two(Math.atan2)], ["ceil", one(Math.ceil)],
  ["cos", one(Math.cos)], ["cosh", one(Math.cosh)], ["e", zero(Math.E)],
  ["exp", one(Math.exp)], ["fac", one(fac)], ["floor", one(Math.floor)],
  ["ln", one(Math.log)], ["log", one(Math.log10)], ["log10", one(Math.log10)],
  ["ncr", two(ncr)], ["npr", two(npr)], ["pi", zero(Math.PI)],
  ["pow", two(cpow)], ["sin", one(Math.sin)], ["sinh", one(Math.sinh)],
  ["sqrt", one(Math.sqrt)], ["tan", one(Math.tan)], ["tanh", one(Math.tanh)],
]);

const bool = (b: boolean): number => (b ? 1 : 0);

/** Binary operators by precedence level, loosest first. */
const LEVELS: ReadonlyArray<Readonly<Record<string, Fn>>> = [
  { "||": ((a: number, b: number) => bool(a !== 0 || b !== 0)) as Fn },
  { "&&": ((a: number, b: number) => bool(a !== 0 && b !== 0)) as Fn },
  {
    "==": ((a: number, b: number) => bool(a === b)) as Fn,
    "!=": ((a: number, b: number) => bool(a !== b)) as Fn,
  },
  {
    "<": ((a: number, b: number) => bool(a < b)) as Fn,
    "<=": ((a: number, b: number) => bool(a <= b)) as Fn,
    ">": ((a: number, b: number) => bool(a > b)) as Fn,
    ">=": ((a: number, b: number) => bool(a >= b)) as Fn,
  },
  {
    "+": ((a: number, b: number) => a + b) as Fn,
    "-": ((a: number, b: number) => a - b) as Fn,
  },
  {
    "*": ((a: number, b: number) => a * b) as Fn,
    "/": ((a: number, b: number) => a / b) as Fn,
    "%": ((a: number, b: number) => a % b) as Fn,
  },
];

const negate = ((a: number) => -a) as Fn;
const not = ((a: number) => bool(a === 0)) as Fn;
const truth = ((a: number) => bool(a !== 0)) as Fn;
const comma = ((_a: number, b: number) => b) as Fn;

interface Token {
  kind: "num" | "name" | "op" | "end" | "bad";
  text: string;
  value: number;
  end: number;
}

class ParseError {
  constructor(readonly position: number) {}
}

const TOKEN =
  /(0[xX][0-9a-fA-F]+|(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?)|([A-Za-z][A-Za-z0-9_]*)|(\|\||&&|==|!=|<=|>=|[-+*/%^!<>(),])/y;
const SPACE = /\s*/y;

/** Builds a call node, folding it at once if it is pure and all arguments are constant. */
function call(fn: Fn, args: TeExpr[], pure = true): TeExpr {
  if (pure && args.every((a) => a.kind === "const")) {
    return { kind: "const", value: fn(...args.map((a) => (a as { value: number }).value)) };
  }
  return { kind: "call", fn, args };
}

class Parser {
  private pos = 0;
  private depth = 0;
  private token!: Token;

  constructor(
    private readonly source: string,
    private readonly variables: ReadonlyMap<string, TeVariable>,
    private readonly options: TeOptions,
  ) {
    this.advance();
  }

  parse(): TeExpr {
    const result = this.list();
    if (this.token.kind !== "end") this.fail();
    return result;
  }

  private fail(): never {
    throw new ParseError(Math.max(1, this.token.end));
  }

  private advance(): void {
    SPACE.lastIndex = this.pos;
    SPACE.exec(this.source);
    const start = SPACE.lastIndex;
    if (start >= this.source.length) {
      this.token = { kind: "end", text: "", value: 0, end: this.source.length };
      return;
    }
    TOKEN.lastIndex = start;
    const match = TOKEN.exec(this.source);
    if (!match) {
      this.pos = start + 1;
      this.token = { kind: "bad", text: this.source[start], value: 0, end: this.pos };
      return;
    }
    this.pos = TOKEN.lastIndex;
    const kind = match[1] !== undefined ? "num" : match[2] !== undefined ? "name" : "op";
    this.token = { kind, text: match[0], value: kind === "num" ? Number(match[0]) : 0, end: this.pos };
  }

  private is(op: string): boolean {
    return this.token.kind === "op" && this.token.text === op;
  }

  private accept(op: string): boolean {
    if (!this.is(op)) return false;
    this.advance();
    return true;
  }

  private expect(op: string): void {
    if (!this.accept(op)) this.fail();
  }

  private nested<T>(body: () => T): T {
    if (++this.depth > (this.options.maxDepth ?? TE_MAX_DEPTH)) this.fail();
    const result = body();
    this.depth--;
    return result;
  }

  private list(): TeExpr {
    let node = this.binary(0);
    while (this.accept(",")) node = call(comma, [node, this.binary(0)]);
    return node;
  }

  private binary(level: number): TeExpr {
    if (level === LEVELS.length) return this.factor();
    const ops = LEVELS[level];
    let node = this.binary(level + 1);
    while (this.token.kind === "op" && Object.prototype.hasOwnProperty.call(ops, this.token.text)) {
      const fn = ops[this.token.text];
      this.advance();
      node = call(fn, [node, this.binary(level + 1)]);
    }
    return node;
  }

  private factor(): TeExpr {
    if (this.options.powFromRight) return this.rightPower();
    let node = this.power();
    while (this.accept("^")) node = call(cpow as Fn, [node, this.power()]);
    return node;
  }

  private rightPower(): TeExpr {
    const apply = this.prefix();
    let node = this.base();
    if (this.accept("^")) {
      const exponent = this.nested(() => this.rightPower());
      node = call(cpow as Fn, [node, exponent]);
    }
    return apply(node);
  }

  private power(): TeExpr {
    const apply = this.prefix();
    return apply(this.base());
  }

  /** Consumes unary operators and reduces them to at most three operations. */
  private prefix(): (node: TeExpr) => TeExpr {
    let negative = false;
    let nots = 0;
    while (this.is("-") || this.is("+") || this.is("!")) {
      if (this.is("!")) nots++;
      else if (this.is("-") && nots === 0) negative = !negative;
      this.advance();
    }
    return (node) => {
      if (nots > 0) node = call(nots % 2 ? not : truth, [node]);
      return negative ? call(negate, [node]) : node;
    };
  }

  private base(): TeExpr {
    const token = this.token;
    if (token.kind === "num") {
      this.advance();
      return { kind: "const", value: token.value };
    }
    if (token.kind === "name") return this.named(token.text);
    if (this.accept("(")) {
      const node = this.nested(() => this.list());
      this.expect(")");
      return node;
    }
    return this.fail();
  }

  private named(name: string): TeExpr {
    const user = this.variables.get(name);
    let fn: Fn;
    let arity: number;
    let pure = false;
    if (user) {
      const type = user.type ?? TE_VARIABLE;
      if (type === TE_VARIABLE) {
        const address = user.address;
        const read = typeof address === "function" ? () => address() : () => address.value;
        this.advance();
        return { kind: "var", read };
      }
      if (type < TE_FUNCTION0 || type > TE_FUNCTION7 || typeof user.address !== "function") this.fail();
      fn = user.address as Fn;
      arity = type - TE_FUNCTION0;
    } else {
      const builtin = BUILTINS.get(name);
      if (!builtin) return this.fail();
      fn = name === "log" && this.options.natLog ? (Math.log as Fn) : builtin.fn;
      arity = builtin.arity;
      pure = true;
    }
    this.advance();
    const args: TeExpr[] = [];
    if (arity === 0) {
      if (this.accept("(")) this.expect(")");
    } else if (arity === 1) {
      args.push(this.nested(() => this.power()));
    } else {
      this.expect("(");
      for (let i = 0; i < arity; i++) {
        if (i > 0) this.expect(",");
        args.push(this.nested(() => this.binary(0)));
      }
      this.expect(")");
    }
    return call(fn, args, pure);
  }
}

/** Compiles an expression. Returns null on failure and reports the position in `error`. */
export function te_compile(
  expression: string,
  variables?: readonly TeVariable[] | null,
  var_count?: number,
  error?: TeError | null,
  options: TeOptions = {},
): TeExpr | null {
  const lookup = new Map<string, TeVariable>();
  for (const v of (variables || []).slice(0, var_count || variables?.length || 0)) {
    if (!lookup.has(v.name)) lookup.set(v.name, v);
  }
  try {
    const node = new Parser(expression, lookup, options).parse();
    if (error) error.error = 0;
    return node;
  } catch (e) {
    if (!(e instanceof ParseError)) throw e;
    if (error) error.error = e.position;
    return null;
  }
}

/** Evaluates a compiled expression using the current variable values. */
export function te_eval(expr: TeExpr | null): number {
  if (!expr) return NaN;
  switch (expr.kind) {
    case "const":
      return expr.value;
    case "var":
      return expr.read();
    default:
      return expr.fn(...expr.args.map(te_eval));
  }
}

/** Present for API parity; memory is reclaimed by the garbage collector. */
export function te_free(_expr: TeExpr | null): void {}

/** Parses and evaluates an expression in one step. Returns NaN on a parse error. */
export function te_interp(expression: string, error?: TeError | null, options?: TeOptions): number {
  return te_eval(te_compile(expression, null, 0, error, options));
}
