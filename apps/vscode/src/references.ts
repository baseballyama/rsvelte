// Finds the places that import the file in the editor, or use the component, as the Svelte
// extension's commands do.
import * as vscode from 'vscode';
import type { LanguageClient } from 'vscode-languageclient/node';
import { showLocations, type Location } from './locations.ts';

/** The command that shows where `clientOf` finds the file in the active editor imported. */
export function findFileReferences(
	clientOf: (document: vscode.TextDocument) => LanguageClient | undefined,
): vscode.Disposable {
	return findReferences('rsvelte.findFileReferences', '$/getFileReferences', clientOf);
}

/** The command that shows where `clientOf` finds the component in the active editor used. */
export function findComponentReferences(
	clientOf: (document: vscode.TextDocument) => LanguageClient | undefined,
): vscode.Disposable {
	return findReferences('rsvelte.findComponentReferences', '$/getComponentReferences', clientOf);
}

/** The command `name` that shows the places the server's `method` finds for the active editor. */
function findReferences(
	name: string,
	method: string,
	clientOf: (document: vscode.TextDocument) => LanguageClient | undefined,
): vscode.Disposable {
	return vscode.commands.registerCommand(name, async () => {
		const document = vscode.window.activeTextEditor?.document;
		if (document === undefined) return;
		const client = clientOf(document);
		if (client === undefined) return;
		const uri = document.uri.toString();
		const locations = await client.sendRequest<Location[] | null>(method, uri);
		await showLocations(uri, { line: 0, character: 0 }, locations ?? []);
	});
}
