import type { SourceFile } from 'tsrs/ast';
import { API } from 'tsrs/sync';

// One type checker process parses every script; it ends with this one.
const api = new API();

/** The syntax tree of a TypeScript or JavaScript text. */
export function syntaxTree(text: string): SourceFile {
	using retained = api.createSourceFile('/script.ts', text);
	return retained.sourceFile;
}
