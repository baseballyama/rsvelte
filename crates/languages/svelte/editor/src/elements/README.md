Data printed from the MIT-licensed svelte-language-server and vscode-html-languageservice.
`data.rs` holds the elements, attributes and values the server's HTML data describes
(`svelteHtmlDataProvider`), the parts of the documentation it shows for each, and the character
references the language service names. Its first line names the versions, which a test compares
with `tools/oracle/package.json`.

vscode-html-languageservice takes the descriptions from the HTML 5.1 W3C Working Draft and from
[MDN Web Docs](https://developer.mozilla.org/), by Mozilla Contributors, licensed under
[CC BY-SA 2.5](https://creativecommons.org/licenses/by-sa/2.5/).

Regenerate with `mise exec -- node tools/oracle/oracle.ts html-data`.
