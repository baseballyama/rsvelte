---
'@rsvelte/cli': patch
'rsvelte': patch
---

`rsvelte lsp` shows the types of `{#each}` items, event parameters and component props. It showed `any` for them, because the checker did not read the declarations `rsvelte typecheck` adds. Going to the definition of a component opens its file. Completion and hover name a component `Button`, not `Button__SvelteComponent_`.
