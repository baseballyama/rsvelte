---
'@rsvelte/cli': patch
---

The compiler writes state, a prop or a store through a TypeScript assertion, such as `count!++` or `(count as number) = 1`, as svelte does. Before, it panicked.
