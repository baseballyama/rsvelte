# @rsvelte/cli

## 0.16.0

### Patch Changes

- a093c6c: Scope the elements that the inner `:has(...)`, `:is(...)` and `:not(...)` of an `:is(...)` or `:where(...)` argument select, when the rule stays although the argument matches no element of the component. In `.c:is(.f .c:has(+ .d))` with no `.f` around `.c`, the `.d` element lost its class.
- 74f3706: Show a call in a component's markup under the name of the component's file in the call hierarchy. Before, it had the internal name `$$render`.
- 23af27e: Complete the name of a component as you type its tag. Before, the list that opened at `<` had only HTML elements. The list no longer offers an imported component again, nor an attribute value such as `button` in `type=""` twice.
- d250ce3: "Find All References" on a component's tag or import now lists every file that uses the component. Before, it listed only the places in the open file, with the end tags too.
- 8502401: Support svelte's `experimental.customRenderer` option and the `customRenderer` attribute of `<svelte:options>`. The compiler takes `true`, a module or a function that returns one for each file, as svelte does. `rsvelte lint` and `rsvelte typecheck` read the option from the project's Svelte configuration.
- 7f902d2: Read the expression of a `{#key}` block outside the block in `rsvelte typecheck`, so a name declared in the block no longer gives false errors.
- 0a6e6ac: Make `rsvelte lint` faster in projects with a `svelte.config.*` or `vite.config.*`: it now evaluates each file once per run, not once per component.
- 4bb6b3e: Make `rsvelte lint` faster: files with the same rules, `settings`, `env` and `globals` now share one configuration. Before, each file built its own, with every global of its `env`.
- c1ae465: `rsvelte lsp` stops a type check that still runs when the editor closes it, so it no longer leaves a temporary directory behind.
- ba34b87: Show a syntax error of a Svelte component once in the editor. The lint and the type check each found it, so it showed up to three times.
- 60ab1fd: Mark the arguments of `:is(...)`, `:where(...)`, `:has(...)` and `:not(...)` as svelte does. An argument that rsvelte never compares with an element now gets the comment and the `css_unused_selector` warning that svelte gives it. An argument that matched keeps its scope inside a selector that did not. Nested selectors over deeply nested elements no longer take a time that multiplies with every level.
- 8502401: Compile a self-closing `<script />` or `<style />` inside markup for the server to the calls svelte writes.
- c4897d2: Fold the code of a Svelte component in the editor, such as its imports and functions. Each branch of a block, such as `{#if}` or `{#each}`, folds too. Before, only elements, scripts and styles folded.
- b6c28dd: Highlight both tags of an element, and the keywords of a block such as `{#if}`, `{:else}` and `{/if}`, with the cursor on one of them. "Rename Symbol" on an element's name now changes both of its tags.
- 3e34c7d: `rsvelte typecheck` opens a project with components one time fewer: what it needs to know of the project before the check now comes from the step that lists its files.
- 5177bc8: The commands of the Visual Studio Code extension that show the compiled code or CSS, the places that import a file and the places that use a component work again. The language server refused the parameters that Visual Studio Code sends.

## 0.15.0

### Minor Changes

- 1e134d6: `lint` and `format` read the `lint` and `fmt` fields of `vite.config.*` where Vite+ runs them with `VP_VERSION`, as oxlint and oxfmt do.

### Patch Changes

- a8d2f18: In the AST that `parse` returns, the `loc` of JavaScript now counts lines as svelte's parser does around a `\r`, U+2028 or U+2029 line break. A template expression counts only the breaks after its parse starts, and a script counts only each `\n` before it.
- bb41089: `parse` and `compile` now end a template expression before an arrow that comes after a line break, as svelte does. So `{(a)` followed by a new line and `=> a}` now fails with `expected_token` where svelte expects the `}`, also in the loose parser, which accepted it before. The same goes for a declaration tag such as `{const f = (a)` and for a typed head: the expression ends before the `: U` in `(a: T): U` and before the `(` in `<T,>(a)`. In a script, the same arrow fails as svelte's "Unexpected token". When the loose parser reads an expression or a declaration it cannot parse as one without a name, it now keeps the comments svelte read before it failed.
- 7088740: `lint` and `typecheck` report `await_block_deprecated` for an `{#await}` block when the Svelte config turns on `experimental.async`, as Svelte does.
- 2cb468c: `rsvelte compile` and `parse` read the pattern of an `{#each}`, `{:then}`, `{:catch}` or `{@const}` to where its syntax ends, as Svelte does.
  A regular expression such as `/[}]/`, a comment or a type that holds a bracket or a quote no longer ends the pattern.
  A comment after a pattern or a snippet's parameters is an error, as in Svelte.
  A `super` in a snippet parameter's default is an error instead of a crash.
- b68fbfa: A TypeScript function without a body, such as `declare function f(): void`, no longer clashes with another declaration of its name, as in svelte's parser.
- 85eac9a: `parse` now keeps a comment after a type parameter's name, as in `<T /* c */ extends U>`, and gives a comment beside a type in parentheses to the parentheses, as svelte does.
- 3de257d: `rsvelte compile` checks the attributes of a start tag in their order, as Svelte does, so it reports the same error first.
  Code that ends with the file is `unexpected_eof`, and a `for await` needs `experimental.async`.
- 1599eb8: `compile` now matches svelte in four more cases. An `each` index that repeats a name of its context is a `declaration_duplicate`. A component whose name starts with `$` takes a `_` before it. The `<svelte:self>` hint names a source without a filename `Self`. The parser reads `<svelte:options customRenderer>`. The compiler refuses it, as svelte does without its experimental option, which rsvelte does not support.
- 25a56f4: In the AST that `parse` returns, a CSS comment in a declaration's value or an at-rule's prelude now has its `position` in that value, as svelte's parser writes it. Text like a comment inside a string or a `url()` now stays in the value, and is not listed as a comment.
- 84d10aa: In the AST that `parse` returns, a CSS name keeps an escape that is not hexadecimal, such as `.b\+`, as svelte's parser does. A hexadecimal escape is still decoded.
- 4f714ec: A `cssHash` function now gets the component's name as svelte passes it, such as `Button-group` for `Button-group.svelte`, before it becomes an identifier.
- 6916420: `format` no longer panics on a `<style>` with a class name such as `.-1a`. It keeps that style sheet as written.
- 4a6aa3f: `compile` in `@rsvelte/rsvelte/compiler` takes `customElement` and `cssHash`, with what `svelte/compiler` takes for each. A custom element may now use `<slot>` beside `{@render}`. `custom_element_props_identifier` covers the type annotation, and `customElement={null}` no longer makes a component a custom element in warnings.
- 7fe021b: `rsvelte compile` renders a name destructured from `$state()` or `$state.raw()` without an argument, as Svelte does, instead of folding it to empty text.
  It also no longer warns `state_referenced_locally` for such a name where Svelte does not.
  `rsvelte lint`'s `no-unnecessary-condition` no longer types a destructured name as the whole value it comes from.
- 4bac4b1: `rsvelte compile`'s parse ends an `{#each}` expression's `loc` where Svelte does in TypeScript. With a loose operator before `as`, as in `a ?? []`, Svelte's `loc` runs to the end of the context.
- 3de257d: `rsvelte compile` gives the `{:else}` of an `{#each}` that holds only a component, a `{@render}` or a `{@const}` the anchor Svelte gives it.
  It no longer makes a snippet parameter's default in parentheses, such as `{#snippet a(b = (1))}`, a lazy fallback.
  It compiles `{$inspect(...)}` in a template expression, as Svelte does.
  `parse` keeps the parentheses around a type in the template.
- b68fbfa: `format` keeps a script inside an element, such as one in `<svelte:head>` or `{#if}`, as written where prettier-plugin-svelte keeps it. Before, it refused the file, or formatted code that Prettier's parser rejects. It also formats a script with a trailing comma after a rest element, and `lint` runs its rules on one.
- 2a62677: `parse` now reads long lists of type parameters and type arguments in time linear in their length. A declaration tag with an arrow after a line break, such as `{const f = <A, B>(a: A)` before `=> a`, took quadratic time. So did an `{#each}` block whose expression does not parse.

  A comment after the source of `import(a /* c */, {})` no longer breaks the syntax tree in TypeScript. The loose parser now reads `{const f = f(c), g = (a)` before a line break and `=>}` as svelte does.

- 1922a48: Fix `:is(...)` and `:where(...)` selectors nested in each other, which took twice as long to compile with every level.
- 2cb468c: `rsvelte compile` reports `declaration_duplicate` for a `{#snippet}` that has the name of a `{let}` or `{@const}` beside it, as Svelte does.
  It does so for a function declared twice in a function's body too.
  A `{let}` at the top may now have the name of an import, of a type or of the module script.
  The content of an element with `let:` may declare the name again.
- 7e8b1d9: `lint` and `format` are now those of oxlint 1.100 and oxfmt 0.85. `format` keeps a comment next to its code in more places, such as `a || /* note */ b`. Like oxfmt, `format` no longer reads `"svelte": false` as "leave Svelte files alone": list them in `ignorePatterns` instead. `compile` keeps more of the comments of a TypeScript file.
- 3de257d: `parse` gives the values of `<svelte:options>` that Svelte reads, and raises errors such as a name declared twice in a script, in loose mode too.
- 494dcc3: The loose `parse` gives up on a TypeScript expression that oxc cannot finish, such as `(a /* c */` followed by a new line and `as T)`. It now keeps the comments read before it stopped, as svelte does.
- e581a49: In the AST that `parse` returns, the argument of a pseudo-class such as `:nth-child(2n)` or `:lang(en)` is now the selector list svelte's parser reads, not an empty list. An `An+B` followed by `of` now takes the whitespace after the `of`, as svelte's does.
- 6dc7ada: In the AST that `parse` returns, more comments attach to the same nodes as in svelte's AST:

  - Around a parenthesized expression in a tag, block or attribute, such as `{/* c */ (a)}`, which lost its comment
  - Around the expression of a TypeScript `{#each a || b as item}`, and before the one of `{#each a, i}`
  - Inside a template literal's `${…}`, a `switch` case, a label, and the type arguments and parameters of a call or function

  A comment after the declaration in a tag, such as `{const a = b /* c */}`, is now an error, as in svelte.

- 4b4417d: `rsvelte` resolves imports with oxc_resolver 11.25.1, which reads a tsconfig's `include`, `exclude`, `extends` and project references as TypeScript does.
- eb5131a: In the AST that `parse` returns, a script now takes only its own comments, as svelte's parser does. A comment in `<script module>` or in the markup no longer attaches to the instance script. An HTML comment before one script no longer leads the program of a later script.
- 8c9d282: Compile a `style:` directive on `<svelte:window>`, `<svelte:body>` or `<svelte:document>` as Svelte does: the client still runs each expression in its value.
- a3a2cd6: In the AST that `parse` returns, comments in a `{@debug}` tag and between a snippet's parameters now attach to the same nodes as in svelte's AST. `{@debug /* c */ a, b}` gives `a` no leading comment, and in `{#snippet s(a, // c` the comment trails `a` instead of leading the next parameter.
- 5413cbe: The text of a `<textarea>` in the AST that `parse` returns now decodes its character references by the rules of an attribute value, as svelte's parser does. So `&notit` stays as written.
- 1d71861: `parse` gives a destructuring pattern of a block or a `{@const}` its type and its positions as Svelte does.
- e926ec7: `parse` and `compile` now end a template expression before every arrow svelte does not take, and report the same error. A head with type parameters is one, such as `<T>(a: T)` before a line break and `=> a`. So are `(this: T)` and `(a?)` there. The head may end a longer expression, such as `x, (a: T)` or `x + (a: T)`. It may come after `async` and a line break, and the arrow may have no body. The loose parser now fails there too, as svelte's does.

  A comma after the last type argument, as in `f<T,>(a)`, now parses. `{#each x as T, b +}` now fails where svelte does.

- d40c2d6: `format` formats a component with a typed `{let}` that has no value, such as `{let picked: string | undefined}`. Before, it refused the file.

## 0.14.2

### Patch Changes

