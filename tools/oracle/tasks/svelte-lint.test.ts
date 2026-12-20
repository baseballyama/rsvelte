import assert from 'node:assert/strict';
import test from 'node:test';
import { ORACLE_DIR } from '../paths.ts';
import task from './svelte-lint.ts';

test('valid-compile compiles the script as written, though the oracle declares typescript', async () => {
	process.chdir(ORACLE_DIR);
	assert.equal(task.unreproducible?.(), undefined);
	const src = '<script lang="ts">\n\tenum E {\n\t\tA,\n\t}\n\tconsole.log(E.A);\n</script>\n';
	const unit = { path: 'a.svelte', lang: 'svelte' } as Parameters<typeof task.run>[0];
	const artifacts = await task.run(unit, src, task.variants[0]!);
	assert.match(artifacts.findings!.text, /typescript_invalid_feature/);
});
