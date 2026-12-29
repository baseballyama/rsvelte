---
'@rsvelte/cli': patch
---

In the AST that `parse` returns, a script now takes only its own comments, as svelte's parser does. A comment in `<script module>` or in the markup no longer attaches to the instance script. An HTML comment before one script no longer leads the program of a later script.