- bb455ca: In the AST that `parse` returns, an `abstract` class member and an `accessor` property now take svelte's shape. Each is a `MethodDefinition` or `PropertyDefinition` with `abstract: true` or `accessor: true`, not a node of its own type.
- 32ebf76: In a `.svelte.ts` module, the compiler now compiles an abstract member with a body and a parameter property with a destructuring pattern, as Svelte does. In a component, it compiles a `declare` or `readonly` method with type parameters.
- 95f9d00: The compiler now rejects a value given to an `accessor` field in an ambient class, such as `declare class C { accessor x = 1; }`, as Svelte does.
- a5e8658: In a `.svelte.ts` module, the compiler no longer refuses an ambient class with a field value inside a namespace, such as `namespace N { declare class C { x = 1 } }`, as Svelte does.
- 14388b6: A name that an ambient declaration declares, such as `declare class Chart`, no longer renames the component function or a generated name. The official compiler erases these declarations before it picks names.
- 40a2363: Refuse an `import X = require()` below the top level of a `.svelte.ts` module, as svelte does, instead of dropping it.
- 5414962: `compile` now reads `filename` and `rootDir` as svelte does. The component takes its name from the `filename` as written, so `index.svelte` right in `rootDir` takes the name of its folder. A report raised before svelte checks the names in the source names the file before `rootDir` shortens it. The `runes` and `css` functions are no longer asked for an error that svelte raises before it asks them. They are not asked either for an option that `<svelte:options>` sets.
- 1dd49b2: `svelte.compile` and `svelte.compileModule` read a `declare function` as the body of an `if`, a loop or a label, as Svelte does.
- 1ab6962: Refuse a parameter property in a default-exported class in `ts.compile`, as for any other class, instead of dropping the property.
- 6065f53: `parse` and `compile` now accept a definite assignment assertion wherever svelte's parser does, such as `static y!: number` or `declare let a!: number`. An `accessor` property with one now parses. `compile` refuses it as `typescript_invalid_feature`, the error svelte gives for any `accessor` property.
- 70f2065: `$derived(read())` now calls the function that `read` holds at that time. Before, it kept the function `read` held at first, so an import that its module reassigns gave an old value.
- 0044d6a: Compile a const enum that merges with a namespace, and a `var` that shares a name with an enum or a namespace, as svelte does.
- e5c886d: A template read through a namespace that holds no values, such as `{A.x}` with `namespace A { export declare const x: number }`, now compiles to static text. The official compiler erases such a namespace and treats the name as a global.
- 88ade42: `compile` now reads a `filename` written with backslashes as svelte does. The scope class, the `<svelte:head>` hash and each diagnostic's `filename` come from the name with forward slashes, so a Windows path gives the same class as one with forward slashes. `rootDir` now strips a backslash path too.
- c8bb27b: The compiler now prints a destructuring assignment target named as its key in shorthand, as Svelte does: `for ({ y: y = 1 } of a)` prints `for ({ y = 1 } of a)`.
- fc1d748: `svelte.compile` refuses `get m<T>(a)` and `set m<T>()` as Svelte does, counting the parameters once type parameters are present, and compiles `readonly set m<T>(v)`.
- f24f3f4: In the AST that `parse` returns, a class method with type parameters now holds them on its `MethodDefinition`, as svelte's parser does. The function of a generic method in a class or an object now starts at its parameters.
- 54c48f1: Read `global {}` without `declare` as svelte does: a component erases one that holds only types, and a `.svelte.ts` module lowers one with values as a namespace named `global`.
- 39a6a73: `svelte.lint` reports a parsing error for a decorator on a method without a body, such as an overload or an abstract method, as typescript-eslint does, and runs no rule.
- fc1d748: `svelte.lint` reports typescript-eslint's parsing error for `declare` or `readonly` on a generic method, which Svelte's compiler accepts.
- 4e4ede0: `svelte.lint` reports a parsing error for a property access right after type arguments, such as `a<number>.c`, as typescript-eslint does, and runs no rule.
- b69adf4: `svelte.lint` reports TypeScript's error for type arguments followed by a property access at the `<`, also when a later error stops the parse.
- b769152: `svelte.lint` words a legacy octal such as `00010` or `-010` as TypeScript does.
- 158bdf6: `svelte.lint` reports TypeScript's parsing error for an optional chain in what `new` constructs, such as `new a?.b`, in TypeScript's words, naming the expression it constructs.
- 1d518d2: `svelte.lint` fails the parse on a decorator of a parameter where typescript-eslint does not allow one.
- b35fb2f: `rsvelte lint` reports the parsing error TypeScript reports for an escape that has too few hexadecimal digits. For an optional chain from `new`, it names the expression to call without the comment before its type arguments.
- 1d518d2: `svelte.lint` fails the parse on a private name in an optional chain, or a misplaced parameter decorator, in a plain script with TypeScript syntax.
- 9615379: `svelte.lint` reports TypeScript's scanner errors and a private name in an optional chain in source order, before the errors typescript-eslint finds when it checks the tree.
- b769152: `svelte.lint` reports a legacy octal that comes before another parsing error, as typescript-eslint does, instead of the later error.
- 030a33a: `svelte.lint` reports a parsing error for a string, template or `/*` comment that a script leaves open, as typescript-eslint does, and runs no rule.
- eae97f1: Refuse a `.svelte.ts` namespace whose emit svelte refuses: an `await` in its body, or a namespace declared before a class or function of the same name.
- aec4d9e: On Linux, `rsvelte` exits without waiting for the kernel to free its memory: a child that shares the memory frees it after the run has exited. Set `RSVELTE_NO_HANDOFF` to free it before exiting.
- 15c5d58: In a module, the compiler now writes a line comment after a multi-line call or block at the end of that line, as Svelte does. A comment that closes a body follows an empty line.
- 62f26f8: Stop reporting an error inside an ambient declaration in a namespace of a `.svelte.ts` module, since TypeScript's emit drops the declaration before svelte reads the module.
- 4e3b17c: Read an array pattern a namespace exports by index, and its rest with `slice`, as TypeScript's emit does, so a `Set` or a generator gives each name the same value.
- 95f04bd: `ts.compile` writes an import alias in a block inside a namespace as JavaScript, as TypeScript does, instead of keeping the TypeScript syntax.
- e79aa70: Compile a class that a namespace exports as its default as TypeScript's emit does: as a class assigned to the namespace, named `default_1` when it has no name.
- 0044d6a: Compile a `.svelte.ts` namespace that exports a variable twice, as TypeScript's emit assigns each to the namespace object and declares nothing twice.
- f8e67be: Read a name that a namespace's exported declaration binds earlier from its binding, so a default after it gets its value as in TypeScript's emit.
- f8e67be: `rsvelte compile` refuses a TypeScript namespace that exports a name and declares it again where TypeScript reads the other declaration, instead of reading the namespace's property.
- 80c11eb: `svelte.compile`, `svelte.compileModule` and `ts.compile` print a nested `if` without an `else` as written, adding braces only where an `else` would otherwise attach to it.
- 8f43b5b: Compile a namespace or an import alias below the top level of a `.svelte.ts` module as TypeScript's emit does, and read such a namespace in a component as svelte does.
- fa381ee: `ts.compile` refuses a parameter property marked only `override`, as it refuses one marked `public` or `readonly`, instead of dropping the property.
- ea8c96c: `rsvelte compile` calls a `$derived` and reads a `$store` in a `class:` or `style:` shorthand in its server output, as Svelte does, instead of passing the function or an unbound name.
- a6a300e: A component and a `.svelte.ts` module compile a TypeScript declaration that is the body of an `if`, a loop or a label, such as `if (a) type T = 1;`, as Svelte does.
- 2b72706: Compile a `static` that ends its line before a generic method's `declare` or `readonly` in a component as a modifier, as TypeScript reads it, rather than refusing it.
- 10c66a7: `ts.compile` stops at a legacy octal number or escape, such as `010`, `08` or `"\01"`, with the error TypeScript's scanner reports.

## 0.14.1

### Patch Changes

- cdb980f: `compile` reports `expected_token` at an `as` or `satisfies` in a JavaScript template expression that a lexer error follows, as svelte does, instead of the lexer error.

  `lint` reports typescript-eslint's parsing error for a stray decorator or modifier, a field named `constructor`, an optional chain's tagged template and a dynamic import with three arguments.

  `format` keeps such a script as written, as Prettier does.

- ab0a399: The compiler keeps CSS nested under `:global(...)` when an element outside the component completes the selector. Before, it dropped rules such as `& > .x`, `& + .x` and `&.x` as unused.
- bc2c8e3: `ts.compile` now keeps the `;` after a `declare function` written with a body, as TypeScript's emit does.
- fdb639d: A decorator on a method overload or an abstract method is now `typescript_invalid_feature` in a component, as in svelte. A `.svelte.ts` module compiles it, since TypeScript's emit drops the member.
- 4b3e024: A module script's `export { Q }` of a type, an ambient declaration or a type-only import now raises `export_undefined`, as Svelte does. A parameter property followed by a class member of the same name now raises `duplicate_class_field`.
- 689a955: `ts.compile` emits a class with a decorated constructor without the decorator, as TypeScript does. A `.svelte.ts` module compiles the modifiers TypeScript's emit drops from an object literal and from `declare get` in a class.
- d5a78dc: Import aliases now compile as svelte compiles them. In a `.svelte.ts` module, a type-only alias inside a namespace compiles, and a reference to an exported alias goes through the namespace. An `export import` exported again is a duplicate export. In `<script module>`, exporting an alias is `export_undefined`.
- 8153e38: The compiler now keeps the comments inside an enum or a namespace of a `.svelte.ts` module and drops those that TypeScript's emit leaves out, as Svelte does.
- c681f68: A component's TypeScript script rejects `type as = …` and `type satisfies = …` as svelte does, since its parser reads `as` and `satisfies` there as operators.
- 8d8e3eb: `ts.compile` and a `.svelte.ts` module read a `static` or `async` method named `constructor` as TypeScript does: in a class with TypeScript in it, they emit the method as the constructor.
- 0ed3264: `rsvelte typecheck` reads the types of a component of another package that the `imports` of `package.json` name, where it reported a false TS6263.
- 73f8ae6: With `allowJs`, `typecheck` gives a JavaScript component of a linked package its own types where a file of that package imports it through `#imports`, `paths` or the package's own name. Before, an import of the component gave `any` or a TS7016 error.

## 0.14.0

### Minor Changes

- 549541e: `rsvelte lsp` completes the custom properties of global style sheets in the style sheet of a component, as `var(--name)`. `svelte.plugin.css.globals` names the files, such as `src/app.css,src/theme/**/*.css`.
- afcf7ff: `rsvelte lsp` puts an import in a new `<script>` when a component has none. Before, the import went into the markup and broke it. `svelte.plugin.svelte.defaultScriptLanguage` set to `ts` makes that script TypeScript, for "Extract Component" too.
- 3940d01: `rsvelte lsp` completes the props of a component in its tag, and the values of a prop in quotes, as in `<Button kind="" />`.
- 0857ddb: `rsvelte lsp` completes Svelte's blocks and tags, such as `{#if}` and `{@html}`, and shows what each does on hover. It also completes event modifiers and `@component` comments. `svelte.plugin.svelte.completions.enable` and `svelte.plugin.svelte.hover.enable` turn this off.

### Patch Changes

- 2b31281: `rsvelte format` uses half the memory on Linux: 13 MB instead of 28 MB for 1,681 components on 16 threads. `rsvelte lint` uses less memory too, and is up to 7% slower on one thread.
- 273321f: `rsvelte lsp` completes in markup that does not parse yet, such as `{user.}`, `{}` or `<Butt`. Before, one unfinished tag or expression stopped the completions from TypeScript in the whole markup.
- a2e3064: `rsvelte lsp` offers names to import at the end of a word typed in the markup, such as `{format}` or `<Button />`. Before, it offered them only inside the word.
- 0f7d620: `rsvelte lsp` no longer hangs now and then when the editor stops it, for example right after it started.
- e1bf36f: The compiler reads class member and parameter modifiers as svelte's reader does. A component's script takes `accessor` before a method, `declare` on a private field and the modifiers of a method's parameter. A `.svelte.ts` module keeps the body of a `declare` or `abstract` method and a constructor parameter property with `static`. A non-exported `declare class` is no longer refused.
- ca4f550: The compiler now analyzes a `.svelte.ts` module that has an enum or a namespace once instead of twice.
- 2a30f28: Every `rsvelte` command starts a little faster. The built-in Emmet snippets and word lists no longer hold addresses that the system must fix up each time the program loads.
- aacea0b: The compiler now places or drops a `@__PURE__` mark by the same rule as every other comment, as Svelte's printer does.
- 1478357: `ts.compile` now stops only at errors TypeScript's parser reports, as `transpileModule` does, and keeps decorators and `accessor` fields.
- 01b6df7: `typecheck` reads a JavaScript component that TypeScript does not load as svelte-check does. It has the type your `declare module '*.svelte'` declares, or `any`. Checked JavaScript now reports TS7016 for such a component in a comment such as `/** @import C from "./C.svelte" */` too. JavaScript that `checkJs` does not check no longer reports it.
- 789f7da: `typecheck` reports TS2665 for a `declare module "…"` that augments an untyped component, as svelte-check does.
- 06a3d8c: `typecheck` loads the JavaScript components TypeScript loads. With `allowJs` a linked package's component keeps its type where the package's own files import it. Without `allowJs` and `noImplicitAny` a component outside `include` is `any`.
- 9da722a: `typecheck` reports no TS7016 for the import of an untyped component that `@ts-ignore`, `@ts-expect-error` or `@ts-nocheck` silences.
- b4b6e5e: `typecheck` accepts enums, namespaces, ambient modules and parameter properties in a TypeScript script that your Svelte config turns into JavaScript first. That is the case with `vitePreprocess({ script: true })`, with `svelte-preprocess`, or with no Svelte config at all.

