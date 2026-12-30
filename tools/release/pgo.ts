// Builds a platform's release programs or addon with profile-guided optimization: an instrumented
// build runs format, lint and typecheck over the corpus sources in pgo-training.json, the addon
// also compile and parse, and the release build reads the merged profile.
//
//   node tools/release/pgo.ts <programs|addon> --target <triple>
//
// The profile matches a function only when both builds compile it identically, so the two builds
// share one argument list and one environment, and differ in RUSTFLAGS alone.
import { spawnSync, type SpawnSyncOptions } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { parseArgs } from 'node:util';

import { readPack } from '../oracle/pack.ts';
import { writeSynthetic } from '../performance/workloads/check-versus-svelte-check/synthetic.ts';

const ROOT = path.resolve(import.meta.dirname, '../..');
const WORK = path.join(ROOT, 'target', 'pgo');

/** A release's two cargo builds, apart so that the addon's dependencies do not change the programs' features. */
export type Build = 'programs' | 'addon';

/** The cargo command of one build; the instrumented and the optimized build differ only in `rustflags`. */
export function cargoInvocation(
	which: Build,
	target: string,
	rustflags: string,
	environment: NodeJS.ProcessEnv,
): { args: string[]; env: NodeJS.ProcessEnv } {
	const packages =
		which === 'programs'
			? ['-p', 'rsvelte_command_line', '-p', 'rsvelte_content_mapper']
			: ['-p', 'rsvelte_node', '-p', 'rsvelte_content_mapper', '--lib'];
	// The addon's training starts the content mapper beside it.
	const binaries = [
		...(which === 'programs' ? ['--bin', 'rsvelte'] : []),
		'--bin',
		'rsvelte-content-mapper',
	];
	return {
		args: ['build', '--profile', 'dist', '--locked', '--target', target, ...packages, ...binaries],
		env: { ...environment, RUSTFLAGS: rustflags },
	};
}

/** A build whose cargo settings differ misses some 20,000 functions; a matching one, under 5,000. */
const MISSING_LIMIT = 10_000;

/** format, lint and typecheck exit with 1 or 2 for what they find in the corpus. */
const FOUND = 2;

/** Below this many counted blocks, the training ran nothing. */
const COUNT_FLOOR = 1e9;

/** The "no profile data" warnings in a profile-use build's output. */
export function missingProfiles(output: string): number {
	return output.match(/no profile data available for function/g)?.length ?? 0;
}

/** A build's output without the warnings that `missingProfiles` counts, which would bury every other line. */
export function withoutMissingProfiles(output: string): string {
	return output
		.replace(/^.*no profile data available for function.*\n\n?/gm, '')
		.replace(/^.*warning.* generated \d+ warnings?.*\n/gm, '');
}

/** Runs a command and returns its stdout; an exit status above `accepted` is a failure. */
export function run(
	command: string,
	args: string[],
	options: SpawnSyncOptions = {},
	accepted = 0,
): string {
	const result = spawnSync(command, args, {
		cwd: ROOT,
		encoding: 'utf8',
		maxBuffer: 1 << 30,
		stdio: ['ignore', 'pipe', 'inherit'],
		...options,
	});
	if (result.error || result.signal || result.status === null || result.status > accepted)
		throw new Error(
			`${command} ${args.join(' ')}: ${result.error ?? result.signal ?? result.status}`,
		);
	return `${result.stdout ?? ''}`;
}

function cargo(which: Build, target: string, rustflags: string): string {
	const { args, env } = cargoInvocation(which, target, rustflags, process.env);
	const result = spawnSync('cargo', args, {
		cwd: ROOT,
		env,
		encoding: 'utf8',
		maxBuffer: 1 << 30,
	});
	process.stderr.write(withoutMissingProfiles(result.stderr));
	if (result.status !== 0) throw new Error(`cargo build of the ${which} failed`);
	return result.stderr;
}

/** Writes the training sources' units under `directory`, and a project for typecheck. */
function writeTraining(directory: string): void {
	const sources: string[] = JSON.parse(
		fs.readFileSync(path.join(import.meta.dirname, 'pgo-training.json'), 'utf8'),
	);
	for (const source of sources) {
		for (const entry of readPack(path.join(ROOT, 'corpus/svelte', source, 'inputs.pack'))) {
			const file = path.join(directory, 'files', source, entry.path);
			fs.mkdirSync(path.dirname(file), { recursive: true });
			fs.writeFileSync(file, entry.body);
		}
	}
	// A configuration that differs from every default it can, so the options' paths run as well.
	fs.writeFileSync(
		path.join(directory, 'options.json'),
		JSON.stringify({ useTabs: true, printWidth: 100, singleQuote: true, semi: false }),
	);
	const project = path.join(directory, 'typecheck');
	writeSynthetic(project, 200);
	fs.mkdirSync(path.join(project, 'node_modules'));
	for (const [name, installed] of [
		['svelte', 'svelte'],
		['typescript', 'typescript-7'],
	])
		fs.symlinkSync(
			path.join(ROOT, 'node_modules', installed!),
			path.join(project, 'node_modules', name!),
			'junction',
		);
}

