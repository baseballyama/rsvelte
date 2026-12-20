// Which text the editor typed asks the server for an end tag.

/** One change of the editor's text, as much of it as the choice reads. */
export interface Typed {
	text: string;
	rangeLength: number;
	line: number;
	character: number;
}

/**
 * Where to ask after the editor's last change: right after a `>` or `/` it typed, or `undefined`
 * after anything else, such as a change that replaced text.
 */
export function askedAt(last: Typed): { line: number; character: number } | undefined {
	const typed = last.text.at(-1);
	if (last.rangeLength > 0 || (typed !== '>' && typed !== '/')) return undefined;
	return { line: last.line, character: last.character + last.text.length };
}
