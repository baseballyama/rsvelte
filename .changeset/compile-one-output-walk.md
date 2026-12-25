---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`compile` walks the output once, not twice, for a TypeScript component with a directive whose name maps to no source location. That is a shorthand `bind:`, `class:` or `style:` directive, or a `use:`, transition or `animate:` directive.
