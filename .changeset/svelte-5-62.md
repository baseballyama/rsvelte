---
'@rsvelte/cli': minor
---

rsvelte now targets Svelte 5.62.0. The compiler and `rsvelte lint` give the deprecation warnings 5.62 adds. They cover actions, `class:` and `let:` directives, `{@const}` and `{@debug}`. They also cover `slot` attributes, `<svelte:fragment>` and `$$slots`. `on:` warns with 5.62's new messages. `$state(prop)` now proxies the prop's value whatever its default.
