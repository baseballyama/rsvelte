---
'@rsvelte/cli': patch
---

In the AST that `parse` returns, a class method with type parameters now holds them on its `MethodDefinition`, as svelte's parser does. The function of a generic method in a class or an object now starts at its parameters.
