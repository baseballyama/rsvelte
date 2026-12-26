// Moves the selected markup to a new component, as the Svelte extension's "Extract Component"
// does; the server writes the edit.
import * as vscode from 'vscode';
import type { LanguageClient } from 'vscode-languageclient/node';

/** The command that extracts the selection of the active editor, named as the user names it. */
export function extractComponent(
	clientOf: (resource: { uri: vscode.Uri }) => LanguageClient | undefined,
): vscode.Disposable {
	return vscode.commands.registerTextEditorCommand(
		'rsvelte.extractComponent',
		async (editor, _edit, given?: string) => {
			if (editor.document.languageId !== 'svelte') return;
			const client = clientOf(editor.document);
			if (client === undefined) return;
			const filePath =
				given ??
				(await vscode.window.showInputBox({
					prompt: 'Component name',
					placeHolder: 'NewComponent',
				}));
			if (!filePath) return;
			const edit = await client.sendRequest<unknown>('$/extractComponent', {
				uri: editor.document.uri.toString(),
				range: client.code2ProtocolConverter.asRange(editor.selection),
				filePath,
			});
			if (edit === null) {
				void vscode.window.showWarningMessage(
					'rsvelte: select markup that starts and ends between words, outside the scripts and the style sheet.',
				);
				return;
			}
			const workspaceEdit = await client.protocol2CodeConverter.asWorkspaceEdit(
				edit as Parameters<LanguageClient['protocol2CodeConverter']['asWorkspaceEdit']>[0],
			);
			if (workspaceEdit !== undefined) await vscode.workspace.applyEdit(workspaceEdit);
		},
	);
}
