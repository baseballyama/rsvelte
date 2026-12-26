import * as compiler from '@rsvelte/rsvelte/compiler';
import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';
import { highlight } from './scripts/highlight.ts';

export default defineConfig({
	// The playground's worker loads WebAssembly, which needs a module.
	worker: { format: 'es' },
	// They find their WebAssembly beside their own files.
	optimizeDeps: { exclude: ['@rsvelte/rsvelte', '@tsrs/wasm'] },
	plugins: [
		sveltekit({
			adapter: adapter(),
			compiler,
			compilerOptions: { runes: true },
			preprocess: [highlight()],
			// GitHub Pages serves the site below /rsvelte (PAGES=1); a local build serves it at the root.
			paths: { base: process.env.PAGES === '1' ? '/rsvelte' : '' },
		}),
	],
});
