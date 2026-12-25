---
'@rsvelte/cli': patch
'@rsvelte/rsvelte': patch
---

`rsvelte format` and `rsvelte lint` are faster. The release builds the programs and the addon for Node with profile-guided optimization, trained on format, lint and typecheck.
