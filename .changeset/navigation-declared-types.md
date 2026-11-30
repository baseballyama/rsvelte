---
'@rsvelte/cli': patch
---

`svelte/no-navigation-without-resolve` accepts a link to a value whose declared type is `ResolvedPathname` from `$app/types`, as eslint-plugin-svelte does with type information. The rule reads the annotation in the component or in a module it imports. It finds that module through `tsconfig.json` `paths` such as `$lib`, package `imports` such as `#lib`, or a relative path.
