---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`rsvelte typecheck` checks the Vue components of a project that installs `vue`, as `vue-tsc` does, with nothing to configure. The `vue` option of `vue.check` now defaults to the project's package.
