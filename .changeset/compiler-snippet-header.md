---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

The compiler reads a snippet's parameters and type parameters with the JavaScript parser, as Svelte 5.62 does. A parenthesis or an angle bracket inside a string, a template, a regular expression or a comment no longer ends the list, so `{#snippet row(a = ')')}` compiles. A list that runs to the end of the input reports `unexpected_eof`.
