---
'@rsvelte/cli': minor
---

rsvelte now targets Svelte 5.62.0. The compiler and `rsvelte lint` give 5.62's deprecation warnings for actions, `class:` directives, `{@const}`, `{@debug}`, `let:` directives, `slot` attributes, `<svelte:fragment>` and `$$slots`, and its new `on:` messages. `$state(prop)` now proxies the prop's value whatever its default.
