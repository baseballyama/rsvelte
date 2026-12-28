---
'@rsvelte/cli': patch
---

On Linux, `rsvelte` exits without waiting for the kernel to free its memory: a child that shares the memory frees it after the run has exited. Set `RSVELTE_NO_HANDOFF` to free it before exiting.
