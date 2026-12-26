// Runs oxlint's JS plugins for `rsvelte lint`, which starts this with `node --eval`. A request is
// the lengths of its two parts (u32, little-endian), a JSON object and bytes; its answer is the
// byte 0xff, a length and JSON.
// oxlint-disable no-await-in-loop -- each read waits for the one before it
import { createRequire } from 'node:module';
import vm from 'node:vm';

const send = process.stdout.write.bind(process.stdout);
// The answers are this process's output; anything a plugin logs goes to the errors.
process.stdout.write = process.stderr.write.bind(process.stderr);

const input = process.stdin[Symbol.asyncIterator]();
let unread = Buffer.alloc(0);

/** Fills `target` from the input, or returns false at the input's end. */
async function fill(target) {
	for (let filled = 0; filled < target.length;) {
		if (unread.length === 0) {
			const { done, value } = await input.next();
			if (done) return false;
			unread = value;
		}
		const copied = unread.copy(target, filled);
		unread = unread.subarray(copied);
		filled += copied;
	}
	return true;
}

/** oxlint's code, and the plugin that stands for the host's. */
let oxlint, host;
/** The memory a tree is read from, laid out as the arena it was in; its pages are used as written. */
let arena;

const operations = {
	start({ name, rules, length }, source) {
		const module = { exports: {} };
		const run = vm.compileFunction(source.toString(), ['require', 'module', 'exports'], {
			filename: 'oxlint-js-plugins.js',
		});
		run(createRequire(import.meta.url), module, module.exports);
		oxlint = module.exports;
		if (length !== oxlint.BUFFER_SIZE) throw new Error('the arena is not the size oxlint reads');
		arena = new ArrayBuffer(length);
		// rsvelte's rules take the first numbers on both sides, and their plugin's name is taken.
		const rule = { meta: { schema: false }, create: () => ({}) };
		host = { name, rules: Object.fromEntries(Array.from({ length: rules }, (_, i) => [i, rule])) };
		return null;
	},
	workspace({ workspace }) {
		if (workspace !== null) oxlint.createWorkspace(workspace);
		oxlint.registerPlugin(host, host.name, true, workspace);
		return null;
	},
	/** oxlint's `loadPlugin`, whose `import()` does not work in the code run here. */
	async load({ url, name, alias, workspace }) {
		try {
			const { default: plugin } = await import(url);
			return { Success: oxlint.registerPlugin(plugin, name, alias, workspace) };
		} catch (error) {
			return { Failure: oxlint.getErrorMessage(error) };
		}
	},
	configure({ options }) {
		return oxlint.setupRuleConfigs(options);
	},
};

let sent = false;

/** Answers with the JSON oxlint gives, which can be large. */
function lint({ path, rules, options, settings, globals, timings, workspace }) {
	const buffer = sent ? null : arena;
	sent = true;
	return oxlint.lintFile(path, 0, buffer, rules, options, settings, globals, timings, workspace);
}

const lengths = Buffer.alloc(8);
while (await fill(lengths)) {
	const json = Buffer.alloc(lengths.readUInt32LE(0));
	const length = lengths.readUInt32LE(4);
	await fill(json);
	const { operation, ...request } = JSON.parse(json);
	let answer;
	if (operation === 'lint') {
		await fill(new Uint8Array(arena, arena.byteLength - length, length));
		answer = lint(request) ?? 'null';
	} else {
		const bytes = Buffer.alloc(length);
		await fill(bytes);
		answer = JSON.stringify(await operations[operation](request, bytes));
	}
	const body = Buffer.from(answer);
	const head = Buffer.of(0xff, 0, 0, 0, 0);
	head.writeUInt32LE(body.length, 1);
	send(Buffer.concat([head, body]));
}
// A plugin may have left something running.
process.exit();
//# sourceURL=rsvelte:js-plugins
