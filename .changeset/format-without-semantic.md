---
'@rsvelte/cli': patch
---

`rsvelte format` is faster. It no longer analyzes the scopes and bindings of a whole component. It checks each script and each template expression alone for the errors Prettier's parsers throw, as prettier-plugin-svelte and Svelte's parser read them.
