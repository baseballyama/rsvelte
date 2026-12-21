---
'@rsvelte/cli': patch
---

`rsvelte typecheck` compiles each component with `compilerOptions.runes` and `compilerOptions.experimental.async` from the nearest `svelte.config.*`, as svelte-check does. An `await` in a project that turns on `experimental.async` is then no error.
