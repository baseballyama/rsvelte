/* oxlint-disable no-await-in-loop -- The checks share one editor. */
// Uses each feature the extension offers on the project of project.ts, through the commands and the
// providers of VS Code that a person's keys reach.
import assert from 'node:assert/strict';
import { setTimeout } from 'node:timers/promises';
import * as vscode from 'vscode';
import {
	uriOf,
	show,
	withText,
	relative,
	activePlace,
	places,
	hover,
	completes,
	actions,
	opened,
	listsPlaces,
	withSetting,
	type,
	adds,
	problems,
	script,
} from './shown.ts';
import { until } from './until.ts';

/** Runs every check, and fails with what each failed one found. */
export async function features(): Promise<void> {
	const failures: string[] = [];
	for (const [name, check] of Object.entries(CHECKS)) {
		try {
			await check();
		} catch (error) {
			failures.push(`${name}: ${error instanceof Error ? error.message : String(error)}`);
		} finally {
			await vscode.commands.executeCommand('closeReferenceSearch');
		}
	}
	assert.equal(failures.length, 0, failures.join('\n\n'));
}

/** The lines that fold in the document at `uri`. */
async function foldsAt(uri: vscode.Uri): Promise<number[]> {
	const folds = await vscode.commands.executeCommand<vscode.FoldingRange[]>(
		'vscode.executeFoldingRangeProvider',
		uri,
	);
	return folds.map(({ start }) => start + 1).toSorted((a, b) => a - b);
}

