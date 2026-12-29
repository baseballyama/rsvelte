---
'@rsvelte/cli': patch
---

`parse` now keeps a comment after a type parameter's name, as in `<T /* c */ extends U>`, and gives a comment beside a type in parentheses to the parentheses, as svelte does.
