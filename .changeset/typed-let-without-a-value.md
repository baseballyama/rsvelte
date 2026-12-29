---
'@rsvelte/cli': patch
---

`format` formats a component with a typed `{let}` that has no value, such as `{let picked: string | undefined}`. Before, it refused the file.
