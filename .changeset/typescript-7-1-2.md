---
'@rsvelte/cli': patch
---

`rsvelte typecheck` runs TypeScript 7.1.2. It does not report TS18125, which TypeScript 7.1.2 reports where a component's declaration output would be in a package of another module format, since the check writes no output.
