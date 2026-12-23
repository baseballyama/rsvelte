# Package versus svelte

Times `compile` and `parse` of `@rsvelte/rsvelte/compiler` against `svelte/compiler`, as an app
calls them from JavaScript. The package runs over the native addon and over the WebAssembly
module, so the times include the transfer of each result into JavaScript objects. All three arms
run in one Node process, on one thread, over the same components.

| Arm         | What it calls                                                      |
| ----------- | ------------------------------------------------------------------ |
| svelte      | The `svelte/compiler` module that `apps/rsvelte` installs          |
| addon       | `apps/rsvelte/compiler-api.js` over the addon that `--addon` names |
| WebAssembly | The same API over `apps/rsvelte/generated/wasm/`                   |

- `compile` takes `filename: 'App.svelte'`; `parse` takes `modern: true`.
- `--every 10` takes one in ten of the corpus's components. Every arm leaves out a component that
  any arm rejects.
- Each task runs one round to warm up, then `--rounds` rounds, and prints the median. The arms take
  turns in each round.

Build both bindings in release mode first, from the repository root:

```sh
cargo build --release -p rsvelte_node
node apps/rsvelte/scripts/generate.ts
node tools/performance/workloads/package-versus-svelte/run.ts --addon target/release/librsvelte_node.dylib
```

On Linux the addon is `librsvelte_node.so`. The report names the tree, svelte's version and the
number of components measured.
