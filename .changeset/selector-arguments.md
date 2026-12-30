---
'@rsvelte/cli': patch
---

Mark the arguments of `:is(...)`, `:where(...)`, `:has(...)` and `:not(...)` as svelte does. An argument that rsvelte never compares with an element now gets the comment and the `css_unused_selector` warning that svelte gives it. An argument that matched keeps its scope inside a selector that did not. Nested selectors over deeply nested elements no longer take a time that multiplies with every level.
