---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`rsvelte format` now keeps two empty lines that prettier-plugin-svelte prints. One follows a text that `<!-- prettier-ignore -->` keeps before an element. The other fills a branch that holds only a space, as in `{:else} {/each}`.
