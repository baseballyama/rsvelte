---
'@rsvelte/cli': patch
---

`rsvelte format` now fails with Svelte's parse error when a template expression holds JavaScript that Svelte's parser rejects, such as U+0085 between tokens or an octal number, as prettier-plugin-svelte does. It formatted the first and refused the second before.
