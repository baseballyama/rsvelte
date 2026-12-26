---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`lint` and `typecheck` use less memory. On Linux, `lint` no longer asks for 2 MB pages: on 16 threads it held 57 MiB instead of 225 MiB for `shadcn-svelte`. `typecheck` now starts at most 2 type checker processes instead of 4, which took about 40% off its peak. To use more, set `processes` in the options of `typescript.check`.
