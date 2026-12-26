import { defineConfig } from 'oxlint';

export default defineConfig({
	plugins: ['typescript', 'unicorn', 'oxc', 'import', 'node', 'promise'],
	categories: { correctness: 'error', suspicious: 'error', perf: 'error' },
	env: { node: true, browser: true, es2026: true },
	rules: {
		// Stylesheets are imported for their side effect.
		'import/no-unassigned-import': ['error', { allow: ['**/*.css'] }],
	},
	ignorePatterns: [
		'corpus/**',
		'crates/**/tests/**',
		'tools/oracle/behaviour/tests/**',
		// Broken on purpose: the editor test opens them.
		'apps/vscode/test/editor/*.svelte',
		'apps/vscode/upstream/**',
		'**/vendor/**',
		'**/generated/**',
		// Text that a compiler embeds in its output byte for byte (include_str!).
		'crates/bridges/svelte_to_vue_vapor/src/compilation/**/*.js',
		'crates/languages/svelte/typescript_projection/projection.d.ts',
	],
});
