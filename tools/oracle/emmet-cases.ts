// `oracle emmet-cases`: write what the official Emmet offers for the cases of the Emmet crates
// (crates/languages/<language>/emmet/tests/cases). `<name>.txt` holds an abbreviation a line, with a
// `¦` where the cursor is if not at its end; `<name>.json` the editor's `emmet` settings, with the
// user's files in `<name>.snippets/`; and `<name>.expected.txt` each case and what is offered for
// it, an item a line. `<name>` starts with the language and a `-` where that is not the crate's.
import fs from 'node:fs';
import path from 'node:path';
import { completions, readExtensions, withFixedRandom } from './emmet-helper.ts';

const LANGUAGES = path.resolve(import.meta.dirname, '../../crates/languages');
const DIALECTS = ['scss', 'less', 'sass'];

export async function main(): Promise<void> {
	for (const language of ['html', 'css']) {
		// oxlint-disable-next-line no-await-in-loop -- Emmet keeps the files of one case at a time
		await write(path.join(LANGUAGES, language, 'emmet/tests/cases'), language);
	}
}

async function write(root: string, language: string): Promise<void> {
	for (const file of fs.readdirSync(root).filter((name) => /^[^.]+\.txt$/.test(name))) {
		const name = file.slice(0, -'.txt'.length);
		const syntax = DIALECTS.find((dialect) => name.startsWith(`${dialect}-`)) ?? language;
		const config = JSON.parse(fs.readFileSync(path.join(root, `${name}.json`), 'utf8'));
		const paths: string[] = config.extensionsPath ?? [];
		// oxlint-disable-next-line no-await-in-loop -- Emmet keeps the files of one case at a time
		await readExtensions(paths.map((directory) => path.join(root, directory)));
		let out = '';
		for (const written of fs.readFileSync(path.join(root, file), 'utf8').split('\n')) {
			if (!written) continue;
			const cursor = written.indexOf('¦');
			const line = written.replace('¦', '');
			const offset = cursor < 0 ? line.length : cursor;
			// oxlint-disable-next-line no-await-in-loop -- each case has the random numbers for itself
			const items = await withFixedRandom(() => completions(line, offset, syntax, config));
			out += `${written}\n`;
			for (const item of items) {
				const { start, end } = item.textEdit!.range;
				const fields = [
					item.label,
					`${start.character}-${end.character}`,
					item.sortText ?? '',
					item.filterText ?? '',
					item.textEdit!.newText,
					item.documentation as string,
				];
				out += `\t${fields.map((field) => JSON.stringify(field)).join(' ')}\n`;
			}
		}
		fs.writeFileSync(path.join(root, `${name}.expected.txt`), out);
	}
}
