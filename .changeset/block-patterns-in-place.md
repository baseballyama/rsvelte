---
'@rsvelte/cli': patch
---

`rsvelte compile` and `parse` read the pattern of an `{#each}`, `{:then}`, `{:catch}` or `{@const}` to where its syntax ends, as Svelte does.
A regular expression such as `/[}]/`, a comment or a type that holds a bracket or a quote no longer ends the pattern.
A comment after a pattern or a snippet's parameters is an error, as in Svelte.
A `super` in a snippet parameter's default is an error instead of a crash.
