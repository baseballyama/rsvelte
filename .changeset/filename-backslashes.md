---
'@rsvelte/cli': patch
---

`compile` now reads a `filename` written with backslashes as svelte does. The scope class, the `<svelte:head>` hash and each diagnostic's `filename` come from the name with forward slashes, so a Windows path gives the same class as one with forward slashes. `rootDir` now strips a backslash path too.
