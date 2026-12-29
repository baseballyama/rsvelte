---
'@rsvelte/cli': patch
---

`parse` and `compile` now end a template expression before every arrow svelte does not take, and report the same error. A head with type parameters is one, such as `<T>(a: T)` before a line break and `=> a`. So are `(this: T)` and `(a?)` there. The head may end a longer expression, such as `x, (a: T)` or `x + (a: T)`. It may come after `async` and a line break, and the arrow may have no body. The loose parser now fails there too, as svelte's does.

A comma after the last type argument, as in `f<T,>(a)`, now parses. `{#each x as T, b +}` now fails where svelte does.
