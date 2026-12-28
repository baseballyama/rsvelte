---
'@rsvelte/cli': patch
---

`parse` and `compile` now accept a definite assignment assertion wherever svelte's parser does, such as `static y!: number` or `declare let a!: number`. An `accessor` property with one now parses. `compile` refuses it as `typescript_invalid_feature`, the error svelte gives for any `accessor` property.