/** The command and leading arguments that run a build's `rsvelte`, and the addon it loads. */
function program(which: Build, target: string): { command: string[]; env: NodeJS.ProcessEnv } {
	const built = path.join(ROOT, 'target', target, 'dist');
	if (which === 'addon')
		return {
			command: [process.execPath, path.join(ROOT, 'apps/rsvelte/bin.js')],
			env: { ...process.env, RSVELTE_BINDING: path.join(built, addonFile(target)) },
		};
	const name = process.platform === 'win32' ? 'rsvelte.exe' : 'rsvelte';
	return { command: [path.join(built, name)], env: process.env };
}

function train(directory: string, which: Build, target: string): void {
	const { command, env } = program(which, target);
	const [executable, ...leading] = command;
	const rsvelte = (args: string[], cwd: string) =>
		run(executable!, [...leading, ...args], { cwd, env, stdio: 'ignore' }, FOUND);
	rsvelte(['format', '--threads=1', '--check', 'files'], directory);
	rsvelte(['format', '--threads=1', '--check', '-c', 'options.json', 'files'], directory);
	rsvelte(['lint', '--threads', '1', 'files'], directory);
	rsvelte(['typecheck'], path.join(directory, 'typecheck'));
}

function trainCompile(directory: string, target: string): void {
	const { env } = program('addon', target);
	const script = path.join(import.meta.dirname, 'compile-training.ts');
	run(process.execPath, [script, path.join(directory, 'files')], { env });
}

/** Merges the profiles in `raw` into `profile`, and returns how many blocks they counted. */
function merge(raw: string, profile: string): number {
	const sysroot = run('rustc', ['--print', 'sysroot']).trim();
	const host = /host: (\S+)/.exec(run('rustc', ['-vV']))![1]!;
	const profdata = path.join(sysroot, 'lib/rustlib', host, 'bin', 'llvm-profdata');
	const profiles = fs.readdirSync(raw).map((f) => path.join(raw, f));
	// The type checker can end a content mapper while it writes its profile. The merge skips that one.
	run(profdata, ['merge', '--failure-mode=all', '-o', profile, ...profiles]);
	return Number(/Total count: (\d+)/.exec(run(profdata, ['show', profile]))![1]);
}

function addonFile(target: string): string {
	if (target.includes('windows')) return 'rsvelte_node.dll';
	return target.includes('apple') ? 'librsvelte_node.dylib' : 'librsvelte_node.so';
}

function buildWithProfile(which: Build, target: string): void {
	const raw = path.join(WORK, 'raw');
	const profile = path.join(WORK, 'merged.profdata');
	fs.rmSync(raw, { recursive: true, force: true });
	// Outside the repository, so that neither its ignore files nor its configuration apply.
	const training = fs.mkdtempSync(path.join(os.tmpdir(), 'rsvelte-pgo-'));
	writeTraining(training);
	cargo(which, target, `-Cprofile-generate=${raw}`);
	train(training, which, target);
	const count = merge(raw, profile);
	console.error(`profile: ${count} counted blocks`);
	if (count < COUNT_FLOOR)
		throw new Error(`the training ran almost nothing (${count} counted blocks)`);
	// The programs have no compile or parse command. Compile counts enough blocks to pass the floor
	// alone, so it runs after that check.
	if (which === 'addon') {
		trainCompile(training, target);
		console.error(`profile with compile and parse: ${merge(raw, profile)} counted blocks`);
	}
	fs.rmSync(training, { recursive: true });
	const output = cargo(
		which,
		target,
		`-Cprofile-use=${profile} -Cllvm-args=-pgo-warn-missing-function`,
	);
	const missing = missingProfiles(output);
	console.error(`${which}: ${missing} functions without a profile`);
	if (missing > MISSING_LIMIT)
		throw new Error(
			`${which}: the profile does not match the build (${missing} functions miss it)`,
		);
}

if (import.meta.main) {
	const { positionals, values } = parseArgs({
		allowPositionals: true,
		options: { target: { type: 'string' } },
	});
	const [which] = positionals;
	if ((which !== 'programs' && which !== 'addon') || !values.target) {
		console.error('usage: node tools/release/pgo.ts <programs|addon> --target <triple>');
		process.exit(2);
	}
	buildWithProfile(which, values.target);
}
