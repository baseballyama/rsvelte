// Finds the places that import the file in the editor, as the Svelte extension's command does.
import * as vscode from 'vscode';
import type { LanguageClient } from 'vscode-languageclient/node';
import { showLocations, type Location } from './locations.ts';

/** The command that shows where `clientOf` finds the file in the active editor imported. */
export function findFileReferences(
	clientOf: (document: vscode.TextDocument) => LanguageClient | undefined,
): vscode.Disposable {
	return vscode.commands.registerCommand('rsvelte.findFileReferences', async () => {
		const document = vscode.window.activeTextEditor?.document;
		if (document === undefined) return;
		const client = clientOf(document);
		if (client === undefined) return;
		const uri = document.uri.toString();
		const locations = await client.sendRequest<Location[] | null>('$/getFileReferences', uri);
		await showLocations(uri, { line: 0, character: 0 }, locations ?? []);
	});
}
