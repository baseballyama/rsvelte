// The texts of one vendored Rust table, written as offsets into one string literal, so that the
// table holds no pointers for the loader to rewrite (`rsvelte_kernel::source::packed`).

// A Rust string literal: JSON's escapes, with each `\uXXXX` and `\b` or `\f` spelled as Rust does.
export const string = (text: string): string =>
	`"${[...text]
		.map((c) => {
			if (c === '"' || c === '\\') return `\\${c}`;
			if (c === '\n') return '\\n';
			if (c === '\t') return '\\t';
			if (c === '\r') return '\\r';
			const code = c.codePointAt(0)!;
			// Characters that do not show, such as U+200B, stay readable in the source.
			const hidden = code !== 0x20 && /[\p{Cc}\p{Cf}\p{Z}]/u.test(c);
			return hidden ? `\\u{${code.toString(16)}}` : c;
		})
		.join('')}"`;

// A Rust integer literal, grouped by thousands past five digits as Clippy asks.
const integer = (value: number): string =>
	value < 100_000 ? String(value) : String(value).replace(/\B(?=(\d{3})+$)/g, '_');

/** The rows of a Rust slice literal, one a line. */
export const rows = (table: string[]): string => table.map((row) => `    ${row},\n`).join('');

export class Packed {
	readonly #strings: string[] = [];
	readonly #offsets = new Map<string, string>();
	#bytes = 0;

	/** `value` as a `Text`, each distinct value stored once. */
	text(value: string): string {
		let found = this.#offsets.get(value);
		if (found === undefined) {
			const length = Buffer.byteLength(value);
			found = `Text::new(${integer(this.#bytes)}, ${integer(length)})`;
			this.#strings.push(value);
			this.#bytes += length;
			if (this.#bytes > 0xffff_ffff) throw new Error('the strings pass u32');
			this.#offsets.set(value, found);
		}
		return found;
	}

	/** `values` as a slice of `Text`. */
	texts(values: string[]): string {
		return `&[${values.map((value) => this.text(value)).join(', ')}]`;
	}

	/** `added` appended to `table`, as the `Run` of them. */
	run(table: string[], added: string[]): string {
		const start = table.length;
		table.push(...added);
		return added.length === 0
			? 'Run::EMPTY'
			: `Run::new(${integer(start)}, ${integer(added.length)})`;
	}

	/** The `STRINGS` static the texts point into, one literal a line. */
	strings(visibility: string): string {
		const lines = this.#strings.map((value) => `    ${string(value)},\n`).join('');
		return `${visibility} static STRINGS: Strings = Strings::new(concat!(\n${lines}));\n`;
	}
}