## 0.13.0

### Minor Changes

- c504c6a: `rsvelte lsp` now expands Emmet abbreviations such as `ul>li*3` in a component's markup, and follows the editor's `emmet.*` settings. `svelte.plugin.html.completions.emmet` turns it off.
- 2397520: `rsvelte lsp` expands Emmet abbreviations such as `m10` in a component's style sheet. It also completes a half-typed style sheet, such as `p { col`, which got no completions before.
- 9989aed: `rsvelte lsp --typescript-files` reads SvelteKit's route and hooks files with the types `rsvelte typecheck` gives their exports. The event of an untyped `load` then has a type in hover and completion.
- 89a9122: `rsvelte lsp --typescript-files` offers TypeScript's features in TypeScript and JavaScript files too, where an imported component has the types of its props. Use it in an editor that runs no other TypeScript server.
- 1719f38: `rsvelte lsp` lists the functions, variables and types of a component's scripts in the outline, and finds them among the symbols of the workspace. `svelte.plugin.typescript.documentSymbols.enable` and `svelte.plugin.typescript.workspaceSymbols.enable` turn this off.
- 10a47a6: On macOS and Linux, the `rsvelte` command starts without Node after its first run in a project, about 50 ms sooner. The first run changes the command in `node_modules` to start the native program. The package still has no install script, which npm 12 and pnpm block by default. On Windows, with Yarn 2 or later, and where nothing can write to `node_modules`, Node starts the program as before.
- a9045e8: The Visual Studio Code extension shows components in TypeScript and JavaScript files: the types of their props, and definitions, references, renames and completions that reach Svelte files. A type error that VS Code's own TypeScript reports too shows once. This needs the new `@rsvelte/cli`, whose `rsvelte lsp` offers these answers to an editor that sets the initialization option `typescriptFiles` to `components`.

### Patch Changes

- 1cc9f54: `compile` accepts the class modifier orders svelte accepts, such as `abstract protected`. `compileModule` accepts TypeScript modifiers in any order, since erasing the types removes them.
- e431237: `compile` places parentheses where svelte does, by svelte's precedence rules and not by the source. It wraps a function, class or object expression that it calls or reads from, such as `new (function () {})()` and `({}).x`. It wraps a unary or update expression after `await`, as in `await (-x)`, and it wraps every comma sequence. It drops the parentheses the source puts around a function where svelte drops them, so `(function () {})()` keeps one pair and `f((() => 1))` prints `f(() => 1)`.
- 1ceb229: `compile` no longer reports `const_tag_invalid_reference` for a snippet inside an element or a block in a component's content. Such a snippet stays in the content and reads its `{const}` and `{@const}` declarations, as in svelte's output. The error is now raised for every snippet inside a snippet that sits directly in the component, such as one in another component or in a boundary. There, too, svelte's output throws.
- c07e5fa: `compile` erases a `declare accessor` member from a `.svelte.ts` module, as TypeScript's emit does, and no longer reports a parse error for it.
- 1296ce6: `compileModule` compiles a `.svelte.ts` module with `import type A = B.C`, which TypeScript's emit removes.
- 31da6d0: With `hmr: true`, `compile` for the server writes the `<!---->` after a component that stands alone in its block, as svelte does. Without it, the development server logged a `hydration_mismatch` warning.
- 07954fd: `rsvelte lsp` shows the types of `{#each}` items, event parameters and component props. It showed `any` for them, because the checker did not read the declarations `rsvelte typecheck` adds. Going to the definition of a component opens its file. Completion and hover name a component `Button`, not `Button__SvelteComponent_`.
- 51d2c29: Every `rsvelte` command starts faster. The built-in tables of HTML, CSS, accessibility and global names no longer hold addresses that the system must fix up each time the program loads.
- a614865: `compile` writes a `<select>` as svelte 5.63 does. The client template holds `multiple` when the element has a spread or a dynamic `multiple`, which `$.set_multiple` then applies. A `bind:value` on a `<select>` and a `bind:group` keep the selected values in state through `$.proxy_selection`. On the server, the hydration marker at the end of an `<optgroup>` or `<select>` with rich content is `<!---->`. A checkbox with `bind:group` also renders there when the bound value is `undefined`.
- 3d78461: `typecheck` reports TS7016 in a JavaScript component that TypeScript checks because of `checkJs` or `@ts-check`.
- c2c7460: `typecheck` reports TS7016 where a type names an untyped component with `import("…")`, as svelte-check does.
- 85b6c7a: `typecheck` finds a component of a package that a script imports when the project has no component of its own. It reported TS2307 for the import.
- 342c365: `typecheck` reads a component by the declaration beside it, such as `C.svelte.d.ts`, as svelte-check does. Wrong, missing and unknown props of a packaged JavaScript component such as `svelte-fa`'s are now reported.
- 95271fa: `typecheck` reads a package's JavaScript component as `any` where `noImplicitAny` is off, as TypeScript does.
- ec09e75: `typecheck` reads an import of an untyped JavaScript component as `any` where it kept a type: a component with `export let`, and a component of a package with `allowJs`. Uses of the import no longer give errors beside its TS7016.
- bd277bf: A `.svelte.ts` module now drops the comments that TypeScript's emit leaves out. These are the comments in and before erased types, and some comments next to the brackets of bodies, classes, literals and argument lists.

## 0.12.0

### Minor Changes

- 54a86d7: `rsvelte lsp` now follows the `svelte.plugin.*` settings of the official Svelte extension, which turn single features off, such as `svelte.plugin.css.hover.enable`. `svelte.plugin.svelte.compilerWarnings` hides a compiler warning or shows it as an error. A change of these settings, or of the editor's TypeScript settings, now takes effect in Visual Studio Code without a restart.
- 4ddd8f8: rsvelte now targets Svelte 5.63.0. The compiler reads the new `$state.deep` and `$derived.deep` runes, evaluates a destructuring pattern from left to right, and binds `focused` on `<svelte:window>`, `<svelte:document>` and `<svelte:body>`. It rejects `await` in the binding pattern of a block or a derived. `rsvelte lint` and the compiler warn about `<audio>` and `<video>` that start by themselves with sound.

### Patch Changes

- 0c668ba: `compile` and `ts.compile` keep the quotes of each directive, as svelte and TypeScript do. In a `.svelte.ts` module, a string that opens a namespace after the type erasure prints as a directive.
- 4b6a5d1: `compile` prints parentheses where svelte prints them. A literal before a property access or call gets a pair, such as `("a").length`. A directive prints bare wherever it lands. Erasing a type assertion around an optional chain joins the chain to the link after it. `ts.compile` keeps a string statement as written, keeps the pair a comment needs after `return`, and puts a space before a tagged template's template.
- 3d5fd82: An enum member inside a function that the code calls at once no longer reads a constant declared after it, as in TypeScript's emit.
- 5c12bce: `lint` and `typecheck` use less memory. On Linux, `lint` no longer asks for 2 MB pages: on 16 threads it held 57 MiB instead of 225 MiB for `shadcn-svelte`. `typecheck` now starts at most 2 type checker processes instead of 4, which took about 40% off its peak. To use more, set `processes` in the options of `typescript.check`.
- aaf9241: `svelte/no-navigation-without-resolve` no longer reports a safe link read from an array or object that the component also gives to a rune, as in `let team = $state(data.teams[0])`. The same holds for an object whose snippet it renders, as in `{@render item.icon?.()}`.
- a1afb5b: Every `rsvelte` command starts and exits faster. It now manages memory with the same library version as oxfmt, which does not hand memory back when the process ends.
- 3469fa3: A `.svelte.ts` module with a decorator or an `accessor` field now fails as Svelte does, since TypeScript's emit keeps them and Svelte's parser does not read them. rsvelte now also drops a decorator on a constructor, as TypeScript's emit does.
- 11b1aee: A `.svelte.js` or `.svelte.ts` module that exports a name nothing declares now fails with `js_parse_error` "Export 'A' is not defined", as Svelte's parser reports it, instead of `export_undefined`.
- 213afdd: `svelte.parse` rejects a script that acorn rejects after oxc's parser, such as `yield` as a name, as `compile` already did.
- 479c2db: `compile` and `svelte.parse` report a `js_parse_error` that suggests `lang="ts"` where a JavaScript component parses as TypeScript, as svelte 5.62 does.
- a487554: `compile` and `compileModule` accept a type keyword as the name of a TypeScript declaration, such as `class any {}`, as svelte does.
- 61054b5: `typecheck` no longer reports TS7016 for an import that reaches the declaration of a package's component, such as `copy.svelte.d.ts`, when the project also reads the component itself. This affected the icons of `@tabler/icons-svelte`.
- 61054b5: `typecheck` no longer runs the content mappers that the project's `tsconfig.json` names or inherits, such as the `@sveltejs/ts-content-mapper` that svelte-check needs with TypeScript 7.1. A project with that setting was slow to check, because the mapper read each component a second time.

## 0.11.0

### Minor Changes

- 497b2c8: `rsvelte lint`, `rsvelte lsp` and `lint()` now run the JS plugins of `jsPlugins` with `node`, as oxlint does. Before, they ignored the option without a word. A plugin that does not load fails the run. So does a plugin named `svelte`, the name of the built-in rules: give it an alias.

  The rules of oxlint now read a `<script lang="ts">` without an import or export as a module, as Svelte does.

### Patch Changes

- 9ee9e26: `compileModule` now reads a `.svelte.ts` module with no import or export as module code, as Svelte does, so it rejects `let await`, `let yield` and `delete x` there. It also rejects a name that the module exports twice in the JavaScript left after erasing its types.
- 052b075: The content mapper the packages ship is now `rsvelte-content-mapper`, in place of `rsvelte-svelte-content-mapper`. Native TypeScript reads the documents of every language rsvelte checks through this one program. A configuration that names the old program in the `contentMapper` option of `svelte.check` needs the new name.
- 5d510bf: `rsvelte typecheck` gives a generic component the constructor svelte-check gives it, which makes a `SvelteComponent`. TypeScript now infers the props of `render(GenericComponent, { ... })` from `@testing-library/svelte`, where it reported TS7006 before.
- 5e6c489: `rsvelte typecheck` checks the Vue components of a project that installs `vue`, as `vue-tsc` does, with nothing to configure. The `vue` option of `vue.check` now defaults to the project's package.
- de9a0e1: `ts.compile` now lowers enums and namespaces instead of refusing them, and a `.svelte.ts` module writes them as TypeScript does: `var E;` then `(function (E) { … })(E || (E = {}));`, with a namespace's exports assigned to its parameter.
- 5e7397c: The Vue type check reads each component through the content mapper, as `vue-tsc` reads it through its language plugin. A project check now selects the `.vue` files its `tsconfig.json` includes. The check reads a JavaScript component as JavaScript: an import of one reports TS7016 without `allowJs`, and reads its typed default export with it.

## 0.10.0

### Minor Changes

