---
'@rsvelte/cli': patch
---

`compile` in `@rsvelte/rsvelte/compiler` takes `customElement` and `cssHash`, with what `svelte/compiler` takes for each. A custom element may now use `<slot>` beside `{@render}`. `custom_element_props_identifier` covers the type annotation, and `customElement={null}` no longer makes a component a custom element in warnings.
