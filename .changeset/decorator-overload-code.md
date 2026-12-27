---
'@rsvelte/cli': patch
---

A decorator on a method overload or an abstract method is now `typescript_invalid_feature` in a component, as in svelte. A `.svelte.ts` module compiles it, since TypeScript's emit drops the member.
