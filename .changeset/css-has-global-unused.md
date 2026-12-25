---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

A `:has(...)` that holds only `:global(...)` selectors, such as `.a:has(:global(.b))`, now counts as used when its element has no element inside it, as in Svelte. It no longer gets the `css_unused_selector` warning.
