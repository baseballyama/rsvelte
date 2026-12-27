# Vendored data

`known_properties.rs` is `data/all.json` of
[known-css-properties](https://github.com/known-css-properties/known-css-properties)
(MIT, see `LICENSE.known-css-properties.md`), the list `eslint-plugin-svelte` checks style
directives against, sorted and deduplicated. Its first line names the version.

Regenerate with `mise exec -- node tools/oracle/oracle.ts known-properties`.