const CHECKS: Record<string, () => Promise<void>> = {
	async 'every command of the package'() {
		const extension = vscode.extensions.getExtension('baseballyama.rsvelte');
		assert.ok(extension);
		const { contributes } = extension.packageJSON as {
			contributes: { commands: { command: string }[] };
		};
		const registered = await vscode.commands.getCommands();
		for (const { command } of contributes.commands)
			assert.ok(registered.includes(command), `${command} does nothing`);
	},

	async 'hover'() {
		const app = await show('src/App.svelte');
		const wanted = async (what: string, at: vscode.Position, text: string) => {
			let last = '';
			await until(what, async () => {
				last = await hover(app, at);
				return last.includes(text) ? true : undefined;
			}).catch(() => assert.fail(`the hover of ${what} is ${last}`));
		};
		await wanted('a name of the script', app.at('total ='), 'const total: number');
		await wanted('a name in the markup', app.at('{total}', 1), 'const total: number');
		await wanted('a component', app.at('<Button', 2), 'const Button: Component');
		await wanted('a prop', app.at('label=', 1), '(property) label: string');
		await wanted('an element', app.at('<h1', 1), 'section heading');
		await wanted('an attribute', app.at('class=', 1), 'list of the classes');
		await wanted('a reference', app.at('&amp;', 1), 'U+0026');
		await wanted('a block', app.at('#each', 1), '{#each expression as name}');
		await wanted('a property of the style sheet', app.at('color:', 1), 'color of an element');
		await wanted('a selector', app.at('.title {', 1), 'Selector Specificity');
	},

	async 'definitions, implementations and types'() {
		const app = await show('src/App.svelte');
		const definition = (at: vscode.Position) => places('vscode.executeDefinitionProvider', app, at);
		assert.deepEqual(await definition(app.at('double(items')), ['src/lib/math.ts:2:17']);
		assert.deepEqual(await definition(app.at('<Button', 2)), ['src/lib/Button.svelte:1:1']);
		assert.deepEqual(await definition(app.at('label=', 1)), ['src/lib/Button.svelte:4:29']);
		assert.deepEqual(
			await places('vscode.executeImplementationProvider', app, app.at('double(items')),
			['src/lib/math.ts:2:17'],
		);
		const types = await vscode.commands.executeCommand<unknown[]>(
			'vscode.executeTypeDefinitionProvider',
			app.document.uri,
			app.at('items ='),
		);
		assert.ok(types.length > 0, 'the type of an array');
		const main = await show('src/main.ts');
		const component = await places('vscode.executeDefinitionProvider', main, main.at('Button', 1));
		assert.ok(component.includes('src/lib/Button.svelte:1:1'), component.join());
	},

	async 'references, highlights and renames'() {
		const app = await show('src/App.svelte');
		assert.deepEqual(await places('vscode.executeReferenceProvider', app, app.at('double(items')), [
			'src/App.svelte:3:11',
			'src/App.svelte:6:16',
			'src/lib/Button.svelte:2:11',
			'src/lib/Button.svelte:8:18',
			'src/lib/math.ts:2:17',
			'src/main.ts:3:10',
			'src/main.ts:5:34',
		]);
		const component = [
			'src/App.svelte:11:3',
			'src/App.svelte:13:2',
			'src/App.svelte:2:9',
			'src/main.ts:2:8',
			'src/main.ts:5:26',
		];
		const references = 'vscode.executeReferenceProvider';
		assert.deepEqual(await places(references, app, app.at('<Button', 2)), component);
		const main = await show('src/main.ts');
		assert.deepEqual(await places(references, main, main.at('Button')), component);
		const highlights = async (at: vscode.Position) => {
			const found = await vscode.commands.executeCommand<vscode.DocumentHighlight[]>(
				'vscode.executeDocumentHighlights',
				app.document.uri,
				at,
			);
			return found.map(({ range }) => app.document.getText(range));
		};
		assert.deepEqual(await highlights(app.at('items =')), ['items', 'items', 'items']);
		assert.deepEqual(await highlights(app.at('</h1', 3)), ['h1', 'h1']);
		assert.deepEqual(await highlights(app.at('/each', 2)), ['#each', '/each']);
		const renames = async (at: vscode.Position, to: string) => {
			const edit = await vscode.commands.executeCommand<vscode.WorkspaceEdit>(
				'vscode.executeDocumentRenameProvider',
				app.document.uri,
				at,
				to,
			);
			return edit.entries().map(([uri, edits]) => [relative(uri), edits.length]);
		};
		assert.deepEqual(await renames(app.at('items ='), 'things'), [['src/App.svelte', 3]]);
		assert.deepEqual(await renames(app.at('</h1', 3), 'h2'), [['src/App.svelte', 2]]);
	},

	async 'signature help and calls'() {
		const button = await show('src/lib/Button.svelte');
		const help = await vscode.commands.executeCommand<vscode.SignatureHelp>(
			'vscode.executeSignatureHelpProvider',
			button.document.uri,
			button.at('grow(size', 5),
			'(',
		);
		assert.equal(help.signatures[0]?.label, 'grow(by: number, twice: boolean): number');
		const [grow] = await vscode.commands.executeCommand<vscode.CallHierarchyItem[]>(
			'vscode.prepareCallHierarchy',
			button.document.uri,
			button.at('grow(by'),
		);
		assert.equal(grow?.name, 'grow');
		const from = await vscode.commands.executeCommand<vscode.CallHierarchyIncomingCall[]>(
			'vscode.provideIncomingCalls',
			grow,
		);
		assert.deepEqual(
			from.map((call) => [call.from.name, relative(call.from.uri)]),
			[['Button.svelte', 'src/lib/Button.svelte']],
		);
		const to = await vscode.commands.executeCommand<vscode.CallHierarchyOutgoingCall[]>(
			'vscode.provideOutgoingCalls',
			grow,
		);
		assert.deepEqual(
			to.map((call) => call.to.name),
			['double'],
		);
	},

	async 'inlay hints and code lenses'() {
		const button = await show('src/lib/Button.svelte');
		const showsHints = async () => {
			const hints = await until('inlay hints', async () => {
				const found = await vscode.commands.executeCommand<vscode.InlayHint[]>(
					'vscode.executeInlayHintProvider',
					button.document.uri,
					new vscode.Range(0, 0, button.document.lineCount, 0),
				);
				return found.length > 0 ? found : undefined;
			});
			const texts = hints.map(({ label }) =>
				typeof label === 'string' ? label : label.map(({ value }) => value).join(''),
			);
			assert.deepEqual(texts, ['initial:', 'value:', 'by:', 'twice:']);
		};
		// Of the workspace, then of the folder alone.
		const { Workspace, WorkspaceFolder } = vscode.ConfigurationTarget;
		for (const target of [Workspace, WorkspaceFolder])
			await withSetting('typescript.inlayHints.parameterNames.enabled', 'all', showsHints, target);
		const showsLenses = async () => {
			const command = await until('a code lens', async () => {
				const found = await vscode.commands.executeCommand<vscode.CodeLens[]>(
					'vscode.executeCodeLensProvider',
					button.document.uri,
					20,
				);
				return found.find((lens) => lens.command?.command === 'rsvelte.showLocations')?.command;
			});
			assert.equal(command.title, '3 references');
			await vscode.commands.executeCommand(command.command, ...(command.arguments ?? []));
			await until('a place of the code lens', async () => {
				await vscode.commands.executeCommand('goToNextReference');
				return activePlace()?.startsWith('src/App.svelte') ? true : undefined;
			});
		};
		await withSetting('typescript.referencesCodeLens.enabled', true, showsLenses);
	},

	async 'the outline, symbols, folds and colors of names'() {
		const { document } = await show('src/lib/Button.svelte');
		const outline = await vscode.commands.executeCommand<vscode.DocumentSymbol[]>(
			'vscode.executeDocumentSymbolProvider',
			document.uri,
		);
		assert.deepEqual(
			outline.map(({ name, children }) => [name, children.map((child) => child.name)]),
			[
				['script', ['label', 'size', 'count', 'grow']],
				['button', []],
				['style', ['button']],
			],
		);
		const symbols = await vscode.commands.executeCommand<vscode.SymbolInformation[]>(
			'vscode.executeWorkspaceSymbolProvider',
			'grow',
		);
		assert.deepEqual(
			symbols.map(({ location }) => relative(location.uri)),
			['src/lib/Button.svelte'],
		);
		// The script, its function, the element, the style sheet and its rule.
		assert.deepEqual(await foldsAt(document.uri), [1, 7, 12, 17, 18]);
		// The script, its imports, the block, the style sheet and its rule.
		assert.deepEqual(
			await foldsAt((await show('src/App.svelte')).document.uri),
			[1, 2, 10, 15, 16],
		);
		const tokens = await vscode.commands.executeCommand<vscode.SemanticTokens>(
			'vscode.provideDocumentSemanticTokens',
			document.uri,
		);
		assert.ok(tokens.data.length > 0);
	},

	async 'the colors of a style sheet'() {
		const app = await show('src/App.svelte');
		const colors = await vscode.commands.executeCommand<vscode.ColorInformation[]>(
			'vscode.executeDocumentColorProvider',
			app.document.uri,
		);
		assert.deepEqual(
			colors.map(({ color }) => [color.red, color.green, color.blue, color.alpha]),
			[[1, 0, 0, 1]],
		);
		const range = new vscode.Range(app.at('#ff0000'), app.at('#ff0000', 7));
		const ways = await vscode.commands.executeCommand<vscode.ColorPresentation[]>(
			'vscode.executeColorPresentationProvider',
			new vscode.Color(0, 1, 0, 1),
			{ uri: app.document.uri, range },
		);
		assert.ok(ways.some(({ label }) => label === '#00ff00'));
	},

	async 'selections and linked tags'() {
		const app = await show('src/App.svelte');
		const [selection] = await vscode.commands.executeCommand<vscode.SelectionRange[]>(
			'vscode.executeSelectionRangeProvider',
			app.document.uri,
			[app.at('{total}', 1)],
		);
		const grown: string[] = [];
		for (let range = selection; range !== undefined; range = range.parent)
			grown.push(app.document.getText(range.range));
		assert.ok(grown.includes('{total}'), grown.join('\n'));
		assert.ok(grown.includes('<h1 class="title">{total} &amp; more</h1>'), grown.join('\n'));
		const linked = await vscode.commands.executeCommand<{ ranges: unknown[] } | undefined>(
			'_executeLinkedEditingProvider',
			app.document.uri,
			app.at('<h1', 2),
		);
		assert.equal(linked?.ranges.length, 2);
	},

	async 'completion in markup'() {
		await completes('<|', ['div', 'svelte:head'], { trigger: '<' });
		await completes('<button |></button>', ['type', 'onclick', 'bind:this', 'class']);
		await completes('<button type="|"></button>', ['submit', 'reset']);
		await completes('{#|', ['if', 'each', 'key', 'snippet'], { trigger: '#' });
		await completes('{@|', ['html', 'render', 'const', 'debug'], { trigger: '@' });
		await completes(`${script("import Button from './lib/Button.svelte';")}<Button | />`, [
			'label',
		]);
	},

	async 'completion in scripts and style sheets'() {
		await completes(script("const text = 'x';\ntext.|"), ['length'], { trigger: '.' });
		await completes('<script>\nconst text = "x";\ntext.|\n</script>', ['length'], {
			trigger: '.',
		});
		await completes(script('let a = $st|'), ['$state']);
		await completes(script("import Button from './lib/|';"), ['Button.svelte', 'math']);
		await completes('<style>p { col| }</style>', ['color']);
		await completes('<style>p { display: | }</style>', ['flex']);
		await completes('kit|', ['kitLoad', 'kitActions', 'kitEndpoint', 'kitParamMatcher'], {
			name: 'src/lib/math.ts',
		});
	},

	async 'completion that adds an import'() {
		await adds('src/Plain.svelte', script('\tdoubl|'), 'double', '$lib/math');
		await adds('src/Plain.svelte', `${script('')}<Mover|`, 'Mover', './Mover.svelte');
		await adds('src/lib/math.ts', 'Mover|', 'Mover', '../Mover.svelte');
	},

	async 'problems and their fixes'() {
		const image = await show('src/Image.svelte');
		assert.deepEqual(await problems('src/Image.svelte'), ['a11y_missing_attribute']);
		const start = new vscode.Range(0, 1, 0, 2);
		const ignore = await actions(image, start, vscode.CodeActionKind.QuickFix);
		const silence = '(svelte) Disable a11y_missing_attribute for this line';
		assert.equal(ignore.filter(({ title, edit }) => title === silence && edit).length, 1);
		const missing = await show('src/Missing.svelte');
		assert.deepEqual(await problems('src/Missing.svelte'), ['2304']);
		const name = new vscode.Range(missing.at('double'), missing.at('double', 6));
		const fixes = await actions(missing, name, vscode.CodeActionKind.QuickFix);
		assert.ok(
			fixes.some(({ title, edit }) => title === 'Add import from "$lib/math"' && edit),
			fixes.map(({ title }) => title).join(),
		);
		const organize = await actions(
			await show('src/App.svelte'),
			new vscode.Range(0, 0, 0, 0),
			vscode.CodeActionKind.SourceOrganizeImports,
		);
		assert.ok(organize.some(({ edit }) => edit));
		assert.deepEqual(await problems('src/Broken.svelte'), ['expected_whitespace']);
	},

	async 'the compiled code and style sheet'() {
		const code = await opened('rsvelte.showCompiledCode', 'src/lib/Button.svelte');
		assert.equal(code?.languageId, 'javascript');
		assert.match(code.getText(), /export default function Button\(/);
		const sheet = await opened('rsvelte.showCompiledCss', 'src/lib/Button.svelte');
		assert.equal(sheet?.languageId, 'css');
		assert.match(sheet.getText(), /button\.svelte-/);
		await withText('src/Unsaved.svelte', '<b>typed</b>\n', async () => {
			const typed = await opened('rsvelte.showCompiledCode', 'src/Unsaved.svelte');
			assert.match(typed?.getText() ?? '', /<b>typed<\/b>/);
		});
		assert.equal(await opened('rsvelte.showCompiledCss', 'src/Plain.svelte'), undefined);
		assert.equal(await opened('rsvelte.showCompiledCode', 'src/Broken.svelte'), undefined);
	},

	async 'the places that import a file or use a component'() {
		const button = 'src/lib/Button.svelte';
		await listsPlaces('rsvelte.findFileReferences', button, [
			'src/App.svelte:2:22',
			'src/main.ts:2:21',
		]);
		await listsPlaces('rsvelte.findFileReferences', 'src/lib/math.ts', [
			'src/App.svelte:3:26',
			'src/lib/Button.svelte:2:26',
			'src/main.ts:3:25',
		]);
		await listsPlaces('rsvelte.findComponentReferences', button, [
			'src/App.svelte:2:9',
			'src/App.svelte:11:3',
			'src/App.svelte:13:2',
			'src/main.ts:2:8',
			'src/main.ts:5:26',
		]);
	},

	async 'a component as a person types its tag'() {
		const imported = script("import Button from './lib/Button.svelte';");
		// The first list may come late, so a try that takes another item starts over.
		await until('the component in the list', () =>
			withText('src/Unsaved.svelte', imported, async (shown) => {
				await type(shown, '<');
				await setTimeout(1000);
				await type(shown, 'Butt');
				await setTimeout(1000);
				await vscode.commands.executeCommand('acceptSelectedSuggestion');
				return shown.document.getText().endsWith('\n<Button') ? true : undefined;
			}),
		);
	},

	async 'end tags as a person types'() {
		await withText('src/Unsaved.svelte', '', async (shown) => {
			await type(shown, '<em>');
			await until('the end tag', () =>
				shown.document.getText() === '<em></em>' ? true : undefined,
			);
		});
		await withText('src/Unsaved.svelte', '<ul><li>x', async (shown) => {
			await type(shown, '</');
			await until('the rest of the end tag', () =>
				shown.document.getText() === '<ul><li>x</li>' ? true : undefined,
			);
		});
	},

	async 'the format on save'() {
		await withSetting('editor.formatOnSave', true, async () => {
			const { document, editor } = await show('src/Save.svelte');
			await editor.edit((edit) => edit.insert(new vscode.Position(0, 0), '\n'));
			assert.ok(await document.save());
			assert.equal(
				document.getText(),
				'<script>\n  let a = 1;\n</script>\n\n<p class="x">{a}</p>\n',
			);
		});
	},

	async 'the imports of a file that moves'() {
		const { document } = await show('src/Mover.svelte');
		const move = new vscode.WorkspaceEdit();
		move.renameFile(uriOf('src/Moved.svelte'), uriOf('src/lib/Shifted.svelte'));
		assert.ok(await vscode.workspace.applyEdit(move));
		await until('the new import', () =>
			document.getText().includes("import Moved from './lib/Shifted.svelte';") ? true : undefined,
		);
	},

	async 'the route files of SvelteKit'() {
		for (const [command, file, text] of [
			['page', '+page.svelte', 'data: PageData'],
			['pageLoad', '+page.ts', 'satisfies PageLoad'],
			['pageServerLoad', '+page.server.ts', 'satisfies PageServerLoad'],
			['layout', '+layout.svelte', '{@render children()}'],
			['layoutLoad', '+layout.ts', 'satisfies LayoutLoad'],
			['layoutServerLoad', '+layout.server.ts', 'satisfies LayoutServerLoad'],
			['server', '+server.ts', 'GET: RequestHandler'],
			['error', '+error.svelte', '.status}'],
		] as const) {
			const folder = uriOf('src/routes');
			await vscode.commands.executeCommand(`rsvelte.sveltekit.${command}`, folder, 'made');
			const document = vscode.window.activeTextEditor?.document;
			assert.ok(document);
			assert.equal(relative(document.uri), `src/routes/made/${file}`);
			assert.ok(document.getText().includes(text), document.getText());
			assert.equal(document.isDirty, false);
		}
	},

	async 'a server that restarts, and settings that stop it'() {
		await vscode.commands.executeCommand('rsvelte.showOutputChannel');
		await vscode.commands.executeCommand('rsvelte.restartServer');
		const button = await show('src/lib/Button.svelte');
		const shows = (what: string, at: vscode.Position, wanted: boolean) =>
			until(what, async () => ((await hover(button, at)) !== '') === wanted || undefined);
		await shows('a hover of the new server', button.at('count ='), true);
		await withSetting('rsvelte.typescript', 'off', async () => {
			await shows('no hover of a name', button.at('count ='), false);
			await shows('a hover of an element', button.at('<button', 1), true);
		});
		await withSetting('rsvelte.enable', false, () =>
			shows('no hover', button.at('<button', 1), false),
		);
		await shows('the hover again', button.at('count ='), true);
	},
};
