---
'@rsvelte/cli': minor
'rsvelte': minor
---

`rsvelte lsp` now answers `$/getComponentReferences` with the imports of a component in the workspace and the places that use them, from the type checker. The Visual Studio Code extension's "rsvelte: Find the places that use this component" lists them.
