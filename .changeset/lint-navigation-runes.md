---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`svelte/no-navigation-without-resolve` no longer reports a safe link read from an array or object that the component also gives to a rune, as in `let team = $state(data.teams[0])`. The same holds for an object whose snippet it renders, as in `{@render item.icon?.()}`.
