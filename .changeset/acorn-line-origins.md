---
'@rsvelte/cli': patch
---

In the AST that `parse` returns, the `loc` of JavaScript now counts lines as svelte's parser does around a `\r`, U+2028 or U+2029 line break. A template expression counts only the breaks after its parse starts, and a script counts only each `\n` before it.
