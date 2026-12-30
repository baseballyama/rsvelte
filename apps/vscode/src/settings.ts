// Answers the server's requests for settings with those of the folder it serves.
import * as vscode from 'vscode';
import type { ConfigurationMiddleware } from 'vscode-languageclient/node';
import { withoutOutranked } from './specific.ts';

/** The middleware of the client that serves `folder`. */
export function settingsOf(folder: vscode.WorkspaceFolder): Required<ConfigurationMiddleware> {
	return {
		async configuration(params, token, next) {
			// The type checker names no file, for which VS Code leaves out the settings of folders.
			const items = params.items.map((item) => ({ scopeUri: folder.uri.toString(), ...item }));
			const answer = await next({ items }, token);
			if (!Array.isArray(answer)) return answer;
			const unified = vscode.workspace.getConfiguration('js/ts', folder);
			const typescript = vscode.workspace.getConfiguration('typescript', folder);
			return answer.map((settings: unknown, i) =>
				items[i]?.section === 'js/ts'
					? withoutOutranked(settings, (name) => ({
							unified: unified.inspect(name),
							typescript: typescript.inspect(name),
						}))
					: settings,
			);
		},
	};
}
