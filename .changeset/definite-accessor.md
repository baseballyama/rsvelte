---
'@rsvelte/cli': patch
---

`parse` now reads an `accessor` property with a definite assignment assertion, such as `static accessor z!: number`, as svelte's parser does. `compile` refuses it as `typescript_invalid_feature`, the error svelte gives for any `accessor` property.
