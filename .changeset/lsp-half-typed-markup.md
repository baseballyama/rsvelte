---
'@rsvelte/cli': patch
'rsvelte': patch
---

`rsvelte lsp` completes in markup that does not parse yet, such as `{user.}`, `{}` or `<Butt`. Before, one unfinished tag or expression stopped the completions from TypeScript in the whole markup.
