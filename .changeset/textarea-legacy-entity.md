---
'@rsvelte/cli': patch
---

The text of a `<textarea>` in the AST that `parse` returns now decodes its character references by the rules of an attribute value, as svelte's parser does. So `&notit` stays as written.
