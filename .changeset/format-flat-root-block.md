---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`rsvelte format` now keeps a block that is a component's only markup on one line where it fits, such as `{#if open} <p>open</p> {/if}`, as prettier-plugin-svelte does.
