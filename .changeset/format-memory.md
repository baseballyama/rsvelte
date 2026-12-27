---
'@rsvelte/cli': patch
---

`rsvelte format` uses half the memory on Linux: 13 MB instead of 28 MB for 1,681 components on 16 threads. `rsvelte lint` uses less memory too, and is up to 7% slower on one thread.
