# Divergences

Where `ts.compile` gives a different result from TypeScript's `transpileModule` on purpose. Each
entry says what TypeScript does, what rsvelte does instead, and the code that does it. Behavior
rsvelte has not built yet is not listed here.

## An export list in a namespace

An `export { … }` list in a namespace that no `declare` makes ambient is an error, TS1194
("Export declarations are not permitted in a namespace."). TypeScript reports it from its checker,
so `transpileModule` compiles the file.

- TypeScript drops the list from its emit. Its binder's `getModuleInstanceStateForAliasTarget`
  looks each name up in the enclosing statement lists to decide whether the emit keeps the
  namespace, and a name it cannot find counts as a value.
- rsvelte counts the list as a value unless every specifier is `type`
  (`instantiates_namespace` in [`strip.rs`](src/strip.rs)). It then refuses the namespace as
  "namespaces with values", including a list that names only types, such as
  `namespace N { type T = 1; export { T }; }`, which TypeScript erases.
- An `export … from` or an `export *` in a namespace is a parse error from oxc (TS1194), where
  `transpileModule` compiles it.
- A `.svelte.ts` module follows TypeScript: its lowering reads the whole namespace and drops the
  list.
- Lowering a namespace with values ([#5404](https://github.com/baseballyama/rsvelte/issues/5404))
  should reuse oxc's binder, which resolves these names, and would remove this entry.
- Grid: [#5403](https://github.com/baseballyama/rsvelte/issues/5403).
