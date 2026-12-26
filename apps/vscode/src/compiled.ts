// Shows the JavaScript or the style sheet the component in the editor compiles to, beside it.
import * as vscode from 'vscode';
import type { LanguageClient } from 'vscode-languageclient/node';

interface Compiled {
	js: { code: string };
	css: { code: string } | null;
}

/** The commands that show the code `clientOf` compiles for the component in the active editor. */
export function showCompiled(
	clientOf: (document: vscode.TextDocument) => LanguageClient | undefined,
): vscode.Disposable {
	return vscode.Disposable.from(
		show(clientOf, 'rsvelte.showCompiledCode', 'javascript', (compiled) => compiled.js.code),
		show(clientOf, 'rsvelte.showCompiledCss', 'css', (compiled) => compiled.css?.code),
	);
}

function show(
	clientOf: (document: vscode.TextDocument) => LanguageClient | undefined,
	command: string,
	language: string,
	code: (compiled: Compiled) => string | undefined,
): vscode.Disposable {
	return vscode.commands.registerCommand(command, async () => {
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
		const content = code(compiled);
		if (content === undefined) {
			void vscode.window.showInformationMessage('rsvelte: the component has no style sheet.');
			return;
		}
		const document = await vscode.workspace.openTextDocument({ language, content });
		await vscode.window.showTextDocument(document, vscode.ViewColumn.Beside, true);
	});
}
