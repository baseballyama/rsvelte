---
'@rsvelte/cli': patch
---

In the AST that `parse` returns, the text of a `<textarea>` now decodes its character references as svelte's parser does, by the rules of an attribute value: `&notit` stays as written.
