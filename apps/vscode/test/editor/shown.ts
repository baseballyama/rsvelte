/* oxlint-disable no-await-in-loop -- Keys come one after another, as a person types them. */
// How the checks of features.ts show a file of the project and ask the editor about it.
import assert from 'node:assert/strict';
import * as vscode from 'vscode';
import { until } from './until.ts';

const root = (): vscode.Uri => {
	const folder = vscode.workspace.workspaceFolders?.find(({ name }) => name === 'kit');
	assert.ok(folder, 'the project is open');
	return folder.uri;
};
export const uriOf = (name: string) => vscode.Uri.joinPath(root(), name);

/** An open file of the project, in the active editor. */
interface Shown {
	document: vscode.TextDocument;
	editor: vscode.TextEditor;
	/** The position `after` characters into the first `text`. */
	at: (text: string, after?: number) => vscode.Position;
}

export async function show(name: string): Promise<Shown> {
	const document = await vscode.workspace.openTextDocument(uriOf(name));
	const editor = await vscode.window.showTextDocument(document, {
		viewColumn: vscode.ViewColumn.One,
		preview: false,
	});
	return {
		document,
		editor,
		at: (text, after = 0) => {
			const start = document.getText().indexOf(text);
			assert.notEqual(start, -1, `${name} has no ${text}`);
			return document.positionAt(start + after);
		},
	};
}

/** Shows `name` with `text`, unsaved, while `use` runs. */
export async function withText<T>(name: string, text: string, use: (shown: Shown) => Promise<T>) {
	const shown = await show(name);
	const edit = new vscode.WorkspaceEdit();
	edit.replace(shown.document.uri, new vscode.Range(0, 0, shown.document.lineCount, 0), text);
	assert.ok(await vscode.workspace.applyEdit(edit));
	try {
		return await use(shown);
	} finally {
		await show(name);
		await vscode.commands.executeCommand('workbench.action.files.revert');
	}
}

export const relative = (uri: vscode.Uri) => uri.path.slice(root().path.length + 1);
const placed = (uri: vscode.Uri, { line, character }: vscode.Position) =>
	`${relative(uri)}:${line + 1}:${character + 1}`;
export const activePlace = () => {
	const editor = vscode.window.activeTextEditor;
	return editor && placed(editor.document.uri, editor.selection.active);
};

/** The places a provider gives, as definitions and references do. */
export async function places(command: string, { document }: Shown, at: vscode.Position) {
	const found = await vscode.commands.executeCommand<(vscode.Location | vscode.LocationLink)[]>(
		command,
		document.uri,
		at,
	);
	const all = found.map((place) =>
		'targetUri' in place
			? placed(place.targetUri, (place.targetSelectionRange ?? place.targetRange).start)
			: placed(place.uri, place.range.start),
	);
	return [...new Set(all)].toSorted();
}

export async function hover({ document }: Shown, at: vscode.Position): Promise<string> {
	const hovers = await vscode.commands.executeCommand<vscode.Hover[]>(
		'vscode.executeHoverProvider',
		document.uri,
		at,
	);
	return hovers
		.flatMap(({ contents }) => contents)
		.map((content) => (typeof content === 'string' ? content : content.value))
		.join('\n');
}

const labelOf = ({ label }: vscode.CompletionItem) =>
	typeof label === 'string' ? label : label.label;

async function completions(
	{ document }: Shown,
	at: vscode.Position,
	{ trigger, resolve }: { trigger?: string; resolve?: number } = {},
): Promise<vscode.CompletionItem[]> {
	const list = await vscode.commands.executeCommand<vscode.CompletionList>(
		'vscode.executeCompletionItemProvider',
		document.uri,
		at,
		trigger,
		resolve,
	);
	return list.items;
}

/** Checks that `wanted` complete at the `|` of `text`, in `name`. */
export async function completes(
	text: string,
	wanted: string[],
	{ name = 'src/Plain.svelte', trigger }: { name?: string; trigger?: string } = {},
): Promise<void> {
	const cursor = text.indexOf('|');
	await withText(name, text.replace('|', ''), async (shown) => {
		let labels: string[] = [];
		await until(wanted.join(), async () => {
			const at = shown.document.positionAt(cursor);
			labels = (await completions(shown, at, trigger ? { trigger } : {})).map(labelOf);
			return wanted.every((label) => labels.includes(label)) ? true : undefined;
		}).catch(() => assert.fail(`${text} lacks some of ${wanted.join()}: ${labels.join()}`));
	});
}

export async function actions(
	{ document }: Shown,
	range: vscode.Range,
	kind: vscode.CodeActionKind,
) {
	return vscode.commands.executeCommand<vscode.CodeAction[]>(
		'vscode.executeCodeActionProvider',
		document.uri,
		range,
		kind.value,
	);
}

/** The document that `command` opens beside the component `name`, if it opens one. */
export async function opened(
	command: string,
	name: string,
): Promise<vscode.TextDocument | undefined> {
	await show(name);
	const before = new Set(vscode.workspace.textDocuments);
	await vscode.commands.executeCommand(command);
	return vscode.window.visibleTextEditors.find(({ document }) => !before.has(document))?.document;
}

/** Checks that `command` lists places in the peek view, by going to one of them from there. */
export async function listsPlaces(
	command: string,
	name: string,
	expected: string[],
): Promise<void> {
	await show(name);
	await vscode.commands.executeCommand(command);
	const reached = await until(`a place that ${command} lists`, async () => {
		await vscode.commands.executeCommand('goToNextReference');
		const place = activePlace();
		return place?.startsWith(name) ? undefined : place;
	});
	assert.ok(expected.includes(reached), `${reached} is none of ${expected.join()}`);
}

/** Runs `use` while the setting `name` is `value` for the workspace, or for the project alone. */
export async function withSetting<T>(
	name: string,
	value: unknown,
	use: () => Promise<T>,
	target = vscode.ConfigurationTarget.Workspace,
): Promise<T> {
	const update = (to: unknown) =>
		vscode.workspace.getConfiguration(undefined, root()).update(name, to, target);
	await update(value);
	try {
		return await use();
	} finally {
		await update(undefined);
	}
}

/** Types `text` key by key, as a person does. */
export async function type({ document, editor }: Shown, text: string): Promise<void> {
	const end = document.positionAt(document.getText().length);
	editor.selection = new vscode.Selection(end, end);
	for (const key of text) await vscode.commands.executeCommand('type', { text: key });
}

/** Checks that `label` completes at the `|` of `text`, in `name`, and imports `module`. */
export const adds = async (name: string, text: string, label: string, module: string) => {
	const cursor = text.indexOf('|');
	await withText(name, text.replace('|', ''), async (shown) => {
		await until(`${label} with its import in ${name}`, async () => {
			const at = shown.document.positionAt(cursor);
			const items = await completions(shown, at, { resolve: 2000 });
			return items
				.filter((item) => labelOf(item) === label)
				.flatMap((item) => item.additionalTextEdits ?? [])
				.find(({ newText }) => newText.includes(module));
		});
	});
};

/** The codes of the problems shown in `name`, once there are any. */
export const problems = (name: string) =>
	until(`problems of ${name}`, () => {
		const codes = vscode.languages
			.getDiagnostics(uriOf(name))
			.map(({ code }) => String(typeof code === 'object' ? code.value : code));
		return codes.length > 0 ? codes : undefined;
	});

export const script = (text: string) => `<script lang="ts">\n${text}\n</script>\n`;
