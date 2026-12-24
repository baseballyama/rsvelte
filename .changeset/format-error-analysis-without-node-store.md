---
'@rsvelte/cli': patch
---

`rsvelte format` formats Svelte files a little faster. It checks each script and template expression for the errors Prettier's parsers throw without first building a table of every node, which only a part with such an error needs. Reading a Svelte file also copies the tokens of its scripts and expressions with less work. The output does not change.
