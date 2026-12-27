---
'@rsvelte/cli': patch
---

Import aliases now compile as svelte compiles them. In a `.svelte.ts` module, a type-only alias inside a namespace compiles, and a reference to an exported alias goes through the namespace. An `export import` exported again is a duplicate export. In `<script module>`, exporting an alias is `export_undefined`.
