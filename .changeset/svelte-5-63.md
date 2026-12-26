---
'@rsvelte/cli': minor
'@rsvelte/rsvelte': minor
---

rsvelte now targets Svelte 5.63.0. The compiler reads the new `$state.deep` and `$derived.deep` runes, evaluates a destructuring pattern from left to right, and binds `focused` on `<svelte:window>`, `<svelte:document>` and `<svelte:body>`. It rejects `await` in the binding pattern of a block or a derived. `rsvelte lint` and the compiler warn about `<audio>` and `<video>` that start by themselves with sound.
