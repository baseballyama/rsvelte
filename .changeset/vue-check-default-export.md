---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

A TypeScript import of a Vue component with a TypeScript `<script setup>` now reads the component's default export, as `vue-tsc` does. It no longer reports that the component is not a module. `vue-tsc` exports a generic component differently, and so it does with the macros `defineEmits`, `defineExpose`, `defineModel` and `defineSlots`. The type check does not support those components yet.
