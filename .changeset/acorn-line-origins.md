---
'@rsvelte/cli': patch
---

In the AST that `parse` returns, the `loc` of JavaScript now counts lines as svelte's parser does when a component has a `\r`, U+2028 or U+2029 line break: a template expression counts only the breaks from where its parse starts on its line, and a script counts only the `\n` before it.
