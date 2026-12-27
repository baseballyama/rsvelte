---
'@rsvelte/cli': patch
'@rsvelte/rsvelte': patch
---

`compile` writes a `<select>` as svelte 5.63 does. The client template holds `multiple` when the element has a spread or a dynamic `multiple`, which `$.set_multiple` then applies. A `bind:value` on a `<select>` and a `bind:group` keep the selected values in state through `$.proxy_selection`. On the server, the hydration marker at the end of an `<optgroup>` or `<select>` with rich content is `<!---->`. A checkbox with `bind:group` also renders there when the bound value is `undefined`.
