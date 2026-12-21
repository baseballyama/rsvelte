---
'@rsvelte/cli': patch
---

TypeScript emit now writes the second dot after an integer that a private field access follows, as in `1..#p`. Before, it wrote `1.#p`, which does not parse.
