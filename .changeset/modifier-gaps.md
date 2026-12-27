---
'@rsvelte/cli': patch
---

The compiler reads class member and parameter modifiers as the reader svelte meets does: a component's script takes `accessor` before a method, `declare` on a private field and the modifiers of a method's parameter, a `.svelte.ts` module keeps a `declare` or `abstract` method's body and a constructor parameter property with `static`, and a non-exported `declare class` is no longer refused.
