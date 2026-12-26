import type { Finding } from './check.d.ts';

export type { Finding, Position } from './check.d.ts';

/**
 * Type checks a project held in memory, in a browser, and resolves to what `rsvelte typecheck`
 * reports in each file: TypeScript's errors and the Svelte compiler's errors and warnings.
 *
 * `files` are texts by absolute path, such as `/src/App.svelte`. It holds the project's files, its
 * `/tsconfig.json` if it has one, and the declarations of its packages in `/node_modules`, with
 * svelte's `package.json` and `.d.ts` files. The check runs on the calling thread, so call it in a
 * worker. It needs the package `@tsrs/wasm`.
 *
 * It rejects when the configuration has an error and when `files` lacks svelte's types. While a
 * script has a syntax error, TypeScript reports only the syntax errors.
 */
export function checkFiles(files: Record<string, string>): Promise<Record<string, Finding[]>>;
