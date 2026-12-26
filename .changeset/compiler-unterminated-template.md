---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

The compiler reports a template literal that never closes where Svelte does. The error now points one character after the `` ` `` or `}` where the unfinished part starts.
