---
'@rsvelte/cli': patch
---

`rsvelte typecheck` constructs a class component with `new C({ target, props })`, as svelte2tsx does, so a generic constructor infers its generics from the props. A snippet passed to such a component, such as `{#snippet children(field)}` under `@tanstack/svelte-form`'s `form.Field`, no longer reports its parameters as implicitly `any`.
