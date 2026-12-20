---
'@rsvelte/cli': patch
---

`rsvelte format` no longer breaks an attribute value written in single quotes that holds a `"`, such as `title='say "hi" {b}'`. It prints the value in double quotes as before and writes each `"` of its text as `&quot;`, which Svelte reads back as `"`. prettier-plugin-svelte prints the `"` bare, so its output does not compile.
