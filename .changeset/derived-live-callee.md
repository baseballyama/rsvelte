---
'@rsvelte/cli': patch
---

`$derived(read())` now calls the function that `read` holds at that time. Before, it kept the function `read` held at first, so an import that its module reassigns gave an old value.
