---
'@rsvelte/cli': patch
---

`rsvelte typecheck` types the instance `bind:this` assigns from a component as svelte-check does, a `SvelteComponent` with the component's exports, so a variable typed `SvelteComponent` accepts it.
