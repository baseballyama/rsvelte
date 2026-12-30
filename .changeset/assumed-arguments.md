---
'@rsvelte/cli': patch
---

Scope the elements that the inner `:has(...)`, `:is(...)` and `:not(...)` of an `:is(...)` or `:where(...)` argument select, when the rule stays although the argument matches no element of the component. In `.c:is(.f .c:has(+ .d))` with no `.f` around `.c`, the `.d` element lost its class.
