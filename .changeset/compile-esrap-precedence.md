---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`compile` places parentheses where svelte does, by svelte's precedence rules and not by the source. It wraps a function, class or object expression that it calls or reads from, such as `new (function () {})()` and `({}).x`. It wraps a unary or update expression after `await`, as in `await (-x)`, and it wraps every comma sequence. It drops the parentheses the source puts around a function where svelte drops them, so `(function () {})()` keeps one pair and `f((() => 1))` prints `f(() => 1)`.
