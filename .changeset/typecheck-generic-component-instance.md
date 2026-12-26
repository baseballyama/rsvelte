---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`rsvelte typecheck` gives a generic component the constructor svelte-check gives it, which makes a `SvelteComponent`. TypeScript now infers the props of `render(GenericComponent, { ... })` from `@testing-library/svelte`, where it reported TS7006 before.
