// Makes the `rsvelte` command of a project start the native program, so that only its first run
// starts Node. An install script would do it earlier, but package managers block those.
import fs from 'node:fs';
import path from 'node:path';

/**
 * Changes what starts `command`, the file that Node runs, to start `native`. A package manager puts
 * a link to `command` in node_modules/.bin, or, as pnpm does, a shell script that runs Node on it.
 * @param {string} command
 * @param {string} native
 */
export function replaceCommand(command, native) {
	// npm's command files on Windows name Node.
	if (process.platform === 'win32') return;
	for (const directory of directories()) {
		const entry = path.join(directory, 'rsvelte');
		try {
			if (fs.lstatSync(entry).isSymbolicLink()) {
				if (fs.realpathSync(entry) !== command) continue;
				// `yarn run` of Yarn 2 and later runs Node on the file itself.
				if (fs.existsSync(path.join(directory, '../.yarn-state.yml'))) return;
				const target = path.relative(path.dirname(command), native);
				place(command, (next) => fs.symlinkSync(target, next));
				return;
			}
			const script = nativeScript(entry, command, native);
			if (!script) continue;
			place(entry, (next) => fs.writeFileSync(next, script, { mode: 0o755 }));
			return;
		} catch {
			// Not there, or not writable: Node goes on starting the program.
		}
	}
}

/** Where the entry that started this process can be: the project's own directories and the PATH. */
function* directories() {
	for (let at = process.cwd(); ; at = path.dirname(at)) {
		yield path.join(at, 'node_modules/.bin');
		if (at === path.dirname(at)) break;
	}
	yield* (process.env.PATH ?? '').split(path.delimiter).filter((directory) => directory);
}

/**
 * pnpm's script at `entry`, which starts `native` where it is and falls back to what pnpm wrote;
 * nothing when the script runs another file than `command`, or already starts a program.
 * @param {string} entry
 * @param {string} command
 * @param {string} native
 */
function nativeScript(entry, command, native) {
	const script = fs.readFileSync(entry, 'utf8');
	const directory = fs.realpathSync(path.dirname(entry));
	// pnpm 12 quotes the path apart from the directory.
	const named = /^\s*exec node\s+"\$basedir\w*"?\/'?([^"'\n]+)['"] "\$@"$/m.exec(script)?.[1];
	if (!named || fs.realpathSync(path.join(directory, named)) !== command) return;
	const program = path.relative(directory, native);
	if (/["$`\\\n]/.test(program) || directory.includes("'") || script.includes(program)) return;
	const start = [
		`if [ -x "\${0%/*}/${program}" ]; then`,
		`  exec "\${0%/*}/${program}" "$@"`,
		'fi',
	];
	// What pnpm's script passes on to the programs that the native one starts.
	const passed = /^\s*export NODE_PATH=(.+)$/m.exec(script)?.[1];
	if (passed) {
		const paths = passed.replaceAll('"$basedir_abs"', () => `'${directory}'`);
		if (/[$`\\]/.test(paths)) return;
		start.splice(1, 0, `  export NODE_PATH=${paths}"\${NODE_PATH:+:$NODE_PATH}"`);
	}
	// First, since what pnpm does to find Node takes longer than the program's own start.
	const [shebang, ...rest] = script.split('\n');
	return shebang === '#!/bin/sh' ? [shebang, ...start, ...rest].join('\n') : undefined;
}

/**
 * Puts what `write` makes at `file` in one step, so that another process sees either file.
 * @param {string} file
 * @param {(next: string) => void} write
 */
function place(file, write) {
	const next = `${file}.${process.pid}`;
	try {
		write(next);
		fs.renameSync(next, file);
	} finally {
		fs.rmSync(next, { force: true });
	}
}
