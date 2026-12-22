---
'@rsvelte/cli': minor
'rsvelte': minor
---

`rsvelte lsp` now answers `$/getFileReferences` with the imports, exports and `import()` calls in the workspace that name a file, and the Visual Studio Code extension's "rsvelte: Find the places that import this file" lists them.
