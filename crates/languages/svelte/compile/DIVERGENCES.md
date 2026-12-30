# Divergences

Where `compile` gives a different result from svelte on purpose. Each entry says what svelte does,
what rsvelte does instead, and the code that does it. Behavior rsvelte has not built yet is not
listed here.

## JavaScript syntax errors

Svelte parses JavaScript with acorn and rsvelte with oxc, so the two word and place a syntax error
in their own ways.

- Both raise `js_parse_error` for the same sources. The message and the position are oxc's.
- rsvelte still follows acorn where that decides the outcome: what acorn accepts or rejects, and
  where acorn's expression ends in the template, which decides the next Svelte error. The rest of
  acorn's wording, position and order is not copied.
- The lexer of oxc decides where an error inside a token goes. A bad `\u` escape in a name is
  "Invalid Unicode escape sequence" at the backslash. A combining mark at the start of a name
  makes the `let` before it reserved. See
  [#5353](https://github.com/baseballyama/rsvelte/issues/5353) and
  [#5399](https://github.com/baseballyama/rsvelte/issues/5399).
- A `yield` or a class field's `arguments` can sit inside a target that no one can assign to.
  rsvelte then reports the target, and acorn the inner error. See
  [#5345](https://github.com/baseballyama/rsvelte/issues/5345).
- oxc reads two forms that acorn 8.19.2 does not, and rsvelte keeps what it reads. `import.defer(…)`
  compiles as written, where acorn reads only `import.meta`. An `import … with {}` keeps its empty
  attributes, which mean the same as none, where Svelte prints none.
- In a TypeScript component, Svelte compiles `{#each arr as v = 1}`, since acorn-typescript reads an
  assignment to `arr as v`. TypeScript and oxc reject that target, and rsvelte reports
  the `=`.
- Of two names declared twice, one in an `{#each}` and one in its `{:else}`, Svelte reports the one
  in the `{:else}`, which it walks first. rsvelte reports the first in the source.
- The corpus records such a unit as `js-equivalent` rather than `match`
  ([the verdicts](../../../language_independent/corpus/README.md#verdicts)).
- Tests: `tests/compile/official_parity/outcomes.rs` keeps only the code of a `js_parse_error`.

## TypeScript module syntax

TypeScript's module syntax at the top of a script: an import equals (`import A = B.C;`,
`export import A = B.C;`, `import A = require("x");`), an export assignment (`export = foo;`) and
a namespace export (`export as namespace N;`).

- Svelte 5.57.3 and 5.59.1 compile all three. `remove_typescript_nodes` has no visitor for these
  nodes, so the output keeps them as TypeScript, and the module does not parse. An `export import`
  loses its `export` on the way.
- rsvelte refuses an import equals and an export assignment with `unsupported`: "`import name = …`
  is not supported yet" or "`export = …` is not supported yet", at the declaration.
  `port_refuses` in [`validation.rs`](src/lower/validation.rs) lists the two features, and
  `typescript_invalid_feature` there words them.
- rsvelte erases a namespace export, as TypeScript does: `is_type_declaration` in the TypeScript
  crate's `strip.rs` counts it as a type, so the component compiles without it.
- The refusal does not read the import's kind: rsvelte refuses `import type A = require("x");`
  and `export import A = B.C;` like the others. `import type A = B.C;` is a parse error in both,
  with a different message and offset ([#5247](https://github.com/baseballyama/rsvelte/issues/5247)).
- Inside a namespace both refuse the namespace with `typescript_invalid_feature`, so this entry is
  about the top level only.
- An error svelte raises first still comes first. Its scopes do not read an import alias, so
  `export { A }` of one in `<script module>` is `export_undefined` in both
  (`binds_import_alias` in [`validation.rs`](src/lower/validation.rs)).
- Tests: `tests/compile/official_parity/import_equals.rs`, and `namespaces.rs` for the namespace.
- The upstream bug is item 178 of [#4939](https://github.com/baseballyama/rsvelte/issues/4939),
  and the decision is [#5218](https://github.com/baseballyama/rsvelte/issues/5218).

## A `.svelte.ts` module that oxc cannot read on

TypeScript reads on past some syntax errors in a `.svelte.ts` module: a reserved word as a name
(`declare let enum: number;`, `interface enum {}`) and a type operator with no operand
(`let v: keyof;`, `function f(this: infer) {}`).

- Svelte 5.59.1 compiles TypeScript 6.0.3's emit of the module. Of the 38 shapes in the report,
  24 compile, as `let v: keyof;` does, since the emit drops the error. The other 14 fail, since
  the emit keeps text that acorn rejects: `declare const v = enum;` fails with "Unexpected token",
  and `interface enum {}` fails with a reserved keyword error at `interface`.
- rsvelte reads the module with oxc, which stops at the error. `compileModule` fails with
  `js_parse_error` at oxc's position and message. Where oxc reads on, rsvelte reports the error
  only in code the emit keeps: `erased_program` in the TypeScript tree crate's
  [`program.rs`](../../typescript/tree/src/builder/program.rs) drops the others, with the spans
  that [`erase.rs`](src/module/erase.rs) removes.
- A bundler reads the module as oxc does. `esbuild` 0.28.2 rejects 36 of the 38 shapes and
  accepts `declare function f({ enum }: any): void;` and `declare namespace A.enum {}`. The oxc
  transform of `rolldown` 1.2.19 rejects all 38.
- A number that oxc's lexer refuses stops it the same way. TypeScript writes `0_8` as `8`, which
  Svelte compiles, and rsvelte fails with "Numeric separator is not allowed in legacy octal
  numeric literals". TypeScript writes `export const a = 08n;` as `export const a = 8, n;`, a
  `const` with no value, which Svelte rejects with "Unexpected token" at the `;`, and rsvelte
  fails with "Invalid number" at the number. `07e1` gives the same pair.
- rsvelte reads the module as module code, as acorn reads the emit, so an HTML comment such as
  `<!-- x` fails with "HTML comments are not allowed in modules". TypeScript reads it as
  `--x`, which Svelte 5.62.0 compiles.
- Test: `a_typescript_module_that_oxc_cannot_read_fails_where_typescript_reads_on` in
  `src/module/tests/erased_errors.rs`.
- The report is [#5347](https://github.com/baseballyama/rsvelte/issues/5347).

## TypeScript emit in a `.svelte.ts` module

Svelte 5.62.0 compiles TypeScript 6.0.3's emit of a `.svelte.ts` module. rsvelte lowers enums
and namespaces as `ts.compile` does (`lower` in the TypeScript crate's
[`lower.rs`](../../typescript/compile/src/lower.rs)), then erases the rest with oxc's transform
(`typescript_emit` in [`module.rs`](src/lower/module.rs)). The differences come from that
lowering, listed in the TypeScript crate's [DIVERGENCES.md](../../typescript/compile/DIVERGENCES.md),
and from oxc's transform:

- TypeScript keeps a module's `export {};`, and rsvelte drops it.
- In a development build, svelte writes the emit's assignment of a value that is not a literal to
  a member as `$.assign(A, 'B', '=', {}, location)`. Examples are `A.B = {}` in
  `B = A.B || (A.B = {})` for a dotted namespace, and `E["A"] = f()` for an enum member. rsvelte
  lowers enums and namespaces after svelte's own lowering and keeps the plain assignment, which
  assigns the same value.
- For the same reason svelte sees a class in a namespace inside the function the emit wraps it in,
  and warns `perf_avoid_nested_class`. rsvelte does not warn, since the source nests no class in a
  function.
- TypeScript writes `export { type T } from "./b";` as `export {} from "./b";`, which still
  loads `./b`. oxc drops the request and writes `export {};`, so `./b` no longer runs.
- Svelte places an error in the emit, and the emit's source map starts a member after the modifiers
  it erased. rsvelte places a `duplicate_class_field` at the member's start in the source.
- rsvelte keeps oxc's emit. Writing TypeScript's text would patch oxc's transform at each of these
  places.

## The syntax tree of `parse`

`parse` gives a component's syntax tree as Svelte's does ([`estree.rs`](src/parse/estree.rs)), with
the exceptions below. Some TypeScript nodes keep the shape oxc and typescript-eslint give them, where
Svelte has that of `@sveltejs/acorn-typescript`. Svelte documents no shape for these nodes, and its
compiler erases them.

- An enum has a `body` and `const`, where Svelte has `members`. A mapped type has `key`,
  `constraint` and `readonly`, where Svelte has a `typeParameter`. A template literal type is a
  `TSTemplateLiteralType`, where Svelte has a `TSLiteralType`.
- rsvelte leaves out Svelte's `extra.trailingComma` of a type parameter list, `optional` of a tuple
  element, and `isExport` and `importKind` of an import equals.
- A constructor's parameter property has `static`, and a decorator's call has `optional`.
- The report is [#5929](https://github.com/baseballyama/rsvelte/issues/5929).
- Svelte gives an invalid tag in the object of `<svelte:options customElement={…}>` no position, since
  it passes its error function a pair where a node is due. rsvelte points at the property.
- Svelte reads the key of `{#each a, i (/* c */ k)}` twice, first as a part of the sequence
  `a, i(k)`, and so gives a comment in it twice. rsvelte gives it once.
- In loose mode Svelte reads an expression or a declaration tag that acorn rejects as an empty
  identifier. rsvelte does so where oxc's parser rejects it too. Where only oxc's checker does, as in
  `{delete x}` or `{(a, a) => 1}`, it keeps the nodes oxc read, which tell an editor more. Both
  throw such an error in a script, a pattern or a snippet's parameters.
- Svelte reads `x as T = 1` as an assignment. The parser of oxc refuses its target without
  parentheses, as TypeScript does, so rsvelte reports an error, also in `{#each x as T = 1}`.

## JavaScript layout

Svelte prints its output with esrap, and rsvelte prints with `oxc_codegen`
([`print.rs`](../../typescript/compile/src/print.rs)). Each lays out the same tree in its own way.
The corpus compares JavaScript as a syntax tree
([the verdicts](../../../language_independent/corpus/README.md#verdicts)), as the oracle asks with
`compare: 'js-ast'` in `tools/oracle/tasks/compile-artifacts.ts`.

- esrap 2.4.2 compares an operand's precedence with a member's. Below it, the object of a member,
  the function a call reads and the tag of a template get parentheses. See
  [its precedence table](https://github.com/sveltejs/esrap/blob/f968d9e35b5bf3d3b78c191064476fa69e87fa05/src/languages/ts/index.js#L23-L30)
  and [its member](https://github.com/sveltejs/esrap/blob/f968d9e35b5bf3d3b78c191064476fa69e87fa05/src/languages/ts/index.js#L1616-L1620).
- Svelte 5.59.1 wraps a literal there: `"a".length` prints as `("a").length`. It wraps a
  number, a regular expression, `true` and `null` the same way. In a module it also wraps an
  object, a function or a class there, as in `({}).x` and `(function () {})()`. A template
  literal, an array, a name, a member and a call stay bare.
- rsvelte prints a literal bare, as in `"a".length` and `1 .x`. Both write the parentheses
  JavaScript needs, such as those around an arrow function or a sequence.
- The report is [#5387](https://github.com/baseballyama/rsvelte/issues/5387).
- A plain `.ts` file is not part of this entry. There, TypeScript 6.0.3's emit is the output, and
  `ts.compile` prints it with the parentheses TypeScript keeps
  ([`parentheses.rs`](../../typescript/compile/src/parentheses.rs)). TypeScript keeps those of the
  source, except around a type assertion. Its factory adds others at the start of a statement, an
  arrow's body or a default export. The `ts.compile` corpus task compares that emit with parentheses kept
  as nodes. Two shapes still differ, as [#5389](https://github.com/baseballyama/rsvelte/issues/5389)
  tracks:
  - The parser keeps no parentheses in an assignment target, so `(a) = 1` and `[(a)] = b` print
    without the pair TypeScript keeps. The corpus reads both sides with that parser, so it cannot
    see this one.
  - The tree does not say whether `new A` had an argument list, so `(new A as any).b` prints as
    `new A().b` where TypeScript writes `(new A).b`.
  - Test: `tests/parentheses.rs` in `crates/languages/typescript/compile`.

## CSS that an element outside the component can match

A selector can start outside the component, as `:global(.box) > .x` does, and the compiler sees only
the elements inside. Both keep such a rule. Svelte 5.63.0 still drops some of them, and rsvelte
keeps a rule when an element outside can match (`all_outside` in the CSS crate's
[`matcher.rs`](../../css/semantic/src/matcher.rs)).

- Under `:root` or `:global(.a) :global(.b)`, svelte marks the `&` of `:is(&) .x` as unused and
  writes `:is() .x`, which matches nothing. rsvelte keeps the `&`.
- An element after a component, both inside an element, can have a sibling from that component.
  Svelte tests that sibling only against one `:global(...)`, so it drops `& + .x` there.
- Svelte looks for the start of a `:has(...)` argument in the component, so it drops
  `&:has(:global(.k) .x)` when `.k` is outside.
- Test: `a_rule_that_an_element_outside_the_component_completes_is_used` in the semantic crate's
  `analyze/tests.rs`.

## Elements that a selector matches only in part

Svelte puts its class on an element as soon as a part of a selector matches it, and leaves it there
when the rest does not match. rsvelte gives the class only to elements that the whole selector
matches, so an element can have no class where svelte gives one. No rule selects such an element.

- In `.z { > :global(div) > .c {} }` with no `.z`, svelte removes the rule and still scopes the
  `div`.
- Both keep a rule for an argument that neither can check, as in `.c:is(.f .c:has(+ .d))`. rsvelte
  then scopes what the argument holds, as svelte does.
- The upstream bug is item 78 of [#4939](https://github.com/baseballyama/rsvelte/issues/4939).
- Test: `an_element_that_misses_the_selector_is_not_scoped` in the semantic crate's
  `analyze/tests.rs`.

## Custom elements

Svelte's own output fails when it runs in these components, and rsvelte's does not:

- `$state` in the head of a `for` loop or in a `case`. Svelte reads the signal and not its value.
- `$host()` in the markup of a component without `$props()`. Svelte reads `$$props`, which the
  component's function does not declare.
- A store named `state` beside `$state` in the module script. Svelte's output does not parse.

## Source maps

Svelte maps the output with esrap's locations, and rsvelte follows them. Each node maps its start
at the first text it prints, and a name upstream builds without a location maps nowhere. The
`svelte.compile.sourcemap` ledger compares the position of each name
([its README](../../../language_independent/corpus/README.md)). Three kinds of unit still differ.

- Lines. Svelte 5.57.3 gives a template expression or a script acorn's locations, which also end a
  line at `\r`, U+2028 and U+2029, and gives the rest locations that only `\n` ends. So a file
  with one of the others before a name maps that name a line apart from the rest of the same map.
  rsvelte counts only `\n` for every name, as Svelte does for an element or a block.
- A sequence. esrap wraps every sequence in parentheses, so a statement whose expression is one,
  such as a destructuring assignment Svelte rewrites, maps its start at the `(`. rsvelte prints
  the sequence bare (see [JavaScript layout](#javascript-layout)), so that start falls on the first
  name, often `$`.
- A parenthesis Svelte drops. A node that starts at a `(` esrap does not print, such as
  `(i / n) * w` or `(value as T).name`, maps that `(` at the first name it prints, before the
  name's own segment at the same column. A consumer takes the first, so the name points at the
  `(`. rsvelte keeps one segment, the name's own.
