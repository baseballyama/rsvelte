---
'@rsvelte/cli': patch
---

`rsvelte compile` calls a `$derived` and reads a `$store` in a `class:` or `style:` shorthand in its server output, as Svelte does, instead of passing the function or an unbound name.
