---
'@rsvelte/cli': patch
---

`compile` accepts the class modifier orders svelte accepts, such as `abstract protected`. `compileModule` accepts TypeScript modifiers in any order, since erasing the types removes them.
