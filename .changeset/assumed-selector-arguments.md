---
'@rsvelte/cli': patch
---

Give the scoping class to the elements that a `:not(...)` or `:has(...)` selects inside an argument such as `.a:is(.b .a:not(.c .d))`, as svelte does.
