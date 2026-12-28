---
'@rsvelte/cli': patch
---

On Linux and macOS, `rsvelte` works in a child process and exits once the child has written its output. The shell then does not wait while the kernel frees the child's memory. Set `RSVELTE_NO_FORK` to run in one process.
