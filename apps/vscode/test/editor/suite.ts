/* oxlint-disable no-await-in-loop -- A wait asks again only after the last answer. */
// What VS Code shows and does with the extension running, as an editor user meets it.
import assert from 'node:assert/strict';
import * as vscode from 'vscode';

const PATIENCE_MS = 60_000;

/** The first value `probe` gives that is not `undefined`, asked again until the patience ends. */
async function until<T>(
	what: string,
	probe: () => T | undefined | Promise<T | undefined>,
): Promise<T> {
	const end = Date.now() + PATIENCE_MS;
	while (Date.now() < end) {
		const value = await probe();
		if (value !== undefined) return value;
		await new Promise((resolve) => setTimeout(resolve, 200));
	}
	throw new Error(`no ${what} within ${PATIENCE_MS} ms`);
}

async function open(name: string, inFolder = 0): Promise<vscode.TextDocument> {
	const folder = vscode.workspace.workspaceFolders?.[inFolder];
	assert.ok(folder, 'the workspace is open');
	const document = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(folder.uri, name));
	await vscode.window.showTextDocument(document);
	return document;
}

function linted(document: vscode.TextDocument): Promise<vscode.Diagnostic[]> {
	return until(`lint diagnostics of ${document.uri.fsPath}`, () => {
		const found = vscode.languages.getDiagnostics(document.uri).filter((d) => d.source === 'oxc');
		return found.length > 0 ? found : undefined;
	});
}

async function apply(
	document: vscode.TextDocument,
	edits: vscode.TextEdit[] | vscode.WorkspaceEdit,
) {
	const edit = edits instanceof vscode.WorkspaceEdit ? edits : new vscode.WorkspaceEdit();
	if (Array.isArray(edits)) edit.set(document.uri, edits);
	assert.ok(await vscode.workspace.applyEdit(edit));
}

/** What a script shows of a component, beside VS Code's own TypeScript, which reads none. */
async function inScripts(): Promise<void> {
	const main = await open('src/main.ts');
	const at = (text: string) => main.positionAt(main.getText().indexOf(text) + 1);
	const hovers = async (text: string) => {
		const found = await vscode.commands.executeCommand<vscode.Hover[]>(
			'vscode.executeHoverProvider',
			main.uri,
			at(text),
		);
		return found.flatMap((hover) =>
			hover.contents.map((content) => (typeof content === 'string' ? content : content.value)),
		);
	};
	await until("the component's props", async () =>
		(await hovers('Button')).some((text) => text.includes('Component<$$ComponentProps'))
			? true
			: undefined,
	);
	const plain = await until("the hover of VS Code's TypeScript", async () => {
		const texts = (await hovers('title')).filter((text) => text.includes('title'));
		return texts.length > 0 ? texts : undefined;
	});
	assert.equal(plain.length, 1, plain.join('\n'));
	// Both type checks find the missing name, and only rsvelte's the wrong prop.
	const errors = () =>
		vscode.languages
			.getDiagnostics(main.uri)
			.filter((d) => d.source === 'ts')
			.map((d) => String(typeof d.code === 'object' ? d.code.value : d.code))
			.toSorted();
	await until('each type error once', () =>
		errors().join() === '2304,2322' ? true : undefined,
	).catch(() => assert.deepEqual(errors(), ['2304', '2322']));

	const names = await open('src/names.ts');
	const edit = await vscode.commands.executeCommand<vscode.WorkspaceEdit>(
		'vscode.executeDocumentRenameProvider',
		names.uri,
		names.positionAt(names.getText().indexOf('title')),
		'heading',
	);
	assert.deepEqual(
		edit
			.entries()
			.map(([uri]) => uri.path.split('/').at(-1))
			.toSorted(),
		['Button.svelte', 'main.ts', 'names.ts'],
	);
}

/** Another extension may hold the command that oxlint's language server names, as oxc's does. */
async function besideOxc(): Promise<void> {
	const extension = vscode.extensions.getExtension('baseballyama.rsvelte');
	assert.ok(extension);
	await extension.activate();
	// Throws when rsvelte holds the command.
	vscode.commands.registerCommand('oxc.fixAll', () => undefined);
	// The rest of the test runs on a server that starts while another extension holds it.
	await vscode.commands.executeCommand('rsvelte.restartServer');
}

