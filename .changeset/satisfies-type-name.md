---
'@rsvelte/cli': patch
---

A component's TypeScript script rejects `type as = …` and `type satisfies = …` as svelte does, since its parser reads `as` and `satisfies` there as operators.
