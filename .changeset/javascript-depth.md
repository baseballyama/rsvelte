---
'@rsvelte/cli': patch
---

`rsvelte typecheck` no longer checks a JavaScript component of a package that TypeScript finds beyond `maxNodeModuleJsDepth`, as svelte-check does not.
