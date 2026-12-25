---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

The compiler reports a template literal that never closes where Svelte does: at the first character after the `` ` `` or `}` that opens the unclosed part, not at that character itself.
