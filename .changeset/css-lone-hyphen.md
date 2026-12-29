---
'@rsvelte/cli': patch
---

`format` no longer panics on a `<style>` with a class name such as `.-1a`. It keeps that style sheet as written.
