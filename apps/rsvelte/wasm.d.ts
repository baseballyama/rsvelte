// The modules that `node scripts/generate.ts` builds into generated/wasm/, typed before they are
// built.
declare module '#wasm' {
	import type { Module } from './wasm-binding.js';
	export default function init(): Promise<unknown>;
	export function initSync(options: { module: BufferSource }): unknown;
	export const version: Module['version'];
	export const compile: Module['compile'];
	export const compileModule: Module['compileModule'];
	export const parse: Module['parse'];
}

declare module '#wasm-tools' {
	export default function init(): Promise<unknown>;
	export function format(fileName: string, source: string, options: string): string;
	export function lint(fileName: string, source: string, configuration: string): string;
}

declare module '#wasm-check' {
	export default function init(): Promise<unknown>;
	export class FilesCheck {
		constructor(files: string);
		readonly tsconfig: string;
		readonly files: string;
		finish(diagnostics: string): string;
	}
}
