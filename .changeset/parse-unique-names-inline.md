---
'@rsvelte/cli': patch
---

Parsing a Svelte component is a little faster: the check for an attribute given twice keeps a tag's first eight names in place instead of hashing them.
