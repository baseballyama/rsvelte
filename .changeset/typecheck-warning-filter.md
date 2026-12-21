---
'@rsvelte/cli': patch
---

`rsvelte typecheck` and `rsvelte lint` apply the `compilerOptions.warningFilter` of `svelte.config.*` when it compares the warning's `code` or `message` with strings, such as `(w) => !w.code.startsWith('a11y')`.
