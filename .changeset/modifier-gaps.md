---
'@rsvelte/cli': patch
---

The compiler reads class member and parameter modifiers as svelte's reader does. A component's script takes `accessor` before a method, `declare` on a private field and the modifiers of a method's parameter. A `.svelte.ts` module keeps the body of a `declare` or `abstract` method and a constructor parameter property with `static`. A non-exported `declare class` is no longer refused.
