---
'@rsvelte/cli': patch
---

The loose `parse` gives up on a TypeScript expression that oxc cannot finish, such as `(a /* c */` followed by a new line and `as T)`. It now keeps the comments read before it stopped, as svelte does.
