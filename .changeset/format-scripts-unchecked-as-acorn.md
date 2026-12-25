---
'@rsvelte/cli': patch
---

`rsvelte format` formats Svelte files a little faster. It no longer checks each script the way Svelte's parser reads it, since Prettier's Svelte plugin takes the scripts out before Svelte parses a component. The output and the files it refuses do not change.
