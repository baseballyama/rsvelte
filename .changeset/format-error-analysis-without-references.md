---
'@rsvelte/cli': patch
---

`rsvelte format` formats Svelte files a little faster. It checks each script and template expression for the errors Prettier's parsers throw. That check no longer records each place a script reads or writes a name, since none of those errors needs it. The output does not change.
