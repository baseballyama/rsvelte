// Writes what the playground loads into generated/ (ignored by Git): the browser build and the types
// of Svelte. Run from apps/site: `node scripts/generate.ts`. dev, check, test and build run it first.

import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { bundleRuntime, svelteDeclarations } from './runtime.ts';

const out = path.resolve(import.meta.dirname, '../generated');
rmSync(out, { recursive: true, force: true });
mkdirSync(out);
writeFileSync(path.join(out, 'runtime.json'), JSON.stringify(await bundleRuntime()));
writeFileSync(path.join(out, 'declarations.json'), JSON.stringify(svelteDeclarations()));
