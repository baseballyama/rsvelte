---
'@rsvelte/cli': patch
---

The compiler now rejects a value given to an `accessor` field in an ambient class, such as `declare class C { accessor x = 1; }`, as Svelte does.
