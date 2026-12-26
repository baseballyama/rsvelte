---
'@rsvelte/cli': patch
---

`compile` accepts the class modifier orders svelte accepts, such as `abstract protected` in a component, and `compileModule` accepts TypeScript modifiers in any order in a `.svelte.ts` module, since TypeScript's emit removes them.
