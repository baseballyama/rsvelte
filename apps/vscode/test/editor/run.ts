// Runs the files the extension's package ships in a real VS Code, against the rsvelte of this
// repository's debug build:
// `cargo build -p rsvelte_command_line -p rsvelte_content_mapper --bins`, then `node --run test:editor`.
// VSCODE_VERSION picks the version, by default the oldest one package.json accepts.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { runTests } from '@vscode/test-electron';
import { listFiles, PackageManager } from '@vscode/vsce';
import { bundle } from '../../build.ts';
import { PROJECT } from './project.ts';

const here = import.meta.dirname;
const extension = path.resolve(here, '../..');
const repository = path.resolve(extension, '../..');
const generated = path.join(extension, 'generated');
const executable = `rsvelte${process.platform === 'win32' ? '.exe' : ''}`;
const built = path.join(repository, 'target/debug', executable);
if (!fs.existsSync(built)) throw new Error(`${built} is missing; build it with cargo first`);

// A project that installs @rsvelte/cli, whose platform package holds the debug build. Outside
// this repository, whose oxfmt configuration would otherwise format it.
const scratch = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'rsvelte-vscode-')));
const workspace = path.join(scratch, 'workspace');
const files: Record<string, string> = {
	'package.json': '{ "private": true }',
	'.oxlintrc.json': fs.readFileSync(path.join(here, 'oxlintrc.json'), 'utf8'),
	'src/Lint.svelte': fs.readFileSync(path.join(here, 'Lint.svelte'), 'utf8'),
	'src/Format.svelte': fs.readFileSync(path.join(here, 'Format.svelte'), 'utf8'),
	'src/Typed.svelte': fs.readFileSync(path.join(here, 'Typed.svelte'), 'utf8'),
	'src/Button.svelte': `<script lang="ts">
	import { title } from './names';
	let { label }: { label: string } = $props();
</script>

<button {title}>{label}</button>
`,
	'src/names.ts': "export const title = 'x';\n",
	// A prop of a wrong type, and a name that is missing.
	'src/main.ts': `import { mount } from 'svelte';
import Button from './Button.svelte';
import { title } from './names';

mount(Button, { target: document.body, props: { label: title.length } });
missing;
`,
	'tsconfig.json': JSON.stringify({
		compilerOptions: {
			strict: true,
			skipLibCheck: true,
			module: 'esnext',
			moduleResolution: 'bundler',
			target: 'esnext',
		},
		include: ['src'],
	}),
	'node_modules/@rsvelte/cli/package.json': '{ "name": "@rsvelte/cli", "type": "module" }',
	'node_modules/@rsvelte/cli/platforms.json': JSON.stringify({
		[`${process.platform}-${process.arch}`]: 'rsvelte-debug',
	}),
	'node_modules/@rsvelte/cli/bin/program.js': fs.readFileSync(
		path.join(repository, 'apps/cli/program.js'),
		'utf8',
	),
	'node_modules/rsvelte-debug/package.json': '{ "name": "rsvelte-debug" }',
};
write(workspace, files);
fs.symlinkSync(built, path.join(workspace, 'node_modules/rsvelte-debug', executable));
// The type check runs the content mapper beside the program, and the project's svelte and
// TypeScript, which are this repository's.
const mapper = `rsvelte-content-mapper${process.platform === 'win32' ? '.exe' : ''}`;
fs.symlinkSync(
	path.join(repository, 'target/debug', mapper),
	path.join(workspace, 'node_modules/rsvelte-debug', mapper),
);
for (const [name, from] of Object.entries({ svelte: 'svelte', typescript: 'typescript-7' })) {
	fs.symlinkSync(
		fs.realpathSync(path.join(repository, 'node_modules', from)),
		path.join(workspace, 'node_modules', name),
	);
}
// A second folder with a server of its own.
const other = path.join(scratch, 'other');
fs.mkdirSync(path.join(other, 'src'), { recursive: true });
for (const file of ['package.json', '.oxlintrc.json', 'src/Lint.svelte'])
	fs.copyFileSync(path.join(workspace, file), path.join(other, file));
fs.symlinkSync(path.join(workspace, 'node_modules'), path.join(other, 'node_modules'), 'junction');

// A third, a SvelteKit project.
const kit = path.join(scratch, 'kit');
write(kit, PROJECT);
fs.symlinkSync(path.join(workspace, 'node_modules'), path.join(kit, 'node_modules'), 'junction');

// Only what `node --run package` puts in the package, so a file it leaves out fails the test.
const packaged = path.join(scratch, 'package');
for (const file of await listFiles({ cwd: extension, packageManager: PackageManager.None })) {
	fs.mkdirSync(path.dirname(path.join(packaged, file)), { recursive: true });
	fs.copyFileSync(path.join(extension, file), path.join(packaged, file));
}

const user = path.join(scratch, 'user');
// A newer VS Code opens its chat, which takes the focus from the editor.
write(user, { 'User/settings.json': '{ "chat.disableAIFeatures": true }' });

await bundle('test/editor/suite.ts', 'generated/suite.cjs');
try {
	await runTests({
		version: process.env.VSCODE_VERSION ?? '1.91.0',
		cachePath: path.join(generated, 'vscode'),
		extensionDevelopmentPath: packaged,
		extensionTestsPath: path.join(generated, 'suite.cjs'),
		launchArgs: [
			workspace,
			other,
			kit,
			'--disable-extensions',
			'--disable-workspace-trust',
			'--skip-welcome',
			// Short, since a socket's path has at most 103 bytes on macOS.
			`--user-data-dir=${user}`,
			`--extensions-dir=${path.join(scratch, 'extensions')}`,
		],
	});
} finally {
	fs.rmSync(scratch, { recursive: true, force: true });
}

/** Writes each of `texts` at its path below `folder`. */
function write(folder: string, texts: Record<string, string>): void {
	for (const [file, text] of Object.entries(texts)) {
		fs.mkdirSync(path.dirname(path.join(folder, file)), { recursive: true });
		fs.writeFileSync(path.join(folder, file), text);
	}
}
