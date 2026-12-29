---
'@rsvelte/cli': patch
'@rsvelte/rsvelte': patch
---

A TypeScript function without a body, such as `declare function f(): void`, no longer clashes with another declaration of its name, as in svelte's parser.
