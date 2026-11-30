# Divergences

Where `ts.compile` gives a different result from TypeScript's `transpileModule` on purpose. Each
entry says what TypeScript does, what rsvelte does instead, and the code that does it. Behavior
rsvelte has not built yet is not listed here.

## A reexport in a namespace

An `export … from` or an `export *` in a namespace that no `declare` makes ambient is an error,
TS1194 ("Export declarations are not permitted in a namespace."). TypeScript reports it from its
checker, so `transpileModule` compiles the file and emits the namespace without it.

- rsvelte reports it as a `parse_error`: oxc's parser raises TS1194, and `ts.compile` reads oxc's
  tree (`rsvelte_typescript_tree`). TypeScript emits such a namespace, so erasing types would
  refuse it as "namespaces with values" in any case; only the diagnostic differs.
- An `export { … }` list in a namespace is not a divergence: oxc's parser accepts it, and
  [`instantiation.rs`](src/instantiation.rs) resolves its names as TypeScript's binder does.
