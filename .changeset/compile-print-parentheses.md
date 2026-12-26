---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`compile` prints parentheses where svelte prints them. A literal before a property access or call gets a pair, such as `("a").length`. A directive prints bare wherever it lands. Erasing a type assertion around an optional chain joins the chain to the link after it. `ts.compile` keeps a string statement as written, keeps the pair a comment needs after `return`, and puts a space before a tagged template's template.
