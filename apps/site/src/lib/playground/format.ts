import { format } from '@rsvelte/rsvelte/format';
import type { ProjectFile } from './project.ts';

// The editor is narrow.
const OPTIONS = { svelte: true, printWidth: 80 };

export async function formatFile({ name, text }: ProjectFile): Promise<string> {
	const { code, errors } = await format(name, text, OPTIONS);
	const error = errors.find(({ severity }) => severity === 'Error');
	if (error) throw new Error(error.message);
	return code;
}
