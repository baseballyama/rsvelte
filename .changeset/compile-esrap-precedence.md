---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`compile` wraps a function, class or object expression in parentheses where svelte does, such as `new (function () {})()` and `({}).x`. It also wraps a unary or update expression after `await`, as in `await (-x)`.
