---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

The compiler reads U+2028, U+00A0, the byte order mark and the other spaces of JavaScript's `\s` as whitespace in a `<style>`, as Svelte does. It used to reject such a sheet or read the space as part of a name. A declaration value that holds a character from U+0080 to U+009F no longer crashes the compiler.
