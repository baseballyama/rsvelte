---
'@rsvelte/cli': patch
---

`compileModule` now rejects `export default name` in a `.svelte.js` module when `name` holds `$derived` state or state the module reassigns, as svelte does.
