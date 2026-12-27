# Native TypeScript content mapper

This crate implements the external content mapper protocol used by native TypeScript 7.1.
It has no language parser and no type checker.

| API                                | Use                                                                             |
| ---------------------------------- | ------------------------------------------------------------------------------- |
| `write_mappings(mappings, output)` | Write copied byte ranges as native verbatim span tuples                         |
| `serve_precomputed()`              | Serve saved projections without parsing their original inputs again             |
| `serve_precomputed_or(missing)`    | Serve saved projections, and call `missing` for any other file or with no store |
| `declaration_beside(path)`         | The declaration beside a component, such as `C.svelte.d.ts`                     |

The protocol uses UTF-8 byte positions. Native TypeScript converts positions for its API
and editor features. Synthesized gaps have no original range. The mapper writes a copy's end
as no point mapping, and an empty atom of an empty original as one, where a fix may insert. It
decodes JSON input into typed records and writes output with the kernel's streaming writer.

`rsvelte-typescript-content-mapper` serves precomputed projections. The project's
`contentMappers[].options.projections` names one store file. Its `files` object holds a
projection for each filename the checker reads: `source`, `text`, `extension` (the virtual
one, such as `.ts`) and `mappings`. Each tuple is
`[virtualStart, virtualLength, originalStart, originalLength, kind]`. The mapper reads a store
once for each distinct `options`, so a host that rewrites a store also changes another option.
The original content must equal `source`. Native TypeScript removes a leading byte order mark
before it sends the content, so `source` and the mappings count from after it. Native TypeScript
validates ranges and verbatim text, and stops using a mapper after five failed transforms.

`contentMappers[].options.declared` lists extensions, such as `.svelte`. When the store does not
hold a file with such an extension and `C.svelte.d.ts` or `C.d.svelte.ts` is beside it, the mapper
serves the exports of that declaration.

```sh
cargo install --path crates/languages/typescript/content_mapper
```

The mapper package declares `typescript.contentMapper.exec` in its `package.json`.
The project selects that package and its input extensions through top-level `contentMappers`.
Native TypeScript requires `--runExternalCode` for CLI use, or `runExternalCode: true`
for its native API. The fixture tools pin `7.1.2`.