export async function run(): Promise<void> {
	await besideOxc();
	await linted(await open('src/Lint.svelte', 1));
	const lint = await open('src/Lint.svelte');
	assert.equal(lint.languageId, 'svelte');
	const diagnostics = await linted(lint);
	const shown = diagnostics
		.map((d) => `${d.range.start.line + 1}:${d.range.start.character + 1} ${String(d.code)}`)
		.toSorted();
	// As `rsvelte lint` prints them; the emoji counts two UTF-16 units.
	assert.deepEqual(shown, [
		'2:7 eslint(no-unused-vars)',
		'4:11 svelte(no-useless-mustaches)',
		'4:4 svelte(no-useless-mustaches)',
		'5:1 svelte(button-has-type)',
	]);

	const whole = new vscode.Range(0, 0, lint.lineCount, 0);
	const quick = await vscode.commands.executeCommand<vscode.CodeAction[]>(
		'vscode.executeCodeActionProvider',
		lint.uri,
		whole,
		vscode.CodeActionKind.QuickFix.value,
	);
	assert.ok(quick.filter((a) => a.isPreferred).length >= 2, quick.map((a) => a.title).join('\n'));
	const all = await vscode.commands.executeCommand<vscode.CodeAction[]>(
		'vscode.executeCodeActionProvider',
		lint.uri,
		whole,
		'source.fixAll.oxc',
	);
	const fixAll = all.find((a) => a.kind?.value === 'source.fixAll.oxc');
	assert.ok(fixAll?.edit, 'a fix of every problem');
	await apply(lint, fixAll.edit);
	assert.equal(
		lint.getText(),
		'<script>\n  let unused = 1;\n</script>\n<p>😀 x</p>\n<button>b</button>\n',
	);
	// The fixed text, unsaved, is what the server lints next.
	await until('the diagnostics of the fixed text', () => {
		const left = vscode.languages.getDiagnostics(lint.uri).filter((d) => d.source === 'oxc');
		return left.length === 2 ? left : undefined;
	});

	const typed = await open('src/Typed.svelte');
	const typeErrors = () =>
		vscode.languages
			.getDiagnostics(typed.uri)
			.filter((d) => d.source === 'ts')
			.map((d) => `${d.range.start.line + 1}:${d.range.start.character + 1} ${String(d.code)}`);
	// As `rsvelte typecheck` prints it.
	assert.deepEqual(
		await until('type errors', () => (typeErrors().length > 0 ? typeErrors() : undefined)),
		['2:8 2322'],
	);
	const literal = typed.getText().indexOf("'x'");
	const fixed = new vscode.Range(typed.positionAt(literal), typed.positionAt(literal + 3));
	await apply(typed, [vscode.TextEdit.replace(fixed, '1')]);
	// The unsaved text is what the type check reads next.
	await until('no type errors', () => (typeErrors().length === 0 ? true : undefined));
	// In the template too, from the checker through the content mapper.
	const used = typed.positionAt(typed.getText().indexOf('{n}') + 1);
	const hovered = await until('a hover', async () => {
		const hovers = await vscode.commands.executeCommand<vscode.Hover[]>(
			'vscode.executeHoverProvider',
			typed.uri,
			used,
		);
		const texts = hovers.flatMap((hover) =>
			hover.contents.map((content) => (typeof content === 'string' ? content : content.value)),
		);
		return texts.length > 0 ? texts : undefined;
	});
	assert.ok(
		hovered.some((text) => text.includes('const n: number')),
		hovered.join('\n'),
	);

	// The outline holds the names of the script, in its element.
	const outline = await until('the outline', async () => {
		const symbols = await vscode.commands.executeCommand<vscode.DocumentSymbol[]>(
			'vscode.executeDocumentSymbolProvider',
			typed.uri,
		);
		return symbols?.length > 0 ? symbols : undefined;
	});
	const script = outline.find((symbol) => symbol.name === 'script');
	assert.deepEqual(
		script?.children.map((symbol) => symbol.name),
		['n'],
	);
	const found = await vscode.commands.executeCommand<vscode.SymbolInformation[]>(
		'vscode.executeWorkspaceSymbolProvider',
		'n',
	);
	assert.ok(found.some((symbol) => symbol.location.uri.path.endsWith('/Typed.svelte')));

	// The server follows a changed setting without a restart, though VS Code tells only that one
	// changed.
	const settings = vscode.workspace.getConfiguration('svelte.plugin', typed.uri);
	const hovers = async () =>
		(
			await vscode.commands.executeCommand<vscode.Hover[]>(
				'vscode.executeHoverProvider',
				typed.uri,
				used,
			)
		).length;
	await settings.update('typescript.hover.enable', false);
	await until('no hover', async () => ((await hovers()) === 0 ? true : undefined));
	await settings.update('typescript.hover.enable', undefined);
	await until('the hover again', async () => ((await hovers()) > 0 ? true : undefined));

	await inScripts();

	const format = await open('src/Format.svelte');
	const edits = await vscode.commands.executeCommand<vscode.TextEdit[]>(
		'vscode.executeFormatDocumentProvider',
		format.uri,
		{ tabSize: 2, insertSpaces: true },
	);
	await apply(format, edits);
	assert.equal(format.getText(), '<script>\n  let a = 1;\n</script>\n\n<p class="x">{a}</p>\n');

	// Typing a start tag's `>` writes its end tag after the cursor.
	const end = format.positionAt(format.getText().length);
	await apply(format, [vscode.TextEdit.insert(end, '<b>')]);
	await until('the end tag', () => (format.getText().endsWith('<b></b>') ? true : undefined));

	// A block completes, and an abbreviation in the markup or a style sheet expands.
	const last = format.positionAt(format.getText().length);
	for (const [before, after, label, snippet] of [
		['\n{#', '}', 'if', 'if $1}\n\t$2\n{/if'],
		['\nul>li*2', '', 'ul>li*2', '<ul>\n\t<li>${1}</li>\n\t<li>${0}</li>\n</ul>'],
		['\n<style>p { m10', ' }</style>', 'margin: 10px;', 'margin: 10px;'],
	] as const) {
		await apply(format, [vscode.TextEdit.insert(last, before + after)]);
		const cursor = format.positionAt(format.getText().length - after.length);
		const expansion = await until(`the expansion of ${label}`, async () => {
			const list = await vscode.commands.executeCommand<vscode.CompletionList>(
				'vscode.executeCompletionItemProvider',
				format.uri,
				cursor,
			);
			return list.items.find((item) => item.label === label);
		});
		assert.ok(expansion.insertText instanceof vscode.SnippetString);
		assert.equal(expansion.insertText.value, snippet);
		const typedAbbreviation = new vscode.Range(last, format.positionAt(format.getText().length));
		await apply(format, [vscode.TextEdit.delete(typedAbbreviation)]);
	}

	// A selected element takes a block around it, with its tab stops, as the Svelte extension's
	// snippets give it.
	const element = format.getText().indexOf('<p');
	const selected = new vscode.Range(
		format.positionAt(element),
		format.positionAt(format.getText().indexOf('</p>') + 4),
	);
	const refactors = await vscode.commands.executeCommand<vscode.CodeAction[]>(
		'vscode.executeCodeActionProvider',
		format.uri,
		selected,
		vscode.CodeActionKind.RefactorRewrite.value,
	);
	const surround = refactors.find((action) => action.title === 'Surround with if block');
	assert.ok(surround?.edit, refactors.map((action) => action.title).join('\n'));
	await apply(format, surround.edit);
	assert.match(
		format.getText(),
		/\n\{#if condition\}\n[ \t]+<p class="x">\{a\}<\/p>\n\{\/if\}\n<b>/,
	);

	// A route command creates a file in a folder below the one picked in the explorer, with the
	// text the server writes for the project.
	const folder = vscode.workspace.workspaceFolders?.[0];
	assert.ok(folder);
	await vscode.commands.executeCommand('rsvelte.sveltekit.page', folder.uri, 'src/routes/about');
	const page = vscode.Uri.joinPath(folder.uri, 'src/routes/about/+page.svelte');
	const written = new TextDecoder().decode(await vscode.workspace.fs.readFile(page));
	assert.match(written, /let \{ data \}/);

	// The selected markup moves to a new component, which the component then imports.
	const extracting = await vscode.window.showTextDocument(format);
	const bold = format.getText().indexOf('<b></b>');
	extracting.selection = new vscode.Selection(format.positionAt(bold), format.positionAt(bold + 7));
	await vscode.commands.executeCommand('rsvelte.extractComponent', 'Bold');
	await until('the extracted component', () =>
		format.getText().includes('<Bold></Bold>') ? true : undefined,
	);
	assert.match(format.getText(), /import Bold from '\.\/Bold\.svelte';/);
	const extracted = vscode.Uri.joinPath(folder.uri, 'src/Bold.svelte');
	// VS Code does not wait for a text editor command, so the file may come after its import.
	const component = await until('the text of the new component', async () => {
		try {
			return (await vscode.workspace.openTextDocument(extracted)).getText() || undefined;
		} catch {
			return undefined;
		}
	});
	assert.ok(component.startsWith('<script>'), component);
	assert.ok(component.includes('<b></b>'), component);
}
