---
'@rsvelte/cli': patch
---

`format` keeps a script inside an element, such as one in `<svelte:head>` or `{#if}`, as written where prettier-plugin-svelte keeps it. Before, it refused the file, or formatted code that Prettier's parser rejects. It also formats a script with a trailing comma after a rest element, and `lint` runs its rules on one.
