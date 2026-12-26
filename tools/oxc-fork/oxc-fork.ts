// oxc-fork <command> [options]
//
//   rebase [--repo <dir>] [--push] [--skip-tests]   replay the fork's patches on the pinned revision
//                                                   onto the latest oxlint release and test them;
//                                                   --push pushes the result as rsvelte-pin-on-<tag>
//   js-plugins [--check]                            bundle the pinned revision's JavaScript side of
//                                                   oxlint's JS plugins for `rsvelte lint`; --check
//                                                   fails when the committed bundle differs
const commands: Record<string, () => Promise<{ main(args: string[]): Promise<void> }>> = {
	rebase: () => import('./rebase.ts'),
	'js-plugins': () => import('./js-plugins.ts'),
};

const [name = '', ...args] = process.argv.slice(2);
if (!Object.hasOwn(commands, name)) {
	console.error(`usage: oxc-fork <${Object.keys(commands).join('|')}> [options]`);
	process.exit(2);
}
await (await commands[name]!()).main(args);
