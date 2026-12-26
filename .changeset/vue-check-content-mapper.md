---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

The Vue type check reads each component through the content mapper, as `vue-tsc` reads it through its language plugin. A project check now selects the `.vue` files its `tsconfig.json` includes. The check reads a JavaScript component as JavaScript: an import of one reports TS7016 without `allowJs`, and reads its typed default export with it.
