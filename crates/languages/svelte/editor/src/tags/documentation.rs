//! The documentation of each block and tag, from the MIT-licensed `svelte-language-server`, whose
//! license is in `elements/vendor`.

pub(super) const AWAIT: &str = r"`{#await ...}`\
Await blocks allow you to branch on the three possible states of a Promise — pending, fulfilled or rejected.
#### Usage:
`{#await expression}...{:then name}...{:catch name}...{/await}`\
`{#await expression}...{:then name}...{/await}`\
`{#await expression then name}...{/await}`\
\
https://svelte.dev/docs/svelte/await
";

pub(super) const EACH: &str = r"`{#each ...}`\
Iterating over lists of values can be done with an each block.
#### Usage:
`{#each expression as name}...{/each}`\
`{#each expression as name, index}...{/each}`\
`{#each expression as name, index (key)}...{/each}`\
`{#each expression as name}...{:else}...{/each}`\
\
https://svelte.dev/docs/svelte/each
";

pub(super) const IF: &str = r"`{#if ...}`\
Content that is conditionally rendered can be wrapped in an if block.
#### Usage:
`{#if expression}...{/if}`\
`{#if expression}...{:else if expression}...{/if}`\
`{#if expression}...{:else}...{/if}`\
\
https://svelte.dev/docs/svelte/if
";

pub(super) const KEY: &str = r"`{#key expression}...{/key}`\
Key blocks destroy and recreate their contents when the value of an expression changes.\
This is useful if you want an element to play its transition whenever a value changes.\
When used around components, this will cause them to be reinstantiated and reinitialised.
#### Usage:
`{#key expression}...{/key}`\
\
https://svelte.dev/docs/svelte/key
";

pub(super) const SNIPPET: &str = r"`{#snippet identifier(parameter)}...{/snippet}`\
Snippets allow you to create reusable UI blocks you can render with the {@render ...} tag.
They also function as slot props for components.
#### Usage:
`{#snippet identifier(parameter)}...{/snippet}`\
\
https://svelte.dev/docs/svelte/snippet
";

pub(super) const RENDER: &str = r"`{@render ...}`\
Renders a snippet with the given parameters.
#### Usage:
`{@render identifier(parameter)}`\
\
https://svelte.dev/docs/svelte/@render
";

pub(super) const RAW_MARKUP: &str = r"`{@html ...}`\
In a text expression, characters like < and > are escaped; however, with HTML expressions, they're not.
The expression should be valid standalone HTML.
#### Caution
Svelte does not sanitize expressions before injecting HTML.
If the data comes from an untrusted source, you must sanitize it, or you are exposing your users to an XSS vulnerability.
#### Usage:
`{@html expression}`\
\
https://svelte.dev/docs/svelte/@html
";

pub(super) const DEBUG: &str = r"`{@debug ...}`\
Offers an alternative to `console.log(...)`.
It logs the values of specific variables whenever they change, and pauses code execution if you have devtools open.
It accepts a comma-separated list of variable names (not arbitrary expressions).
#### Usage:
`{@debug}`
`{@debug var1, var2, ..., varN}`\
\
https://svelte.dev/docs/svelte/@debug
";

pub(super) const CONST: &str = r"`{@const ...}`\
Defines a local constant\
#### Usage:
`{@const a = b + c}`\
\
https://svelte.dev/docs/svelte/@const
";

pub(super) const ATTACH: &str = r"`{@attach ...}`\
Defines an attachment that is attached to an element or component\
#### Usage:
`<div {@attach (node) => {...}}></div>`\
`<Component {@attach namedAttachment} />`\
\
https://svelte.dev/docs/svelte/@attach
";
