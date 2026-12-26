---
'@rsvelte/cli': patch
'@rsvelte/rsvelte': patch
---

`compile` no longer reports `const_tag_invalid_reference` for a snippet inside an element or a block in a component's content. Such a snippet stays in the content and reads its `{const}` and `{@const}` declarations, as in svelte's output. A snippet directly inside the component, or a snippet within one, still gets the error.
