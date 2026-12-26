---
'@rsvelte/cli': patch
---

A `.svelte.ts` module with a decorator or an `accessor` field now fails as Svelte does, since TypeScript's emit keeps them and Svelte's parser does not read them. rsvelte now also drops a decorator on a constructor, as TypeScript's emit does.
