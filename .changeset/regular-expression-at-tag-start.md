---
'@rsvelte/cli': patch
---

`rsvelte format` no longer breaks a tag in the markup whose code starts with a regular expression, such as `{(/a/).source}`. It printed `{/a/.source}`, which Svelte reads as a block's closing tag. Such code now prints in parentheses: `{(/a/.source)}`. In attribute values and block heads, where a `/` is code, the parentheses still go. The output of prettier-plugin-svelte does not compile, because it drops them everywhere.
