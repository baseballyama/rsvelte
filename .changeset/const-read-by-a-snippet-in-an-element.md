---
'@rsvelte/cli': patch
'@rsvelte/rsvelte': patch
---

`compile` no longer reports `const_tag_invalid_reference` for a snippet inside an element or a block in a component's content. Such a snippet stays in the content and reads its `{const}` and `{@const}` declarations, as in svelte's output. The error is now raised for every snippet inside a snippet that sits directly in the component, such as one in another component or in a boundary. There, too, svelte's output throws.
