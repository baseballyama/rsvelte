# Divergences

Where `ts.compile` gives a different result from TypeScript's `transpileModule` on purpose. Each
entry says what TypeScript does, what rsvelte does instead, and the code that does it. Behavior
rsvelte has not built yet is not listed here.

## A reexport in a namespace

An `export … from` or an `export *` in a namespace that no `declare` makes ambient is an error,
TS1194 ("Export declarations are not permitted in a namespace."). TypeScript reports it from its
checker, so `transpileModule` compiles the file and emits the namespace without it.

- rsvelte reports it as a `parse_error`: oxc's parser raises TS1194, and `ts.compile` reads oxc's
  tree (`rsvelte_typescript_tree`).
- An `export { … }` list in a namespace is not a divergence: the parser accepts it, and the
  binder resolves its names as TypeScript's does to decide whether to emit the namespace.

## An import of a module in a namespace

`namespace N { import A = require("x"); }` is an error, TS1147 ("Import declarations in a
namespace cannot reference a module."). TypeScript reports it from its checker, so
`transpileModule` emits the namespace without the import.

- rsvelte reports it as a `parse_error`: oxc's parser raises TS1147. A `.svelte.ts` module reads on
  past it as acorn would, and the lowering drops the import as TypeScript's emit does.

## An exported destructuring in a namespace

TypeScript writes `namespace N { export const { a, b: [c] } = o; }` as `N.a = o.a, N.c = o.b[0];`,
flattening the pattern with a temporary when the value is not a name.

- rsvelte keeps the declaration and assigns each name it binds:
  `const { a, b: [c] } = o; N.a = a, N.c = c;`. Its defaults and computed keys, and every later
  read, go through `N` as in TypeScript, so the two give each name the same value.
- Code: `export_member` in [`lower.rs`](src/lower.rs).

## A comment before the object of a member or the function of a call

TypeScript writes `return ( /*c*/ x as any).y;` as `return /*c*/ x.y;`: it drops the parentheses
with the type, unless a comment in them ends the line of the `return`.

- rsvelte writes `return (/*c*/ x).y;`, as oxc's codegen prints a comment that belongs to the
  object or the called function inside parentheses. The two run the same.
- Code: `print_commented_call_operand` in oxc's codegen.

## A namespace or an enum as a statement's body

`if (c) namespace N { … }` is an error, TS1235 for a namespace. TypeScript reports it from its
checker, and its emit wraps the declaration in a block.

- rsvelte reports a `parse_error`: oxc's parser rejects a declaration as the body of a statement.
  oxc reads an enum in that place, and the lowering puts it in a block as TypeScript's emit does.
