# @rsvelte/rsvelte

The JavaScript API of rsvelte and the `rsvelte` command, over a native addon built from Rust.
This release is experimental.

```sh
npm install --save-dev @rsvelte/rsvelte
```

- `@rsvelte/rsvelte/compiler` has the API of `svelte/compiler`. In a browser, or where the addon
  does not load, it runs WebAssembly. It throws on an option it does not support.
- `@rsvelte/rsvelte/format` has `format(fileName, sourceText, options)`, as oxfmt's `format()`.
- `@rsvelte/rsvelte/lint` has `lint(fileName, sourceText, config)`, which lints one file as
  `rsvelte lint --format json` does.
- `rsvelte` is the command of [`@rsvelte/cli`](https://www.npmjs.com/package/@rsvelte/cli).

npm installs the addon for the machine, such as `@rsvelte/rsvelte-linux-x64-gnu`, as an optional
dependency.
