---
'@rsvelte/cli': patch
---

`rsvelte compile` raises Svelte's error for `<svelte:element>` with no `this` or a bare `this`, for `let:` on an element that cannot take it, and for `bind:group` on a snippet parameter. Before, it raised a different error or refused the file as unsupported.
