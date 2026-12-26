---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`typecheck` no longer runs the content mappers that the project's `tsconfig.json` names or inherits, such as the `@sveltejs/ts-content-mapper` that svelte-check needs with TypeScript 7.1. A project with that setting was slow to check, because the mapper read each component a second time.
