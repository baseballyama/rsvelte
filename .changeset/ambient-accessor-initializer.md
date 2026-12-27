---
'@rsvelte/cli': patch
---

The compiler now rejects an accessor's initializer in an ambient class, such as `declare class C { accessor x = 1; }`, as Svelte does.
