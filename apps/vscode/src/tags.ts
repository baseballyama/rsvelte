// Writes the end tag the server gives after the editor types a start tag's `>` or an end tag's
// `</` in a component, as the Svelte extension does through the same request.
import * as vscode from 'vscode';
import type { LanguageClient } from 'vscode-languageclient/node';
import { askedAt } from './typed.ts';

/** The request the server answers with the snippet to insert, or `null`. */
const METHOD = 'html/tag';

/** Closes tags in the components `clientOf` serves, while `html.autoClosingTags` is on. */
export function closeTags(
	clientOf: (document: vscode.TextDocument) => LanguageClient | undefined,
): vscode.Disposable {
	let waiting: ReturnType<typeof setTimeout> | undefined;
	return vscode.workspace.onDidChangeTextDocument(({ document, contentChanges }) => {
		const last = contentChanges.at(-1);
		const editor = vscode.window.activeTextEditor;
		if (last === undefined || editor?.document !== document || document.languageId !== 'svelte')
			return;
		if (!vscode.workspace.getConfiguration('html', document).get<boolean>('autoClosingTags', true))
			return;
		clearTimeout(waiting);
		const { text, rangeLength, range } = last;
		const { line, character } = range.start;
		const at = askedAt({ text, rangeLength, line, character });
		const client = clientOf(document);
		if (at === undefined || client === undefined) return;
		const position = new vscode.Position(at.line, at.character);
		const version = document.version;
		// As the Svelte extension does, after a pause, so a fast typist's next key comes first.
		waiting = setTimeout(async () => {
			waiting = undefined;
			const snippet = await client
				.sendRequest<string | null>(
					METHOD,
					client.code2ProtocolConverter.asTextDocumentPositionParams(document, position),
				)
				.catch(() => null);
			const active = vscode.window.activeTextEditor;
			if (!snippet || active?.document !== document || document.version !== version) return;
			const cursors = active.selections.map((selection) => selection.active);
			const places = cursors.some((cursor) => cursor.isEqual(position)) ? cursors : position;
			await active.insertSnippet(new vscode.SnippetString(snippet), places);
		}, 100);
	});
}
