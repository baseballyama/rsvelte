// Shows the JavaScript the component in the editor compiles to, beside it.
import * as vscode from 'vscode';
import type { LanguageClient } from 'vscode-languageclient/node';

interface Compiled {
	js: { code: string };
}

/** The command that shows the code `clientOf` compiles for the component in the active editor. */
export function showCompiledCode(
	clientOf: (document: vscode.TextDocument) => LanguageClient | undefined,
): vscode.Disposable {
	return vscode.commands.registerCommand('rsvelte.showCompiledCode', async () => {
		const editor = vscode.window.activeTextEditor;
		if (editor?.document.languageId !== 'svelte') return;
		const client = clientOf(editor.document);
		if (client === undefined) return;
		const compiled = await client.sendRequest<Compiled | null>(
			'$/getCompiledCode',
			editor.document.uri.toString(),
		);
		if (compiled === null) {
			void vscode.window.showWarningMessage('rsvelte: the component does not compile.');
			return;
		}
		const document = await vscode.workspace.openTextDocument({
			language: 'javascript',
			content: compiled.js.code,
		});
		await vscode.window.showTextDocument(document, vscode.ViewColumn.Beside, true);
	});
}