- bafdd72: `compile` in `@rsvelte/rsvelte/compiler` now takes `css: 'injected'`, which puts the stylesheet in the module as `svelte/compiler` does, and the `svelte.compile` plugin of `rsvelte` takes `css` too.
- c5f12e1: `compile` in `@rsvelte/rsvelte/compiler` now returns the source map of the stylesheet as `css.map`, the one `svelte/compiler` returns, with a preprocessor's map merged under it. `rsvelte lsp` gives it in its answer to `$/getCompiledCode`.
- 913d9a4: The Visual Studio Code extension moves selected markup to a new component, as the Extract Component command of the official Svelte extension does. `rsvelte lsp` writes the new component and its import.
- 7c41d9c: `rsvelte lsp` now shows the call hierarchy of a function in a component: the functions it calls, and the functions of the component that call it.
- a29d4d1: `rsvelte lsp` now shows TypeScript's code lenses in components, which count the references and implementations of a name, and the Visual Studio Code extension shows those places when you click one.
- fe21aff: `rsvelte lsp` now answers `$/getCompiledCode` with the JavaScript and the style sheet an open component compiles to, and the Visual Studio Code extension's "rsvelte: Show the compiled code" opens that JavaScript beside the component.
- e7dd6b4: `rsvelte lsp` now answers `$/getComponentReferences` with the imports of a component in the workspace and the places that use them, from the type checker. The Visual Studio Code extension's "rsvelte: Find the places that use this component" lists them.
- 991330f: `rsvelte lsp` now answers `$/getFileReferences` with the imports, exports and `import()` calls in the workspace that name a file, and the Visual Studio Code extension's "rsvelte: Find the places that import this file" lists them.
- 0a1db60: `rsvelte lsp` now shows TypeScript's inlay hints in components and follows the editor's TypeScript settings, such as `typescript.inlayHints.parameterNames.enabled` and the quote style of an added import.
- 5bb934e: `rsvelte lsp` now colors the names in components by what TypeScript knows of them, in the script and the markup.
- ebb22d2: `rsvelte lsp` now serves the snippets of the official Svelte extension. Code actions surround the selected markup with a block, and `kitLoad` and the other SvelteKit snippets complete in JavaScript and TypeScript files.
- 90313e7: `rsvelte lsp` now offers a quick fix that silences a Svelte compiler warning. It writes a `svelte-ignore` comment before the element, block or statement that holds the warning, as the official server does.
- 0cfb446: The Visual Studio Code extension creates SvelteKit route files from the explorer, as the official Svelte extension does. `rsvelte lsp` writes their text for the project, in JavaScript or TypeScript, for the installed SvelteKit.
- ab96b31: `rsvelte typecheck --fail-on-warnings` exits with 1 when it finds a warning, as `svelte-check --fail-on-warnings` does.

### Patch Changes

