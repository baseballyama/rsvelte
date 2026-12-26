---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`compile` prints parentheses where svelte and TypeScript print them: a literal before a property access or call in parentheses, such as `("a").length`, a directive bare wherever it lands, and an optional chain joined to the next link after a type assertion around it is erased. `ts.compile` keeps a string statement as written, keeps the pair a comment needs after `return`, and puts a space before a tagged template's template.
