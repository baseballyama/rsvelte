---
'@rsvelte/cli': patch
---

`rsvelte compile` of a TypeScript file writes `(x?.y as any)?.()` as `x?.y?.()`, as TypeScript does. There and in a `.svelte.ts` module, `(1 as any).x` becomes `1..x`.
