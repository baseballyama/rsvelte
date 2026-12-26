---
'@rsvelte/cli': patch
---

Every `rsvelte` command starts and exits faster. It now manages memory with the same library version as oxfmt, which does not hand memory back when the process ends.