- d71bc91: `compile` and `rsvelte lint` decide faster that an element is static when no interactivity schema names it, such as a `div`.
- ea743a8: The compiler now rejects a class expression named `eval` or `arguments`, such as `const C = class eval {};`, with `js_parse_error`, as svelte 5.62.0 does.
- 6b39418: The `svelte.compile` plugin of `rsvelte` takes a function for `css`, which gets `{ filename }` and returns `'injected'` or `'external'` for each component.
- 7dcd46e: `rsvelte` reads a `.svelte.js` or `.svelte.ts` module once for all the `compileModule` targets and builds it runs, not once for each of them.
- db4ae62: `@rsvelte/rsvelte/compiler` now loads its addon or WebAssembly module in a server build that bundles the package, as Vite's `ssr.noExternal` does, from the installed package.
- 1ede1ae: The compiler reads U+2028, U+00A0, the byte order mark and the other spaces of JavaScript's `\s` as whitespace in a `<style>`, as Svelte does. It used to reject such a sheet or read the space as part of a name. A declaration value that holds a character from U+0080 to U+009F no longer crashes the compiler.
- ffaee85: `compile` in `@rsvelte/rsvelte/compiler` now leaves out an `{:else}` of `{#each}` that renders nothing, such as one of only whitespace, as `svelte/compiler` does. The client then creates no empty fallback effect.
- add89b7: `parse` in `@rsvelte/rsvelte/compiler` is faster again. The compiler writes each script's tree in one pass instead of two, and keeps the shapes of objects from one component to the next.
- e1a9d79: `parse` in `@rsvelte/rsvelte/compiler` is faster: it revives the values JSON cannot hold only in a tree that has them, and writes the tree's JSON with less work.
- 91ec358: The compiler reads a snippet's parameters and type parameters with the JavaScript parser, as Svelte 5.62 does. A parenthesis or an angle bracket inside a string, a template, a regular expression or a comment no longer ends the list, so `{#snippet row(a = ')')}` compiles. A list that runs to the end of the input reports `unexpected_eof`.
- 20490e3: The compiler reads a `<!--` or `-->` in a `<style>` as a CSS token, as Svelte 5.62 does. A `</style>` after a `<!--` now ends the style sheet, and a rule between the two applies.
- f44cb3d: `compile` keeps each text of a component as one token, and `rsvelte lint` splits it into words only when a rule reads them.
- 0776751: The compiler reports a template literal that never closes where Svelte does. The error now points one character after the `` ` `` or `}` where the unfinished part starts.
- efc764a: A `:has(...)` that holds only `:global(...)` selectors, such as `.a:has(:global(.b))`, now counts as used when its element has no element inside it, as in Svelte. It no longer gets the `css_unused_selector` warning.
- 0d85ed6: `rsvelte format` formats Svelte files faster. The layout of a start tag's attributes is now written in a form the printer can measure and print in one step, instead of element by element. The output does not change.
- a6b2e90: `rsvelte format` formats Svelte files a little faster. The parse now records which elements are Svelte's regular elements, so the formatter no longer works that out from each name again. It also no longer copies the whole output to put a byte order mark in front. The output does not change.
- 123fbca: `rsvelte format` formats Svelte files a little faster. It places the layout oxc builds for each script, style sheet and expression in the document as one piece, instead of copying it element by element. The output does not change.
- c6837b6: `rsvelte format` formats Svelte files a little faster. It checks each script and template expression for the errors Prettier's parsers throw without first building a table of every node, which only a part with such an error needs. Reading a Svelte file also copies the tokens of its scripts and expressions with less work. The output does not change.
- 5b5c938: `rsvelte format` formats Svelte files a little faster. It checks each script and template expression for the errors Prettier's parsers throw. That check no longer records each place a script reads or writes a name, since none of those errors needs it. The output does not change.
- b783efd: `rsvelte format` now keeps a block that is a component's only markup on one line where it fits, such as `{#if open} <p>open</p> {/if}`, as prettier-plugin-svelte does.
- cb14602: `rsvelte format` formats Svelte files a little faster. Its parse no longer records tokens for a component without JavaScript comments in its markup, since the formatter reads tokens only around those comments. The output does not change.
- b8a4c19: `rsvelte format` now refuses a `<svelte:element>` without a `this` value, with svelte's `svelte_element_missing_this` error, as prettier-plugin-svelte does. The parser raises the error, so compile, check and lint report it where svelte's parser does, and the language server still folds the document and lists its symbols.
- e5cf058: `rsvelte format` formats Svelte files a little faster. The parse no longer copies each token of a script into the component's token list, since the formatter reads a script's tokens from its program. The output does not change.
- b442138: `rsvelte format` formats Svelte files a little faster. It reads a script without `lang="ts"` as TypeScript once, as Prettier's `babel-ts` parser does, instead of reading it as JavaScript and then again as TypeScript. The output does not change.
- a9388d7: `rsvelte format` formats Svelte files a little faster. It no longer checks each script the way Svelte's parser reads it, since Prettier's Svelte plugin takes the scripts out before Svelte parses a component. The output and the files it refuses do not change.
- f22dc42: `rsvelte format` is faster on small components: it no longer analyzes the template's expressions when the template has none.
- a605e93: `rsvelte format` ends a `<style>` where Prettier's Svelte plugin does: at the first `</style>`, even inside a CSS string or comment. It no longer parses the sheet twice. A component with a `</style>` inside its sheet now reports Prettier's error, where the formatter refused it before.
- c4de512: `rsvelte format` formats Svelte files a little faster. It writes a component's layout straight into the elements oxc's printer reads, instead of building a document first and converting it. The output does not change.
- ff77c6c: `rsvelte format` formats Vue files a little faster. It writes a component's layout straight into the elements oxc's printer reads, as it does for Svelte. The output does not change.
- 5f4bf12: `rsvelte format` is faster. It no longer analyzes the scopes and bindings of a whole component. It checks each script and each template expression alone for the errors Prettier's parsers throw, as prettier-plugin-svelte and Svelte's parser read them.
- 74d93cf: The first import that a TypeScript fix of `rsvelte lsp` adds to a component's script is now indented as the script's other lines, as the official Svelte language server indents it.
- 8ec59e7: `rsvelte lint` reads the Svelte options that `vite.config.*` passes to `sveltekit(...)` or `svelte(...)`, and a `svelte.config.cjs` or `.mjs`, as `rsvelte typecheck` does.
- a9e02b9: `rsvelte format` is about 5% faster on 16 threads. It now uses the same memory library version as oxfmt.
- 64bba4c: Parsing a Svelte component is a little faster: the check for an attribute given twice keeps a tag's first eight names in place instead of hashing them.
- 9650760: `rsvelte format` and `rsvelte lint` are faster. The release builds the programs and the addon for Node with profile-guided optimization, trained on format, lint and typecheck.
- 8f07ddd: The compiler follows three more changes of Svelte 5.62. `parse` gives a script every HTML comment before it, with its position. A TypeScript class may declare a method's overloads beside a field of the same name. `{@render}` may call a snippet through `apply`, `bind` or `call`.
- e5b6ef6: `rsvelte format` reads a component with fewer instructions: the parser no longer calls a function for each token it does not record.
- c0bc84d: `rsvelte typecheck` types the instance `bind:this` assigns from a component as svelte-check does, a `SvelteComponent` with the component's exports, so a variable typed `SvelteComponent` accepts it.
- 3988de4: `rsvelte typecheck` reports the parse errors svelte-check reports in a `<style>` read as CSS, such as `{ expected`, also in a sheet the Svelte parser rejects.
- 7314cab: `rsvelte typecheck` reports the parse errors and linting warnings svelte-check reports in a `<style lang="scss">` or `<style lang="less">`, read with the language service's own parsers for those languages.
- 01f8c8a: `rsvelte typecheck` reads the Svelte options that `vite.config.*` passes to `sveltekit(...)` or `svelte(...)`, as svelte-check does.
- f446547: A TypeScript import of a Vue component with a TypeScript `<script setup>` now reads the component's default export, as `vue-tsc` does. It no longer reports that the component is not a module. `vue-tsc` exports a generic component differently, and so it does with the macros `defineEmits`, `defineExpose`, `defineModel` and `defineSlots`. The type check does not support those components yet.

## 0.9.0

### Minor Changes

- 528c04a: The compiler takes `dev: true` for a component or a module, and `hmr: true` for a component, and writes what Svelte writes for them. The `svelte.compile/client-dev`, `svelte.compile/server-dev`, `svelte.compile/client-hmr`, `svelte.compileModule/client-dev` and `svelte.compileModule/server-dev` tasks write those builds.

  An `$inspect` outside a statement of its own or a template tag is an error, `inspect_invalid_placement`, as in Svelte 5.62.

### Patch Changes

- 33d2cc5: `rsvelte format` formats Svelte files a little faster. It formats a template expression from the tree the component's parse already holds, instead of parsing its text a second time. The output does not change.

## 0.8.0

### Minor Changes

- f38d283: The `svelte.compile.sourcemap/client` and `svelte.compile.sourcemap/server` tasks write a component's module with its source map, `js.map`.
- 8685369: `rsvelte lsp` now offers TypeScript's fixes and import organizing in components, beside the lint fixes.
- af0682c: `rsvelte lsp` now completes the elements, attributes, attribute values and character references of Svelte components, as the official Svelte language server does.
- 937d4a5: `rsvelte lsp` now rewrites the relative imports in components when the editor renames or moves a file or folder.
- ec844ff: `rsvelte lsp` now folds the markup of Svelte components, as the official Svelte language server does.
- c9d1816: `rsvelte lsp` now shows the documentation of HTML elements, attributes and character references in Svelte components, as the official Svelte language server does.
- 61fa1c5: `rsvelte lsp` now renames an element's start and end tag together through linked editing, as the official Svelte language server does.
- c729d0b: `rsvelte lsp` now grows a selection in a component's markup through the same ranges as the official Svelte language server, and still does so in a component the compiler rejects.
- 2f6d84f: `rsvelte lsp` now shows the colors in a component's style sheet and offers the official Svelte language server's ways to write each one.
- a0d0f54: `rsvelte lsp` now completes properties, values, selectors and at-rules in a component's style sheet, as the official Svelte language server does.
- c079ee8: `rsvelte lsp` now highlights the other uses of a selector, custom property, animation name or value under the cursor in a component's style sheet, as the official Svelte language server does.
- 6bc5bab: `rsvelte lsp` now shows what a selector matches and its specificity, and the documentation of a property, in a component's style sheet, as the official Svelte language server does.
- f5ab0dd: `rsvelte lsp` now lists the rules of a component's style sheet among its symbols and folds the sheet's blocks and comments, as the official Svelte language server does.
- 9834a4f: `rsvelte lsp` now grows a selection in a component's style sheet through the same ranges as the official Svelte language server.
- 990c720: `rsvelte lsp` now lists the elements of Svelte components as symbols, as the official Svelte language server does.
- fc83f1f: `rsvelte lsp` now writes an element's end tag after its `>` or a `</`, as the official Svelte language server does.
- 2603cc8: `rsvelte lsp` now also reports type errors: after each change, the errors `rsvelte typecheck` run in the workspace folder finds in every file of the project, with the editor's unsaved texts.
- 0d0511e: `rsvelte lsp` now offers TypeScript's features in Svelte components, such as hover and completion, from the TypeScript 7.1 that `rsvelte typecheck` runs. `--no-typescript` turns them off. The Visual Studio Code extension leaves them to the Svelte extension where you install that one, unless `rsvelte.typescript` says otherwise.
- c59f59d: `@rsvelte/rsvelte` is on npm: rsvelte's `compiler`, `format` and `lint` APIs and the `rsvelte` command, over a native addon.
- 5893afa: rsvelte now targets Svelte 5.62.0. The compiler and `rsvelte lint` give the deprecation warnings 5.62 adds. They cover actions, `class:` and `let:` directives, `{@const}` and `{@debug}`. They also cover `slot` attributes, `<svelte:fragment>` and `$$slots`. `on:` warns with 5.62's new messages. `$state(prop)` now proxies the prop's value whatever its default.

### Patch Changes

- a612427: `rsvelte typecheck` resolves an import of a component that svelte2tsx rejects even where it checks no other component of the project, as svelte-check does. Before, the import reported TS2307.
- 2de4e9a: `rsvelte format` no longer refuses a component whose script uses `arguments` in the value of a class field or in a class static block. It keeps a JavaScript script as written there, since Prettier's `babel-ts` parser throws on it, and formats a `lang="ts"` script, as prettier-plugin-svelte does.
- 6d2736d: The compiler now rejects the attributes svelte rejects. An element's attribute name such as `3aa` or `+` fails with `attribute_invalid_name`. An unquoted value with text and an expression, such as `title=a{b}`, fails with `attribute_unquoted_sequence`. A script fails on a reserved attribute such as `server`, on `module` with a value, and on a `context` other than `"module"`.
- f666291: `rsvelte typecheck` checks the other files of a project with a file whose name holds a `\` outside Windows, as svelte-check does, instead of failing on every file.
- 78ddfe9: `rsvelte typecheck` no longer reports `check_unmapped` for a component whose `generics` list does not parse. Where such a list closes the render function, an importer reads the component as svelte-check does.
- 8ca0702: `rsvelte typecheck` checks a project once where a package's JavaScript component reads as untyped, instead of twice.
- 9d56922: `rsvelte typecheck` types the other props of a `$props()` pattern that has a computed key, as svelte-check does. Before, a TypeScript component reported `check_unsupported` and the check read a JavaScript one as untyped.
- dd15abb: `rsvelte typecheck` constructs a component the way svelte2tsx does. A component whose props are a union now reports a missing prop with TS2322, as svelte-check does. A `null` component, or a function that returns no object, now reports TS2351 `This expression is not constructable.` at svelte-check's position. A function component that is generic takes its constraints, as in svelte-check.
- 9f0f531: `rsvelte compile` of a TypeScript file writes the second dot after a number where TypeScript does. That includes a byte order mark, a next line character or a zero width space before the dot.
- 9a35ba1: TypeScript emit now writes the second dot TypeScript writes after an integer that a property access follows, as in `1..toString()`.
- c8dd998: TypeScript emit now writes the second dot after an integer that a private field access follows, as in `1..#p`. Before, it wrote `1.#p`, which does not parse.
- 0c73aed: `rsvelte format` no longer breaks an attribute value written in single quotes that holds a `"`, such as `title='say "hi" {b}'`. It prints the value in double quotes as before and writes each `"` of its text as `&quot;`, which Svelte reads back as `"`. The output of prettier-plugin-svelte does not compile, because it prints the `"` bare.
- ba34675: `rsvelte format` formats Svelte files a little faster. It takes a file's options from the configuration oxfmt resolved, without building and reading a JSON object of Prettier options for each file.
- 8952941: `rsvelte format` reads each script with the parser prettier-plugin-svelte picks for it:

  - It formats JSON and import map scripts.
  - It formats a JavaScript script that holds JSX.
  - It keeps a nested or JSON script as written where Prettier rejects U+0085 or U+200B in it.
  - It keeps a JavaScript script as written where a class field or static block names `arguments`.
  - It keeps a script with any of eight more TypeScript errors as written, and no longer refuses it.
  - It trims comments and prints a form feed in JSX text as Prettier does.

- 5b0343e: `rsvelte format` no longer splits each text of a component into words, which only lint reads. A component made of markup, such as one with large inline SVG, formats about a third faster.
- 6fabddb: `rsvelte typecheck` infers the generics of a class component from the props a tag passes, as svelte-check does. A snippet under `@tanstack/svelte-form`'s `form.Field` now types its parameter, with no TS7006.
- 8dbb177: `rsvelte typecheck` types a `let:` value that a component forwards from a generic component by the generics' constraints, as svelte-check does. Before, the value was `any`.
- 7ab0e24: `rsvelte typecheck` no longer checks a JavaScript component of a package that TypeScript finds beyond `maxNodeModuleJsDepth`, as svelte-check does not.
- b227115: `rsvelte typecheck` adds Svelte's shims and types to a project without components too, as svelte-check does. An import of a component that does not exist is then TS2307 in such a project as well.
- 10abb5c: `rsvelte lsp` now completes right after you type `<` or `</`, as the official Svelte language server does.
- 5e5b0cb: `rsvelte compile` raises Svelte's `declaration_duplicate` when two `let:` directives of one element declare the same name. Before, it raised `js_parse_error`.
- 5b34377: `compileModule` now rejects `export default name` in a `.svelte.js` module when `name` holds `$derived` state or state the module reassigns, as svelte does.
- bf61e27: `compileModule` now leaves an undeclared `$name` in a `.svelte.js` or `.svelte.ts` module alone, as svelte does, instead of reading it as a store subscription. `promise.then($DONE)` no longer becomes `promise.then($DONE())`.
- 74251bf: `rsvelte typecheck` moves a top-level snippet into the module script when the component has no instance script, as svelte2tsx does, so `<script module>` can reference a snippet that uses its own declarations. The `@storybook/addon-svelte-csf` pattern `defineMeta({ render: template })` no longer reports TS2304.
- 65d8468: An `export { … }` list inside a namespace now resolves its names as TypeScript's emit does. `ts.compile` and a `.svelte.ts` module erase a namespace whose list names only types, where `ts.compile` refused it before. A `.svelte.ts` module also drops the list instead of printing it into the namespace's function.
- 9d58750: `svelte/no-navigation-without-resolve` accepts a link to a value whose declared type is `ResolvedPathname` from `$app/types`, as eslint-plugin-svelte does with type information. The rule reads the annotation in the component or in a module it imports. It finds that module through `tsconfig.json` `paths` such as `$lib`, package `imports` such as `#lib`, or a relative path.
- eccdc13: `rsvelte typecheck` reports nothing for a component that declares its `$$Slots` interface inside a function, as svelte-check does. Before, it reported a `check_unmapped` error.
- cd49586: `no-unused-vars` and `no-undef` in a component now read their options from the configuration, such as `varsIgnorePattern` and `typeof`. Before, a component ignored them. An option the Svelte linter does not take now fails when oxlint reads the configuration.
- 02a773a: `no-unused-vars` in a component now follows typescript-eslint's rule, as oxlint's does. It no longer reports the parameters of a function type such as `(mode: string) => void`. A report covers the name without its type annotation.
- dc007ca: `rsvelte format` keeps a JavaScript script as written when it has U+0085 or U+200B between two tokens, since Prettier's `babel-ts` parser throws on them, as prettier-plugin-svelte does. A `lang="ts"` script is still formatted.
- 41644b4: `rsvelte format` formats `.astro` files, as oxfmt now does.
- a557b58: `rsvelte typecheck` reports TS7016 at an import of a JavaScript component inside a package's `node_modules`, as svelte-check does. Such a file is no document of the run, so the check reads its scripts to tell its language.
- f07c678: `rsvelte compile` raises Svelte's `unexpected_eof` for a declaration tag that runs to the end of the file. It raises `expected_token` for an attribute value left open at a `/>` that starts a regular expression. Before, both raised `js_parse_error`.
- 2451cf2: `rsvelte format` no longer breaks a tag in the markup whose code starts with a regular expression, such as `{(/a/).source}`. It printed `{/a/.source}`, which Svelte reads as a block's closing tag. Such code now prints in parentheses: `{(/a/.source)}`. In attribute values and block heads, where a `/` is code, the parentheses still go. The output of prettier-plugin-svelte does not compile, because it drops them everywhere.
- 8d329d3: `typecheck` reads a component that svelte2tsx rejects as its instance script, else its module script, as svelte-check does. An import of the component now reports a missing default export and the types of the script's exports, instead of TS2306. A script that neither imports nor exports declares no names for the rest of the project, unlike in svelte-check.
- f162ae0: The compiler reports a `return` outside a function at the `return` even when its argument does not parse, as svelte does. Before, it reported the error in the argument.
- 62ad9d7: `rsvelte format` follows `trailingComma: "none"` in the Sass maps of a component's `<style lang="scss">`, as Prettier does.
- 92a428c: A block or a tag inside a `<textarea>` or an attribute value now fails with svelte's `block_invalid_placement` or `tag_invalid_placement`, at the `{`.
- b68da07: `rsvelte typecheck` reports a `<slot>` that misses a required slot prop at the slot's tag. Before, it reported a `check_unmapped` error at the start of the file.
- 8a30cc2: A compiled component's source map maps a node's start at its first name when a comment comes before it, as Svelte's does.
- f9611b5: A compiled component's source map maps each node's start where Svelte's does, and gives no position to the names Svelte builds without one.
- a48654b: A compiled component's source map maps a token that starts at the same source position as the token before it, such as `el` in `$.get(el)`.
- dbc56e2: `rsvelte compile` raises Svelte's error for `<svelte:element>` with no `this` or a bare `this`, for `let:` on an element that cannot take it, and for `bind:group` on a snippet parameter. Before, it raised a different error or refused the file as unsupported.
- f162ae0: The compiler reports a statement whose expression is a name, or a parenthesized expression, followed by a token on the same line at that token, as svelte does. Before, it reported the name.
- e1dd63a: `rsvelte typecheck` no longer reports `Cannot find name` at an exported function when a stray `}` closes the component's script before it, as svelte-check does not.
- 80be01d: `svelte/no-unused-svelte-ignore` no longer reports the words of a note after the codes, such as `-- reason`, which Svelte reads as prose in runes mode. A Svelte code there is still reported, since Svelte does not read it.
- d73726d: `rsvelte format` now fails with Svelte's parse error when a template expression holds JavaScript that Svelte's parser rejects, such as U+0085 between tokens or an octal number, as prettier-plugin-svelte does. It formatted the first and refused the second before.
- 3164e0a: `rsvelte compile` of a TypeScript file writes `(x?.y as any)?.()` as `x?.y?.()`, as TypeScript does. There and in a `.svelte.ts` module, `(1 as any).x` becomes `1..x`.
- 2dc4c1f: `rsvelte compile` of a TypeScript file keeps a module one as TypeScript does. It writes `export {}` where every import and export was a type, and keeps an import or export of types only without its names.
- 17ebcea: `rsvelte compile` of a TypeScript file keeps the parentheses TypeScript keeps. Those are the source's, except around a type assertion, plus the ones TypeScript adds at the start of a statement, an arrow body or a default export.
- c613a89: The compiler now raises `global_reference_invalid` for a `$name` whose `name` is only a type import, as svelte does, instead of reading it as a store.
- c613a89: `rsvelte typecheck` now reports the Svelte compiler's errors and warnings in each component, before TypeScript's findings, as svelte-check does. Like svelte-check, it skips a component under `node_modules`, outside the project's directory, or one TypeScript does not load.
- 9bd05fa: `rsvelte typecheck` reports the CSS linting warnings svelte-check reports in a plain CSS `<style>`, such as an unknown property or an empty rule.
- 83a91a1: `rsvelte typecheck` reports a missing prop of a component with slots at the tag name's last character, as svelte-check does.
- 704cdb4: `rsvelte typecheck` compiles each component with `compilerOptions.runes` and `compilerOptions.experimental.async` from the nearest `svelte.config.*`, as svelte-check does. An `await` in a project that turns on `experimental.async` is then no error.
- 26ffaeb: `rsvelte typecheck` and `rsvelte lint` apply the `compilerOptions.warningFilter` of `svelte.config.*` when it compares the warning's `code` or `message` with strings, such as `(w) => !w.code.startsWith('a11y')`.
- c56ab2d: `rsvelte typecheck` runs TypeScript 7.1.2. It does not report TS18125, which TypeScript 7.1.2 reports where a component's declaration output would be in a package of another module format, since the check writes no output.
- 939a668: The compiler writes state, a prop or a store through a TypeScript assertion, such as `count!++` or `(count as number) = 1`, as svelte does. Before, it panicked.
- f6e4bae: `rsvelte typecheck` no longer checks a file that only an untyped package component imports. TypeScript never loads such a component, so svelte-check never reaches what it imports.
- f36a123: `rsvelte typecheck` reports TS7016 alone at an import of a JavaScript component that does not parse and exports nothing, as svelte-check does, instead of TS2306.
- 597d5f5: `rsvelte typecheck` no longer reports TS2305, TS2614, TS2724 or TS1192 at an import of a JavaScript component that TypeScript reads as untyped. Like svelte-check, it reports TS7016 there alone.
- 9e3f302: `rsvelte typecheck` types a component's untyped `$props()` as svelte-check does, as `$$ComponentProps`. A missing or unknown prop now gets the error and message that svelte-check reports, in both JavaScript and TypeScript components.
- 6d33d0a: The TypeScript compile writes the `"use strict"` prologue TypeScript writes at the top of a file that is not a module.
- a1d6180: The Vue Vapor translation now reports the error svelte reports for a component svelte rejects, such as `<svelte:element />`, instead of panicking.
- 88df103: `vuelte.compile` imports `shallowRef` once for a component with an `{#await}` block and a prop that keeps its own cell, where its client output imported it twice and did not parse.
- 0befc5f: `vuelte.compile` erases the TypeScript declarations at the top level of a script, which it used to print into its JavaScript: `type`, `interface`, `declare` and namespaces of types. It refuses the TypeScript that Svelte refuses.
- 8cf7772: `rsvelte format`, `rsvelte lint` and `rsvelte lsp` run each file on a worker thread with a deep enough stack. Before, most files larger than about 1 KB got a new stack segment, which the kernel had to map and free again.

## 0.7.6

### Patch Changes

- 286660a: Under `declaration` or `composite`, `typecheck` now reports the errors TypeScript finds while it builds the declarations, such as TS4094. It reports them in modules and in components, as `tsc` and svelte-check do.
- fb93e4a: `compile`, `check` and `lint` now report a JavaScript syntax error (`js_parse_error`) with oxc's message and position. They no longer try to copy acorn's, which Svelte uses. rsvelte still rejects the same sources as Svelte does and still raises the same Svelte errors around them.
- 1c3b310: Fold a string with a lone surrogate, such as `{'\uD800'}`, as svelte does, instead of crashing on the client and writing `\\ud800` into a server attribute.
- 87e988b: `rsvelte lint` reports what typescript-eslint throws for an optional rest element in an arrow function's parameters, such as `([...a?]) => {}`: "Expression expected." at the token after the `?`. Before, it ran the rules on the script as if it parsed.
- 385bcbe: Writing a source map reserves its text once instead of growing it.
- 4b9fb64: `ts.compile` erases a `declare enum` as TypeScript's emit does, instead of refusing it, and a `.svelte.ts` module keeps a namespace that holds one.
- cc52ea4: `typecheck` starts fewer type checker processes and opens the project fewer times. It no longer runs `--version` first, and the process that lists the files goes on to check them. It adds a process only where that process would check for as long as it takes to open the project. In a project with no component, it checks in the same snapshot that listed the files, so it builds the program once.
- a4be90a: `typecheck` reads fewer paths and files from the disk. It takes a file's real path only where a replaced file may be behind it. It no longer reads every file twice to check a project with no component.

## 0.7.5

### Patch Changes

- 7d8094f: Report the error acorn raises while it reads a token before the place the parser fails. Such tokens include a legacy octal number or escape in strict code, an `@`, and a `#` with no name after it.
- efb3991: In a component's TypeScript script, `compile` refuses a reserved word as a name in an ambient context, such as `declare let static: number`, as Svelte does. It also refuses a class named by a TypeScript keyword, such as `class type {}`. A class field's value in an ambient context, or on an abstract field, is now reported at its `=`. The error for an abstract field names its key as Svelte does. A bundler erases the types of a `.svelte.ts` module before Svelte reads it, so these rules no longer apply there, and neither do the rules for `override` and `export declare global`.
- c230874: `rsvelte typecheck` checks a component's value against svelte2tsx's constraint. A value that is no component now gives one finding at its tag, as svelte-check does, where it gave a second one about `never`.
- d418d89: A directive with an escape, such as `"it\'s"`, keeps its value in a compiled module and in a
  component's module script. A `.svelte.ts` script that spells `"use strict"` with an escape no
  longer gets a second one, as in TypeScript's emit.
- 5c129ba: `rsvelte typecheck` writes an `{#each}` block as svelte2tsx does, with the index declared in the loop's body. Under `noUnusedLocals`, an unused item or index is now TS6133 at its name, as in svelte-check, instead of TS6198 at the block.
- 45b6705: `rsvelte typecheck` reads `$store` in a JavaScript component as svelte-check does. It reports a value that is no store at each read, and types an untyped custom store's value as `any`.
- 569f9e4: `compile` now drops an ambient `enum` declaration, such as `declare enum E { A }`, from a `.svelte.ts` module before it analyzes the module, as TypeScript's emit does. A name the module declares again beside it no longer fails as declared twice.
- c8b1e52: `compileModule` no longer fails on a syntax error in the types of a `.svelte.ts` module, such as `declare class C { x = 1 }`. TypeScript's emit drops that code before Svelte reads it.
- 6c28995: `rsvelte typecheck` no longer reads `$ns` of a namespace import `ns` as a store, as svelte-check does. It reports that it cannot find `$ns`, where it reported TS2769 or nothing.
- a2c7a86: `compile` prints a number from the source in its source spelling, such as `0x10` or `1_000`, as Svelte does. For a number the compiler makes itself, it prints what `String(value)` gives.
- e31102d: `rsvelte typecheck` adds svelte-check's "Possible causes" note to an argument that is not assignable to `ConstructorOfATypedSvelteComponent`.
- 9212e8f: Report a binary, octal or hex number such as `0b12` after an expression where acorn's parser fails, at the start of the number. acorn reads it as `0b1` and then `2`.
- 2e4e9f1: Writing a source map reads each copied line fewer times.
- 96c2f81: `rsvelte typecheck` drops a finding in the code it generates to declare `$store` and a component's snippets, as svelte-check does. A type-only store no longer gives an error at its import, and a store that refers to itself no longer refuses the component.
- 514f7d8: `rsvelte typecheck` counts the columns of a file's first line from after a byte order mark, as svelte-check does. A finding there was one column to the right.

## 0.7.4

### Patch Changes

- 0f4aa70: Report an `await` inside a target that no one can assign to, such as `(() => await x) = 1`, with Svelte's message and position again. The linter now also reads the variables inside such a target, so it no longer calls them unused.

## 0.7.3

### Patch Changes

- b510037: The `js.map` of `compile` for a component with `\r\n` line ends keeps the mapping of its last line, which it dropped.
- 637d050: A `.svelte.js` or `.svelte.ts` module keeps its leading directives, such as `"use strict"`, after
  the runtime import, as `compileModule` does.
- 2f8a593: rsvelte now erases the types of a `.svelte.ts` module before it analyzes it. A name that only a dropped `import A = require("x")` or a type binds no longer exists, and rsvelte drops `export =` too.
- b510037: `typecheck` reports a `let:` on a component without slots, such as a runes component, as svelte-check does: its slots read as `unknown`. It also reports the `children` of a component's content at the column svelte-check uses when the start tag has a directive.
- 575fe48: `compile` drops an `import A = require("x")` from a `.svelte.ts` module, as TypeScript's emit for an ES module does.
- ce18e42: A number that JavaScript does not allow, such as `1_`, `08x` or `0x`, is now reported with Svelte's message and position.
- aaf08ee: Report an `await` in a class static block where svelte does when the assignment target around it also fails. `class A { static { (await x) = 1; } }` now fails at the `await`.
- e46069e: `typecheck` places a finding in a file with `\r\n`, `\r`, U+2028 or U+2029 line ends at svelte-check's line and column, instead of `check_unmapped` at 1:1 or a wrong line.
- 82f2393: `rsvelte typecheck` now reports an unknown slot name on every child that fills a slot, with or without `let:` and inside blocks, as svelte-check does.

## 0.7.2

### Patch Changes

- 04a61db: `compile` reads a component's class without its abstract methods, as svelte does.
- 8316c62: `typecheck` no longer reports TS7016 when `allowJs` is on for a component without `<script>` that a linked package's own files import by a relative path. TypeScript loads such a component, as svelte-check does, even though the search of `node_modules` found the package.
- f146718: On Windows, `rsvelte typecheck` hands the type checker every filename in TypeScript's form, with forward slashes.
- fa96fcf: `rsvelte typecheck` reports a finding in a slot prop once, at the `<slot>`, as svelte-check does, instead of refusing the component over the copy in the render function's return.
- 3660690: `typecheck` now types the `args` of a `@storybook/addon-svelte-csf` story's `template` snippet by the props of the story's component, as svelte-check does. In 0.7.0 they were `{ [x: string]: any }`, so `typecheck` reported a required prop as missing where a component took them as a spread.

## 0.7.1

### Patch Changes

- 52a6ba8: `compile` now reports a character ECMAScript does not allow inside the module reference of an `import type` alias, such as U+0085, before the alias error, as Svelte does.
- 530da27: `typecheck` now types the untyped `$props()` of a JavaScript route component, such as `+page.svelte`, from the route's `./$types` in `JSDoc`, as svelte2tsx does. Where `./$types` is missing, it reports the import, as svelte-check does.
- a6853db: `compile` no longer prints a `.svelte.ts` module's `declare const` as `const g;`, and reads a class's overloads and `declare` fields the way svelte does.
- 804a752: `rsvelte lint` and `rsvelte format` follow oxlint 1.95 and its oxfmt. `rsvelte format` keeps the parentheses of `(a < b) > c`, which TypeScript would otherwise read as a call of `a<b>`.
- ab7def8: `compile` now reports `expected_token` for a digit a binary or octal number does not take in a template expression, such as `{0b12}`, where svelte does.
- a46b6cc: `typecheck` reads the language of a component svelte2tsx rejects, such as one with a template expression error, off its script elements, as svelte-check does. Before, it read every such component as JavaScript.
- e92fa0c: `typecheck` now reads `${configDir}` in `tsconfig.json` as the directory of the checked `tsconfig.json`, as `tsc` does, also when an extended one has it. Before, `typecheck` still checked a file that such an `exclude` pattern removes.
- e8ce62c: `typecheck` now reports TS7016 for an import of a JavaScript component it does not check, such as one with a legacy `export let`, as svelte-check does for any JavaScript component.
- 07d2c54: `rsvelte typecheck` on Windows names a file as TypeScript does, with forward slashes. That fixes two problems: a component's precomputed projection was not found, and its TS7016 message did not match svelte-check's.

## 0.7.0

### Minor Changes

- 4496c0e: `rsvelte lsp` serves an editor over the Language Server Protocol: the problems `rsvelte lint` finds in the text in the editor, their fixes, and formatting as `rsvelte format` does. A Visual Studio Code extension runs it.

### Patch Changes

- ed7da1b: `typecheck` no longer reports TS7016 for an import of an untyped component when an ambient module's pattern, such as `declare module '*.svelte'`, matches its specifier. TypeScript reads that module instead, as svelte-check does.
- 84b9cd6: Type check a generic component's slot props as svelte-check does: `let:` on it reads the slots of the generics its props infer. A component that fills a named slot and has its own `on:` or `let:` now reads its parent's slot, not its own.
- 567bd0f: `compile` reports `import type` on an import alias with acorn-typescript's message, at the module reference, as svelte does.
- f1be923: `compile` now reports acorn's "Identifier directly after number" for a name right after a number, and "Unexpected token" for a stray digit as in `0b12`, where svelte does.
- b6f17d1: Report an assignment target whose left edge is in parentheses where svelte does. `(a)?.b = x` and `(f)() = 1` now fail at the opening parenthesis, which starts the node acorn rejects, instead of at the name inside it.

  An `await` outside an async function that comes before another syntax error is now reported with svelte's wording and position, instead of the later error.

- 7df6e2d: `typecheck` now types a `<slot>` prop that reads an `{#each}` item, an `{#await}` value or a component's `let:` name, as svelte-check does. A parent's `let:` of that prop was `any` before.
- 7355888: `typecheck` runs on Windows again. rsvelte now gives TypeScript, the content mapper and its output each real path as `C:\…`, where it gave the `\\?\C:\…` form that TypeScript 7 refuses as a network path. `lint` and `format` read real paths the same way.

## 0.6.0

### Minor Changes

- 8b7a9cc: `rsvelte lint` is oxlint with a built-in Svelte linter. It takes oxlint's options and reads `.oxlintrc.json`, where it configures Svelte rules under the `svelte/` prefix with oxlint's categories. `rsvelte.config` no longer configures lint, so it has no `svelte.lint` and `typescript.lint` any more. `@rsvelte/eslint-plugin` now turns off only the rules rsvelte adds to oxlint, to use beside `eslint-plugin-oxlint`, and gains `buildFromOxlintConfig` and `buildFromOxlintConfigFile`.

### Patch Changes

- 1a88d20: In a component's script, `compile` now refuses a namespace that holds a statement in an ambient context, as svelte does. It reports an implementation there only for a function declaration, at its start.
- 570a9f8: `compile` refuses `eval` and `arguments` as the name of an ambient declaration or parameter, and a `declare` variable's value that svelte refuses, with acorn's message and position.
- 7715867: `typecheck` now checks JavaScript modules as `tsconfig.json` says, as svelte-check does: `checkJs` checks each one, and `allowJs` checks a module that starts with `// @ts-check`. A JavaScript route, hooks or `params` file of SvelteKit gets its types from a `JSDoc` comment, as svelte2tsx writes them.
- 2e28ee8: The compiler hashes the CSS of a component without a filename from its stylesheet, as svelte does.
- 46ee17a: `rsvelte lint` follows `eslint-plugin-svelte` 3.24.1 and `svelte-eslint-parser` 1.10.1.

  - `svelte/valid-compile` and `svelte/no-unused-svelte-ignore` compile a component with the `compilerOptions.runes` of its `svelte.config.js`, so they report the warnings of runes mode in a component that relies on that option.
  - `svelte/no-unused-svelte-ignore` no longer reports a `svelte-ignore` comment for a runtime warning, such as `ownership_invalid_binding`, which the compiler never reports.
  - `svelte/valid-compile` and `svelte/no-unused-svelte-ignore` read a `svelte-ignore` comment before a node inside a statement, such as an object property or a call argument, as Svelte 5 does. A comment at the end of the line before a node no longer ignores warnings of that node.
  - `svelte/indent` accepts a comment before a closing bracket when the comment has the indentation of the line above it.
  - `svelte/sort-attributes` no longer reports or moves a shorthand attribute or a directive across a spread attribute.
  - `svelte/prefer-svelte-reactivity` no longer reports in a component that is not in runes mode.
  - `svelte/prefer-const` and `no-unused-vars` read the `$bindable()` props of `$props() as T`, `$props()!` and `$props() satisfies T` as those of `$props()`.

- 6ac2227: `typecheck` now reads a file that only an import reaches as `tsc` does, such as a file of a package linked into `node_modules`. It made every such file a root of the project before, so with `outDir` set it reported TS6059 for a linked package's file, which `tsc` does not.
- 46ee17a: `rsvelte format` now puts an element's content on its own lines instead of hugging `>` and `</`, as `prettier-plugin-svelte` 4.2.0 does.
  Elements whose edge whitespace Svelte keeps still hug their content: in `<pre>` or `<textarea>`, a `<title>` in `<svelte:head>`, and a component with `preserveWhitespace`.
  `htmlWhitespaceSensitivity: "strict"` keeps hugging as before.
  `rsvelte format` now formats `<menu>` as a block element.
  `rsvelte format` now keeps an empty `{:catch}` in an `{#await}` block.
  `rsvelte format` now prints a string in `<svelte:element this={...}>` with the quotes `singleQuote` picks.
  `rsvelte format` now keeps a comment in an opening tag without attributes, and one after the last attribute that holds a `>`.
  `rsvelte format` now formats a `<script>` that has a `break` or `continue` without a target, as Prettier 3.10 does.
- 8112215: `typecheck` now prints a path inside the project as an absolute path in TypeScript's messages, such as TS7016's, as svelte-check does. It printed that path from the project's root before.
- 455719b: `typecheck` now reads a JavaScript component that a package import reaches as untyped when `allowJs` is on, as svelte-check does. TypeScript loads such a component only within `maxNodeModuleJsDepth`, so beyond it the import reports TS7016, its props are not typed, and the component itself is not checked.

## 0.5.2

### Patch Changes

- ffc3018: `rsvelte check` now reports a finding on an `animate:` directive's movement where svelte-check does. That is the name's last character when the start tag's `>` directly follows the name, and the name's end otherwise.
- 44c2249: `rsvelte check` now reports an event key that svelte2tsx cannot name, as svelte-check does. A
  key in brackets names an event only through a top-level variable that holds a string. Any other
  key in `$$Events` or in a typed `createEventDispatcher` gets that report.
- 52504bd: `compile` now accepts a class expression, type parameter or signature parameter named `eval` or `arguments`, and reports a class expression named `arguments` as svelte does.
- bf43bad: The output of a `.svelte.js` or `.svelte.ts` module starts with the
  `/* <file> generated by Svelte v<version> */` line that `compileModule` writes.
- a06b54d: Type check a component's events as svelte-check does. Events from `createEventDispatcher` and from a bare `on:` keep their own types, and `strictEvents` limits a component to them.
- 9247ecd: `compile` now refuses a `declare` namespace, module or `global` block that holds a value, as svelte does.
- 5024339: Report a name that a typed `createEventDispatcher` cannot resolve once, at the type argument, as svelte-check does, without a second finding that has no source range.
- 4e311b8: Type check a generic component's events as svelte-check does. `on:` on it checks the events it dispatches and forwards, typed by the generics its props infer.
- 1e552ef: `rsvelte lint` now knows the globals that ESLint 10.15.0 knows from `globals` 16.5.0, such as `DigitalCredential`. As in eslint-plugin-svelte, `svelte/no-top-level-browser-globals` no longer reports `localStorage`, `sessionStorage` and `ErrorEvent`, which are now also globals in `node`.
- 0246df2: `typecheck` no longer reports a text `slot` attribute as an unknown prop on a component that fills a slot of its parent component, as svelte-check does. Inside a snippet or a plain element, `slot` stays a prop.
- 2439699: Without a `command`, `rsvelte typecheck` starts the native executable of `typescript` or `@typescript/native-preview` directly instead of through `node`. It saves about 100 ms on each run.
- 3d2714c: Without a `command`, `rsvelte typecheck` also starts `tsrs`'s native executable directly instead of through `node`, or the program `TSRS_BINARY` names.
- 0f84ead: The `typecheck` command reports TS7016 at an import of a JavaScript component, as svelte-check does, also through a package or from a `.ts` file. It no longer reports the findings of a JavaScript component that only such an import reaches.

## 0.5.1

### Patch Changes

- 5c7fece: Report `arguments` in a class field or a class static block with the same error as Svelte.
- 008f2f6: `rsvelte check` no longer skips a component that has a `use:`, transition, `animate:` or `style:` directive on a child component. The compiler rejects those directives, and `rsvelte check` now types their expressions as svelte2tsx does, with any value standing for the node.
- ee9878f: `rsvelte check` no longer skips a component whose instance script has an `export default`. Like svelte2tsx, it removes the `export` of a default function or class, reports the `default` left in its place, and exports a named one by its name. It leaves an interface or an expression as written.
- c90cc27: `rsvelte check` no longer skips a component that has a directive on a `<slot>`. The compiler rejects them, and `rsvelte check` now types them as svelte2tsx does. `use:`, transition and `animate:` take the slot as their element, `on:` and an unfilled `let:` are properties of the slot, and `bind:this` reads the slot as `Record<string, any>`.
- 59a972b: `rsvelte format` prints the files it cannot format in the same order on every run, sorted by path.
- d50923c: The README says that `rsvelte format` refuses `experimentalTernaries`, as oxfmt does.
- 27daac6: `compile` now reports an error in an arrow function's expression body before a clash between its parameter names, as svelte does.
- 0ee77f9: A string statement in a component script no longer becomes a directive in the compiled output. Before, `let { x } = $props(); "use strict";` could print `"use strict";` first in the component function, where it turned on strict mode. It now prints in parentheses, as Svelte does. The compiler also reads an optional property's `?:` in a template type annotation, as in `{#each items as item: { a?: string }}` or `{@const first: { a?: string } = row[0]}`, and an arrow type in a snippet's type parameters, as in `{#snippet s<T extends () => void>(x: T)}`.
- d026f45: Follow Svelte 5.59.1. The client output imports `svelte/internal/init-operations`, which Svelte 5.59 needs to mount a component. The server output renders `<title>` after the rest of `<svelte:head>`. It also drops the comments inside removed `$effect` and `$inspect.trace` statements.
- 64e3921: `compile` now refuses a TypeScript `enum` with a repeated member as svelte does, with `typescript_invalid_feature`, instead of reporting the repeated name.

## 0.5.0

### Minor Changes

- 1c04c06: `format` reads `oxfmt.config.ts` with `node`. It formats Svelte files with every value that oxfmt takes for `quoteProps`, `trailingComma` and `bracketSpacing`. The same holds for `objectWrap`, `arrowParens` and `experimentalOperatorPosition`.

### Patch Changes

- b119ed1: `rsvelte check` no longer types a component as `void` when a stray `}` in its script closes the render function before its return. Like svelte2tsx, it types that component by the export helper's constraints, so an importer can pass any prop.
- 717f866: `compile` now reports the first JavaScript error in the document, as svelte does, when the template and the scripts both carry one.
- 4d94e22: `rsvelte typecheck` reads the `generics` attribute of a JavaScript component, as svelte-check does, instead of reporting `Cannot find name` for its type parameters.
- e949791: Report a parenthesized element of a destructuring pattern at its parenthesis, before any element's own error, as Svelte does.
- 268efc7: `compile` now raises what svelte raises for a TypeScript class member or block function declared again, instead of oxc's TypeScript errors.
- 0855204: `compile` now accepts two parameters of one name in a TypeScript signature or a function without a body, as svelte does.

## 0.4.0

### Minor Changes

- 6e69490: Add `rsvelte help <command>` and `rsvelte <command> --help`, which print what `lint` and `typecheck` read and print, how to configure them and their exit codes. For `format`, they print oxfmt's help.
- 8927eb6: Run `lint`, `format` and `typecheck` in one command, as `rsvelte format lint typecheck --check`. `format` runs first, and the run exits with the worst exit code of its commands.
- 01752cb: Add `rsvelte version`. For each command, it names the official tools and versions whose output the tests compare with. It also names the oxfmt and oxc inside rsvelte and the type checker that `typecheck` would run.
- ad32b26: `format` sorts the imports and formats the `/** */` comments of a Svelte file's scripts when the configuration sets `sortImports` or `jsdoc`, as oxfmt does, instead of reporting an error. It also formats the `svelte` code blocks of a Markdown file.
- fcd7c8e: `format` sorts the Tailwind CSS classes of a Svelte file with `sortTailwindcss`, as oxfmt does with prettier-plugin-svelte. It sorts `class` and the attributes `sortTailwindcss` names, the functions it names in the scripts, and `@apply`. It runs the `prettier-plugin-tailwindcss` installed in the file's project with `node`.
- c224d76: `format` sorts Tailwind CSS classes with `sortTailwindcss`, as oxfmt does, in each file other than a Svelte file. It runs the `prettier-plugin-tailwindcss` installed in the file's project with `node`, and reports an error for each file whose classes it cannot sort.

### Patch Changes

- c974c57: Report a `$` catch parameter that a `var` in its clause declares again at the parameter, as Svelte does.
- 2bcf59b: In `typecheck`, a bindable prop with a numeric or `BigInt` key now has the name the compiled component gives it. For example, `0x10` is `16` and `10n` is `10`.
- 221b441: `rsvelte check` types a component outside runes mode, or one with `$$Events` or slots, as svelte2tsx's isomorphic component, so messages that print its type match svelte-check. A template `await` puts a component in runes mode, and an import can name a JavaScript component as a type.
- ad518d8: `rsvelte check` types a JavaScript component's props by the `JSDoc` comment before `$props()`, as svelte2tsx does. It now reports a wrong prop from an importer and a default of the wrong type.
- 2eeaef2: In `typecheck`, a regular expression with no closing slash now ends where TypeScript ends it, at the first unbalanced bracket of its line. The statements after it on that line, such as `$props()`, stay in the component.
- 79bddb2: Read `<!-->` as an open HTML comment and `/*/` in a tag as an open block comment, as Svelte does, instead of panicking.
- b592719: `compile` and `compileModule` now report acorn's error for `await` or `yield` as an arrow function's parameter, such as `(await) => 1`.
- 39d95b2: The compiler now reports a keyword used as a name, or written with an escape, in the official compiler's words. For example, `let await = 1` gives "Cannot use keyword 'await' outside an async function".
- 3069dfa: Reject a `$` name that a `var` declares again over a parameter, and report a `var` declared twice inside a function at its last declaration, as Svelte does.
- 4491a40: Format a block pattern with a `BigInt` key, such as `{#each xs as { 10n: a }}`, as prettier-plugin-svelte does, instead of refusing the file.
- 5a8666c: `format` sorts the classes of the Svelte attributes that `sortTailwindcss` names by a regular expression, as `prettier-plugin-tailwindcss` matches them, instead of reporting an error.
- 67333ae: Format a file with a typed `{@const}` that spans more than one line, keeping the tag as written, instead of refusing the file.
- f2a3985: Report a JavaScript error in a template expression such as `{delete x}` before an error the parser raises later in the component, as Svelte does.
- a3df8af: `svelte/no-dom-manipulating`, `svelte/require-store-reactive-access` and the rules that skip components now tell a component from an HTML element as Svelte does: `<Foo-bar>` is an HTML element, and `<Ärger>` and `<Foo.>` are components.
- a773ed0: Report an optional chain as the target of an assignment in Svelte's words: "Optional chaining cannot appear in left-hand side".
- c197977: `compile` and `compileModule` now name and place the identifier, as acorn does, when a `var` declares again a name a function declared, such as `function a() {} var { a } = {}`.
- 55ca8bc: The Svelte formatter no longer takes Prettier's `rangeStart` and `rangeEnd`, which oxfmt does not have either. `rsvelte format` never passed them on, so its output does not change.
- 15b4a10: `rsvelte format` formats Svelte files with `semi: false` and `singleQuote: true` instead of reporting an error.
- 689a5fa: Vue: an attribute name with a non-ASCII character no longer crashes the parser, and compiling it leaves the object key bare as `@vue/compiler-sfc` does (`ä: "1"`, not `"ä": "1"`).

## 0.3.0

### Minor Changes

- 0b08084: `format` is now oxfmt with a built-in Svelte formatter. It formats each file type that oxfmt formats in Rust, and it takes the options and the `.oxfmtrc.json` of oxfmt. It no longer reads `.prettierrc`, the `prettier` field of `package.json`, or the `svelte.format` and `typescript.format` options of `rsvelte.config`.
- aaf6775: New package `@rsvelte/eslint-plugin`, the counterpart of `eslint-plugin-oxlint`: it turns off each ESLint rule that `rsvelte lint` runs, so a project can run both. Each rule now has one of oxlint's categories.

### Patch Changes

- 0f52a42: `rsvelte typecheck` now checks a component whose script has a syntax error with its props and default export, as svelte-check does, instead of reporting "has no default export" at each import of it. A dependency component the check cannot project now reads its module script's exports, as a project component does.
- 176499f: A `10n` key in a `$props()` pattern no longer panics the client compiler. It names the prop by its decimal digits, as Svelte does.
- 997f3f9: Compile a snippet whose name starts with `$`, such as `{#snippet $s()}`, which panicked.

## 0.2.5

### Patch Changes

- 6fb6b25: `rsvelte typecheck` now checks a component whose script only TypeScript reads, such as a plain `<script>` declaring `let { n }: { n: number } = $props()`, with its props and default export, as svelte-check does.
- b468347: `compile` and `svelte/valid-compile` raise `props_illegal_name` for a `$$` key of `$props()` and a `$$` member of a rest prop, such as `rest.$$slots`, as Svelte does.
- 8410329: A content binding such as `bind:innerHTML` without a static `contenteditable` now raises `attribute_contenteditable_missing` or `attribute_contenteditable_dynamic` as Svelte does. The compiler used to refuse it as unsupported.
- 52a741c: `rsvelte format` names the `.editorconfig` property it refuses, such as `indent_size` or `max_line_length`, instead of the formatter option it maps to.
- 9150665: The suggestion of `svelte/no-add-event-listener` now finds the arguments after a `//` comment that a carriage return or a line separator ends, and after a byte order mark, as ESLint does.
- accd4b0: `svelte/no-useless-mustaches` now fixes a string literal that starts or ends with U+0085, as ESLint does.
  Numeric `svelte.config.js` keys such as `1e21` or `1e-7` now get the names JavaScript gives them.
- 9150665: `svelte/infinite-reactive-loop` and `svelte/no-immutable-reactive-statements` now read the `$:` statements of a component in source order, as ESLint does. When a `<script module>` with a `$:` statement came after the instance `<script>`, the first rule missed reports and the second reported statements that are reactive.
- 8b23a89: A number key in a `$props()` pattern with a rest element is now excluded from the rest as a number, as Svelte does, so the rest keeps that prop.
- 0eb266c: Name a reserved word written with escapes by its value, `The keyword 'let' is reserved`, as Svelte does.
- 017107d: Reject a `$` or `$`-prefixed name that a declaration tag or a declaration inside a template expression declares in runes mode, as Svelte does.

## 0.2.4

### Patch Changes

- 6b20383: `rsvelte format` now loads each option value as its formatter loads it, from a configuration or from `.editorconfig`. It leaves the files of a value the formatter refuses, such as `endOfLine: "auto"` under oxfmt. It refuses a `printWidth` or `tabWidth` out of range before writing any file.
- 209b3ca: Do not warn `element_implicitly_closed` about an element closed by an end tag that names the element a start tag closed before, as Svelte does.
- d217e69: The server output now renders a binding named after an inherited property, such as `bind:toString` on a `<div>`, as the attribute Svelte renders.
- 26a5293: A rest prop member that an assignment writes directly, such as the setter of `bind:checked={rest.c}`, now stays `rest.c` as Svelte compiles it instead of becoming `$$props.c`.
- 22f9760: `rsvelte typecheck` reports every file of the TypeScript program that svelte-check reports. This includes a file outside `include` that the project imports, such as a component of a workspace package linked into `node_modules`. It honors `skipLibCheck` as svelte-check does and prints a file outside the current directory with `../` as `tsc` does.

## 0.2.3

### Patch Changes

- fb3b328: Read `{let$: 1}`, `{constñ: 1}` and `{typeñ: 1}` as declaration tags of the wrong type, as Svelte does: a declaration keyword ends where an ASCII word ends.
- 4ed91f3: `rsvelte format` now formats the other files when it cannot read or honor one configuration. It leaves the files of that configuration, names it, and exits with 2.
- 8a3c481: A binding named after an inherited object property, such as `bind:toString` on a `<select>` with a dynamic `multiple`, now gets the same checks as any binding.
- 318cb91: A binding on an `<input>` whose `type` is not static text now raises `attribute_invalid_type` as Svelte does. The compiler used to refuse it as unsupported.
- 3c5a684: Lint reads `/* global */` and `/* globals */` comments, so `no-undef` and the rules that track globals see the names they declare or turn off.
- 89b4ef4: `svelte/no-immutable-reactive-statements` reads the type references of a reactive statement, so an undeclared type or a `typeof` of a reassigned variable makes the statement reactive as in eslint-plugin-svelte.
- a411f92: `rsvelte lint` prints the line and column `ESLint` prints for a file that starts with a byte order mark or uses `\r`, U+2028 or U+2029 line breaks. It prints a Svelte syntax error as `ESLint` does: the 0-based column and a `Parsing error: ` message with no rule.
- 0b5746f: Svelte constant folding converts strings such as `"0x+1"`, long hex strings and large `ToInt32` inputs as JavaScript does.

## 0.2.2

### Patch Changes

- 8a99b42: Read `as`, `then` and `catch` in a block tag as a prefix, so `{#each items asx}` reports `expected_whitespace` as Svelte does.
- f022127: Report `each_key_without_as` for a keyed `{#each}` block without `as` instead of crashing, and read an `{#each}` key with its types erased, as Svelte does.
- aacdd5a: Report `element_invalid_closing_tag_autoclosed` for an end tag of an element that a start tag already closed, as Svelte does.
- 9810d15: `rsvelte format` resolves the formatter options of each file as Prettier and oxfmt do: from the nearest configuration and `.editorconfig`. It ignores an unknown option with a warning, and an option that `rsvelte.config` gives a plugin replaces the project's.
- 507e702: `rsvelte lint` reads `compilerOptions.experimental.async` from `svelte.config.js`, so `svelte/valid-compile` no longer reports `experimental_async` for top-level `await` when the option is on.
- 5a1f605: Report a repeated attribute in a Vue template at the repeated attribute instead of at 1:1.

## 0.2.1

### Patch Changes

- c8116c2: Compile `bind:group` beside a `value` made of text and expressions, such as `value="{a}-{b}"`, instead of refusing it.
- ea61e22: `rsvelte typecheck` no longer reports a false "has no default export" at an import of a component whose script only TypeScript reads, such as a plain `<script>` with TypeScript syntax.
- 1db7820: An `{#each}` block without `as` now ends its expression where Svelte does, so a comment or a closing parenthesis after the expression is an error.
- c9c88b5: `rsvelte format` now takes the options of the nearest oxfmt or Prettier configuration, as the 0.2.0 notes announced; 0.2.0 shipped without this change and formatted with Prettier's defaults.
- cf93141: Inside a Git repository, `rsvelte lint` and `rsvelte format` read `.gitignore` files only up to the repository root, so an enclosing repository's no longer skip a nested project's files. Outside Git, `.gitignore` files still apply.
- 9893576: Compile `bind:focused` on `<svelte:window>` and `<svelte:document>` as Svelte does.
- cce073d: `svelte/no-navigation-without-resolve` accepts a link whose `href` an `{#each}` item takes from `resolve()` in a constant array or object literal.
- 050637e: `rsvelte lint` supports the `no-undef` rule for Svelte components.
- 4e358aa: Report `attribute_invalid_multiple` for a binding on a `<select>` with a dynamic `multiple` attribute, as Svelte does.
- dc51a86: The README says that `on:click`, `<slot>` and `createEventDispatcher` work as in the official compiler's runes mode, and that `typecheck` reports `$$props` and `$$restProps` as unknown names.
- d6270b1: The README states that rsvelte supports only Svelte 5 components in runes mode, and what each command does on a legacy component.
- e2b3c65: `rsvelte typecheck` reports the errors of the project's `tsconfig.json` and exits 1, as svelte-check does. Examples are an `include` that matches no file, an empty `files` and an unknown compiler option.
- 7154a25: A `<svelte:options>`, `<svelte:head>`, component or `<slot>` left open at the end of a file now raises `block_unclosed` like Svelte does. A regular element left open raises `element_unclosed`.

## 0.2.0

### Minor Changes

- 1b50998: `rsvelte format` takes the options of the nearest oxfmt or Prettier configuration unless `rsvelte.config` names them. It refuses a configuration it cannot honor and writes nothing. When the Svelte formatter cannot print an option yet, it leaves the Svelte files and exits with 2.
- 1b50998: `rsvelte lint` and `rsvelte format` skip the files that `.gitignore`, `.git/info/exclude` and `.ignore` exclude. `rsvelte format` also skips what `.prettierignore` lists. A `.gitignore` counts only inside a Git repository, and a file named on the command line is still read.

### Patch Changes

- 4f3a68e: `rsvelte typecheck` accepts `bind:this` on a generic component, as svelte-check does.
- afb93f4: `rsvelte typecheck` types the `load` functions and endpoints of SvelteKit files as svelte-check does, so their untyped parameters are no longer implicitly `any`. It also types form actions and the hooks files.
- 1b50998: `rsvelte typecheck` passes over a TypeScript older than 7.1 instead of stopping at it. When it finds no type checker, it prints the command that installs tsrs with the project's package manager.
- 656fa37: `rsvelte typecheck` no longer reports every file as outside `rootDir` (TS6059) in a project that sets `outDir` but not `rootDir`.
- c162947: `rsvelte lint` reports `@typescript-eslint/no-unused-vars` in TypeScript files as typescript-eslint does. Signature parameters, parameter properties and what an ambient context declares count as used, and a `typeof` does not.

## 0.1.0

- The first release: `rsvelte lint`, `rsvelte format` and `rsvelte typecheck`.
