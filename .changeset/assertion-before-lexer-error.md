---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`compile` reports `expected_token` at an `as` or `satisfies` in a JavaScript template expression that a lexer error follows, as svelte does, instead of the lexer error.

`lint` reports typescript-eslint's parsing error for a stray decorator or modifier, a field named `constructor`, an optional chain's tagged template and a dynamic import with three arguments.

`format` keeps such a script as written, as Prettier does.
