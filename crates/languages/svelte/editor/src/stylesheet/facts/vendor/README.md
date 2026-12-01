Data printed from the MIT-licensed `vscode-css-languageservice`, as the `svelte-language-server`
the oracle installs uses it. `data.rs` holds the properties and at-rules its CSS data describes, the
parts of the documentation hover shows for each, and the names of the pseudo-elements it knows. Its
first line names the versions, which a test compares with `tools/oracle/package.json`.

The language service takes the descriptions from the Web Docs of the Mozilla Developer Network, by
Mozilla Contributors, licensed under
[CC BY-SA 2.5](https://creativecommons.org/licenses/by-sa/2.5/).

Regenerate with `node tools/oracle/oracle.ts stylesheet-data`.
