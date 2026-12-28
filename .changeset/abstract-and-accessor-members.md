---
'@rsvelte/cli': patch
---

In the AST that `parse` returns, an `abstract` class member and an `accessor` property now take svelte's shape. Each is a `MethodDefinition` or `PropertyDefinition` with `abstract: true` or `accessor: true`, not a node of its own type.
