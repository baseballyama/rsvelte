---
'@rsvelte/cli': patch
---

`rsvelte typecheck` moves a top-level snippet into the module script when the component has no instance script, as svelte2tsx does, so `<script module>` can reference a snippet that uses its own declarations. The `@storybook/addon-svelte-csf` pattern `defineMeta({ render: template })` no longer reports TS2304.
